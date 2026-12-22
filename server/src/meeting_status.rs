//! Status is derived from durable jobs and saved artifacts, never a client spinner.
use crate::{internal, ApiError, App};
use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    routing::get,
    Json, Router,
};
use serde_json::{json, Value};
use sqlx::Row;
pub fn routes() -> Router<App> {
    Router::new()
        .route("/api/v1/meetings/{id}/status", get(status))
        .route(
            "/api/v1/meetings/{id}/compress",
            axum::routing::post(compress),
        )
}
pub(crate) async fn queue_compression(
    app: &App,
    owner: &str,
    id: &str,
) -> Result<String, ApiError> {
    let m = crate::library::owned(app, owner, id).await?;
    if m.status != "ready" {
        return Err(ApiError(StatusCode::CONFLICT, "meeting_not_ready"));
    }
    crate::audio_compression::admit(app, owner, id, true).await?;
    sqlx::query_scalar("SELECT id FROM audio_compression_jobs WHERE owner_id=? AND meeting_id=? AND state IN ('queued','running') ORDER BY created_at DESC,rowid DESC LIMIT 1").bind(owner).bind(id).fetch_one(&app.db).await.map_err(internal)
}
async fn compress(
    State(app): State<App>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let (user, _) = app.authenticate(&headers).await?;
    let _guard = app.storage.lock().await;
    Ok(Json(
        json!({"id":queue_compression(&app,&user.id,&id).await?,"state":"queued"}),
    ))
}
async fn status(
    State(app): State<App>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    let (user, _) = app.authenticate(&headers).await?;
    let m = crate::library::owned(&app, &user.id, &id).await?;
    crate::audio_compression::schema(&app).await?;
    let mut jobs=sqlx::query("SELECT id,kind,state,error FROM processing_jobs WHERE owner_id=? AND meeting_id=? ORDER BY created_at DESC,rowid DESC").bind(&user.id).bind(&id).fetch_all(&app.db).await.map_err(internal)?.into_iter().map(|r|json!({"id":r.get::<String,_>("id"),"kind":r.get::<String,_>("kind"),"state":r.get::<String,_>("state"),"error":r.get::<Option<String>,_>("error")})).collect::<Vec<_>>();
    if let Some(r)=sqlx::query("SELECT state,error FROM audio_compression_jobs WHERE owner_id=? AND meeting_id=? ORDER BY created_at DESC,rowid DESC LIMIT 1").bind(&user.id).bind(&id).fetch_optional(&app.db).await.map_err(internal)?{jobs.push(json!({"kind":"compress","state":r.get::<String,_>("state"),"error":r.get::<Option<String>,_>("error")}));}
    let meta = &m.content.metadata;
    let saved = [
        ("title", "AI title", meta["title_manual"] == false),
        ("stt", "Transcription", !m.content.transcripts.is_empty()),
        ("summary", "Summarize", !m.content.summary.is_null()),
        (
            "action_items",
            "Action items",
            meta["action_items"]
                .as_array()
                .is_some_and(|a| !a.is_empty()),
        ),
        ("embed", "Embedding", meta.get("embedding").is_some()),
        (
            "voice",
            "Voice match",
            meta.get("server_voice_matching").is_some(),
        ),
        (
            "tts",
            "Read aloud",
            m.assets.iter().any(|a| a.kind == "tts"),
        ),
        (
            "compress",
            "Compress Audio",
            meta["audio_compression"]
                .as_object()
                .is_some_and(|v| !v.is_empty()),
        ),
    ];
    let actions=saved.into_iter().map(|(kind,label,exists)|{let job=jobs.iter().find(|j|j["kind"]==kind);json!({"kind":kind,"label":label,"state":job.map(|j|j["state"].clone()).unwrap_or_else(||json!(if exists{"done"}else{"not_run"})),"error":job.map(|j|j["error"].clone()),"hasSavedResult":exists,"jobId":job.map(|j|j["id"].clone())})}).collect::<Vec<_>>();
    let mut breakdown = std::collections::BTreeMap::<&str, u64>::new();
    for a in &m.assets {
        let key = match a.kind.as_str() {
            "audio" | "microphone" | "system" => "audio",
            "video" => "video",
            "attachment" | "image" => "attachments",
            "recording_metadata" => "metadata",
            _ => "other",
        };
        *breakdown.entry(key).or_default() += a.size;
    }
    let content_bytes = serde_json::to_vec(&m.content).map_err(internal)?.len() as u64;
    *breakdown.entry("metadata").or_default() += content_bytes;
    let indexes:i64=sqlx::query_scalar("SELECT COALESCE(SUM(COALESCE(length(CAST(p.passages AS BLOB)),0)+COALESCE(length(CAST(p.embedding AS BLOB)),0)+COALESCE(length(CAST(i.text AS BLOB)),0)),0) FROM library_assets a LEFT JOIN attachment_passages p ON p.asset_id=a.id LEFT JOIN attachment_indexes i ON i.asset_id=a.id WHERE a.meeting_id=?").bind(&id).fetch_one(&app.db).await.map_err(internal)?;
    let history:i64=sqlx::query_scalar("SELECT COALESCE(SUM(length(CAST(content AS BLOB))),0) FROM meeting_revisions WHERE meeting_id=?").bind(&id).fetch_one(&app.db).await.map_err(internal)?;
    breakdown.insert("attachment indexes", indexes as u64);
    breakdown.insert("saved revisions", history as u64);
    let vectors:Option<i64>=sqlx::query_scalar("SELECT length(CAST(vector AS BLOB))+length(CAST(model_identity AS BLOB)) FROM meeting_vectors WHERE meeting_id=?").bind(&id).fetch_optional(&app.db).await.map_err(internal)?;
    breakdown.insert("meeting index", vectors.unwrap_or(0) as u64);
    let total: u64 = breakdown.values().sum();
    Ok(Json(
        json!({"meetingId":id,"revision":m.revision,"actions":actions,"totalBytes":total,"breakdown":breakdown,"files":m.assets.iter().map(|a|json!({"id":a.id,"name":a.name,"kind":a.kind,"bytes":a.size})).collect::<Vec<_>>(),"sizeNote":"Logical saved content and reserved media bytes; database/filesystem overhead and disposable media caches are excluded."}),
    ))
}

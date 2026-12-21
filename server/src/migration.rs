//! Migration replacement keeps the existing meeting until every new asset is verified.
use crate::{internal, ApiError, App};
use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    routing::post,
    Json, Router,
};
use meetily_server_client::library::ImportMeeting;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::Row;

pub fn routes() -> Router<App> {
    Router::new().route("/api/v1/migrations/probe", post(probe))
}
async fn schema(app: &App) -> Result<(), ApiError> {
    sqlx::query("CREATE TABLE IF NOT EXISTS migration_replacements (owner_id TEXT NOT NULL,meeting_id TEXT PRIMARY KEY,target_id TEXT NOT NULL)").execute(&app.db).await.map_err(internal)?;
    Ok(())
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Probe {
    recording_id: String,
    title: String,
    created_at: String,
}
async fn probe(
    State(app): State<App>,
    headers: HeaderMap,
    Json(input): Json<Probe>,
) -> Result<Json<Value>, ApiError> {
    let (user, _) = app.authenticate(&headers).await?;
    if input.recording_id.is_empty()
        || input.recording_id.len() > 240
        || input.title.len() > 1000
        || input.created_at.len() > 100
    {
        return Err(ApiError(StatusCode::BAD_REQUEST, "invalid_migration_probe"));
    }
    let rows=sqlx::query("SELECT id,title,revision,status,recording_id FROM library_meetings WHERE owner_id=? AND deleted=0 AND (recording_id=? OR (json_valid(content) AND json_extract(content,'$.metadata.migration_source_recording_id')=?) OR (title=? AND created_at=?)) ORDER BY id LIMIT 20")
 .bind(&user.id).bind(&input.recording_id).bind(&input.recording_id).bind(&input.title).bind(&input.created_at).fetch_all(&app.db).await.map_err(internal)?;
    Ok(Json(
        json!({"conflicts":rows.into_iter().map(|r|json!({"id":r.get::<String,_>("id"),"title":r.get::<String,_>("title"),"revision":r.get::<i64,_>("revision"),"status":r.get::<String,_>("status")})).collect::<Vec<_>>()}),
    ))
}
fn replacement(metadata: &Value) -> Result<Option<(&str, i64)>, ApiError> {
    let Some(v) = metadata.get("migration_replace") else {
        return Ok(None);
    };
    let id = v["id"]
        .as_str()
        .filter(|s| uuid::Uuid::parse_str(s).is_ok())
        .ok_or(ApiError(
            StatusCode::BAD_REQUEST,
            "invalid_migration_replacement",
        ))?;
    let revision = v["revision"].as_i64().filter(|n| *n >= 0).ok_or(ApiError(
        StatusCode::BAD_REQUEST,
        "invalid_migration_replacement",
    ))?;
    Ok(Some((id, revision)))
}
pub async fn validate(app: &App, owner: &str, input: &ImportMeeting) -> Result<(), ApiError> {
    if let Some((id, revision)) = replacement(&input.content.metadata)? {
        let current: Option<(i64, String)> = sqlx::query_as(
            "SELECT revision,status FROM library_meetings WHERE owner_id=? AND id=? AND deleted=0",
        )
        .bind(owner)
        .bind(id)
        .fetch_optional(&app.db)
        .await
        .map_err(internal)?;
        if current != Some((revision, "ready".into())) {
            return Err(ApiError(StatusCode::CONFLICT, "migration_target_changed"));
        }
        if !input.recording_id.starts_with("migration:") {
            return Err(ApiError(
                StatusCode::BAD_REQUEST,
                "migration_requires_new_upload",
            ));
        }
    }
    Ok(())
}
pub async fn finish(app: &App, owner: &str, id: &str, metadata: &Value) -> Result<(), ApiError> {
    schema(app).await?;
    let mut tx = app.db.begin().await.map_err(internal)?;
    if let Some((target, revision)) = replacement(metadata)? {
        let done:bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM migration_replacements WHERE owner_id=? AND meeting_id=? AND target_id=?)").bind(owner).bind(id).bind(target).fetch_one(&mut *tx).await.map_err(internal)?;
        if !done {
            let assets: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM library_assets WHERE meeting_id=? AND complete=0)",
            )
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(internal)?;
            if assets {
                return Err(ApiError(
                    StatusCode::CONFLICT,
                    "migration_assets_not_verified",
                ));
            }
            let changed=sqlx::query("UPDATE library_meetings SET deleted=1,revision=revision+1 WHERE owner_id=? AND id=? AND revision=? AND status='ready' AND deleted=0")
    .bind(owner).bind(target).bind(revision).execute(&mut *tx).await.map_err(internal)?.rows_affected();
            if changed != 1 {
                return Err(ApiError(StatusCode::CONFLICT, "migration_target_changed"));
            }
            sqlx::query(
                "INSERT INTO migration_replacements(owner_id,meeting_id,target_id) VALUES(?,?,?)",
            )
            .bind(owner)
            .bind(id)
            .bind(target)
            .execute(&mut *tx)
            .await
            .map_err(internal)?;
        }
    }
    sqlx::query(
        "UPDATE library_meetings SET status='ready' WHERE id=? AND owner_id=? AND deleted=0",
    )
    .bind(id)
    .bind(owner)
    .execute(&mut *tx)
    .await
    .map_err(internal)?;
    tx.commit().await.map_err(internal)?;
    Ok(())
}

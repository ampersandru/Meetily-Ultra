use crate::{internal, ApiError, App};
use axum::{
    body::{Body, Bytes},
    extract::{DefaultBodyLimit, Path, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post, put},
    Json, Router,
};
use meetily_server_client::library::{
    Asset, AssetPlan, EditMeeting, Group, ImportMeeting, Meeting,
};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use sqlx::Row;
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use uuid::Uuid;

const CHUNK: usize = 4 * 1024 * 1024;

fn bad() -> ApiError {
    ApiError(StatusCode::BAD_REQUEST, "invalid_library_request")
}
fn missing() -> ApiError {
    ApiError(StatusCode::NOT_FOUND, "resource_not_found")
}
fn conflict() -> ApiError {
    ApiError(StatusCode::CONFLICT, "revision_or_upload_conflict")
}

pub fn routes() -> Router<App> {
    Router::new()
        .merge(crate::migration::routes())
        .route("/api/v1/storage-usage", get(storage_usage))
        .route("/api/v1/group-layout/default", post(save_default_layout))
        .route("/api/v1/assets", get(list_assets))
        .route("/api/v1/actions", get(list_actions))
        .route("/api/v1/assets/{id}", get(asset_detail))
        .route("/api/v1/meetings", get(list).post(import))
        .route("/api/v1/trash", get(list_trash))
        .route("/api/v1/trash/{id}/restore", post(restore_trash))
        .route("/api/v1/meetings/{id}", get(detail).put(edit).delete(trash))
        .route("/api/v1/meetings/{id}/finalize", post(finalize_meeting))
        .route("/api/v1/meetings/{id}/reconcile", post(reconcile))
        .route("/api/v1/meetings/{id}/local-metadata", post(local_metadata))
        .route("/api/v1/groups", get(groups).post(create_group))
        .route(
            "/api/v1/groups/{id}",
            get(group_detail).put(update_group).delete(delete_group),
        )
        .route("/api/v1/groups/{id}/assets", post(group_asset))
        .route("/api/v1/meetings/{id}/assets", post(meeting_asset))
        .route("/api/v1/assets/{id}/chunks", put(chunk))
        .route("/api/v1/assets/{id}/finalize", post(finalize_asset))
        .route("/api/v1/assets/{id}/content", get(content))
        .layer(DefaultBodyLimit::max(8 * 1024 * 1024))
}

fn asset(row: &sqlx::sqlite::SqliteRow) -> Asset {
    Asset {
        id: row.get("id"),
        key: row.get("asset_key"),
        name: row.get("name"),
        kind: row.get("kind"),
        size: row.get::<i64, _>("size") as u64,
        sha256: row.get("sha256"),
        offset: row.get::<i64, _>("offset") as u64,
        complete: row.get("complete"),
        audio_time: row.get("audio_time"),
    }
}
pub(crate) async fn owned(app: &App, owner: &str, id: &str) -> Result<Meeting, ApiError> {
    let row = sqlx::query("SELECT * FROM library_meetings WHERE id=? AND owner_id=? AND deleted=0")
        .bind(id)
        .bind(owner)
        .fetch_optional(&app.db)
        .await
        .map_err(internal)?
        .ok_or_else(missing)?;
    let assets = sqlx::query("SELECT * FROM library_assets WHERE meeting_id=? ORDER BY asset_key")
        .bind(id)
        .fetch_all(&app.db)
        .await
        .map_err(internal)?;
    Ok(Meeting {
        id: row.get("id"),
        title: row.get("title"),
        created_at: row.get("created_at"),
        duration_seconds: row.get("duration"),
        revision: row.get("revision"),
        group_id: row.get("group_id"),
        status: row.get("status"),
        content: {let mut content=serde_json::from_str(row.get("content")).map_err(internal)?;crate::post_call::normalize_mobile_words(&mut content);content},
        assets: assets.iter().map(asset).collect(),
    })
}
pub(crate) async fn own_asset(app: &App, owner: &str, id: &str) -> Result<Asset, ApiError> {
    let row=sqlx::query("SELECT a.* FROM library_assets a LEFT JOIN library_meetings m ON m.id=a.meeting_id LEFT JOIN library_groups g ON g.id=a.group_id WHERE a.id=? AND (m.owner_id=? AND m.deleted=0 OR g.owner_id=?)")
        .bind(id).bind(owner).bind(owner).fetch_optional(&app.db).await.map_err(internal)?.ok_or_else(missing)?;
    Ok(asset(&row))
}
#[derive(Deserialize)]
struct Filter {
    after: Option<String>,
    q: Option<String>,
    group: Option<String>,
}
async fn list(
    State(app): State<App>,
    headers: HeaderMap,
    Query(filter): Query<Filter>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let (user, _) = app.authenticate(&headers).await?;
    let q = filter.q.unwrap_or_default();
    if q.len() > 256 {
        return Err(bad());
    }
    let rows=sqlx::query("SELECT id,title,created_at,duration,revision,group_id,status,substr(json_extract(content,'$.summary'),1,20000) AS summary,json_extract(content,'$.metadata.summary_preview') AS preview,json_extract(content,'$.metadata.person_speakers') AS people,(SELECT json_group_array(json_object('speaker',speaker,'personId',person,'messageCount',n,'speakingSeconds',seconds,'excerpt',excerpt)) FROM (SELECT json_extract(t.value,'$.speaker') AS speaker,COALESCE(json_extract(t.value,'$.person_id'),json_extract(t.value,'$.personId')) AS person,count(*) AS n,sum(MAX(0,COALESCE(json_extract(t.value,'$.audio_end_time'),json_extract(t.value,'$.end'),0)-COALESCE(json_extract(t.value,'$.audio_start_time'),json_extract(t.value,'$.start'),0))) AS seconds,substr(COALESCE(json_extract(t.value,'$.transcript'),json_extract(t.value,'$.text'),''),1,200) AS excerpt FROM json_each(library_meetings.content,'$.transcripts') t GROUP BY speaker,person LIMIT 1000)) AS participants FROM library_meetings WHERE owner_id=? AND deleted=0 AND id>? AND (?='' OR instr(lower(title || content),lower(?))>0) AND (? IS NULL OR group_id=?) ORDER BY id LIMIT 101")
        .bind(user.id).bind(filter.after.unwrap_or_default()).bind(&q).bind(&q).bind(&filter.group).bind(&filter.group).fetch_all(&app.db).await.map_err(internal)?;
    let next = if rows.len() > 100 {
        Some(rows[99].get::<String, _>("id"))
    } else {
        None
    };
    let meetings=rows.iter().take(100).map(|r|{
        let parsed=|column:&str|r.get::<Option<String>,_>(column).and_then(|s|serde_json::from_str::<serde_json::Value>(&s).ok());
        let raw=r.get::<Option<String>,_>("summary");
        let summary=parsed("summary").unwrap_or_else(||raw.clone().map(serde_json::Value::String).unwrap_or_default());
        let preview=parsed("preview").filter(|p|p["summary"]["blocks"][0]["content"].as_str().is_some_and(|s|!s.is_empty())).unwrap_or_else(||crate::summary_preview::preview(&summary));
        serde_json::json!({"id":r.get::<String,_>("id"),"title":r.get::<String,_>("title"),"created_at":r.get::<String,_>("created_at"),"duration_seconds":r.get::<f64,_>("duration"),"revision":r.get::<i64,_>("revision"),"group_id":r.get::<Option<String>,_>("group_id"),"status":r.get::<String,_>("status"),"assets":[],"content":{"transcripts":[],"notes":null,"summary":summary,"metadata":{"summary_preview":preview,"person_speakers":parsed("people")}},"overview":{"participants":parsed("participants").unwrap_or(serde_json::json!([]))}})
    }).collect::<Vec<_>>();
    Ok(Json(serde_json::json!({"meetings":meetings,"next":next})))
}

async fn detail(
    State(app): State<App>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<Meeting>, ApiError> {
    let (user, _) = app.authenticate(&headers).await?;
    Ok(Json(owned(&app, &user.id, &id).await?))
}
fn validate(input: &ImportMeeting) -> Result<(), ApiError> {
    if input.recording_id.is_empty()
        || input.recording_id.len() > 128
        || input.title.trim().is_empty()
        || input.title.len() > 500
        || input.created_at.len() > 64
        || !input.duration_seconds.is_finite()
        || input.duration_seconds < 0.0
        || input.assets.len() > 512
        || input
            .group_name
            .as_ref()
            .is_some_and(|n| n.is_empty() || n.len() > 200)
    {
        return Err(bad());
    }
    let mut keys = std::collections::HashSet::new();
    for a in &input.assets {
        if a.key.is_empty()
            || a.key.len() > 128
            || !keys.insert(&a.key)
            || a.name.is_empty()
            || a.name.len() > 255
            || a.name.contains(['/', '\\', '\r', '\n', '\0'])
            || ![
                "recording_metadata",
                "audio",
                "microphone",
                "system",
                "attachment",
                "image",
                "video",
            ]
            .contains(&a.kind.as_str())
            || a.size > 8 * 1024 * 1024 * 1024
            || a.sha256.len() != 64
            || !a.sha256.bytes().all(|b| b.is_ascii_hexdigit())
            || a.audio_time.is_some_and(|v| !v.is_finite() || v < 0.0)
        {
            return Err(bad());
        }
    }
    Ok(())
}
async fn import(
    State(app): State<App>,
    headers: HeaderMap,
    Json(input): Json<ImportMeeting>,
) -> Result<Json<Meeting>, ApiError> {
    let (user, _) = app.authenticate(&headers).await?;
    validate(&input)?;
    let hash = hex::encode(Sha256::digest(
        serde_json::to_vec(&input).map_err(internal)?,
    ));
    // One owner serializes reservation, file checkpoint and finalization mutations.
    let _storage = app.storage.lock().await;
    if let Some(row)=sqlx::query("SELECT id,manifest_hash FROM library_meetings WHERE owner_id=? AND recording_id=? AND deleted=0").bind(&user.id).bind(&input.recording_id).fetch_optional(&app.db).await.map_err(internal)? {
        if row.get::<String,_>("manifest_hash")!=hash {return Err(conflict());}
        return Ok(Json(owned(&app,&user.id,row.get("id")).await?));
    }
    crate::migration::validate(&app,&user.id,&input).await?;
    let reserved:i64=sqlx::query_scalar("SELECT COALESCE(sum(a.size),0) FROM library_assets a LEFT JOIN library_meetings m ON m.id=a.meeting_id LEFT JOIN library_groups g ON g.id=a.group_id WHERE COALESCE(m.owner_id,g.owner_id)=?").bind(&user.id).fetch_one(&app.db).await.map_err(internal)?;
    let requested: u64 = input.assets.iter().map(|a| a.size).sum();
    let quota=crate::storage_policy::quota(&app,&user.id).await?;
    if requested > quota || reserved.max(0) as u64 + requested > quota {
        return Err(ApiError(
            StatusCode::PAYLOAD_TOO_LARGE,
            "user_storage_quota_exceeded",
        ));
    }
    let id = Uuid::new_v4().to_string();
    let mut tx = app.db.begin().await.map_err(internal)?;
    let group_id = if let Some(name) = &input.group_name {
        let group = Uuid::new_v4().to_string();
        sqlx::query("INSERT OR IGNORE INTO library_groups (id,owner_id,name) VALUES (?,?,?)")
            .bind(&group)
            .bind(&user.id)
            .bind(name)
            .execute(&mut *tx)
            .await
            .map_err(internal)?;
        Some(
            sqlx::query_scalar::<_, String>(
                "SELECT id FROM library_groups WHERE owner_id=? AND name=?",
            )
            .bind(&user.id)
            .bind(name)
            .fetch_one(&mut *tx)
            .await
            .map_err(internal)?,
        )
    } else {
        None
    };
    sqlx::query("INSERT INTO library_meetings (id,owner_id,recording_id,title,created_at,duration,group_id,content,manifest_hash) VALUES (?,?,?,?,?,?,?,?,?)")
        .bind(&id).bind(&user.id).bind(&input.recording_id).bind(&input.title).bind(&input.created_at).bind(input.duration_seconds).bind(group_id).bind(serde_json::to_string(&input.content).map_err(internal)?).bind(hash).execute(&mut *tx).await.map_err(internal)?;
    for a in input.assets {
        sqlx::query("INSERT INTO library_assets (id,meeting_id,asset_key,name,kind,size,sha256,audio_time) VALUES (?,?,?,?,?,?,?,?)")
            .bind(Uuid::new_v4().to_string()).bind(&id).bind(a.key).bind(a.name).bind(a.kind).bind(a.size as i64).bind(a.sha256.to_ascii_lowercase()).bind(a.audio_time).execute(&mut *tx).await.map_err(internal)?;
    }
    tx.commit().await.map_err(internal)?;
    Ok(Json(owned(&app, &user.id, &id).await?))
}
async fn edit(
    State(app): State<App>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(input): Json<EditMeeting>,
) -> Result<Json<Meeting>, ApiError> {
    let (user, _) = app.authenticate(&headers).await?;
    let _storage = app.storage.lock().await;
    owned(&app, &user.id, &id).await?;
    if input.title.trim().is_empty() || input.title.len() > 500 {
        return Err(bad());
    }
    if let Some(group) = &input.group_id {
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM library_groups WHERE id=? AND owner_id=?)",
        )
        .bind(group)
        .bind(&user.id)
        .fetch_one(&app.db)
        .await
        .map_err(internal)?;
        if !exists {
            return Err(missing());
        }
    }
    let result=sqlx::query("UPDATE library_meetings SET title=?,content=?,group_id=?,revision=revision+1 WHERE id=? AND owner_id=? AND revision=? AND status='ready' AND deleted=0")
        .bind(input.title).bind(serde_json::to_string(&input.content).map_err(internal)?).bind(input.group_id).bind(&id).bind(&user.id).bind(input.revision).execute(&app.db).await.map_err(internal)?;
    if result.rows_affected() != 1 {
        return Err(conflict());
    }
    Ok(Json(owned(&app, &user.id, &id).await?))
}
async fn trash(
    State(app): State<App>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let (user, _) = app.authenticate(&headers).await?;
    let _storage = app.storage.lock().await;
    let result=sqlx::query("UPDATE library_meetings SET deleted=1,revision=revision+1 WHERE id=? AND owner_id=? AND deleted=0").bind(&id).bind(user.id).execute(&app.db).await.map_err(internal)?;
    if result.rows_affected() == 0 {
        return Err(missing());
    }
    sqlx::query("UPDATE processing_jobs SET state=CASE WHEN state='queued' THEN 'canceled' ELSE 'cancel_requested' END WHERE meeting_id=? AND state IN ('queued','running')").bind(&id).execute(&app.db).await.map_err(internal)?;
    Ok(StatusCode::NO_CONTENT)
}
async fn groups(State(app): State<App>, headers: HeaderMap) -> Result<Json<Vec<Group>>, ApiError> {
    let (user, _) = app.authenticate(&headers).await?;
    let rows =
        sqlx::query("SELECT g.id,g.name,COALESCE(d.metadata,'{}') AS metadata FROM library_groups g LEFT JOIN library_group_details d ON d.group_id=g.id WHERE owner_id=? ORDER BY name LIMIT 1000")
            .bind(user.id)
            .fetch_all(&app.db)
            .await
            .map_err(internal)?;
    Ok(Json(
        rows.iter()
            .map(|r| Group {
                id: r.get("id"),
                name: r.get("name"),
                metadata: serde_json::from_str(r.get("metadata")).unwrap_or_default(),
            })
            .collect(),
    ))
}
#[derive(Deserialize)]
struct GroupInput {
    name: String,
    #[serde(default)]
    metadata: serde_json::Value,
}
async fn create_group(
    State(app): State<App>,
    headers: HeaderMap,
    Json(input): Json<GroupInput>,
) -> Result<Json<Group>, ApiError> {
    let (user, _) = app.authenticate(&headers).await?;
    if input.name.trim().is_empty()
        || input.name.len() > 200
        || input.metadata.to_string().len() > 256 * 1024
    {
        return Err(bad());
    }
    let id = Uuid::new_v4().to_string();
    let mut tx = app.db.begin().await.map_err(internal)?;
    sqlx::query("INSERT INTO library_groups (id,owner_id,name) VALUES (?,?,?)")
        .bind(&id)
        .bind(user.id)
        .bind(&input.name)
        .execute(&mut *tx)
        .await
        .map_err(|e| {
            if e.as_database_error()
                .is_some_and(|e| e.is_unique_violation())
            {
                conflict()
            } else {
                internal(e)
            }
        })?;
    sqlx::query("INSERT INTO library_group_details (group_id,metadata) VALUES (?,?)")
        .bind(&id)
        .bind(input.metadata.to_string())
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    tx.commit().await.map_err(internal)?;
    Ok(Json(Group {
        id,
        name: input.name,
        metadata: input.metadata,
    }))
}
#[derive(Deserialize)]
struct Offset {
    offset: u64,
}
async fn chunk(
    State(app): State<App>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Query(offset): Query<Offset>,
    bytes: Bytes,
) -> Result<Json<Asset>, ApiError> {
    let (user, _) = app.authenticate(&headers).await?;
    if bytes.is_empty() || bytes.len() > CHUNK {
        return Err(bad());
    }
    let _storage = app.storage.lock().await;
    let a = own_asset(&app, &user.id, &id).await?;
    if a.complete || a.offset != offset.offset || a.offset + bytes.len() as u64 > a.size {
        return Err(conflict());
    }
    let path = app.media.join(format!("{}.part", a.id));
    if tokio::fs::symlink_metadata(&path)
        .await
        .is_ok_and(|m| m.file_type().is_symlink())
    {
        return Err(internal("unsafe storage"));
    }
    let mut file = tokio::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(path)
        .await
        .map_err(internal)?;
    // DB offset is the durable acknowledgment. Discard an unacknowledged crash tail.
    if file.metadata().await.map_err(internal)?.len() < a.offset {
        return Err(internal("missing upload bytes"));
    }
    file.set_len(a.offset).await.map_err(internal)?;
    file.seek(std::io::SeekFrom::Start(a.offset))
        .await
        .map_err(internal)?;
    file.write_all(&bytes).await.map_err(internal)?;
    file.sync_all().await.map_err(internal)?;
    sqlx::query("UPDATE library_assets SET offset=? WHERE id=?")
        .bind((a.offset + bytes.len() as u64) as i64)
        .bind(&id)
        .execute(&app.db)
        .await
        .map_err(internal)?;
    Ok(Json(own_asset(&app, &user.id, &id).await?))
}
pub(crate) fn file_hash(path: &std::path::Path) -> std::io::Result<String> {
    use std::io::Read;
    let mut file = std::fs::File::open(path)?;
    let mut hash = Sha256::new();
    let mut buffer = [0; 65536];
    loop {
        let size = file.read(&mut buffer)?;
        if size == 0 {
            break;
        }
        hash.update(&buffer[..size]);
    }
    Ok(hex::encode(hash.finalize()))
}
async fn admit_attachment_index(app:&App,owner:&str,asset:&Asset){
 if let Err(error)=crate::documents::enqueue_auto(app,owner,asset).await {
  // The verified receipt is committed already. Optional index admission must
  // not turn a successful transfer into HTTP 500 or block profile migration.
  eprintln!("Attachment auto-index admission failed for {}: {error:?}",asset.id);
  let _=sqlx::query("INSERT INTO attachment_jobs(id,owner_id,asset_id,state,error,stage,created_at) VALUES(?,?,?,'failed','auto_index_admission_failed','Retry Index after checking server logs',?)").bind(Uuid::new_v4().to_string()).bind(owner).bind(&asset.id).bind(crate::now()).execute(&app.db).await;
 }
}
async fn finalize_asset(
    State(app): State<App>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<Asset>, ApiError> {
    let (user, _) = app.authenticate(&headers).await?;
    let finalized = {
        let _storage = app.storage.lock().await;
        let a = own_asset(&app, &user.id, &id).await?;
        if !a.complete {
        if a.offset != a.size {
            return Err(conflict());
        }
        let part = app.media.join(format!("{}.part", a.id));
        let target = app.media.join(&a.id);
        let source = if target.exists() {
            target.clone()
        } else {
            part.clone()
        };
        if a.size == 0 && !source.exists() {
            tokio::fs::File::create(&part).await.map_err(internal)?;
        }
        if tokio::fs::symlink_metadata(&source)
            .await
            .map_err(internal)?
            .file_type()
            .is_symlink()
        {
            return Err(internal("unsafe storage"));
        }
        let expected = a.sha256.clone();
        let size = a.size;
        let valid = tokio::task::spawn_blocking(move || -> std::io::Result<bool> {
            Ok(std::fs::metadata(&source)?.len() == size && file_hash(&source)? == expected)
        })
        .await
        .map_err(internal)?
        .map_err(internal)?;
        if !valid {
            sqlx::query("UPDATE library_assets SET offset=0 WHERE id=?")
                .bind(&id)
                .execute(&app.db)
                .await
                .map_err(internal)?;
            return Err(ApiError(
                StatusCode::UNPROCESSABLE_ENTITY,
                "asset_digest_mismatch_restart_upload",
            ));
        }
        if !target.exists() {
            tokio::fs::rename(part, target).await.map_err(internal)?;
        }
        sqlx::query("UPDATE library_assets SET complete=1 WHERE id=?")
            .bind(&id)
            .execute(&app.db)
            .await
            .map_err(internal)?;
        }
        own_asset(&app, &user.id, &id).await?
    };
    // Storage lock is released before durable auto-index admission.
    admit_attachment_index(&app,&user.id,&finalized).await;
    Ok(Json(finalized))
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LocalMetadata {
    recording_id: String,
    annotations: Vec<serde_json::Value>,
    transcripts: Vec<serde_json::Value>,
}
async fn local_metadata(
    State(app): State<App>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(input): Json<LocalMetadata>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let (user, _) = app.authenticate(&headers).await?;
    let _guard = app.storage.lock().await;
    let m = owned(&app, &user.id, &id).await?;
    let recording: String =
        sqlx::query_scalar("SELECT recording_id FROM library_meetings WHERE id=? AND owner_id=?")
            .bind(&id)
            .bind(&user.id)
            .fetch_one(&app.db)
            .await
            .map_err(internal)?;
    if recording != input.recording_id
        || !recording.starts_with("desktop:")
        || input.annotations.len() > 2000
        || input.transcripts.len() > 2000
    {
        return Err(bad());
    }
    let busy:bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM processing_jobs WHERE meeting_id=? AND state IN('queued','running','cancel_requested'))").bind(&id).fetch_one(&app.db).await.map_err(internal)?;
    if busy {
        return Ok(Json(serde_json::json!({"done":false,"changed":false})));
    }
    let mut seen = m.content.metadata["imported_annotation_ids"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    for a in m.content.metadata["annotations"]
        .as_array()
        .into_iter()
        .flatten()
    {
        if !seen.contains(&a["id"]) {
            seen.push(a["id"].clone())
        }
    }
    let additions = input
        .annotations
        .into_iter()
        .filter(|a| {
            !seen.contains(&a["id"])
                && a["id"]
                    .as_str()
                    .is_some_and(|id| uuid::Uuid::parse_str(id).is_ok())
                && ["bookmark", "highlight"]
                    .iter()
                    .any(|kind| a["kind"] == *kind)
                && a["quote"].as_str().is_some_and(|s| s.len() <= 200000)
        })
        .collect::<Vec<_>>();
    if additions.is_empty() {
        return Ok(Json(serde_json::json!({"done":true,"changed":false})));
    }
    let mut original = m.content.clone();
    original.transcripts = input.transcripts;
    original.metadata["annotations"] = serde_json::json!(additions);
    crate::post_call::remap_annotations(&mut original, &m.content.transcripts);
    let mut content = m.content.clone();
    let mut marks = content.metadata["annotations"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    for mark in original.metadata["annotations"]
        .as_array()
        .into_iter()
        .flatten()
    {
        seen.push(mark["id"].clone());
        marks.push(mark.clone());
    }
    content.metadata["annotations"] = serde_json::json!(marks);
    content.metadata["imported_annotation_ids"] = serde_json::json!(seen);
    sqlx::query("UPDATE library_meetings SET content=?,revision=revision+1 WHERE id=? AND owner_id=? AND revision=?").bind(serde_json::to_string(&content).map_err(internal)?).bind(id).bind(user.id).bind(m.revision).execute(&app.db).await.map_err(internal)?;
    Ok(Json(serde_json::json!({"done":true,"changed":true})))
}
async fn reconcile(
    State(app): State<App>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<Meeting>, ApiError> {
    let (user, _) = app.authenticate(&headers).await?;
    let _guard = app.storage.lock().await;
    crate::meeting_repair::repair(&app, &user.id, &id).await?;
    Ok(Json(owned(&app, &user.id, &id).await?))
}
async fn finalize_meeting(
    State(app): State<App>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<Meeting>, ApiError> {
    let (user, _) = app.authenticate(&headers).await?;
    let _storage = app.storage.lock().await;
    let meeting = owned(&app, &user.id, &id).await?;
    if meeting.assets.iter().any(|a| !a.complete) {
        return Err(conflict());
    }
    crate::post_call::import_contacts(&app, &user.id, &id).await?;
    if meeting.content.metadata.get("remote_post").is_some()
        || meeting.content.metadata.get("contact_exports").is_some()
    {
        crate::meeting_repair::repair(&app, &user.id, &id).await?;
    }
    if meeting.content.metadata["migration_import"] != true { crate::post_call::admit(&app, &user.id, &id).await?; }
    let meeting = owned(&app, &user.id, &id).await?;
    crate::migration::finish(&app,&user.id,&id,&meeting.content.metadata).await?;
    if meeting
        .content
        .metadata
        .get("remote_post")
        .and_then(|v| v.as_bool())
        == Some(true)
    {
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM processing_jobs WHERE meeting_id=? AND kind='stt')",
        )
        .bind(&id)
        .fetch_one(&app.db)
        .await
        .map_err(internal)?;
        if !exists {crate::processing::queue_automatic(&app,&user.id,&id,"stt",meeting.revision).await?;}
    }
    if meeting.content.metadata["migration_import"] != true { crate::post_call::schedule(&app, &user.id, &id, None).await?; }
    if let Err(error)=crate::audio_compression::admit(&app,&user.id,&id,false).await{eprintln!("Optional audio compression admission failed: {error:?}");}
    let result=owned(&app,&user.id,&id).await?;
    drop(_storage);
    for asset in result.assets.iter().filter(|a|a.key.starts_with("merged:")){admit_attachment_index(&app,&user.id,asset).await;}
    Ok(Json(result))
}
pub(crate) fn content_disposition(kind: &str, name: &str) -> String {
    let disp = if kind == "attachment" {
        "attachment"
    } else {
        "inline"
    };
    let clean: String = name
        .chars()
        .filter(|c| !c.is_control())
        .map(|c| if c == '/' || c == '\\' { '_' } else { c })
        .take(255)
        .collect();
    let clean = clean.trim();
    let safe_name = if clean.is_empty() || clean == "." || clean == ".." {
        "download"
    } else {
        clean
    };
    let ascii: String = safe_name
        .chars()
        .map(|c| {
            if c.is_ascii_graphic() && c != '"' && c != '\\' && c != ';' {
                c
            } else if c == ' ' {
                ' '
            } else {
                '_'
            }
        })
        .collect();
    let ascii = ascii.trim();
    let ascii = if ascii.is_empty() || ascii.chars().all(|c| c == '.' || c == '_') {
        "download"
    } else {
        ascii
    };
    let mut encoded = String::with_capacity(safe_name.len() * 3);
    for b in safe_name.as_bytes() {
        let attr_char = b.is_ascii_alphanumeric()
            || matches!(
                *b,
                b'!' | b'#' | b'$' | b'&' | b'+' | b'-' | b'.' | b'^' | b'_' | b'`' | b'|' | b'~'
            );
        if attr_char {
            encoded.push(*b as char);
        } else {
            use std::fmt::Write;
            let _ = write!(encoded, "%{b:02X}");
        }
    }
    format!("{disp}; filename=\"{ascii}\"; filename*=UTF-8''{encoded}")
}
fn mime(name: &str) -> &'static str {
    match name
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "mp4" | "m4a" => "audio/mp4",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "webm" => "audio/webm",
        "ogg" => "audio/ogg",
        "flac" => "audio/flac",
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        _ => "application/octet-stream",
    }
}
pub(crate) fn byte_range(value: Option<&str>, size: u64) -> Result<(u64, u64, bool), ApiError> {
    if size == 0 {
        return if value.is_some() {
            Err(ApiError(StatusCode::RANGE_NOT_SATISFIABLE, "invalid_range"))
        } else {
            Ok((0, 0, false))
        };
    }
    let Some(value) = value else {
        return Ok((0, size, false));
    };
    let invalid = || ApiError(StatusCode::RANGE_NOT_SATISFIABLE, "invalid_range");
    let (start, end) = value
        .strip_prefix("bytes=")
        .and_then(|s| s.split_once('-'))
        .filter(|(_, b)| !b.contains(','))
        .ok_or_else(invalid)?;
    let (start, end) = if start.is_empty() {
        let count: u64 = end.parse().map_err(|_| invalid())?;
        if count == 0 {
            return Err(invalid());
        }
        (size.saturating_sub(count), size - 1)
    } else {
        let start: u64 = start.parse().map_err(|_| invalid())?;
        let end = if end.is_empty() {
            size - 1
        } else {
            end.parse::<u64>().map_err(|_| invalid())?.min(size - 1)
        };
        (start, end)
    };
    if start >= size || end < start {
        return Err(invalid());
    }
    Ok((start, end - start + 1, true))
}
async fn content(
    State(app): State<App>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Response, ApiError> {
    let (user, _) = app.authenticate(&headers).await?;
    let _media_read = app.storage.lock().await;
    let a = own_asset(&app, &user.id, &id).await?;
    if !a.complete {
        return Err(conflict());
    }
    let (start, len, partial) = byte_range(
        headers.get(header::RANGE).and_then(|h| h.to_str().ok()),
        a.size,
    )?;
    let path = app.media.join(&a.id);
    if tokio::fs::symlink_metadata(&path)
        .await
        .map_err(internal)?
        .file_type()
        .is_symlink()
    {
        return Err(internal("unsafe storage"));
    }
    let mut file = tokio::fs::File::open(path).await.map_err(internal)?;
    file.seek(std::io::SeekFrom::Start(start))
        .await
        .map_err(internal)?;
    let mut response =
        Body::from_stream(tokio_util::io::ReaderStream::new(file.take(len))).into_response();
    let h = response.headers_mut();
    h.insert(header::CONTENT_TYPE, mime(&a.name).parse().unwrap());
    h.insert(header::CONTENT_LENGTH, len.into());
    h.insert(header::ACCEPT_RANGES, "bytes".parse().unwrap());
    h.insert(
        header::CONTENT_DISPOSITION,
        content_disposition(&a.kind, &a.name)
            .parse()
            .map_err(internal)?,
    );
    if partial {
        h.insert(
            header::CONTENT_RANGE,
            format!("bytes {start}-{}/{size}", start + len - 1, size = a.size)
                .parse()
                .unwrap(),
        );
        *response.status_mut() = StatusCode::PARTIAL_CONTENT;
    }
    Ok(response)
}
async fn group_detail(
    State(app): State<App>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let (user, _) = app.authenticate(&headers).await?;
    let row = sqlx::query("SELECT g.id,g.name,COALESCE(d.metadata,'{}') AS metadata FROM library_groups g LEFT JOIN library_group_details d ON d.group_id=g.id WHERE g.id=? AND owner_id=?")
        .bind(&id)
        .bind(user.id)
        .fetch_optional(&app.db)
        .await
        .map_err(internal)?
        .ok_or_else(missing)?;
    let rows = sqlx::query("SELECT * FROM library_assets WHERE group_id=? ORDER BY name")
        .bind(id)
        .fetch_all(&app.db)
        .await
        .map_err(internal)?;
    Ok(Json(
        serde_json::json!({"id":row.get::<String,_>("id"),"name":row.get::<String,_>("name"),"metadata":serde_json::from_str::<serde_json::Value>(row.get("metadata")).map_err(internal)?,"assets":rows.iter().map(asset).collect::<Vec<_>>()}),
    ))
}
async fn reserve_asset(
    app: &App,
    owner: &str,
    id: &str,
    group: bool,
    plan: AssetPlan,
) -> Result<Asset, ApiError> {
    let input = ImportMeeting {
        recording_id: "asset".into(),
        title: "asset".into(),
        created_at: String::new(),
        duration_seconds: 0.0,
        group_name: None,
        content: Default::default(),
        assets: vec![plan.clone()],
    };
    validate(&input)?;
    let _guard = app.storage.lock().await;
    let (meeting_id, group_id) = if group {
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM library_groups WHERE id=? AND owner_id=?)",
        )
        .bind(id)
        .bind(owner)
        .fetch_one(&app.db)
        .await
        .map_err(internal)?;
        if !exists {
            return Err(missing());
        }
        (None, Some(id))
    } else {
        owned(app, owner, id).await?;
        (Some(id), None)
    };
    if let Some(row) = sqlx::query(
        "SELECT * FROM library_assets WHERE (meeting_id=? OR group_id=?) AND asset_key=?",
    )
    .bind(meeting_id)
    .bind(group_id)
    .bind(&plan.key)
    .fetch_optional(&app.db)
    .await
    .map_err(internal)?
    {
        let a = asset(&row);
        if a.sha256 != plan.sha256 || a.size != plan.size {
            return Err(conflict());
        }
        return Ok(a);
    }
    let reserved:i64=sqlx::query_scalar("SELECT COALESCE(sum(a.size),0) FROM library_assets a LEFT JOIN library_meetings m ON m.id=a.meeting_id LEFT JOIN library_groups g ON g.id=a.group_id WHERE COALESCE(m.owner_id,g.owner_id)=?").bind(owner).fetch_one(&app.db).await.map_err(internal)?;
    if reserved.max(0) as u64 + plan.size > crate::storage_policy::quota(app,owner).await? {
        return Err(ApiError(
            StatusCode::PAYLOAD_TOO_LARGE,
            "user_storage_quota_exceeded",
        ));
    }
    let asset_id = Uuid::new_v4().to_string();
    sqlx::query("INSERT INTO library_assets (id,meeting_id,group_id,asset_key,name,kind,size,sha256,audio_time) VALUES (?,?,?,?,?,?,?,?,?)").bind(&asset_id).bind(meeting_id).bind(group_id).bind(plan.key).bind(plan.name).bind(plan.kind).bind(plan.size as i64).bind(plan.sha256).bind(plan.audio_time).execute(&app.db).await.map_err(internal)?;
    own_asset(app, owner, &asset_id).await
}
async fn meeting_asset(
    State(app): State<App>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(plan): Json<AssetPlan>,
) -> Result<Json<Asset>, ApiError> {
    let (user, _) = app.authenticate(&headers).await?;
    Ok(Json(reserve_asset(&app, &user.id, &id, false, plan).await?))
}
async fn group_asset(
    State(app): State<App>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(plan): Json<AssetPlan>,
) -> Result<Json<Asset>, ApiError> {
    let (user, _) = app.authenticate(&headers).await?;
    Ok(Json(reserve_asset(&app, &user.id, &id, true, plan).await?))
}
async fn list_trash(
    State(app): State<App>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, ApiError> {
    let (user, _) = app.authenticate(&headers).await?;
    let rows=sqlx::query("SELECT id,title FROM library_meetings WHERE owner_id=? AND deleted=1 ORDER BY id LIMIT 1000").bind(user.id).fetch_all(&app.db).await.map_err(internal)?;
    Ok(Json(serde_json::Value::Array(rows.iter().map(|r|serde_json::json!({"id":r.get::<String,_>("id"),"title":r.get::<String,_>("title")})).collect())))
}
async fn restore_trash(
    State(app): State<App>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let (user, _) = app.authenticate(&headers).await?;
    let _guard = app.storage.lock().await;
    let result=sqlx::query("UPDATE library_meetings SET deleted=0,revision=revision+1 WHERE id=? AND owner_id=? AND deleted=1").bind(id).bind(user.id).execute(&app.db).await.map_err(internal)?;
    if result.rows_affected() == 0 {
        return Err(missing());
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn update_group(
    State(app): State<App>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(input): Json<GroupInput>,
) -> Result<Json<Group>, ApiError> {
    let (user, _) = app.authenticate(&headers).await?;
    if input.name.trim().is_empty()
        || input.name.len() > 200
        || input.metadata.to_string().len() > 256 * 1024
    {
        return Err(bad());
    }
    let _guard = app.storage.lock().await;
    let mut tx = app.db.begin().await.map_err(internal)?;
    let result = sqlx::query("UPDATE library_groups SET name=? WHERE id=? AND owner_id=?")
        .bind(&input.name)
        .bind(&id)
        .bind(user.id)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    if result.rows_affected() == 0 {
        return Err(missing());
    }
    sqlx::query("INSERT INTO library_group_details (group_id,metadata) VALUES (?,?) ON CONFLICT(group_id) DO UPDATE SET metadata=excluded.metadata").bind(&id).bind(input.metadata.to_string()).execute(&mut *tx).await.map_err(internal)?;
    tx.commit().await.map_err(internal)?;
    Ok(Json(Group {
        id,
        name: input.name,
        metadata: input.metadata,
    }))
}
async fn delete_group(
    State(app): State<App>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let (user, _) = app.authenticate(&headers).await?;
    let _guard = app.storage.lock().await;
    // Retain file ownership: groups carrying attachments must not be deleted implicitly.
    let mut tx = app.db.begin().await.map_err(internal)?;
    let exists: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM library_groups WHERE id=? AND owner_id=?)")
            .bind(&id)
            .bind(&user.id)
            .fetch_one(&mut *tx)
            .await
            .map_err(internal)?;
    if !exists {
        return Err(missing());
    }
    let assets: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM library_assets WHERE group_id=?)")
            .bind(&id)
            .fetch_one(&mut *tx)
            .await
            .map_err(internal)?;
    if assets {
        return Err(ApiError(StatusCode::CONFLICT, "group_has_attachments"));
    }
    sqlx::query("UPDATE library_meetings SET group_id=NULL,revision=revision+1 WHERE group_id=? AND owner_id=?").bind(&id).bind(&user.id).execute(&mut *tx).await.map_err(internal)?;
    sqlx::query("DELETE FROM library_groups WHERE id=? AND owner_id=?")
        .bind(id)
        .bind(user.id)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    tx.commit().await.map_err(internal)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn asset_detail(
    State(app): State<App>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<Asset>, ApiError> {
    let (user, _) = app.authenticate(&headers).await?;
    Ok(Json(own_asset(&app, &user.id, &id).await?))
}

#[derive(Deserialize)]
struct ActionFilter {
    person: Option<String>,
    group: Option<String>,
    id: Option<String>,
}
async fn list_actions(
    State(app): State<App>,
    headers: HeaderMap,
    Query(filter): Query<ActionFilter>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let (user, _) = app.authenticate(&headers).await?;
    let contacts=sqlx::query("SELECT id,payload FROM workspace_documents WHERE owner_id=? AND kind='contacts'").bind(&user.id).fetch_all(&app.db).await.map_err(internal)?;
    let names:std::collections::HashMap<String,String>=contacts.into_iter().filter_map(|r|{let data:serde_json::Value=serde_json::from_str(r.get("payload")).ok()?;Some((r.get("id"),data["displayName"].as_str()?.to_owned()))}).collect();
    let contact_ids=names.keys().cloned().collect();
    let rows=sqlx::query("SELECT m.id AS meeting_id,m.title,m.created_at,m.group_id,json_extract(m.content,'$.metadata.person_speakers') AS owner_links,a.value AS item FROM library_meetings m,json_each(m.content,'$.metadata.action_items') a WHERE m.owner_id=? AND m.deleted=0 AND a.type='object' AND (? IS NULL OR m.group_id=?) AND (? IS NULL OR json_extract(a.value,'$.id')=?) AND (? IS NULL OR COALESCE(json_extract(a.value,'$.personId'),json_extract(a.value,'$.person_id'))=?) ORDER BY m.created_at DESC LIMIT 1000").bind(&user.id).bind(&filter.group).bind(&filter.group).bind(&filter.id).bind(&filter.id).bind(&filter.person).bind(&filter.person).fetch_all(&app.db).await.map_err(internal)?;
    let mut items = vec![];
    for row in rows {
        let mut item: serde_json::Value =
            serde_json::from_str(row.get("item")).map_err(internal)?;
        let links=row.get::<Option<String>,_>("owner_links").and_then(|s|serde_json::from_str::<serde_json::Value>(&s).ok()).unwrap_or(serde_json::json!([]));
        // Native migration snapshots preserve snake_case rows. Project the same
        // public action contract used by meeting-local views before owner checks.
        for (camel,snake) in [("personId","person_id"),("ownerLabel","owner_label"),("dueText","due_text"),("audioTime","audio_time"),("transcriptId","transcript_id"),("doneAt","done_at"),("createdAt","created_at"),("updatedAt","updated_at")] {
            if item[camel].is_null() { item[camel]=item[snake].clone(); }
        }
        for key in ["done","edited"]{if let Some(value)=item[key].as_i64(){item[key]=serde_json::json!(value!=0);}}
        safe_generated_owner(&mut item,&links,&contact_ids);
        if let Some(name)=item["personId"].as_str().and_then(|id|names.get(id)){item["personName"]=serde_json::json!(name);}
        if filter.person.as_deref().is_some_and(|id|item["personId"].as_str().or(item["person_id"].as_str())!=Some(id)){continue;}
        item["meetingId"] = serde_json::json!(row.get::<String, _>("meeting_id"));
        item["meetingTitle"] = serde_json::json!(row.get::<String, _>("title"));
        item["meetingCreatedAt"] = serde_json::json!(row.get::<String, _>("created_at"));
        item["groupId"] = serde_json::json!(row.get::<Option<String>, _>("group_id"));
        items.push(item);
    }
    Ok(Json(serde_json::Value::Array(items)))
}

#[derive(Deserialize)]
struct AssetFilter {
    meeting: Option<String>,
    group: Option<String>,
}
async fn list_assets(
    State(app): State<App>,
    headers: HeaderMap,
    Query(filter): Query<AssetFilter>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let (user, _) = app.authenticate(&headers).await?;
    let rows=sqlx::query("SELECT a.*,COALESCE(a.group_id,m.group_id) AS effective_group,m.title AS meeting_title FROM library_assets a LEFT JOIN library_meetings m ON m.id=a.meeting_id LEFT JOIN library_groups g ON g.id=a.group_id WHERE COALESCE(m.owner_id,g.owner_id)=? AND (m.id IS NULL OR m.deleted=0) AND a.complete=1 AND (? IS NULL OR a.meeting_id=?) AND (? IS NULL OR COALESCE(a.group_id,m.group_id)=?) ORDER BY a.name LIMIT 1000").bind(user.id).bind(&filter.meeting).bind(&filter.meeting).bind(&filter.group).bind(&filter.group).fetch_all(&app.db).await.map_err(internal)?;
    let mut result = vec![];
    for row in rows {
        let mut value = serde_json::to_value(asset(&row)).map_err(internal)?;
        value["meeting_id"] = serde_json::json!(row.get::<Option<String>, _>("meeting_id"));
        value["group_id"] = serde_json::json!(row.get::<Option<String>, _>("effective_group"));
        value["meeting_title"] = serde_json::json!(row.get::<Option<String>, _>("meeting_title"));
        result.push(value);
    }
    Ok(Json(serde_json::Value::Array(result)))
}

#[derive(serde::Serialize)]
struct StorageUsage {
    reserved_bytes: u64,
    uploaded_bytes: u64,
    pending_bytes: u64,
    trashed_bytes: u64,
    quota_bytes: u64,
    recordings_bytes: u64,
    attachments_bytes: u64,
    other_files_bytes: u64,
}

async fn storage_usage(
    State(app): State<App>,
    headers: HeaderMap,
) -> Result<Json<StorageUsage>, ApiError> {
    let (user, _) = app.authenticate(&headers).await?;
    let row = sqlx::query(
        "SELECT \
            COALESCE(SUM(a.size), 0) AS reserved_bytes, \
            COALESCE(SUM(CASE WHEN a.complete = 1 THEN a.size ELSE MIN(a.offset, a.size) END), 0) AS uploaded_bytes, \
            COALESCE(SUM(CASE WHEN a.complete = 0 THEN MAX(0, a.size - a.offset) ELSE 0 END), 0) AS pending_bytes, \
            COALESCE(SUM(CASE WHEN m.deleted = 1 THEN a.size ELSE 0 END), 0) AS trashed_bytes, \
            COALESCE(SUM(CASE WHEN a.kind IN ('audio','video') AND a.meeting_id IS NOT NULL AND a.group_id IS NULL THEN a.size ELSE 0 END), 0) AS recordings_bytes, \
            COALESCE(SUM(CASE WHEN a.kind IN ('attachment','image','document') OR a.group_id IS NOT NULL THEN a.size ELSE 0 END), 0) AS attachments_bytes \
         FROM library_assets a \
         LEFT JOIN library_meetings m ON m.id = a.meeting_id \
         LEFT JOIN library_groups g ON g.id = a.group_id \
         WHERE COALESCE(m.owner_id, g.owner_id) = ?",
    )
    .bind(&user.id)
    .fetch_one(&app.db)
    .await
    .map_err(internal)?;
    Ok(Json(StorageUsage {
        reserved_bytes: row.get::<i64, _>("reserved_bytes").max(0) as u64,
        uploaded_bytes: row.get::<i64, _>("uploaded_bytes").max(0) as u64,
        pending_bytes: row.get::<i64, _>("pending_bytes").max(0) as u64,
        trashed_bytes: row.get::<i64, _>("trashed_bytes").max(0) as u64,
        recordings_bytes: row.get::<i64, _>("recordings_bytes").max(0) as u64,
        attachments_bytes: row.get::<i64, _>("attachments_bytes").max(0) as u64,
        other_files_bytes: (row.get::<i64, _>("reserved_bytes")-row.get::<i64, _>("recordings_bytes")-row.get::<i64, _>("attachments_bytes")).max(0) as u64,
        quota_bytes: crate::storage_policy::quota(&app,&user.id).await?,
    }))
}

#[derive(Deserialize)]
struct DefaultLayoutInput {revision:i64, layout:serde_json::Value, #[serde(rename="applyToExisting")] apply_to_existing:bool}
async fn save_default_layout(State(app):State<App>,headers:HeaderMap,Json(input):Json<DefaultLayoutInput>)->Result<Json<serde_json::Value>,ApiError>{
    let (user,_)=app.authenticate(&headers).await?;
    if input.revision<0 || !input.layout.is_array() || input.layout.to_string().len()>10_000 {return Err(bad());}
    // The storage owner and one transaction keep defaults and all existing groups
    // together. A failed CAS or group update must not leave a half-applied layout.
    let _guard=app.storage.lock().await;
    let mut tx=app.db.begin().await.map_err(internal)?;
    let old=sqlx::query("SELECT payload,revision FROM workspace_documents WHERE owner_id=? AND kind='preferences' AND id='group-default-layout'").bind(&user.id).fetch_optional(&mut *tx).await.map_err(internal)?;
    let revision=old.as_ref().map(|r|r.get::<i64,_>("revision")).unwrap_or(0);
    if revision!=input.revision {return Err(conflict());}
    let previous=old.as_ref().and_then(|r|serde_json::from_str::<serde_json::Value>(r.get("payload")).ok()).and_then(|v|v.get("layout").cloned()).unwrap_or(serde_json::json!([]));
    let selected=if input.apply_to_existing {&input.layout}else{&previous};
    // json_set changes only layout and retains concurrent metadata managed by the
    // same storage owner. New-only snapshots inheritance before changing default.
    sqlx::query("INSERT OR IGNORE INTO library_group_details(group_id,metadata) SELECT id,'{}' FROM library_groups WHERE owner_id=?").bind(&user.id).execute(&mut *tx).await.map_err(internal)?;
    sqlx::query("UPDATE library_group_details SET metadata=json_set(CASE WHEN json_type(metadata)='object' THEN metadata ELSE '{}' END,'$.layout',json(?)) WHERE group_id IN (SELECT id FROM library_groups WHERE owner_id=?) AND (? OR json_type(metadata,'$.layout') IS NULL OR json_type(metadata,'$.layout')='null')").bind(selected.to_string()).bind(&user.id).bind(input.apply_to_existing).execute(&mut *tx).await.map_err(internal)?;
    let data=serde_json::json!({"layout":input.layout});
    sqlx::query("INSERT INTO workspace_documents(owner_id,kind,id,payload,revision) VALUES(?,'preferences','group-default-layout',?,1) ON CONFLICT(owner_id,kind,id) DO UPDATE SET payload=excluded.payload,revision=workspace_documents.revision+1").bind(&user.id).bind(data.to_string()).execute(&mut *tx).await.map_err(internal)?;
    tx.commit().await.map_err(internal)?;
    Ok(Json(serde_json::json!({"data":data,"revision":revision+1})))
}

fn safe_generated_owner(item:&mut serde_json::Value,links:&serde_json::Value,contact_ids:&std::collections::HashSet<String>){
 if item["source"]!="ai" || item["edited"].as_bool()==Some(true) || item["done"].as_bool()==Some(true){return;}
 let id=item["personId"].as_str().or(item["person_id"].as_str());let label=item["ownerLabel"].as_str().or(item["owner_label"].as_str()).unwrap_or("");
 let linked=if let Some(id)=id{contact_ids.contains(id)||links.as_array().is_some_and(|rows|rows.iter().any(|l|l["personId"].as_str().or(l["person_id"].as_str())==Some(id)))}else{links.as_array().is_some_and(|rows|rows.iter().any(|l|l["speakerLabel"].as_str().or(l["speaker_label"].as_str()).is_some_and(|s|s.trim().eq_ignore_ascii_case(label.trim()))))};
 if linked || label.eq_ignore_ascii_case("you") || label.eq_ignore_ascii_case("me"){return;}
 if item["unresolvedOwnerLabel"].is_null(){item["unresolvedOwnerLabel"]=serde_json::json!(label);}
 for key in ["personId","person_id","personName","ownerLabel","owner_label"]{item[key]=serde_json::Value::Null;}
}

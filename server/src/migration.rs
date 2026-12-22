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
            if metadata["migration_replace"]["merge"] == true {
                merge_saved(app, &mut tx, owner, id, target).await?;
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

// The caller holds storage ownership. Existing server rows win ID conflicts;
// originals remain in Trash. Finalized blobs are immutable, so a hard link may
// share bytes safely; maintenance replaces blobs atomically rather than editing.
async fn merge_saved(
    app: &App,
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    owner: &str,
    id: &str,
    target: &str,
) -> Result<(), ApiError> {
    let old: String =
        sqlx::query_scalar("SELECT content FROM library_meetings WHERE id=? AND owner_id=?")
            .bind(target)
            .bind(owner)
            .fetch_one(&mut **tx)
            .await
            .map_err(internal)?;
    let new: String =
        sqlx::query_scalar("SELECT content FROM library_meetings WHERE id=? AND owner_id=?")
            .bind(id)
            .bind(owner)
            .fetch_one(&mut **tx)
            .await
            .map_err(internal)?;
    sqlx::query("INSERT OR IGNORE INTO meeting_revisions(id,meeting_id,revision,content,created_at) SELECT ?,id,revision,content,? FROM library_meetings WHERE id=? AND owner_id=?").bind(uuid::Uuid::new_v4().to_string()).bind(crate::now()).bind(id).bind(owner).execute(&mut **tx).await.map_err(internal)?;
    let mut content: meetily_server_client::library::Content =
        serde_json::from_str(&new).map_err(internal)?;
    let old: meetily_server_client::library::Content =
        serde_json::from_str(&old).map_err(internal)?;
    merge_content(&mut content, old);
    let assets = sqlx::query("SELECT * FROM library_assets WHERE meeting_id=? AND complete=1")
        .bind(target)
        .fetch_all(&mut **tx)
        .await
        .map_err(internal)?;
    let reserved:i64=sqlx::query_scalar("SELECT COALESCE(sum(a.size),0) FROM library_assets a LEFT JOIN library_meetings m ON m.id=a.meeting_id LEFT JOIN library_groups g ON g.id=a.group_id WHERE COALESCE(m.owner_id,g.owner_id)=?").bind(owner).fetch_one(&mut **tx).await.map_err(internal)?;
    let quota = crate::storage_policy::quota(app, owner).await?;
    let mut total = reserved.max(0) as u64;
    for a in assets {
        let key: String = a.get("asset_key");
        let sha: String = a.get("sha256");
        let size: i64 = a.get("size");
        let identical:bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM library_assets WHERE meeting_id=? AND asset_key=? AND sha256=? AND size=?)").bind(id).bind(&key).bind(&sha).bind(size).fetch_one(&mut **tx).await.map_err(internal)?;
        if identical {
            continue;
        }
        total = total.saturating_add(size.max(0) as u64);
        if total > quota {
            return Err(ApiError(
                StatusCode::PAYLOAD_TOO_LARGE,
                "user_storage_quota_exceeded",
            ));
        }
        let source: String = a.get("id");
        let new_id = uuid::Uuid::new_v4().to_string();
        let dest = app.media.join(&new_id);
        if tokio::fs::hard_link(app.media.join(&source), &dest)
            .await
            .is_err()
        {
            tokio::fs::copy(app.media.join(&source), &dest)
                .await
                .map_err(internal)?;
        }
        sqlx::query("INSERT INTO library_assets(id,meeting_id,asset_key,name,kind,size,sha256,offset,complete,audio_time) VALUES(?,?,?,?,?,?,?,?,1,?)").bind(&new_id).bind(id).bind(format!("merged:{source}:{key}")).bind(a.get::<String,_>("name")).bind(a.get::<String,_>("kind")).bind(size).bind(sha).bind(size).bind(a.get::<Option<f64>,_>("audio_time")).execute(&mut **tx).await.map_err(internal)?;
        sqlx::query("INSERT OR IGNORE INTO attachment_indexes(asset_id,owner_id,text,enabled,indexed_at) SELECT ?,owner_id,'',enabled,0 FROM attachment_indexes WHERE asset_id=? AND owner_id=?").bind(&new_id).bind(&source).bind(owner).execute(&mut **tx).await.map_err(internal)?;
        remap_asset(&mut content.notes, &source, &new_id);
        remap_asset(&mut content.metadata, &source, &new_id);
    }
    sqlx::query(
        "UPDATE library_meetings SET content=?,revision=revision+1 WHERE id=? AND owner_id=?",
    )
    .bind(serde_json::to_string(&content).map_err(internal)?)
    .bind(id)
    .bind(owner)
    .execute(&mut **tx)
    .await
    .map_err(internal)?;
    Ok(())
}
fn merge_rows(old: Vec<Value>, new: Vec<Value>) -> Vec<Value> {
    let mut rows = old;
    for row in new {
        let duplicate = rows
            .iter()
            .any(|r| r == &row || (!row["id"].is_null() && r["id"] == row["id"]));
        if !duplicate {
            rows.push(row);
        }
    }
    rows
}
fn merge_content(
    new: &mut meetily_server_client::library::Content,
    old: meetily_server_client::library::Content,
) {
    let merged = merge_rows(old.transcripts, new.transcripts.clone());
    crate::post_call::remap_annotations(new, &merged);
    new.transcripts = merged;
    new.transcripts.sort_by(|a, b| {
        a["audio_start_time"]
            .as_f64()
            .or(a["start"].as_f64())
            .unwrap_or(0.)
            .total_cmp(
                &b["audio_start_time"]
                    .as_f64()
                    .or(b["start"].as_f64())
                    .unwrap_or(0.),
            )
    });
    for key in [
        "action_items",
        "annotations",
        "person_speakers",
        "contact_exports",
    ] {
        let rows = merge_rows(
            old.metadata[key].as_array().cloned().unwrap_or_default(),
            new.metadata[key].as_array().cloned().unwrap_or_default(),
        );
        new.metadata[key] = json!(rows);
    }
    if !old.notes.is_null() {
        if let (Some(a), Some(b)) = (old.notes.as_array(), new.notes.as_array()) {
            new.notes = json!(merge_rows(a.clone(), b.clone()));
        } else if new.notes != old.notes && !new.notes.is_null() {
            new.metadata["migration_additional_notes"] = new.notes.clone();
            new.notes = old.notes;
        } else {
            new.notes = old.notes;
        }
    }
    if !old.summary.is_null() {
        if new.summary != old.summary && !new.summary.is_null() {
            new.metadata["migration_alternate_summary"] = new.summary.clone();
        }
        new.summary = old.summary;
    }
    if let (Some(from), Some(to)) = (old.metadata.as_object(), new.metadata.as_object_mut()) {
        for (key, value) in from {
            if key != "embedding" {
                to.entry(key.clone()).or_insert_with(|| value.clone());
            }
        }
    }
    if let Some(m) = new.metadata.as_object_mut() {
        m.remove("embedding");
    }
}
fn remap_asset(v: &mut Value, source: &str, target: &str) {
    match v {
        Value::String(s) => {
            if s == source {
                *s = target.into();
            } else {
                *s = s.replace(
                    &format!("/api/v1/assets/{source}/"),
                    &format!("/api/v1/assets/{target}/"),
                );
            }
        }
        Value::Array(a) => {
            for v in a {
                remap_asset(v, source, target)
            }
        }
        Value::Object(m) => {
            for v in m.values_mut() {
                remap_asset(v, source, target)
            }
        }
        _ => {}
    }
}

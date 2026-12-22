//! Persisted per-account batch plans. Admission and child-job checkpoint are atomic;
//! the worker never holds a browser request or queues every inference at once.
use crate::{internal, now, ApiError, App};
use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    routing::{get, post},
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::Row;
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Options {
    #[serde(default)]
    transcribe: bool,
    #[serde(default)]
    speakers: bool,
    #[serde(default)]
    summary: bool,
    #[serde(default)]
    reindex: bool,
    #[serde(default)]
    compress: bool,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Plan {
    meeting_ids: Vec<String>,
    options: Options,
}
pub fn routes() -> Router<App> {
    Router::new()
        .route("/api/v1/batch", get(status).post(start).delete(clear))
        .route("/api/v1/batch/clear",post(clear))
        .route("/api/v1/reindex-all", post(reindex))
}
async fn status(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>, ApiError> {
    let (user, _) = app.authenticate(&headers).await?;
    let rows = sqlx::query(
        "SELECT target,kind,state,error FROM batch_steps WHERE owner_id=? ORDER BY ordinal",
    )
    .bind(&user.id)
    .fetch_all(&app.db)
    .await
    .map_err(internal)?;
    let running = rows
        .iter()
        .any(|r| matches!(r.get::<String, _>("state").as_str(), "queued" | "running"));
    // Preserve the native DTO: one visible entry per target, not one per stage.
    let mut entries: Vec<Value> = vec![];
    for row in &rows {
        let target: String = row.get("target");
        let state: String = row.get("state");
        let kind: String = row.get("kind");
        let index = entries
            .iter()
            .position(|e| e["meetingId"] == target)
            .unwrap_or_else(|| {
                entries.push(json!({"meetingId":target,"stage":"completed","error":null}));
                entries.len() - 1
            });
        if ["failed", "canceled"].contains(&state.as_str()) {
            if entries[index]["stage"] != "failed" {
                entries[index]["stage"] = json!(if state == "failed" {
                    "failed"
                } else {
                    "interrupted"
                });
                entries[index]["error"] = json!(row.get::<Option<String>, _>("error"));
            }
        } else if entries[index]["stage"] == "completed"
            && ["queued", "running"].contains(&state.as_str())
        {
            entries[index]["stage"] = json!(if state == "running" {
                kind.as_str()
            } else {
                "queued"
            });
        }
    }
    let has = |kind: &str| rows.iter().any(|r| r.get::<String, _>("kind") == kind);
    let options = json!({"transcribe":has("stt"),"speakers":has("voice"),"summary":has("summary"),"reindex":has("embed")||has("attachment"),"compress":has("compress")});
    Ok(Json(
        json!({"running":running,"entries":entries,"options":options}),
    ))
}
async fn clear(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>, ApiError> {
    let (user, _) = app.authenticate(&headers).await?;
    sqlx::query("DELETE FROM batch_steps WHERE owner_id=? AND state NOT IN ('queued','running')")
        .bind(user.id)
        .execute(&app.db)
        .await
        .map_err(internal)?;
    Ok(Json(json!({"cleared":true})))
}
async fn start(
    State(app): State<App>,
    headers: HeaderMap,
    Json(plan): Json<Plan>,
) -> Result<Json<Value>, ApiError> {
    let (user, _) = app.authenticate(&headers).await?;
    if plan.meeting_ids.is_empty() || plan.meeting_ids.len() > 500 {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "select_1_to_500_meetings",
        ));
    }
    let kinds = [
        ("stt", plan.options.transcribe),
        ("voice", plan.options.speakers),
        ("summary", plan.options.summary),
        ("embed", plan.options.reindex),
        ("compress", plan.options.compress),
    ]
    .into_iter()
    .filter_map(|(k, v)| v.then_some(k))
    .collect::<Vec<_>>();
    if kinds.is_empty() {
        return Err(ApiError(StatusCode::BAD_REQUEST, "select_batch_action"));
    }
    let _guard = app.storage.lock().await;
    let mut ids = plan.meeting_ids;
    ids.sort();
    ids.dedup();
    for id in &ids {
        let m = crate::library::owned(&app, &user.id, id).await?;
        if m.status != "ready" {
            return Err(ApiError(StatusCode::CONFLICT, "meeting_not_ready"));
        }
    }
    prepare(&app, &user.id).await?;
    let mut tx = app.db.begin().await.map_err(internal)?;
    for id in ids {
        for kind in &kinds {
            sqlx::query("INSERT INTO batch_steps(owner_id,target,kind) VALUES(?,?,?)")
                .bind(&user.id)
                .bind(&id)
                .bind(kind)
                .execute(&mut *tx)
                .await
                .map_err(internal)?;
        }
    }
    tx.commit().await.map_err(internal)?;
    Ok(Json(json!({"started":true})))
}
async fn prepare(app: &App, owner: &str) -> Result<(), ApiError> {
    let active:bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM batch_steps WHERE owner_id=? AND state IN ('queued','running'))").bind(owner).fetch_one(&app.db).await.map_err(internal)?;
    if active {
        return Err(ApiError(StatusCode::CONFLICT, "batch_already_running"));
    }
    sqlx::query("DELETE FROM batch_steps WHERE owner_id=?")
        .bind(owner)
        .execute(&app.db)
        .await
        .map_err(internal)?;
    Ok(())
}
async fn reindex(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>, ApiError> {
    let (user, _) = app.authenticate(&headers).await?;
    let _guard = app.storage.lock().await;
    prepare(&app, &user.id).await?;
    let mut tx = app.db.begin().await.map_err(internal)?;
    sqlx::query("INSERT INTO batch_steps(owner_id,target,kind) SELECT owner_id,id,'embed' FROM library_meetings WHERE owner_id=? AND status='ready' AND deleted=0 ORDER BY created_at,id").bind(&user.id).execute(&mut *tx).await.map_err(internal)?;
    let sql=format!("INSERT INTO batch_steps(owner_id,target,kind) SELECT COALESCE(m.owner_id,g.owner_id),a.id,'attachment' FROM library_assets a LEFT JOIN library_meetings m ON m.id=a.meeting_id LEFT JOIN library_groups g ON g.id=a.group_id LEFT JOIN attachment_indexes i ON i.asset_id=a.id WHERE COALESCE(m.owner_id,g.owner_id)=? AND a.complete=1 AND COALESCE(m.deleted,0)=0 AND (a.size<=67108864 OR ({} AND a.size<=?)) AND a.kind IN ('attachment','image','video') AND COALESCE(i.enabled,1)=1 AND a.name NOT IN ('metadata.json','transcript.json','transcripts.json','transcript.txt') ORDER BY a.id",crate::documents::VIDEO_SQL);
    sqlx::query(&sql).bind(&user.id).bind(crate::documents::video_limit() as i64).execute(&mut *tx).await.map_err(internal)?;
    tx.commit().await.map_err(internal)?;
    Ok(Json(json!({"started":true})))
}
pub async fn worker(app: App) {
    loop {
        if let Err(e) = tick(&app).await {
            eprintln!("Batch coordinator failed: {:?}", e);
        }
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    }
}
async fn tick(app: &App) -> Result<(), ApiError> {
    let _guard = app.storage.lock().await;
    let owners: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT owner_id FROM batch_steps WHERE state IN ('queued','running') LIMIT 100",
    )
    .fetch_all(&app.db)
    .await
    .map_err(internal)?;
    for owner in owners {
        let Some(step)=sqlx::query("SELECT ordinal,target,kind,job_id FROM batch_steps WHERE owner_id=? AND state IN ('queued','running') ORDER BY ordinal LIMIT 1").bind(&owner).fetch_optional(&app.db).await.map_err(internal)? else{continue};
        let ordinal: i64 = step.get("ordinal");
        let target: String = step.get("target");
        let kind: String = step.get("kind");
        let child: Option<String> = step.get("job_id");
        if kind=="compress" {crate::audio_compression::schema(app).await?;}
        let table = if kind=="compress" {"audio_compression_jobs"} else if kind == "attachment" {
            "attachment_jobs"
        } else {
            "processing_jobs"
        };
        if let Some(child) = child {
            let state = sqlx::query(&format!(
                "SELECT state,error FROM {table} WHERE id=? AND owner_id=?"
            ))
            .bind(child)
            .bind(&owner)
            .fetch_optional(&app.db)
            .await
            .map_err(internal)?;
            let (state, error) = match state {
                Some(r) => (
                    r.get::<String, _>("state"),
                    r.get::<Option<String>, _>("error"),
                ),
                None => ("failed".into(), Some("batch_child_missing".into())),
            };
            if ["queued", "running", "cancel_requested"].contains(&state.as_str()) {
                continue;
            }
            sqlx::query("UPDATE batch_steps SET state=?,error=? WHERE ordinal=?")
                .bind(&state)
                .bind(&error)
                .bind(ordinal)
                .execute(&app.db)
                .await
                .map_err(internal)?;
            if state != "done"
                && state != "complete"
                && state != "completed"
                && state != "succeeded"
            {
                sqlx::query("UPDATE batch_steps SET state='canceled',error='previous_batch_stage_failed' WHERE owner_id=? AND target=? AND state='queued'").bind(&owner).bind(&target).execute(&app.db).await.map_err(internal)?;
            }
            continue;
        }
        let pending:bool=sqlx::query_scalar(&format!("SELECT EXISTS(SELECT 1 FROM {table} WHERE {}=? AND state IN ('queued','running','cancel_requested'))",if kind=="attachment"{"asset_id"}else{"meeting_id"})).bind(&target).fetch_one(&app.db).await.map_err(internal)?;
        if pending {
            continue;
        }
        if kind=="compress" {
            let child=crate::meeting_status::queue_compression(app,&owner,&target).await?;
            sqlx::query("UPDATE batch_steps SET state='running',job_id=? WHERE ordinal=?").bind(child).bind(ordinal).execute(&app.db).await.map_err(internal)?;
            continue;
        }
        let eligible_asset = if kind == "attachment" {
            match crate::library::own_asset(app, &owner, &target).await {
                Ok(asset) => {
                    let disabled:bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM attachment_indexes WHERE asset_id=? AND enabled=0)").bind(&target).fetch_one(&app.db).await.map_err(internal)?;
                    asset.complete
                        && asset.size <= crate::documents::input_limit(&asset.name,&asset.kind)
                        && ["attachment", "image", "video"].contains(&asset.kind.as_str())
                        && !disabled
                }
                Err(error) if error.0 == StatusCode::NOT_FOUND => false,
                Err(error) => return Err(error),
            }
        } else {
            true
        };
        if !eligible_asset {
            sqlx::query(
                "UPDATE batch_steps SET state='failed',error='attachment_missing_or_disabled' WHERE ordinal=?",
            )
            .bind(ordinal)
            .execute(&app.db)
            .await
            .map_err(internal)?;
            continue;
        }
        let child = uuid::Uuid::new_v4().to_string();
        let mut tx = app.db.begin().await.map_err(internal)?;
        if kind == "attachment" {
            sqlx::query("INSERT INTO attachment_indexes(asset_id,owner_id,text,enabled,indexed_at) VALUES(?,?,'',1,0) ON CONFLICT(asset_id) DO NOTHING").bind(&target).bind(&owner).execute(&mut *tx).await.map_err(internal)?;
            sqlx::query(
                "INSERT INTO attachment_jobs(id,owner_id,asset_id,created_at) VALUES(?,?,?,?)",
            )
            .bind(&child)
            .bind(&owner)
            .bind(&target)
            .bind(now())
            .execute(&mut *tx)
            .await
            .map_err(internal)?;
        } else {
            let provider:Option<String>=sqlx::query_scalar("SELECT config FROM model_providers WHERE kind=? ORDER BY (id=(SELECT provider_id FROM model_defaults WHERE kind=model_providers.kind)) DESC,id LIMIT 1").bind(&kind).fetch_optional(&mut *tx).await.map_err(internal)?;
            let revision:Option<i64>=sqlx::query_scalar("SELECT revision FROM library_meetings WHERE owner_id=? AND id=? AND status='ready' AND deleted=0").bind(&owner).bind(&target).fetch_optional(&mut *tx).await.map_err(internal)?;
            if provider.is_none() || revision.is_none() {
                sqlx::query("UPDATE batch_steps SET state='failed',error='meeting_missing_or_provider_not_configured' WHERE owner_id=? AND target=? AND state='queued'").bind(&owner).bind(&target).execute(&mut *tx).await.map_err(internal)?;
                tx.commit().await.map_err(internal)?;
                continue;
            }
            sqlx::query("INSERT INTO processing_jobs(id,owner_id,meeting_id,kind,provider,revision,created_at) VALUES(?,?,?,?,?,?,?)").bind(&child).bind(&owner).bind(&target).bind(&kind).bind(crate::account_preferences::snapshot_defaults(app,&owner,&kind,&target,provider.unwrap()).await?).bind(revision.unwrap()).bind(now()).execute(&mut *tx).await.map_err(internal)?;
        }
        sqlx::query("UPDATE batch_steps SET state='running',job_id=? WHERE ordinal=?")
            .bind(child)
            .bind(ordinal)
            .execute(&mut *tx)
            .await
            .map_err(internal)?;
        tx.commit().await.map_err(internal)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn durable_stages_wait_for_child_and_use_latest_revision() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("batch.sqlite3");
        let app = App::open(&path).await.unwrap();
        app.bootstrap("admin", "synthetic-batch-password".into())
            .await
            .unwrap();
        let owner: String = sqlx::query_scalar("SELECT id FROM users WHERE username='admin'")
            .fetch_one(&app.db)
            .await
            .unwrap();
        sqlx::query("INSERT INTO library_meetings(id,owner_id,recording_id,title,created_at,duration,status,content,manifest_hash) VALUES('m',?,'r','Test','2026-01-01',1,'ready','{}','hash')").bind(&owner).execute(&app.db).await.unwrap();
        for kind in ["summary", "embed"] {
            sqlx::query("INSERT INTO model_providers(id,kind,config) VALUES(?,?,?)")
                .bind(kind)
                .bind(kind)
                .bind("{}")
                .execute(&app.db)
                .await
                .unwrap();
            sqlx::query("INSERT INTO batch_steps(owner_id,target,kind) VALUES(?,'m',?)")
                .bind(&owner)
                .bind(kind)
                .execute(&app.db)
                .await
                .unwrap();
        }
        tick(&app).await.unwrap();
        tick(&app).await.unwrap();
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM processing_jobs")
                .fetch_one(&app.db)
                .await
                .unwrap(),
            1
        );
        app.close().await;
        let app = App::open(&path).await.unwrap();
        tick(&app).await.unwrap();
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM processing_jobs")
                .fetch_one(&app.db)
                .await
                .unwrap(),
            1
        );
        sqlx::query("UPDATE processing_jobs SET state='done'")
            .execute(&app.db)
            .await
            .unwrap();
        sqlx::query("UPDATE library_meetings SET revision=7")
            .execute(&app.db)
            .await
            .unwrap();
        tick(&app).await.unwrap();
        tick(&app).await.unwrap();
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT revision FROM processing_jobs WHERE kind='embed'")
                .fetch_one(&app.db)
                .await
                .unwrap(),
            7
        );
        sqlx::query("UPDATE processing_jobs SET state='failed',error='synthetic_failure' WHERE kind='embed'").execute(&app.db).await.unwrap();
        tick(&app).await.unwrap();
        assert_eq!(
            sqlx::query_scalar::<_, String>("SELECT error FROM batch_steps WHERE kind='embed'")
                .fetch_one(&app.db)
                .await
                .unwrap(),
            "synthetic_failure"
        );
        app.close().await;
    }
}

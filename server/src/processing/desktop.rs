//! Device jobs stay in the regular account queue across disconnects. Only the
//! requesting installation can resume them. No provider credentials travel here.
use super::*;

#[derive(Deserialize)]
pub(super) struct Submission {
    device: String,
    task: Task,
}
fn prefix(device: &str) -> Result<String, ApiError> {
    if Uuid::parse_str(device).is_err() || device.len() != 36 {
        return Err(invalid());
    }
    Ok(format!("desktop:{device}:"))
}
pub(super) async fn submit(
    State(app): State<App>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(input): Json<Submission>,
) -> Result<Json<Value>, ApiError> {
    prefix(&input.device)?;
    if !matches!(input.task.kind.as_str(), "summary" | "embed") || input.task.revision.is_none() {
        return Err(invalid());
    }
    enqueue_for(app, headers, id, input.task, Some(input.device)).await
}
#[derive(Deserialize)]
pub(super) struct Device {
    device: String,
}
async fn fail(app: &App, id: &str, owner: &str, message: &str) -> Result<Json<Value>, ApiError> {
    sqlx::query("UPDATE processing_jobs SET state='failed',error=? WHERE id=? AND owner_id=? AND state IN ('running','queued')").bind(message).bind(id).bind(owner).execute(&app.db).await.map_err(internal)?;
    Ok(Json(json!({"state":"failed"})))
}
pub(super) async fn next(
    State(app): State<App>,
    headers: HeaderMap,
    Json(d): Json<Device>,
) -> Result<Json<Value>, ApiError> {
    let owner = app.authenticate(&headers).await?.0.id;
    let prefix = prefix(&d.device)?;
    let row=sqlx::query("SELECT id,meeting_id,revision,provider,kind FROM processing_jobs WHERE owner_id=? AND state IN ('queued','running') AND provider GLOB ? ORDER BY created_at,rowid LIMIT 1").bind(&owner).bind(format!("{prefix}*")).fetch_optional(&app.db).await.map_err(internal)?;
    let Some(row) = row else {
        return Ok(Json(Value::Null));
    };
    let id: String = row.get("id");
    let mid: String = row.get("meeting_id");
    let rev: i64 = row.get("revision");
    let kind: String = row.get("kind");
    let p: Provider = serde_json::from_str(&row.get::<String, _>("provider")[prefix.len()..])
        .map_err(internal)?;
    let m = match crate::library::owned(&app, &owner, &mid).await {
        Ok(m) if m.revision == rev && m.status == "ready" => m,
        Err(e) if e.0.is_server_error() => return Err(e),
        _ => return fail(&app, &id, &owner, "meeting_changed_during_processing").await,
    };
    let mut result = json!({"id":id,"kind":kind,"revision":rev,"title":m.title});
    if kind == "summary" {
        let contacts = crate::post_call::load_account_contacts(&app, &owner).await?;
        let text = match transcript_with_contacts(&m.content, &contacts) {
            Ok(s) => s,
            Err(_) => return fail(&app, &id, &owner, "missing_or_oversized_transcript").await,
        };
        result["text"] = json!(text);
        result["instructions"] = json!(summary_instructions(&p.request));
    } else {
        if full_text(&m.content).is_err() {
            return fail(&app, &id, &owner, "missing_or_oversized_transcript").await;
        }
        result["texts"] = json!(passages(&m.content)
            .into_iter()
            .take(128)
            .map(|p| p.3)
            .collect::<Vec<_>>());
    }
    let updated=sqlx::query("UPDATE processing_jobs SET state='running' WHERE id=? AND owner_id=? AND state IN ('queued','running')").bind(&id).bind(&owner).execute(&app.db).await.map_err(internal)?;
    if updated.rows_affected() == 0 {
        return Ok(Json(Value::Null));
    }
    Ok(Json(result))
}

fn identity(value: &Value) -> Result<String, ApiError> {
    let hash = value["modelHash"]
        .as_str()
        .filter(|h| h.len() == 64 && h.bytes().all(|x| x.is_ascii_hexdigit()))
        .ok_or_else(invalid)?;
    Ok(format!("desktop:embeddinggemma:v1:{hash}"))
}
fn vector(value: &Value) -> Result<Vec<f64>, ApiError> {
    let values = value
        .as_array()
        .filter(|v| v.len() == 768)
        .ok_or_else(invalid)?;
    let v = values
        .iter()
        .map(|n| {
            n.as_f64()
                .filter(|f| f.is_finite() && f.abs() <= 1.001)
                .ok_or_else(invalid)
        })
        .collect::<Result<Vec<_>, _>>()?;
    if v.iter().all(|&f| f == 0.0) {
        return Err(invalid());
    }
    Ok(v)
}
pub(crate) fn query_vector(value: &Value) -> Result<(String, Vec<f64>), ApiError> {
    Ok((identity(value)?, vector(&value["vector"])?))
}
fn index(content: &Content, result: &Value) -> Result<Value, ApiError> {
    let all = passages(content);
    let vectors = result["vectors"]
        .as_array()
        .filter(|v| !v.is_empty() && v.len() == all.len().min(128))
        .ok_or_else(invalid)?;
    let mut sum = vec![0.0; 768];
    let mut rows = Vec::with_capacity(vectors.len());
    for (p, v) in all.iter().zip(vectors) {
        let v = vector(v)?;
        for (a, b) in sum.iter_mut().zip(&v) {
            *a += *b / vectors.len() as f64;
        }
        rows.push(json!({"source_type":p.0,"transcript_id":p.1,"audio_start_time":p.2,"text":p.3,"vector":v}));
    }
    Ok(
        json!({"model_identity":identity(result)?,"model":"embeddinggemma2-local","input_format":"embeddinggemma","indexed_at":now(),"text":full_text(content).map_err(|_|invalid())?,"vector":sum,"passages":rows,"embedded_passages":vectors.len(),"total_passages":all.len(),"complete":vectors.len()==all.len()}),
    )
}
#[derive(Deserialize)]
pub(super) struct ResultBody {
    device: String,
    id: String,
    revision: i64,
    result: Value,
}
pub(super) async fn finish(
    State(app): State<App>,
    headers: HeaderMap,
    Json(body): Json<ResultBody>,
) -> Result<Json<Value>, ApiError> {
    let owner = app.authenticate(&headers).await?.0.id;
    let id = body.id;
    let row=sqlx::query("SELECT meeting_id,kind FROM processing_jobs WHERE id=? AND owner_id=? AND revision=? AND state='running' AND provider GLOB ?").bind(&id).bind(&owner).bind(body.revision).bind(format!("{}*",prefix(&body.device)?)).fetch_optional(&app.db).await.map_err(internal)?;
    let Some(row) = row else {
        return Ok(Json(json!({"state":"obsolete"})));
    };
    let mid: String = row.get("meeting_id");
    let kind: String = row.get("kind");
    if body.result.is_null() {
        return fail(&app, &id, &owner, "device_inference_failed").await;
    }
    let m = match crate::library::owned(&app, &owner, &mid).await {
        Ok(m) if m.revision == body.revision && m.status == "ready" => m,
        Err(e) if e.0.is_server_error() => return Err(e),
        _ => return fail(&app, &id, &owner, "meeting_changed_during_processing").await,
    };
    let mut content = m.content;
    if kind == "summary" {
        let Some(raw) = body.result["summary"]
            .as_str()
            .filter(|s| !s.trim().is_empty() && s.len() <= 200000)
        else {
            return fail(&app, &id, &owner, "invalid_desktop_summary").await;
        };
        let contacts = crate::post_call::load_account_contacts(&app, &owner).await?;
        crate::post_call::apply_summary_with_actions(&mut content, raw, &contacts);
    } else {
        let Ok(doc) = index(&content, &body.result) else {
            return fail(&app, &id, &owner, "incompatible_desktop_embedding").await;
        };
        if !content.metadata.is_object() {
            content.metadata = json!({"previous_metadata":content.metadata});
        }
        content.metadata["embedding"] = doc;
    }
    let title = content.metadata["generated_title"]
        .as_str()
        .filter(|_| kind == "summary" && content.metadata["title_manual"] != true);
    let encoded = serde_json::to_string(&content).map_err(internal)?;
    if encoded.len() > 7_500_000 {
        return fail(&app, &id, &owner, "meeting_too_large").await;
    }
    let _storage = app.storage.lock().await;
    let mut tx = app.db.begin().await.map_err(internal)?;
    // Take the write lock before snapshotting. Cancellation or a competing result wins once.
    let done = sqlx::query(
        "UPDATE processing_jobs SET state='done' WHERE id=? AND owner_id=? AND state='running'",
    )
    .bind(&id)
    .bind(&owner)
    .execute(&mut *tx)
    .await
    .map_err(internal)?;
    if done.rows_affected() == 0 {
        return Ok(Json(json!({"state":"obsolete"})));
    }
    sqlx::query("INSERT OR IGNORE INTO meeting_revisions(id,meeting_id,revision,content,created_at) SELECT ?,id,revision,content,? FROM library_meetings WHERE id=? AND owner_id=? AND revision=?").bind(Uuid::new_v4().to_string()).bind(now()).bind(&mid).bind(&owner).bind(body.revision).execute(&mut *tx).await.map_err(internal)?;
    let saved=sqlx::query("UPDATE library_meetings SET content=?,title=COALESCE(?,title),revision=revision+1 WHERE id=? AND owner_id=? AND revision=? AND deleted=0 AND status='ready'").bind(encoded).bind(title).bind(&mid).bind(&owner).bind(body.revision).execute(&mut *tx).await.map_err(internal)?;
    if saved.rows_affected() != 1 {
        tx.rollback().await.map_err(internal)?;
        return fail(&app, &id, &owner, "meeting_changed_during_processing").await;
    }
    tx.commit().await.map_err(internal)?;
    Ok(Json(json!({"state":"done"})))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn desktop_commits_are_revision_checked_recoverable_and_scoped() {
        let tmp = tempfile::tempdir().unwrap();
        let app = App::open(&tmp.path().join("jobs.db")).await.unwrap();
        let mut headers = Vec::new();
        for id in ["a", "b"] {
            sqlx::query(
                "INSERT INTO users(id,username,password_hash,role) VALUES(?,?,'invalid','member')",
            )
            .bind(id)
            .bind(id)
            .execute(&app.db)
            .await
            .unwrap();
            let session = crate::issue_session(
                &app,
                crate::User {
                    id: id.into(),
                    username: id.into(),
                    role: "member".into(),
                    disabled: false,
                },
                false,
            )
            .await
            .unwrap();
            let mut h = HeaderMap::new();
            h.insert(
                "authorization",
                format!("Bearer {}", session.0["token"].as_str().unwrap())
                    .parse()
                    .unwrap(),
            );
            headers.push(h);
        }
        let h = headers[0].clone();
        let data = Content {
            transcripts: vec![json!({"text":"hello","speaker":"Alice","start":3})],
            metadata: json!({}),
            ..Default::default()
        };
        sqlx::query("INSERT INTO library_meetings(id,owner_id,recording_id,title,created_at,duration,status,content,manifest_hash) VALUES('m','a','r','Test','2026',4,'ready',?,'x')").bind(serde_json::to_string(&data).unwrap()).execute(&app.db).await.unwrap();
        let key = Uuid::new_v4().to_string();
        let device = || {
            Json(Device {
                device: key.clone(),
            })
        };
        for (n, kind) in ["summary", "embed", "summary", "embed"].iter().enumerate() {
            let rev = [1, 2, 3, 4][n];
            let task = serde_json::from_value(json!({"kind":kind,"revision":rev})).unwrap();
            let job = submit(
                State(app.clone()),
                h.clone(),
                Path("m".into()),
                Json(Submission {
                    device: key.clone(),
                    task,
                }),
            )
            .await
            .unwrap();
            assert!(!run_one(&app).await.unwrap());
            assert!(next(State(app.clone()), headers[1].clone(), device())
                .await
                .unwrap()
                .0
                .is_null());
            assert!(next(
                State(app.clone()),
                h.clone(),
                Json(Device {
                    device: Uuid::new_v4().to_string()
                })
            )
            .await
            .unwrap()
            .0
            .is_null());
            let work = next(State(app.clone()), h.clone(), device())
                .await
                .unwrap()
                .0;
            assert_eq!(work["id"], job.0["id"]);
            assert_eq!(
                next(State(app.clone()), h.clone(), device())
                    .await
                    .unwrap()
                    .0,
                work
            );
            if n == 2 {
                sqlx::query("UPDATE library_meetings SET revision=revision+1 WHERE id='m'")
                    .execute(&app.db)
                    .await
                    .unwrap();
            }
            let result = if *kind == "summary" {
                json!({"summary":"A meeting summary"})
            } else {
                let count = work["texts"].as_array().unwrap().len();
                json!({"modelHash":"a".repeat(64),"vectors":vec![vec![0.01;if n==3{2}else{768}];count]})
            };
            let body = || {
                Json(ResultBody {
                    device: key.clone(),
                    id: work["id"].as_str().unwrap().into(),
                    revision: rev,
                    result: result.clone(),
                })
            };
            let reply = finish(State(app.clone()), h.clone(), body())
                .await
                .unwrap()
                .0;
            assert_eq!(reply["state"], if n < 2 { "done" } else { "failed" });
            assert_eq!(
                finish(State(app.clone()), h.clone(), body())
                    .await
                    .unwrap()
                    .0["state"],
                "obsolete"
            );
        }
        let saved = crate::library::owned(&app, "a", "m").await.unwrap();
        assert_eq!(saved.revision, 4);
        assert_eq!(
            saved.content.metadata["embedding"]["vector"]
                .as_array()
                .unwrap()
                .len(),
            768
        );
        assert_eq!(
            saved.content.metadata["embedding"]["passages"][0]["text"],
            "hello"
        );
        assert_eq!(saved.content.summary, "A meeting summary");
    }
}

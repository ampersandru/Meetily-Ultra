//! Restore account-owned named-speaker evidence from pre-STT revisions, never model numbers.
use crate::{internal, ApiError, App};
use serde_json::{json, Value};
use sqlx::Row;
fn named(s: &str) -> bool {
    let s = s.trim();
    !s.is_empty()
        && s.len() <= 200
        && !s.eq_ignore_ascii_case("you")
        && !s.eq_ignore_ascii_case("guest")
        && !s.to_lowercase().starts_with("speaker ")
}
fn thin(rows: &[Value]) -> Vec<Value> {
    rows.iter().take(25000).map(|t|json!({"id":t["id"],"speaker":t["speaker"],"audio_start_time":t["audio_start_time"],"audio_end_time":t["audio_end_time"],"source":t["source"],"text":t["transcript"].as_str().or(t["text"].as_str()).unwrap_or("").chars().take(200).collect::<String>()})).collect()
}
pub async fn repair(app: &App, owner: &str, id: &str) -> Result<(), ApiError> {
    let mut m = crate::library::owned(app, owner, id).await?;
    if m.content.metadata["library_contract_version"] == 2 {
        return Ok(());
    }
    if !m.content.metadata.is_object() {
        m.content.metadata = json!({})
    }
    let mut turns = m.content.metadata["recorded_speaker_turns"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    if turns.is_empty() {
        turns = thin(&m.content.transcripts);
        let old=sqlx::query_scalar::<_,String>("SELECT content FROM (SELECT content,revision,sum(length(content)) OVER(ORDER BY revision DESC) AS bytes FROM meeting_revisions WHERE meeting_id=?) WHERE bytes<=8388608 ORDER BY revision DESC LIMIT 20").bind(id).fetch_all(&app.db).await.map_err(internal)?;
        for raw in old {
            if let Ok(content) = serde_json::from_str::<Value>(&raw) {
                if let Some(rows) = content["transcripts"].as_array() {
                    let candidate = thin(rows);
                    let count = |rows: &[Value]| {
                        rows.iter()
                            .filter(|t| t["speaker"].as_str().is_some_and(named))
                            .count()
                    };
                    if count(&candidate) > count(&turns) {
                        turns = candidate
                    }
                }
            }
        }
    }
    let mut people = sqlx::query(
        "SELECT id,payload FROM workspace_documents WHERE owner_id=? AND kind='contacts'",
    )
    .bind(owner)
    .fetch_all(&app.db)
    .await
    .map_err(internal)?
    .into_iter()
    .filter_map(|row| {
        serde_json::from_str::<Value>(row.get("payload"))
            .ok()
            .map(|p| (row.get::<String, _>("id"), p))
    })
    .collect::<Vec<_>>();
    let mut links = m.content.metadata["person_speakers"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let mut tx = app.db.begin().await.map_err(internal)?;
    for row in &turns {
        for label in row["speaker"]
            .as_str()
            .unwrap_or("")
            .split(" + ")
            .filter(|s| named(s))
        {
            if links
                .iter()
                .any(|l| l["speakerLabel"].as_str().or(l["speaker_label"].as_str()) == Some(label))
            {
                continue;
            }
            let matches = people
                .iter()
                .filter(|(_, p)| {
                    p["displayName"]
                        .as_str()
                        .is_some_and(|s| s.trim().to_lowercase() == label.trim().to_lowercase())
                })
                .map(|(id, _)| id.clone())
                .collect::<Vec<_>>();
            if matches.len() > 1 {
                continue;
            }
            let person = if let Some(id) = matches.first() {
                id.clone()
            } else {
                if people.len() >= 10000 {
                    break;
                }
                let id = uuid::Uuid::new_v4().to_string();
                let p = json!({"displayName":label,"notes":"","groups":[]});
                sqlx::query("INSERT INTO workspace_documents(owner_id,kind,id,payload,revision) VALUES(?,'contacts',?,?,1)").bind(owner).bind(&id).bind(p.to_string()).execute(&mut *tx).await.map_err(internal)?;
                people.push((id.clone(), p));
                id
            };
            links.push(
                json!({"personId":person,"speakerLabel":label,"source":"saved_named_speech"}),
            );
        }
    }
    m.content.metadata["recorded_speaker_turns"] = json!(turns);
    m.content.metadata["person_speakers"] = json!(links);
    m.content.metadata["library_contract_version"] = json!(2);
    sqlx::query("UPDATE library_meetings SET content=?,revision=revision+1 WHERE id=? AND owner_id=? AND revision=?").bind(serde_json::to_string(&m.content).map_err(internal)?).bind(id).bind(owner).bind(m.revision).execute(&mut *tx).await.map_err(internal)?;
    // Repair only metadata: queued inference still owns the same original text/audio.
    sqlx::query("UPDATE processing_jobs SET revision=revision+1 WHERE meeting_id=? AND revision=? AND state='queued'").bind(id).bind(m.revision).execute(&mut *tx).await.map_err(internal)?;
    tx.commit().await.map_err(internal)?;
    Ok(())
}

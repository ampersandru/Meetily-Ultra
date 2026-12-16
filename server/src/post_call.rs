//! Transfer finalization and inference completion share this server-owned pipeline.
//! The storage mutex is held by callers; queued stages use the latest revision.
use crate::{internal, ApiError, App};
use meetily_server_client::library::Content;
use serde_json::{json, Value};
use sqlx::Row;

pub async fn import_contacts(app: &App, owner: &str, id: &str) -> Result<(), ApiError> {
    let mut meeting = crate::library::owned(app, owner, id).await?;
    if meeting.content.metadata["contacts_imported"] == true {
        return Ok(());
    }
    let exports = meeting.content.metadata["contact_exports"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    if exports.is_empty() {
        return Ok(());
    }
    if exports.len() > 1000 {
        return Err(ApiError(
            axum::http::StatusCode::BAD_REQUEST,
            "too_many_contact_links",
        ));
    }
    let mut links = meeting.content.metadata["person_speakers"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let rows = sqlx::query(
        "SELECT id,payload FROM workspace_documents WHERE owner_id=? AND kind='contacts'",
    )
    .bind(owner)
    .fetch_all(&app.db)
    .await
    .map_err(internal)?;
    let mut people = rows
        .into_iter()
        .filter_map(|r| {
            serde_json::from_str::<Value>(r.get("payload"))
                .ok()
                .map(|d| (r.get::<String, _>("id"), d))
        })
        .collect::<Vec<_>>();
    let mut tx = app.db.begin().await.map_err(internal)?;
    for contact in exports {
        let Some(name) = contact["display_name"]
            .as_str()
            .filter(|s| !s.trim().is_empty() && s.len() <= 200)
        else {
            continue;
        };
        let Some(label) = contact["speaker_label"]
            .as_str()
            .filter(|s| !s.is_empty() && s.len() <= 200)
        else {
            continue;
        };
        // Only explicit native person_speakers rows are imported. Never turn a channel
        // number or an arbitrary provider speaker field into a durable person.
        let person = if let Some((id, _)) = people.iter().find(|(_, p)| {
            p["displayName"]
                .as_str()
                .is_some_and(|n| n.to_lowercase() == name.to_lowercase())
        }) {
            id.clone()
        } else {
            let id = uuid::Uuid::new_v4().to_string();
            let data = json!({"displayName":name,"notes":"","groups":[]});
            sqlx::query("INSERT INTO workspace_documents(owner_id,kind,id,payload,revision) VALUES(?,'contacts',?,?,1)").bind(owner).bind(&id).bind(data.to_string()).execute(&mut *tx).await.map_err(internal)?;
            people.push((id.clone(), data));
            id
        };
        if !links
            .iter()
            .any(|l| l["personId"] == person && l["speakerLabel"] == label)
        {
            links.push(json!({"personId":person,"speakerLabel":label,"source":"desktop_contact_link"}));
        }
    }
    meeting.content.metadata["person_speakers"] = json!(links);
    meeting.content.metadata["contacts_imported"] = json!(true);
    // Keep the public contact exports for recovery, never copy private notes.
    sqlx::query("UPDATE library_meetings SET content=? WHERE id=? AND owner_id=?")
        .bind(serde_json::to_string(&meeting.content).map_err(internal)?)
        .bind(id)
        .bind(owner)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    tx.commit().await.map_err(internal)?;
    Ok(())
}
pub async fn settings(app: &App, owner: &str) -> Result<Value, ApiError> {
    let raw:Option<String>=sqlx::query_scalar("SELECT payload FROM workspace_documents WHERE owner_id=? AND kind='preferences' AND id='automation'").bind(owner).fetch_optional(&app.db).await.map_err(internal)?;
    Ok(raw
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| json!({"summary":true,"index":true})))
}
/// Pin policy only on explicit transfer finalization. Startup repair never admits
/// automation for every historical meeting just because its account settings changed.
pub async fn admit(app: &App, owner: &str, id: &str) -> Result<(), ApiError> {
    let mut m = crate::library::owned(app, owner, id).await?;
    if m.content.metadata.get("automation_plan").is_some()
        || m.content.metadata.get("remote_post").is_none()
            && m.content.metadata.get("remote_summary").is_none()
    {
        return Ok(());
    }
    let options = settings(app, owner).await?;
    m.content.metadata["automation_plan"] = json!({"summary":options["summary"]!=false&&m.content.metadata["remote_summary"]!=false,"index":options["index"]!=false,"voice":options["voice"]==true});
    sqlx::query("UPDATE library_meetings SET content=? WHERE id=? AND owner_id=?")
        .bind(serde_json::to_string(&m.content).map_err(internal)?)
        .bind(id)
        .bind(owner)
        .execute(&app.db)
        .await
        .map_err(internal)?;
    Ok(())
}
pub async fn schedule(
    app: &App,
    owner: &str,
    id: &str,
    _completed: Option<&str>,
) -> Result<(), ApiError> {
    let m = crate::library::owned(app, owner, id).await?;
    if m.status != "ready" || m.content.transcripts.is_empty() {
        return Ok(());
    }
    // Automation is admitted by a recording manifest, never retroactively for arbitrary imports.
    if m.content.metadata.get("remote_post").is_none()
        && m.content.metadata.get("remote_summary").is_none()
    {
        return Ok(());
    }
    let busy:bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM processing_jobs WHERE meeting_id=? AND state IN('queued','running','cancel_requested'))").bind(id).fetch_one(&app.db).await.map_err(internal)?;
    if busy {
        return Ok(());
    }
    let Some(options) = m.content.metadata.get("automation_plan") else {
        return Ok(());
    };
    let stages = [
        ("voice", options["voice"] == true),
        (
            "summary",
            options["summary"] != false && m.content.metadata["remote_summary"] != false,
        ),
        ("embed", options["index"] != false),
    ];
    for (kind, enabled) in stages {
        if !enabled {
            continue;
        }
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM processing_jobs WHERE meeting_id=? AND kind=?)",
        )
        .bind(id)
        .bind(kind)
        .fetch_one(&app.db)
        .await
        .map_err(internal)?;
        let provider: bool =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM model_providers WHERE kind=?)")
                .bind(kind)
                .fetch_one(&app.db)
                .await
                .map_err(internal)?;
        if !exists && provider {
            crate::processing::queue_automatic(app, owner, id, kind, m.revision).await?;
            return Ok(());
        }
    }
    Ok(())
}
/// Project an explicit named turn only when its source and >=80% coverage agree.
/// Conflicting names/overlap retain provider labels; text and timing never change.
pub fn preserve_names(old: &[Value], new: &mut [Value]) {
    for t in new {
        if t["source"] == "microphone" {
            continue;
        }
        let (Some(a), Some(b)) = (t["audio_start_time"].as_f64(), t["audio_end_time"].as_f64())
        else {
            continue;
        };
        if b <= a {
            continue;
        }
        let mut weights = std::collections::HashMap::<String, f64>::new();
        for row in old {
            if row["source"]
                .as_str()
                .is_some_and(|s| s != t["source"].as_str().unwrap_or(""))
            {
                continue;
            }
            let Some(name) = row["speaker"].as_str().filter(|s| {
                !s.is_empty() && *s != "Guest" && *s != "You" && !s.starts_with("Speaker ")
            }) else {
                continue;
            };
            let (Some(x), Some(y)) = (
                row["audio_start_time"].as_f64(),
                row["audio_end_time"].as_f64(),
            ) else {
                continue;
            };
            *weights.entry(name.to_owned()).or_default() += (b.min(y) - a.max(x)).max(0.0);
        }
        if weights.len() == 1 {
            let (name, coverage) = weights.into_iter().next().unwrap();
            if coverage / (b - a) >= 0.8 {
                t["speaker"] = json!(name);
                t["speaker_assignment"] = json!("preserved_timed_name");
            }
        }
    }
}
pub fn apply_summary(content: &mut Content, raw: &str) {
    let text = raw
        .trim()
        .trim_start_matches("```json")
        .trim_start_matches("```")
        .trim_end_matches("```")
        .trim();
    let parsed = serde_json::from_str::<Value>(text).ok();
    if let Some(v) = parsed.filter(|v| v["markdown"].as_str().is_some_and(|s| !s.trim().is_empty()))
    {
        content.summary = v["markdown"].clone();
        let brief = v["brief"]
            .as_str()
            .unwrap_or("")
            .chars()
            .take(1000)
            .collect::<String>();
        let tags = v["tags"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .take(6)
            .map(|s| s.chars().take(64).collect::<String>())
            .collect::<Vec<_>>();
        content.metadata["summary_preview"] = json!({"summary":{"title":"Summary","blocks":[{"content":brief}]},"topics":{"title":"Topics","blocks":tags.iter().map(|tag|json!({"content":tag})).collect::<Vec<_>>()}});
        if let Some(title) = v["title"].as_str().filter(|s| !s.trim().is_empty()) {
            content.metadata["generated_title"] =
                json!(title.trim().chars().take(80).collect::<String>());
        }
    } else {
        content.summary = json!(raw);
        content.metadata["summary_preview"] = json!({"summary":{"title":"Summary","blocks":[{"content":raw.chars().take(500).collect::<String>()}]},"topics":{"title":"Topics","blocks":[]}});
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_survive_only_unambiguous_source_overlap() {
        let old = vec![
            json!({"speaker":"Rafal Lolo","source":"system","audio_start_time":0.,"audio_end_time":4.}),
        ];
        let mut rows = vec![
            json!({"speaker":"Guest","source":"system","text":"hello","audio_start_time":1.,"audio_end_time":3.}),
            json!({"speaker":"You","source":"microphone","audio_start_time":1.,"audio_end_time":3.}),
        ];
        preserve_names(&old, &mut rows);
        assert_eq!(rows[0]["speaker"], "Rafal Lolo");
        assert_eq!(rows[0]["text"], "hello");
        assert_eq!(rows[1]["speaker"], "You");
    }
}

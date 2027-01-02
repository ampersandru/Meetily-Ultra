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
    let mut identities = std::collections::HashMap::new();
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
        if let Some(native) = contact["id"].as_str() {
            identities.insert(native.to_owned(), person.clone());
        }
        if !links
            .iter()
            .any(|l| l["personId"] == person && l["speakerLabel"] == label)
        {
            links.push(
                json!({"personId":person,"speakerLabel":label,"source":"desktop_contact_link"}),
            );
        }
    }
    if let Some(actions) = meeting.content.metadata["action_items"].as_array_mut() {
        for action in actions {
            if let Some(id) = action["personId"]
                .as_str()
                .or(action["person_id"].as_str())
                .and_then(|id| identities.get(id))
                .cloned()
            {
                action["personId"] = json!(id);
                action["person_id"] = json!(id);
            }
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
    // Import checkboxes are explicit user requests, distinct from recording
    // automation defaults. Both still require this account's configured providers.
    let manual_import=m.content.metadata["import_processing_request"]==true;
    m.content.metadata["automation_plan"] = json!({"summary":if manual_import{m.content.metadata["remote_summary"]==true}else{options["summary"]!=false&&m.content.metadata["remote_summary"]!=false},"index":if manual_import{m.content.metadata["remote_index"]==true}else{options["index"]!=false&&m.content.metadata["remote_index"]!=false},"voice":options["voice"]==true});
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
    if m.status != "ready" || m.content.transcripts.is_empty() || m.content.metadata["migration_import"] == true {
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
/// Split only at provider word timestamps with an exact lossless text projection.
/// Unknown/overlapping ownership stays Guest; microphone provenance remains You.
pub fn project_speakers(old: &[Value], rows: &mut Vec<Value>) {
    let mut projected = vec![];
    for row in rows.iter() {
        if row["source"] == "microphone" {
            projected.push(row.clone());
            continue;
        }
        let Some(words) = row["words"].as_array().filter(|w| w.len() > 1) else {
            projected.push(row.clone());
            continue;
        };
        let text = row["text"]
            .as_str()
            .or(row["transcript"].as_str())
            .unwrap_or("");
        let mut positions = vec![];
        let mut cursor = 0;
        let mut valid = true;
        for word in words {
            let token = word["text"].as_str().unwrap_or("").trim();
            if token.is_empty() {
                valid = false;
                break;
            }
            let Some(pos) = text[cursor..].find(token).map(|n| n + cursor) else {
                valid = false;
                break;
            };
            if !text[cursor..pos].trim().is_empty() {
                valid = false;
                break;
            }
            positions.push(pos);
            cursor = pos + token.len();
        }
        if !valid || !text[cursor..].trim().is_empty() {
            projected.push(row.clone());
            continue;
        }
        let labels = words
            .iter()
            .map(|word| {
                let a = word["startTime"].as_f64().unwrap_or(-1000.) / 1000.;
                let b = word["endTime"].as_f64().unwrap_or(-1000.) / 1000.;
                let names = old
                    .iter()
                    .filter(|t| {
                        t["source"].as_str().is_none_or(|s| s == "system") && t["speaker"] != "You"
                    })
                    .filter_map(|t| {
                        let (x, y) = (
                            t["audio_start_time"].as_f64()?,
                            t["audio_end_time"].as_f64()?,
                        );
                        let name = t["speaker"].as_str()?;
                        (b > a && (b.min(y) - a.max(x)).max(0.) / (b - a) >= 0.6).then_some(name)
                    })
                    .collect::<std::collections::BTreeSet<_>>();
                if names.len() == 1 {
                    names.into_iter().next().unwrap().to_owned()
                } else {
                    "Guest".into()
                }
            })
            .collect::<Vec<String>>();
        let mut begin = 0;
        for end in 1..=words.len() {
            if end < words.len() && labels[end] == labels[begin] {
                continue;
            }
            let left = if begin == 0 { 0 } else { positions[begin] };
            let right = if end == words.len() {
                text.len()
            } else {
                positions[end]
            };
            let mut part = row.clone();
            part["id"] = json!(uuid::Uuid::new_v4().to_string());
            part["text"] = json!(&text[left..right]);
            if part.get("transcript").is_some() {
                part["transcript"] = part["text"].clone()
            };
            part["speaker"] = json!(labels[begin]);
            part["words"] = json!(&words[begin..end]);
            part["audio_start_time"] = if begin == 0 {
                row["audio_start_time"].clone()
            } else {
                json!(words[begin]["startTime"].as_f64().unwrap_or(0.) / 1000.)
            };
            part["audio_end_time"] = if end == words.len() {
                row["audio_end_time"].clone()
            } else {
                json!(words[end]["startTime"].as_f64().unwrap_or(0.) / 1000.)
            };
            part["speaker_assignment"] = json!("preserved_word_timed_speech");
            projected.push(part);
            begin = end;
        }
    }
    preserve_names(old, &mut projected);
    *rows = projected;
}
pub fn remap_annotations(content: &mut Content, new: &[Value]) {
    let Some(marks) = content.metadata["annotations"].as_array().cloned() else {
        return;
    };
    let mut output = vec![];
    for mut mark in marks {
        let old = content
            .transcripts
            .iter()
            .find(|t| t["id"] == mark["transcriptId"]);
        let time = old
            .and_then(|t| t["audio_start_time"].as_f64())
            .or(mark["audioTime"].as_f64());
        let quote = mark["quote"].as_str().unwrap_or("").to_owned();
        let candidates = new
            .iter()
            .filter(|t| {
                let text = t["text"]
                    .as_str()
                    .or(t["transcript"].as_str())
                    .unwrap_or("");
                let timed = time.is_none_or(|a| {
                    t["audio_start_time"]
                        .as_f64()
                        .zip(t["audio_end_time"].as_f64())
                        .is_some_and(|(x, y)| a >= x - 0.05 && a < y)
                });
                if mark["kind"] == "bookmark" {
                    timed
                } else {
                    !quote.is_empty()
                        && text.match_indices(&quote).count() == 1
                        && time.is_none_or(|a| {
                            t["audio_start_time"]
                                .as_f64()
                                .zip(t["audio_end_time"].as_f64())
                                .is_some_and(|(x, y)| {
                                    a <= y
                                        && old
                                            .and_then(|t| t["audio_end_time"].as_f64())
                                            .unwrap_or(a)
                                            >= x
                                })
                        })
                }
            })
            .collect::<Vec<_>>();
        if candidates.len() == 1 {
            let row = candidates[0];
            mark["transcriptId"] = row["id"].clone();
            mark["unresolved"] = json!(false);
            if mark["kind"] == "highlight" {
                let text = row["text"]
                    .as_str()
                    .or(row["transcript"].as_str())
                    .unwrap_or("");
                let pos = text.find(&quote).unwrap();
                let offset = text[..pos].encode_utf16().count();
                mark["startOffset"] = json!(offset);
                mark["endOffset"] = json!(offset + quote.encode_utf16().count());
            }
        } else {
            mark["unresolved"] = json!(true)
        }
        mark["audioTime"] = json!(time);
        output.push(mark);
    }
    content.metadata["annotations"] = json!(output);
}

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
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractedDraft {
    pub text: String,
    pub owner_label: Option<String>,
    pub due_text: Option<String>,
}

pub async fn load_account_contacts(app: &App, owner: &str) -> Result<Vec<(String, String)>, ApiError> {
    let rows = sqlx::query(
        "SELECT id,payload FROM workspace_documents WHERE owner_id=? AND kind='contacts'",
    )
    .bind(owner)
    .fetch_all(&app.db)
    .await
    .map_err(internal)?;
    Ok(rows
        .into_iter()
        .filter_map(|r| {
            let id: String = r.get("id");
            let data = serde_json::from_str::<Value>(r.get("payload")).ok()?;
            let name = data["displayName"].as_str()?.trim().to_string();
            (!name.is_empty()).then_some((id, name))
        })
        .collect())
}

fn normalize_person_name(value: &str) -> String {
    value
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn is_person_name(value: &str) -> bool {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.len() > 120 {
        return false;
    }
    let lower = normalize_person_name(trimmed);
    if matches!(
        lower.as_str(),
        "you" | "me" | "guest" | "unknown" | "unassigned" | "tbd" | "n/a" | "none" | "all" | "team" | "everyone"
    ) {
        return false;
    }
    if let Some(rest) = lower.strip_prefix("speaker") {
        if rest.trim().is_empty() || rest.trim().chars().all(|c| c.is_ascii_digit()) {
            return false;
        }
    }
    true
}

fn normalize_heading(raw: &str) -> String {
    let mut s = raw.replace("**", "").replace("__", "").replace('`', "");
    while let (Some(a), Some(b)) = (s.find('('), s.find(')')) {
        if b > a {
            s.replace_range(a..=b, " ");
        } else {
            break;
        }
    }
    let s = s.trim_start_matches(|c: char| c.is_whitespace() || c.is_ascii_digit() || matches!(c, '.' | ')' | '-'));
    let s = s.trim_end_matches(|c: char| c.is_whitespace() || matches!(c, ':' | '：'));
    normalize_person_name(s)
}

fn is_action_heading(raw: &str) -> bool {
    let norm = normalize_heading(raw);
    let mut body = norm.as_str();
    for prefix in ["key ", "open ", "proposed ", "agreed ", "the "] {
        if let Some(rest) = body.strip_prefix(prefix) {
            body = rest;
            break;
        }
    }
    for sep in [" and ", " & ", " / ", "/"] {
        if let Some((left, right)) = body.split_once(sep) {
            if matches!(
                right.trim(),
                "owner" | "owners" | "deadline" | "deadlines" | "due date" | "due dates" | "next step" | "next steps" | "follow up" | "follow-up" | "follow ups" | "follow-ups"
            ) {
                body = left.trim();
                break;
            }
        }
    }
    matches!(
        body,
        "action item"
            | "action items"
            | "actions"
            | "action point"
            | "action points"
            | "next step"
            | "next steps"
            | "todo"
            | "todos"
            | "to-do"
            | "to-dos"
            | "todo list"
            | "follow up"
            | "follow-up"
            | "follow ups"
            | "follow-ups"
            | "followup"
            | "followups"
            | "follow up items"
            | "follow-up items"
            | "tasks"
            | "assignments"
            | "deliverables"
            | "commitments"
    )
}

fn heading_of(line: &str) -> Option<(usize, String)> {
    let trimmed = line.trim();
    if trimmed.starts_with('#') {
        let level = trimmed.chars().take_while(|&c| c == '#').count();
        if (1..=6).contains(&level) {
            let rest = trimmed[level..].trim();
            if !rest.is_empty() {
                return Some((level, rest.trim_end_matches('#').trim().to_string()));
            }
        }
    }
    if let Some(inner) = trimmed.strip_prefix("**") {
        let cleaned = inner.trim_end_matches(':').trim();
        if let Some(title) = cleaned.strip_suffix("**") {
            if !title.trim().is_empty() && !title.contains("**") {
                return Some((7, title.trim().to_string()));
            }
        }
    }
    None
}

fn strip_inline(text: &str) -> String {
    text.replace("**", "")
        .replace("__", "")
        .replace('`', "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn strip_list_prefix(raw: &str) -> &str {
    let s = raw.trim_start();
    let s = if let Some(rest) = s.strip_prefix("- ").or_else(|| s.strip_prefix("* ")).or_else(|| s.strip_prefix("+ ")).or_else(|| s.strip_prefix("• ")) {
        rest
    } else {
        let digits = s.chars().take_while(|c| c.is_ascii_digit()).count();
        if digits > 0 && s[digits..].starts_with(". ") || digits > 0 && s[digits..].starts_with(") ") {
            &s[digits + 2..]
        } else {
            s
        }
    };
    let s = s.trim_start();
    if s.starts_with("[ ] ") || s.starts_with("[x] ") || s.starts_with("[X] ") {
        &s[4..]
    } else {
        s
    }
}

fn parse_action_line(raw: &str) -> ExtractedDraft {
    let mut text = strip_inline(strip_list_prefix(raw));
    let mut owner_label: Option<String> = None;
    if let Some(rest) = text.strip_prefix('@') {
        if let Some((who, task)) = rest.split_once(':').or_else(|| rest.split_once(" - ")) {
            if !who.trim().is_empty() && !task.trim().is_empty() {
                owner_label = Some(who.trim().to_string());
                text = task.trim().to_string();
            }
        }
    }
    if owner_label.is_none() {
        if let Some(rest) = text.strip_prefix('[') {
            if let Some((who, task)) = rest.split_once(']') {
                let task = task.trim_start_matches(|c: char| c.is_whitespace() || matches!(c, ':' | '-' | '–' | '—'));
                if !who.trim().is_empty() && who.len() <= 40 && !task.is_empty() {
                    owner_label = Some(who.trim().to_string());
                    text = task.to_string();
                }
            }
        }
    }
    if owner_label.is_none() {
        if let Some((who, task)) = text.split_once(": ").or_else(|| text.split_once(" - ")).or_else(|| text.split_once(" — ")).or_else(|| text.split_once(" – ")) {
            let who_t = who.trim();
            let task_t = task.trim();
            let words: Vec<&str> = who_t.split_whitespace().collect();
            if !task_t.is_empty()
                && !words.is_empty()
                && words.len() <= 3
                && !matches!(who_t.to_lowercase().as_str(), "note" | "update" | "decision" | "summary" | "context" | "background")
            {
                owner_label = Some(if who_t.eq_ignore_ascii_case("you") || who_t.eq_ignore_ascii_case("me") { "You".into() } else { who_t.to_string() });
                text = task_t.to_string();
            }
        }
    }
    ExtractedDraft {
        text: text.trim_end_matches(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '-' | '–' | '—')).trim().to_string(),
        owner_label,
        due_text: None,
    }
}

fn parse_table(rows: &[&str]) -> Vec<ExtractedDraft> {
    let grid: Vec<Vec<String>> = rows
        .iter()
        .map(|row| {
            let mut body = row.trim();
            if let Some(r) = body.strip_prefix('|') { body = r; }
            if let Some(r) = body.strip_suffix('|') { body = r; }
            body.split('|').map(strip_inline).collect::<Vec<_>>()
        })
        .filter(|cells| cells.iter().any(|c| !c.is_empty()))
        .collect();
    if grid.is_empty() { return vec![]; }
    let header: Vec<String> = grid[0].iter().map(|c| c.to_lowercase()).collect();
    let find = |keys: &[&str]| header.iter().position(|c| keys.iter().any(|k| c.contains(k)));
    let owner_at = find(&["owner", "assignee", "assigned", "who", "responsible"]);
    let task_at = find(&["task", "action", "item", "descr", "to-do", "todo", "deliverable", "what", "next"]);
    let due_at = find(&["due", "date", "when", "deadline", "timeline", "by"]);
    let has_header = owner_at.is_some() || task_at.is_some() || due_at.is_some();
    let mut drafts = vec![];
    for cells in &grid[usize::from(has_header)..] {
        if cells.iter().all(|c| c.is_empty() || c.chars().all(|ch| matches!(ch, '-' | ':' | ' '))) {
            continue;
        }
        let pick = |idx: Option<usize>| idx.and_then(|i| cells.get(i)).map(|s| s.trim().to_string()).unwrap_or_default();
        let mut task = pick(task_at);
        if task.is_empty() {
            task = cells
                .iter()
                .enumerate()
                .filter(|(i, c)| !c.is_empty() && Some(*i) != owner_at && Some(*i) != due_at)
                .max_by_key(|(_, c)| c.len())
                .map(|(_, c)| c.clone())
                .unwrap_or_default();
        }
        if task.is_empty() || matches!(task.as_str(), "-" | "–" | "—") { continue; }
        let owner = pick(owner_at);
        let due = pick(due_at);
        drafts.push(ExtractedDraft {
            text: task,
            owner_label: (!owner.is_empty() && !matches!(owner.to_lowercase().as_str(), "-" | "–" | "—" | "tbd" | "n/a")).then_some(owner),
            due_text: (!due.is_empty() && !matches!(due.to_lowercase().as_str(), "-" | "–" | "—" | "tbd" | "n/a")).then_some(due),
        });
    }
    drafts
}

fn extract_action_items_from_markdown(markdown: &str) -> (Vec<ExtractedDraft>, String, bool) {
    let lines: Vec<&str> = markdown.lines().collect();
    let mut drafts: Vec<ExtractedDraft> = vec![];
    let mut keep = vec![true; lines.len()];
    let mut had_section = false;
    let mut i = 0;
    while i < lines.len() {
        if let Some((level, heading)) = heading_of(lines[i]) {
            if is_action_heading(&heading) {
                let mut end = i + 1;
                while end < lines.len() {
                    if let Some((next_level, _)) = heading_of(lines[end]) {
                        if next_level <= level || level == 7 {
                            break;
                        }
                    }
                    end += 1;
                }
                let mut section_drafts = vec![];
                let mut table_rows: Vec<&str> = vec![];
                let mut saw_none = false;
                for &raw in &lines[i + 1..end] {
                    let trimmed = raw.trim();
                    if trimmed.is_empty() {
                        if !table_rows.is_empty() {
                            section_drafts.extend(parse_table(&table_rows));
                            table_rows.clear();
                        }
                        continue;
                    }
                    if trimmed.starts_with('|') {
                        table_rows.push(raw);
                        continue;
                    }
                    if !table_rows.is_empty() {
                        section_drafts.extend(parse_table(&table_rows));
                        table_rows.clear();
                    }
                    let content = strip_inline(strip_list_prefix(trimmed));
                    let lower = content.trim_end_matches('.').to_lowercase();
                    if matches!(lower.as_str(), "none" | "n/a") || lower.starts_with("no action") || lower.starts_with("no tasks") || lower.starts_with("no next steps") {
                        saw_none = true;
                        continue;
                    }
                    let draft = parse_action_line(trimmed);
                    if !draft.text.is_empty() {
                        section_drafts.push(draft);
                    }
                }
                if !table_rows.is_empty() {
                    section_drafts.extend(parse_table(&table_rows));
                }
                if !section_drafts.is_empty() || saw_none {
                    had_section = true;
                    drafts.extend(section_drafts);
                    for k in &mut keep[i..end] {
                        *k = false;
                    }
                    i = end;
                    continue;
                }
            }
        }
        i += 1;
    }
    let remaining = if had_section {
        lines
            .iter()
            .enumerate()
            .filter(|(idx, _)| keep[*idx])
            .map(|(_, line)| *line)
            .collect::<Vec<_>>()
            .join("\n")
            .trim()
            .to_string()
    } else {
        markdown.to_string()
    };
    (drafts, remaining, had_section)
}

fn extract_structured_drafts(value: &Value) -> Vec<ExtractedDraft> {
    let Some(arr) = value.get("action_items").or_else(|| value.get("actionItems")).or_else(|| value.get("tasks")).and_then(|v| v.as_array()) else {
        return vec![];
    };
    arr.iter()
        .filter_map(|item| {
            if let Some(s) = item.as_str() {
                let d = parse_action_line(s);
                return (!d.text.is_empty()).then_some(d);
            }
            let text = item["text"].as_str().or(item["task"].as_str()).or(item["description"].as_str())?.trim().to_string();
            if text.is_empty() { return None; }
            // OpenAI-compatible endpoints sometimes emit an owner object despite a string
            // schema. Read its name, never treat its arbitrary ID/category as identity.
            let owner = item["owner"].as_str().or(item["owner"]["name"].as_str()).or(item["owner"]["displayName"].as_str()).or(item["ownerLabel"].as_str()).or(item["owner_label"].as_str()).or(item["assignee"].as_str()).or(item["assignee"]["name"].as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).or_else(||parse_action_line(&text).owner_label);
            let due = item["due"].as_str().or(item["dueText"].as_str()).or(item["due_text"].as_str()).or(item["deadline"].as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
            Some(ExtractedDraft { text, owner_label: owner, due_text: due })
        })
        .collect()
}

fn resolve_owner_server(
    owner_label: Option<&str>,
    links: &[Value],
    contacts: &[(String, String)],
) -> (Option<String>, Option<String>) {
    let Some(raw) = owner_label.map(str::trim).filter(|s| is_person_name(s)) else {
        return (None, None);
    };
    let norm = normalize_person_name(raw);
    let linked:Vec<_>=links.iter().filter(|link|{
        let label=link["speakerLabel"].as_str().or(link["speaker_label"].as_str()).unwrap_or("");
        normalize_person_name(label)==norm
    }).filter_map(|link|{
        let pid=link["personId"].as_str().or(link["person_id"].as_str())?;
        contacts.iter().find(|(id,_)|id==pid)
    }).collect();
    let linked_ids:std::collections::HashSet<_>=linked.iter().map(|(id,_)|id.as_str()).collect();
    if linked_ids.len()==1 {return (Some(linked[0].0.clone()),Some(linked[0].1.clone()));}
    if linked_ids.len()>1{return (None,None);}
    let exact: Vec<&(String, String)> = contacts.iter().filter(|(_, name)| normalize_person_name(name) == norm).collect();
    if exact.len() == 1 {
        return (Some(exact[0].0.clone()), Some(exact[0].1.clone()));
    }
    (None, None)
}

fn sync_action_items_into_content(content: &mut Content, drafts: Vec<ExtractedDraft>, contacts: &[(String, String)]) {
    let existing = content.metadata["action_items"].as_array().cloned().unwrap_or_default();
    let kept: Vec<Value> = existing
        .into_iter()
        .filter(|a| a["source"] != "ai" || a["edited"].as_bool() == Some(true) || a["done"].as_bool() == Some(true))
        .collect();
    let mut seen: std::collections::HashSet<String> = kept
        .iter()
        .filter_map(|a| a["text"].as_str().map(normalize_person_name))
        .collect();
    let mut position = kept
        .iter()
        .filter_map(|a| a["position"].as_i64())
        .max()
        .unwrap_or(-1)
        + 1;
    let links = content.metadata["person_speakers"].as_array().cloned().unwrap_or_default();
    let now_ts = crate::now().to_string();
    let mut combined = kept;
    for draft in drafts {
        let text = draft.text.trim().to_string();
        let key = normalize_person_name(&text);
        if text.is_empty() || !seen.insert(key) {
            continue;
        }
        let owner_raw = draft.owner_label.as_deref().map(str::trim).filter(|s| !s.is_empty());
        let (person_id, person_name) = resolve_owner_server(owner_raw, &links, contacts);
        let is_self = owner_raw.is_some_and(|s| s.eq_ignore_ascii_case("you") || s.eq_ignore_ascii_case("me"));
        let owner_label = if person_id.is_some() || is_self { owner_raw.map(str::to_string) } else { None };
        let unresolved = if person_id.is_some() || is_self { None } else { owner_raw.map(str::to_string) };
        combined.push(json!({
            "id": uuid::Uuid::new_v4().to_string(),
            "text": text,
            "ownerLabel": owner_label,
            "unresolvedOwnerLabel": unresolved,
            "personId": person_id,
            "personName": person_name,
            "dueText": draft.due_text,
            "source": "ai",
            "edited": false,
            "done": false,
            "position": position,
            "createdAt": now_ts,
            "updatedAt": now_ts,
        }));
        position += 1;
    }
    content.metadata["action_items"] = json!(combined);
    content.metadata["action_owner_version"] = json!(2);
}

pub fn apply_summary_with_actions(content: &mut Content, raw: &str, contacts: &[(String, String)]) {
    let value = crate::summary_preview::decode(raw);
    let mut drafts = extract_structured_drafts(&value);
    let markdown = value["markdown"].as_str().or_else(|| value.as_str()).unwrap_or("").to_string();
    let (md_drafts, remaining, had_section) = extract_action_items_from_markdown(&markdown);
    drafts.extend(md_drafts);
    if had_section && !markdown.is_empty() {
        content.summary = json!({"markdown": remaining, "original_markdown": markdown});
    } else {
        content.summary = value
            .get("markdown")
            .cloned()
            .unwrap_or_else(|| value.clone());
    }
    content.metadata["summary_preview"] = crate::summary_preview::preview(&value);
    if let Some(title) = value["title"]
        .as_str()
        .or(value["MeetingName"].as_str())
        .filter(|s| !s.trim().is_empty())
    {
        content.metadata["generated_title"] =
            json!(title.trim().chars().take(80).collect::<String>());
    }
    if !drafts.is_empty() || had_section || value.get("action_items").or_else(||value.get("actionItems")).is_some_and(Value::is_array) {
        sync_action_items_into_content(content, drafts, contacts);
    }
}

pub fn apply_action_items_only(content: &mut Content, raw: &str, contacts: &[(String, String)]) -> Result<(),String> {
    let value = crate::summary_preview::decode(raw);
    let array=value.get("action_items").or_else(||value.get("actionItems")).or_else(||value.get("tasks")).and_then(Value::as_array);
    let mut drafts = extract_structured_drafts(&value);
    if let Some(rows)=array {
        // Invalid model output is a failed operation, never an empty replacement.
        if rows.len()>500 || drafts.len()!=rows.len() {return Err("action_items_invalid_response".into());}
    } else {
        let markdown=value["markdown"].as_str().or_else(||value.as_str()).unwrap_or(raw);
        let (md_drafts,_,recognized)=extract_action_items_from_markdown(markdown);
        if !recognized{return Err("action_items_unrecognized_response".into());}
        drafts=md_drafts;
    }
    if drafts.len()>500 || drafts.iter().any(|d|d.text.len()>10_000){return Err("action_items_response_limit".into());}
    sync_action_items_into_content(content,drafts,contacts);
    Ok(())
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

#[cfg(test)]
mod projection_contracts {
    use super::*;
    #[test]
    fn word_boundaries_keep_every_character_and_both_speakers() {
        let old = vec![
            json!({"speaker":"Tracy Smith","audio_start_time":0.,"audio_end_time":1.}),
            json!({"speaker":"Sabrina","audio_start_time":1.,"audio_end_time":2.}),
        ];
        let mut rows = vec![
            json!({"id":"new","source":"system","speaker":"Guest","text":"Hello world!","audio_start_time":0.,"audio_end_time":2.,"words":[{"text":"Hello","startTime":0.,"endTime":900.},{"text":"world!","startTime":1100.,"endTime":1900.}]}),
        ];
        project_speakers(&old, &mut rows);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["speaker"], "Tracy Smith");
        assert_eq!(rows[1]["speaker"], "Sabrina");
        assert_eq!(
            rows.iter()
                .map(|t| t["text"].as_str().unwrap())
                .collect::<String>(),
            "Hello world!"
        );
    }
}

#[cfg(test)]
mod action_response_contract {
 use super::*;
 #[test] fn malformed_generation_keeps_existing_items(){
  let mut c=Content{transcripts:vec![],notes:Value::Null,summary:json!("Summary"),metadata:json!({"action_items":[{"id":"old","text":"Saved","source":"ai"}]})};
  let old=c.clone();assert!(apply_action_items_only(&mut c,"unstructured provider error",&[]).is_err());assert_eq!(c.metadata,old.metadata);
  assert!(apply_action_items_only(&mut c,r#"{"action_items":[{"owner":"Alex"}]}"#,&[]).is_err());assert_eq!(c.metadata,old.metadata);
  apply_action_items_only(&mut c,r#"{"action_items":[]}"#,&[]).unwrap();assert_eq!(c.metadata["action_items"],json!([]));assert_eq!(c.summary,old.summary);
 }
}

#[cfg(test)]
mod owner_shape_tests {
 use super::*;
 #[test]fn endpoint_owner_objects_keep_known_names_but_never_accept_arbitrary_ids(){
 let drafts=extract_structured_drafts(&json!({"action_items":[{"text":"Send report","owner":{"name":"Alice Smith","id":"untrusted"}}]}));assert_eq!(drafts[0].owner_label.as_deref(),Some("Alice Smith"));
 let contacts=vec![("alice".into(),"Alice Smith".into()),("bob".into(),"Bob Smith".into())];
 assert_eq!(resolve_owner_server(drafts[0].owner_label.as_deref(),&[],&contacts).0,Some("alice".into()));
 assert_eq!(resolve_owner_server(Some("Alias"),&[json!({"speakerLabel":"Alias","personId":"alice"}),json!({"speakerLabel":"Alias","personId":"bob"})],&contacts).0,None);
 }
}

#[cfg(test)]mod import_processing_tests{
 use super::*;
 #[tokio::test]async fn explicit_import_processing_is_not_disabled_by_recording_automation_defaults(){
  let temp=tempfile::tempdir().unwrap();let app=App::open(&temp.path().join("import.sqlite3")).await.unwrap();app.bootstrap("admin","synthetic-import-password".into()).await.unwrap();let owner:String=sqlx::query_scalar("SELECT id FROM users WHERE username='admin'").fetch_one(&app.db).await.unwrap();
  sqlx::query("INSERT INTO workspace_documents(owner_id,kind,id,payload,revision) VALUES(?,'preferences','automation',?,1)").bind(&owner).bind(json!({"summary":false,"index":false}).to_string()).execute(&app.db).await.unwrap();
  for (id,manual) in [("import",true),("recording",false)]{
   let content=json!({"transcripts":[{"text":"Synthetic speech"}],"notes":{},"summary":null,"metadata":{"remote_summary":true,"remote_index":true,"import_processing_request":manual}});
   sqlx::query("INSERT INTO library_meetings(id,owner_id,recording_id,title,created_at,duration,status,content,manifest_hash) VALUES(?,?,?,'Test','2026-01-01',1,'ready',?,'hash')").bind(id).bind(&owner).bind(id).bind(content.to_string()).execute(&app.db).await.unwrap();admit(&app,&owner,id).await.unwrap();let meeting=crate::library::owned(&app,&owner,id).await.unwrap();assert_eq!(meeting.content.metadata["automation_plan"]["summary"],manual);assert_eq!(meeting.content.metadata["automation_plan"]["index"],manual);
  }app.close().await;
 }
}

/// Known Android alpha schema used seconds; native/web clients expect milliseconds.
/// Project it at read time as well as on new uploads, without changing any text.
pub fn normalize_mobile_words(content:&mut Content){
 if content.metadata["source"]!="android"{return}
 for row in &mut content.transcripts{
  let row_id=row["id"].as_str().unwrap_or("android").to_owned();
  let Some(words)=row["words"].as_array_mut()else{continue};
  for(index,word)in words.iter_mut().enumerate(){
   if word.get("startTime").is_some(){continue}
   if let Some((start,end))=word["start"].as_f64().zip(word["end"].as_f64()).filter(|(a,b)|a.is_finite()&&b.is_finite()&&*a>=0.&&b>=a){
    word["startTime"]=json!((start*1000.).round());word["endTime"]=json!((end*1000.).round());
    if word["wordID"].is_null(){word["wordID"]=json!(format!("{row_id}:word:{index}"));}
   }
  }
 }
}

#[cfg(test)]
mod mobile_word_contract {
 use super::*;
 #[test] fn legacy_android_words_project_once_and_preserve_text_and_source() {
  let mut content=Content{transcripts:vec![json!({"id":"t","source":"Device audio","transcript":"Hello, world!","words":[{"text":"Hello,","start":1.2,"end":1.8}]})],notes:Value::Null,summary:Value::Null,metadata:json!({"source":"android"})};
  normalize_mobile_words(&mut content);
  assert_eq!(content.transcripts[0]["words"][0]["startTime"],1200.);
  assert_eq!(content.transcripts[0]["transcript"],"Hello, world!");
  assert_eq!(content.transcripts[0]["source"],"Device audio");
  let once=content.transcripts.clone();normalize_mobile_words(&mut content);assert_eq!(content.transcripts,once);
 }
}

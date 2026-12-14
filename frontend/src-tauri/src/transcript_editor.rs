//! Canonical DB edits are atomic with annotations, undo history, and index invalidation.
//! Original on-disk ASR output is untouched. Times are recording-relative seconds.
use crate::state::AppState;
use serde::{Deserialize, Serialize};
use sqlx::{SqliteConnection, SqlitePool};
use std::hash::{Hash, Hasher};
use tauri::State;

#[derive(Clone, Debug, Serialize, Deserialize, sqlx::FromRow, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    pub id: String,
    pub transcript: String,
    pub timestamp: String,
    pub speaker: Option<String>,
    pub audio_start_time: Option<f64>,
    pub audio_end_time: Option<f64>,
    pub duration: Option<f64>,
    pub words: Option<String>,
    pub summary: Option<String>,
    pub action_items: Option<String>,
    pub key_points: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, sqlx::FromRow, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Annotation {
    pub id: String,
    pub transcript_id: String,
    pub kind: String,
    pub quote: String,
    pub label: String,
    pub color: String,
    #[serde(default)]
    pub start_offset: Option<i64>,
    #[serde(default)]
    pub end_offset: Option<i64>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
struct Snapshot {
    lines: Vec<Line>,
    annotations: Vec<Annotation>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Document {
    pub revision: i64,
    pub basis: String,
    pub lines: Vec<Line>,
    pub annotations: Vec<Annotation>,
    pub can_undo: bool,
    pub can_redo: bool,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Edit {
    pub kind: String,
    pub id: Option<String>,
    pub text: Option<String>,
    pub offset: Option<usize>,
    pub time: Option<f64>,
    pub end_time: Option<f64>,
    pub speaker: Option<String>,
    pub annotation: Option<Annotation>,
    pub changes: Option<Vec<TextChange>>,
    pub words: Option<String>,
}
#[derive(Deserialize)]
pub struct TextChange {
    pub id: String,
    pub before: String,
    pub after: String,
}
const SELECT:&str="SELECT id,transcript,timestamp,speaker,audio_start_time,audio_end_time,duration,words,summary,action_items,key_points FROM transcripts WHERE meeting_id=? ORDER BY COALESCE(audio_start_time,1e30),timestamp,id";
async fn snapshot(c: &mut SqliteConnection, id: &str) -> Result<Snapshot, sqlx::Error> {
    Ok(Snapshot{lines:sqlx::query_as(SELECT).bind(id).fetch_all(&mut *c).await?,annotations:sqlx::query_as("SELECT id,transcript_id,kind,quote,label,color,start_offset,end_offset FROM transcript_annotations WHERE meeting_id=? ORDER BY rowid").bind(id).fetch_all(c).await?})
}
fn basis(s: &Snapshot) -> String {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    serde_json::to_string(s).unwrap_or_default().hash(&mut h);
    format!("{:016x}", h.finish())
}
fn encoded(s: &Snapshot) -> Result<String, String> {
    let text = serde_json::to_string(s).map_err(|e| e.to_string())?;
    if text.len() > 8_000_000 {
        return Err("This transcript exceeds the editor's 8 MB safety limit".into());
    }
    Ok(text)
}
async fn ensure(c: &mut SqliteConnection, id: &str, s: &Snapshot) -> Result<(), String> {
    sqlx::query("INSERT OR IGNORE INTO transcript_editor_state(meeting_id,original) VALUES(?,?)")
        .bind(id)
        .bind(encoded(s)?)
        .execute(c)
        .await
        .map_err(|e| e.to_string())?;
    Ok(())
}
#[tauri::command]
pub async fn get_transcript_document(
    state: State<'_, AppState>,
    meeting_id: String,
) -> Result<Document, String> {
    load(state.db_manager.pool(), &meeting_id).await
}
// BEGIN IMMEDIATE acquires the writer before snapshot reads. A deferred read
// transaction cannot upgrade after an import commits (SQLITE_BUSY_SNAPSHOT),
// even with busy_timeout. Short busy retries always start a fresh transaction.
async fn begin_write(pool:&SqlitePool)->Result<sqlx::Transaction<'_,sqlx::Sqlite>,String> {
    for attempt in 0..3 {
        match pool.begin_with("BEGIN IMMEDIATE").await {
            Ok(tx)=>return Ok(tx),
            Err(sqlx::Error::Database(error)) if matches!(error.code().as_deref(),Some("5"|"6"|"517")) && attempt<2 => tokio::time::sleep(std::time::Duration::from_millis(30*(attempt+1))).await,
            Err(error)=>return Err(error.to_string()),
        }
    }
    Err("Database is busy; try again shortly".into())
}
pub(crate) async fn load(pool: &SqlitePool, id: &str) -> Result<Document, String> {
    let mut tx = begin_write(pool).await?;
    let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM meetings WHERE id=?)")
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
    if !exists {
        return Err("Meeting not found".into());
    }
    let s = snapshot(&mut tx, id).await.map_err(|e| e.to_string())?;
    ensure(&mut tx, id, &s).await?;
    let (revision, cursor): (i64, i64) =
        sqlx::query_as("SELECT revision,cursor FROM transcript_editor_state WHERE meeting_id=?")
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
    let undo: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM transcript_edit_history WHERE meeting_id=? AND id<=?)",
    )
    .bind(id)
    .bind(cursor)
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| e.to_string())?;
    let redo: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM transcript_edit_history WHERE meeting_id=? AND id>?)",
    )
    .bind(id)
    .bind(cursor)
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| e.to_string())?;
    tx.commit().await.map_err(|e| e.to_string())?;
    let basis = basis(&s);
    Ok(Document {
        revision,
        basis,
        lines: s.lines,
        annotations: s.annotations,
        can_undo: undo,
        can_redo: redo,
    })
}
fn apply(s: &mut Snapshot, e: Edit) -> Result<(), String> {
    if e.kind == "replace" {
        let changes = e.changes.ok_or("Missing replacements")?;
        if changes.is_empty() || changes.len() > 25000 {
            return Err("No replacements or too many rows".into());
        }
        let index: std::collections::HashMap<String, usize> = s
            .lines
            .iter()
            .enumerate()
            .map(|(i, l)| (l.id.clone(), i))
            .collect();
        let mut seen = std::collections::HashSet::new();
        for change in changes {
            if !seen.insert(change.id.clone()) {
                return Err("Duplicate replacement row".into());
            }
            let i = *index.get(&change.id).ok_or("Transcript changed; refresh")?;
            let l = &mut s.lines[i];
            if l.transcript != change.before {
                return Err("Transcript changed; refresh before replacing".into());
            }
            if change.after.len() > 200000 {
                return Err("Replacement is too long".into());
            }
            if l.transcript == change.after {
                continue;
            }
            remap_highlights(&mut s.annotations, &l.id, &l.transcript, &change.after);
            l.transcript = change.after;
            l.words = None;
        }
        return Ok(());
    }
    if e.kind == "insert" {
        let text = e.text.ok_or("Enter the new segment text")?;
        let start = e.time.ok_or("Enter a start time")?;
        let end = e.end_time.ok_or("Enter an end time")?;
        if text.trim().is_empty()
            || text.len() > 200000
            || !start.is_finite()
            || !end.is_finite()
            || start < 0.
            || end <= start
        {
            return Err("Enter text and a valid recording-relative audio range".into());
        }
        if e.speaker
            .as_ref()
            .is_some_and(|speaker| !s.lines.iter().any(|l| l.speaker.as_ref() == Some(speaker)))
        {
            return Err("Choose an existing speaker or leave this segment unlabeled".into());
        }
        let timestamp = s
            .lines
            .first()
            .map(|l| l.timestamp.clone())
            .unwrap_or_else(|| chrono::Utc::now().to_rfc3339());
        s.lines.push(Line {
            id: format!("transcript-{}", uuid::Uuid::new_v4()),
            transcript: text,
            timestamp,
            speaker: e.speaker,
            audio_start_time: Some(start),
            audio_end_time: Some(end),
            duration: Some(end - start),
            words: None,
            summary: None,
            action_items: None,
            key_points: None,
        });
        s.lines.sort_by(|a, b| {
            a.audio_start_time
                .unwrap_or(f64::MAX)
                .total_cmp(&b.audio_start_time.unwrap_or(f64::MAX))
                .then_with(|| a.timestamp.cmp(&b.timestamp))
                .then_with(|| a.id.cmp(&b.id))
        });
        return Ok(());
    }
    if e.kind == "annotate" {
        let mut a = e.annotation.ok_or("Missing annotation")?;
        let l = s
            .lines
            .iter()
            .find(|l| l.id == a.transcript_id)
            .ok_or("Transcript no longer exists")?;
        if !matches!(a.kind.as_str(), "bookmark" | "highlight")
            || !matches!(a.color.as_str(), "yellow" | "green" | "pink")
            || a.label.len() > 500
        {
            return Err("Invalid annotation".into());
        }
        if a.kind == "highlight" && (a.quote.is_empty() || !l.transcript.contains(&a.quote)) {
            return Err("Select text in this segment to highlight".into());
        }
        if a.kind == "highlight" {
            validate_range(&l.transcript, &a)?;
        }
        if a.kind == "bookmark" {
            if let Some(existing) = s
                .annotations
                .iter_mut()
                .find(|m| m.kind == "bookmark" && m.transcript_id == a.transcript_id)
            {
                if !a.label.is_empty() {
                    existing.label = a.label;
                }
                return Ok(());
            }
        }
        a.id = uuid::Uuid::new_v4().to_string();
        s.annotations.push(a);

        return Ok(());
    }
    let id = e.id.ok_or("Select a segment")?;
    if e.kind == "annotation_note" {
        let text = e.text.unwrap_or_default();
        if text.len() > 500 {
            return Err("Annotation note is too long".into());
        }
        let mark = s
            .annotations
            .iter_mut()
            .find(|a| a.id == id)
            .ok_or("Annotation no longer exists")?;
        mark.label = text;
        return Ok(());
    }
    if e.kind == "unannotate" {
        s.annotations.retain(|a| a.id != id);
        return Ok(());
    }
    let i = s
        .lines
        .iter()
        .position(|l| l.id == id)
        .ok_or("Transcript no longer exists")?;
    match e.kind.as_str() {
        "align" => {
            let l = &mut s.lines[i];
            if e.text.as_deref() != Some(&l.transcript) {
                return Err("Text changed during alignment".into());
            }
            l.words = e.words;
        }
        "edit" => {
            let text = e.text.ok_or("Missing text")?;
            if text.len() > 200000 {
                return Err("Segment is too long".into());
            }
            if s.lines[i].transcript == text {
                return Ok(());
            }
            remap_highlights(&mut s.annotations, &id, &s.lines[i].transcript, &text);
            s.lines[i].transcript = text;
            s.lines[i].words = None;
        }
        "delete" => {
            s.lines.remove(i);
            s.annotations.retain(|a| a.transcript_id != id);
        }
        "split" => {
            let l = &mut s.lines[i];
            let offset = e.offset.ok_or("Choose a split position")?;
            let byte = l
                .transcript
                .char_indices()
                .nth(offset)
                .map(|(i, _)| i)
                .ok_or("Split inside the segment")?;
            let time = e.time.ok_or("Enter the audio time for this split")?;
            let (start, end) = (
                l.audio_start_time.ok_or("Segment has no start time")?,
                l.audio_end_time.ok_or("Segment has no end time")?,
            );
            if byte == 0
                || l.transcript[..byte].trim().is_empty()
                || l.transcript[byte..].trim().is_empty()
                || !time.is_finite()
                || time <= start
                || time >= end
            {
                return Err("Split time must be inside the segment's audio range".into());
            }
            let mut right = l.clone();
            right.id = format!("transcript-{}", uuid::Uuid::new_v4());
            right.transcript = l.transcript[byte..].trim_start().into();
            right.audio_start_time = Some(time);
            right.duration = Some(end - time);
            right.words = None;
            l.transcript = l.transcript[..byte].trim_end().into();
            l.audio_end_time = Some(time);
            l.duration = Some(time - start);
            l.words = None;
            s.annotations
                .retain(|a| a.transcript_id != id || a.kind == "bookmark");
            s.lines.insert(i + 1, right);
        }
        "merge" => {
            if i + 1 >= s.lines.len() {
                return Err("No next segment".into());
            }
            let a = &s.lines[i];
            let b = &s.lines[i + 1];
            if a.speaker != b.speaker
                || a.speaker.is_none()
                || a.audio_end_time.is_none()
                || b.audio_start_time.is_none()
                || b.audio_end_time.is_none()
                || a.audio_end_time > b.audio_start_time
            {
                return Err(
                    "Merge requires adjacent, non-overlapping segments with the same speaker"
                        .into(),
                );
            }
            let b = s.lines.remove(i + 1);
            let a = &mut s.lines[i];
            a.transcript = format!("{} {}", a.transcript.trim_end(), b.transcript.trim_start());
            a.audio_end_time = b.audio_end_time;
            a.duration = a.audio_start_time.zip(a.audio_end_time).map(|(a, b)| b - a);
            a.words = None;
            s.annotations.retain(|mark| {
                mark.kind == "bookmark" || (mark.transcript_id != id && mark.transcript_id != b.id)
            });
            for mark in &mut s.annotations {
                if mark.transcript_id == b.id {
                    mark.transcript_id = id.clone()
                }
            }
        }
        _ => return Err("Unknown edit".into()),
    }
    Ok(())
}
async fn persist(
    c: &mut SqliteConnection,
    id: &str,
    before: &Snapshot,
    after: &Snapshot,
) -> Result<(), sqlx::Error> {
    let after_ids: std::collections::HashSet<&str> =
        after.lines.iter().map(|l| l.id.as_str()).collect();
    let before_rows: std::collections::HashMap<&str, &Line> =
        before.lines.iter().map(|l| (l.id.as_str(), l)).collect();
    for old in &before.lines {
        if !after_ids.contains(old.id.as_str()) {
            sqlx::query("DELETE FROM transcripts WHERE meeting_id=? AND id=?")
                .bind(id)
                .bind(&old.id)
                .execute(&mut *c)
                .await?;
        }
    }
    for l in &after.lines {
        if before_rows.get(l.id.as_str()).copied() == Some(l) {
            continue;
        }
        sqlx::query("INSERT INTO transcripts(id,meeting_id,transcript,timestamp,speaker,audio_start_time,audio_end_time,duration,words,summary,action_items,key_points) VALUES(?,?,?,?,?,?,?,?,?,?,?,?) ON CONFLICT(id) DO UPDATE SET transcript=excluded.transcript,speaker=excluded.speaker,audio_start_time=excluded.audio_start_time,audio_end_time=excluded.audio_end_time,duration=excluded.duration,words=excluded.words WHERE transcripts.meeting_id=excluded.meeting_id")
  .bind(&l.id).bind(id).bind(&l.transcript).bind(&l.timestamp).bind(&l.speaker).bind(l.audio_start_time).bind(l.audio_end_time).bind(l.duration).bind(&l.words).bind(&l.summary).bind(&l.action_items).bind(&l.key_points).execute(&mut *c).await?;
    }
    sqlx::query("DELETE FROM transcript_annotations WHERE meeting_id=?")
        .bind(id)
        .execute(&mut *c)
        .await?;
    for a in &after.annotations {
        sqlx::query("INSERT INTO transcript_annotations(id,meeting_id,transcript_id,kind,quote,label,color,start_offset,end_offset) VALUES(?,?,?,?,?,?,?,?,?)").bind(&a.id).bind(id).bind(&a.transcript_id).bind(&a.kind).bind(&a.quote).bind(&a.label).bind(&a.color).bind(a.start_offset).bind(a.end_offset).execute(&mut *c).await?;
    }
    if before
        .lines
        .iter()
        .map(|l| {
            (
                &l.id,
                &l.transcript,
                &l.speaker,
                l.audio_start_time,
                l.audio_end_time,
            )
        })
        .collect::<Vec<_>>()
        != after
            .lines
            .iter()
            .map(|l| {
                (
                    &l.id,
                    &l.transcript,
                    &l.speaker,
                    l.audio_start_time,
                    l.audio_end_time,
                )
            })
            .collect::<Vec<_>>()
    {
        sqlx::query(
            "UPDATE transcript_editor_state SET text_revision=text_revision+1 WHERE meeting_id=?",
        )
        .bind(id)
        .execute(&mut *c)
        .await?;
        sqlx::query("DELETE FROM embedding_chunks WHERE meeting_id=?")
            .bind(id)
            .execute(&mut *c)
            .await?;
        sqlx::query("DELETE FROM transcript_chunks WHERE meeting_id=?")
            .bind(id)
            .execute(&mut *c)
            .await?;
        sqlx::query("UPDATE meetings SET search_post_transcribed_at=NULL,updated_at=? WHERE id=?")
            .bind(chrono::Utc::now().to_rfc3339())
            .bind(id)
            .execute(c)
            .await?;
    }
    Ok(())
}
#[tauri::command]
pub async fn edit_transcript(
    state: State<'_, AppState>,
    meeting_id: String,
    revision: i64,
    expected: String,
    edit: Edit,
) -> Result<Document, String> {
    let annotation_only=matches!(edit.kind.as_str(),"annotate"|"unannotate"|"annotation_note");
    let _index_guard=if annotation_only {None}else{Some(crate::embeddings::indexer::INDEX_LOCK.try_lock().map_err(|_|"Wait for search indexing to finish before editing")?)};
    let _guard=if annotation_only {None}else{Some(crate::diarization::try_operation_guard().map_err(|_|"Wait for transcription or speaker processing to finish")?)};
    if !annotation_only && crate::audio::recording_commands::is_recording().await {return Err("Stop recording before editing".into());}
    mutate(
        state.db_manager.pool(),
        &meeting_id,
        revision,
        &expected,
        edit,
    )
    .await?;
    load(state.db_manager.pool(), &meeting_id).await
}
pub(crate) async fn mutate(
    pool: &SqlitePool,
    id: &str,
    revision: i64,
    expected: &str,
    edit: Edit,
) -> Result<(), String> {
    let mut tx = begin_write(pool).await?;
    // Acquire SQLite's writer before reading: two WebViews cannot commit the same revision.
    let result = sqlx::query(
        "UPDATE transcript_editor_state SET revision=revision+1 WHERE meeting_id=? AND revision=?",
    )
    .bind(id)
    .bind(revision)
    .execute(&mut *tx)
    .await
    .map_err(|e| e.to_string())?;
    if result.rows_affected() != 1 {
        return Err("Transcript changed; refresh before editing".into());
    }
    let before = snapshot(&mut tx, id).await.map_err(|e| e.to_string())?;
    if basis(&before) != expected {
        return Err("Transcript changed outside the editor; refresh first".into());
    }
    let cursor: i64 =
        sqlx::query_scalar("SELECT cursor FROM transcript_editor_state WHERE meeting_id=?")
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
    let mut after = before.clone();
    if edit.kind == "undo" || edit.kind == "redo" {
        let undo = edit.kind == "undo";
        let query = if undo {
            "SELECT id,before_json,after_json FROM transcript_edit_history WHERE meeting_id=? AND id<=? ORDER BY id DESC LIMIT 1"
        } else {
            "SELECT id,before_json,after_json FROM transcript_edit_history WHERE meeting_id=? AND id>? ORDER BY id LIMIT 1"
        };
        let (key, b, a): (i64, String, String) = sqlx::query_as(query)
            .bind(id)
            .bind(cursor)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| e.to_string())?
            .ok_or("No history available")?;
        let expected: Snapshot =
            serde_json::from_str(if undo { &a } else { &b }).map_err(|e| e.to_string())?;
        if before != expected {
            return Err(
                "Transcript was changed by another operation; history cannot overwrite it".into(),
            );
        }
        after = serde_json::from_str(if undo { &b } else { &a }).map_err(|e| e.to_string())?;
        sqlx::query("UPDATE transcript_editor_state SET cursor=? WHERE meeting_id=?")
            .bind(if undo { key - 1 } else { key })
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
    } else {
        if edit.kind == "restore" {
            let raw: String = sqlx::query_scalar(
                "SELECT original FROM transcript_editor_state WHERE meeting_id=?",
            )
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
            after = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        } else {
            apply(&mut after, edit)?;
        }
        sqlx::query("DELETE FROM transcript_edit_history WHERE meeting_id=? AND id>?")
            .bind(id)
            .bind(cursor)
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
        let key = sqlx::query(
            "INSERT INTO transcript_edit_history(meeting_id,before_json,after_json) VALUES(?,?,?)",
        )
        .bind(id)
        .bind(encoded(&before)?)
        .bind(encoded(&after)?)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?
        .last_insert_rowid();
        sqlx::query("UPDATE transcript_editor_state SET cursor=? WHERE meeting_id=?")
            .bind(key)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
        // Bounded persistent history: at most 20 operations, with an additional 32 MB cap.
        sqlx::query("DELETE FROM transcript_edit_history WHERE meeting_id=? AND id NOT IN (SELECT id FROM transcript_edit_history WHERE meeting_id=? ORDER BY id DESC LIMIT 20)").bind(id).bind(id).execute(&mut *tx).await.map_err(|e|e.to_string())?;
        loop {
            let size:i64=sqlx::query_scalar("SELECT COALESCE(SUM(length(CAST(before_json AS BLOB))+length(CAST(after_json AS BLOB))),0) FROM transcript_edit_history WHERE meeting_id=?").bind(id).fetch_one(&mut *tx).await.map_err(|e|e.to_string())?;
            if size <= 32_000_000 {
                break;
            }
            sqlx::query("DELETE FROM transcript_edit_history WHERE id=(SELECT MIN(id) FROM transcript_edit_history WHERE meeting_id=?)").bind(id).execute(&mut *tx).await.map_err(|e|e.to_string())?;
        }
    }
    if before == after {
        return Ok(());
    }
    if before.annotations != after.annotations {
        // Narrow deletion lets annotations remain editable during unrelated imports.
        sqlx::query("DELETE FROM embedding_chunks WHERE meeting_id=? AND source_type IN ('bookmark','highlight')").bind(id).execute(&mut *tx).await.map_err(|e|e.to_string())?;
    }
    persist(&mut tx, id, &before, &after)
        .await
        .map_err(|e| e.to_string())?;
    tx.commit().await.map_err(|e| e.to_string())?;
    Ok(())
}

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct GroupAnnotation {
    id: String,
    transcript_id: String,
    meeting_id: String,
    meeting_title: String,
    kind: String,
    quote: String,
    label: String,
    color: String,
    transcript: String,
    speaker: Option<String>,
    audio_start_time: Option<f64>,
}
async fn group_annotations(pool: &SqlitePool, group_id: &str) -> Result<Vec<GroupAnnotation>, sqlx::Error> {
    // Current membership and canonical segment joins exclude moved/deleted meetings
    // and orphaned annotations without depending on the search index.
    sqlx::query_as("SELECT a.id,a.transcript_id,a.meeting_id,m.title AS meeting_title,a.kind,a.quote,a.label,a.color,t.transcript,t.speaker,t.audio_start_time FROM transcript_annotations a JOIN meetings m ON m.id=a.meeting_id JOIN transcripts t ON t.id=a.transcript_id AND t.meeting_id=a.meeting_id WHERE m.group_id=? AND a.kind IN ('bookmark','highlight') ORDER BY m.created_at DESC,t.audio_start_time,a.rowid")
        .bind(group_id).fetch_all(pool).await
}
#[tauri::command]
pub async fn get_group_annotations(state: State<'_, AppState>, group_id: String) -> Result<Vec<GroupAnnotation>, String> {
    group_annotations(state.db_manager.pool(), &group_id).await.map_err(|e|e.to_string())
}

#[tauri::command]
pub async fn get_transcript_annotations(
    state: State<'_, AppState>,
    meeting_id: String,
) -> Result<Vec<Annotation>, String> {
    sqlx::query_as("SELECT a.id,a.transcript_id,a.kind,a.quote,a.label,a.color,a.start_offset,a.end_offset FROM transcript_annotations a JOIN transcripts t ON t.id=a.transcript_id AND t.meeting_id=a.meeting_id WHERE a.meeting_id=? ORDER BY a.rowid").bind(meeting_id).fetch_all(state.db_manager.pool()).await.map_err(|e|e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    async fn fixture() -> SqlitePool {
        let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::raw_sql("PRAGMA foreign_keys=ON; CREATE TABLE meetings(id TEXT PRIMARY KEY,updated_at TEXT,search_post_transcribed_at TEXT); CREATE TABLE transcripts(id TEXT PRIMARY KEY,meeting_id TEXT,transcript TEXT,timestamp TEXT,speaker TEXT,audio_start_time REAL,audio_end_time REAL,duration REAL,words TEXT,summary TEXT,action_items TEXT,key_points TEXT); CREATE TABLE embedding_chunks(meeting_id TEXT,source_type TEXT); CREATE TABLE transcript_chunks(meeting_id TEXT); INSERT INTO meetings VALUES('m','today','processed'); INSERT INTO transcripts(id,meeting_id,transcript,timestamp,speaker,audio_start_time,audio_end_time,duration,words) VALUES('a','m','Hello world','today','You',0,10,10,'[]'),('b','m','Next line','tomorrow','You',10,20,10,'[]'); INSERT INTO embedding_chunks VALUES('m','transcript');").execute(&pool).await.unwrap();
        sqlx::raw_sql(concat!(
            include_str!("../migrations/20261211000000_transcript_workspace.sql"),
            "\n",
            include_str!("../migrations/20261211010000_annotation_ranges.sql")
        ))
        .execute(&pool)
        .await
        .unwrap();
        pool
    }
    fn edit(value: serde_json::Value) -> Edit {
        serde_json::from_value(value).unwrap()
    }
    async fn run(pool: &SqlitePool, value: serde_json::Value) -> Document {
        let d = load(pool, "m").await.unwrap();
        mutate(pool, "m", d.revision, &d.basis, edit(value))
            .await
            .unwrap();
        load(pool, "m").await.unwrap()
    }
    #[tokio::test]
    async fn edit_undo_redo_preserve_identity_and_invalidate_index() {
        let p = fixture().await;
        let d = run(
            &p,
            serde_json::json!({"kind":"edit","id":"a","text":"Corrected words"}),
        )
        .await;
        assert_eq!(d.lines[0].speaker.as_deref(), Some("You"));
        assert_eq!(d.lines[0].audio_end_time, Some(10.));
        assert!(d.lines[0].words.is_none());
        assert!(d.can_undo);
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM embedding_chunks")
                .fetch_one(&p)
                .await
                .unwrap(),
            0
        );
        let d = run(&p, serde_json::json!({"kind":"undo"})).await;
        assert_eq!(d.lines[0].transcript, "Hello world");
        assert_eq!(d.lines[0].words.as_deref(), Some("[]"));
        assert!(d.can_redo);
        let d = run(&p, serde_json::json!({"kind":"redo"})).await;
        assert_eq!(d.lines[0].transcript, "Corrected words");
    }
    #[tokio::test]
    async fn stale_revision_and_external_changes_are_rejected() {
        let p = fixture().await;
        let d = load(&p, "m").await.unwrap();
        run(&p, serde_json::json!({"kind":"edit","id":"b","text":"new"})).await;
        assert!(mutate(
            &p,
            "m",
            d.revision,
            &d.basis,
            edit(serde_json::json!({"kind":"delete","id":"a"}))
        )
        .await
        .is_err());
        let d = load(&p, "m").await.unwrap();
        sqlx::query("UPDATE transcripts SET speaker='New name' WHERE id='a'")
            .execute(&p)
            .await
            .unwrap();
        assert!(mutate(
            &p,
            "m",
            d.revision,
            &d.basis,
            edit(serde_json::json!({"kind":"delete","id":"a"}))
        )
        .await
        .unwrap_err()
        .contains("outside"));
        let d = load(&p, "m").await.unwrap();
        assert!(mutate(
            &p,
            "m",
            d.revision,
            &d.basis,
            edit(serde_json::json!({"kind":"undo"}))
        )
        .await
        .is_err());
    }
    #[tokio::test]
    async fn replacements_are_atomic_and_deleted_segments_restore_annotations() {
        let p = fixture().await;
        let d=run(&p,serde_json::json!({"kind":"annotate","annotation":{"id":"ignored","transcriptId":"a","kind":"highlight","quote":"Hello","label":"Important","color":"green"}})).await;
        let error=mutate(&p,"m",d.revision,&d.basis,edit(serde_json::json!({"kind":"replace","changes":[{"id":"a","before":"Hello world","after":"changed"},{"id":"b","before":"WRONG","after":"oops"}]}))).await;
        assert!(error.is_err());
        assert_eq!(
            load(&p, "m").await.unwrap().lines[0].transcript,
            "Hello world"
        );
        run(&p, serde_json::json!({"kind":"delete","id":"a"})).await;
        let d = run(&p, serde_json::json!({"kind":"undo"})).await;
        assert_eq!(d.annotations.len(), 1);
        assert_eq!(d.lines.len(), 2);
    }
    #[tokio::test]
    async fn unicode_split_requires_audio_boundary_and_merge_restores_text() {
        let p = fixture().await;
        run(
            &p,
            serde_json::json!({"kind":"edit","id":"a","text":"你好 world"}),
        )
        .await;
        let d = load(&p, "m").await.unwrap();
        assert!(mutate(
            &p,
            "m",
            d.revision,
            &d.basis,
            edit(serde_json::json!({"kind":"split","id":"a","offset":2,"time":10}))
        )
        .await
        .is_err());
        let d = run(
            &p,
            serde_json::json!({"kind":"split","id":"a","offset":2,"time":4}),
        )
        .await;
        assert_eq!(d.lines.len(), 3);
        assert_eq!(d.lines[0].transcript, "你好");
        assert_eq!(d.lines[1].transcript, "world");
        assert_eq!(d.lines[1].audio_start_time, Some(4.));
        let d = run(&p, serde_json::json!({"kind":"merge","id":"a"})).await;
        assert_eq!(d.lines.len(), 2);
        assert_eq!(d.lines[0].transcript, "你好 world");
        assert_eq!(d.lines[0].audio_end_time, Some(10.));
    }
    #[tokio::test]
    async fn edits_remove_stale_highlights_but_keep_bookmarks() {
        let p = fixture().await;
        for (kind, quote) in [("bookmark", ""), ("highlight", "Hello")] {
            run(&p,serde_json::json!({"kind":"annotate","annotation":{"id":"","transcriptId":"a","kind":kind,"quote":quote,"label":"note","color":"yellow"}})).await;
        }
        let d = run(
            &p,
            serde_json::json!({"kind":"edit","id":"a","text":"Different"}),
        )
        .await;
        assert_eq!(d.annotations.len(), 1);
        assert_eq!(d.annotations[0].kind, "bookmark");
        let d = run(&p, serde_json::json!({"kind":"undo"})).await;
        assert_eq!(d.annotations.len(), 2);
    }
    #[tokio::test]
    async fn new_edit_discards_redo_and_restore_can_be_undone() {
        let p = fixture().await;
        run(
            &p,
            serde_json::json!({"kind":"edit","id":"a","text":"First"}),
        )
        .await;
        run(&p, serde_json::json!({"kind":"undo"})).await;
        let d = run(
            &p,
            serde_json::json!({"kind":"edit","id":"a","text":"Second"}),
        )
        .await;
        assert!(!d.can_redo);
        let d = run(&p, serde_json::json!({"kind":"restore"})).await;
        assert_eq!(d.lines[0].transcript, "Hello world");
        let d = run(&p, serde_json::json!({"kind":"undo"})).await;
        assert_eq!(d.lines[0].transcript, "Second");
    }
    #[tokio::test]
    async fn insertion_uses_explicit_times_and_noop_keeps_word_timings() {
        let p = fixture().await;
        let before = load(&p, "m").await.unwrap();
        let same = run(
            &p,
            serde_json::json!({"kind":"edit","id":"a","text":"Hello world"}),
        )
        .await;
        assert_eq!(same.revision, before.revision);
        assert_eq!(same.lines[0].words.as_deref(), Some("[]"));
        let d=run(&p,serde_json::json!({"kind":"insert","text":"A missing passage","time":5,"endTime":6,"speaker":"You"})).await;
        assert_eq!(d.lines.len(), 3);
        assert_eq!(d.lines[1].transcript, "A missing passage");
        assert_eq!(d.lines[1].audio_start_time, Some(5.));
        assert!(d.lines[1].words.is_none());
        let d = run(&p, serde_json::json!({"kind":"undo"})).await;
        assert_eq!(d.lines.len(), 2);
    }
}

fn utf16_slice(text: &str, start: i64, end: i64) -> Option<String> {
    if start < 0 || end <= start {
        return None;
    }
    let chars: Vec<u16> = text.encode_utf16().collect();
    String::from_utf16(chars.get(start as usize..end as usize)?).ok()
}
fn validate_range(text: &str, a: &Annotation) -> Result<(), String> {
    match (a.start_offset, a.end_offset) {
        (Some(start), Some(end))
            if utf16_slice(text, start, end).as_deref() == Some(a.quote.as_str()) =>
        {
            Ok(())
        }
        (None, None) => Ok(()),
        _ => Err("Selection changed; select the text again".into()),
    }
}
#[tauri::command]
pub async fn add_inline_annotation(
    state: State<'_, AppState>,
    meeting_id: String,
    annotation: Annotation,
) -> Result<(), String> {
    let d = load(state.db_manager.pool(), &meeting_id).await?;
    let edit: Edit =
        serde_json::from_value(serde_json::json!({"kind":"annotate","annotation":annotation}))
            .map_err(|e| e.to_string())?;
    mutate(
        state.db_manager.pool(),
        &meeting_id,
        d.revision,
        &d.basis,
        edit,
    )
    .await
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveMark {
    pub annotation: Annotation,
    pub time: f64,
    pub text: String,
}
#[tauri::command]
pub async fn save_live_annotations(
    state: State<'_, AppState>,
    meeting_id: String,
    marks: Vec<LiveMark>,
) -> Result<Vec<String>, String> {
    if marks.len() > 2000 {
        return Err("Too many live annotations".into());
    }
    transfer_live_marks(state.db_manager.pool(), &meeting_id, marks).await
}
async fn transfer_live_marks(
    pool: &SqlitePool,
    meeting_id: &str,
    marks: Vec<LiveMark>,
) -> Result<Vec<String>, String> {
    let mut tx = begin_write(pool).await?;
    let rows: Vec<(String, String, Option<f64>)> =
        sqlx::query_as("SELECT id,transcript,audio_start_time FROM transcripts WHERE meeting_id=?")
            .bind(&meeting_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
    let mut saved = Vec::new();
    for mark in marks {
        let a = mark.annotation;
        if uuid::Uuid::parse_str(&a.id).is_err() {
            continue;
        }
        let existing: Option<String> =
            sqlx::query_scalar("SELECT meeting_id FROM transcript_annotations WHERE id=?")
                .bind(&a.id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(|e| e.to_string())?;
        if let Some(id) = existing {
            if id == meeting_id {
                saved.push(a.id)
            }
            continue;
        }
        let matches: Vec<_> = rows
            .iter()
            .filter(|(_, text, time)| {
                text.trim() == mark.text.trim()
                    && time.is_some_and(|t| (t - mark.time).abs() < 0.05)
            })
            .collect();
        if matches.len() != 1
            || !matches!(a.kind.as_str(), "bookmark" | "highlight")
            || !matches!(a.color.as_str(), "yellow" | "green" | "pink")
            || a.label.len() > 500
        {
            continue;
        }
        let (id, text, _) = matches[0];
        if a.kind == "highlight" && (!text.contains(&a.quote) || validate_range(text, &a).is_err())
        {
            continue;
        }
        sqlx::query("INSERT INTO transcript_annotations(id,meeting_id,transcript_id,kind,quote,label,color,start_offset,end_offset) VALUES(?,?,?,?,?,?,?,?,?)").bind(&a.id).bind(&meeting_id).bind(id).bind(&a.kind).bind(&a.quote).bind(&a.label).bind(&a.color).bind(a.start_offset).bind(a.end_offset).execute(&mut *tx).await.map_err(|e|e.to_string())?;
        saved.push(a.id);
    }
    tx.commit().await.map_err(|e| e.to_string())?;
    Ok(saved)
}

#[cfg(test)]
mod range_tests {
    use super::*;
    #[test]
    fn selected_range_rejects_the_wrong_occurrence_and_broken_surrogates() {
        let a:Annotation=serde_json::from_value(serde_json::json!({"id":"m","transcriptId":"a","kind":"highlight","quote":"same","label":"","color":"yellow","startOffset":8,"endOffset":12})).unwrap();
        assert!(validate_range("😀 same same", &a).is_ok());
        assert!(validate_range("😀 same changed", &a).is_err());
        assert!(utf16_slice("😀", 1, 2).is_none());
    }
    #[tokio::test]
    async fn live_transfer_is_idempotent_and_refuses_ambiguous_rows() {
        let p = SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::raw_sql("CREATE TABLE meetings(id TEXT PRIMARY KEY);INSERT INTO meetings VALUES('m');CREATE TABLE transcripts(id TEXT,meeting_id TEXT,transcript TEXT,audio_start_time REAL);INSERT INTO transcripts VALUES('row','m','Hello same same',3);").execute(&p).await.unwrap();
        sqlx::raw_sql(concat!(
            include_str!("../migrations/20261211000000_transcript_workspace.sql"),
            "\n",
            include_str!("../migrations/20261211010000_annotation_ranges.sql")
        ))
        .execute(&p)
        .await
        .unwrap();
        let id = uuid::Uuid::new_v4().to_string();
        let make = || {
            serde_json::from_value::<LiveMark>(serde_json::json!({"annotation":{"id":id,"transcriptId":"live-id","kind":"highlight","quote":"same","label":"","color":"green","startOffset":11,"endOffset":15},"time":3,"text":"Hello same same"})).unwrap()
        };
        assert_eq!(
            transfer_live_marks(&p, "m", vec![make()]).await.unwrap(),
            vec![id.clone()]
        );
        assert_eq!(
            transfer_live_marks(&p, "m", vec![make()]).await.unwrap(),
            vec![id.clone()]
        );
        assert_eq!(
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM transcript_annotations")
                .fetch_one(&p)
                .await
                .unwrap(),
            1
        );
        sqlx::query("INSERT INTO transcripts VALUES('ambiguous','m','Hello same same',3)")
            .execute(&p)
            .await
            .unwrap();
        let mut mark = make();
        mark.annotation.id = uuid::Uuid::new_v4().to_string();
        assert!(transfer_live_marks(&p, "m", vec![mark])
            .await
            .unwrap()
            .is_empty());
    }
}

/// Preserve anchors wholly outside the edited interval. Never guess a replacement
/// for text that intersects an edit; undo retains the previous anchored highlight.
fn remap_highlights(marks: &mut Vec<Annotation>, id: &str, before: &str, after: &str) {
    let prefix: usize = before
        .chars()
        .zip(after.chars())
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf16())
        .sum();
    let old: Vec<u16> = before.encode_utf16().collect();
    let new: Vec<u16> = after.encode_utf16().collect();
    let suffix = old
        .iter()
        .rev()
        .zip(new.iter().rev())
        .take(old.len().min(new.len()).saturating_sub(prefix))
        .take_while(|(a, b)| a == b)
        .count();
    let old_end = (old.len() - suffix) as i64;
    let delta = new.len() as i64 - old.len() as i64;
    marks.retain_mut(|mark| {
        if mark.transcript_id != id || mark.kind != "highlight" {
            return true;
        }
        let (Some(mut start), Some(mut end)) = (mark.start_offset, mark.end_offset) else {
            return after.contains(&mark.quote);
        };
        if end <= prefix as i64 {
        } else if start >= old_end {
            start += delta;
            end += delta
        } else {
            return false;
        }
        if start < 0 || end <= start {
            return false;
        }
        let valid = new
            .get(start as usize..end as usize)
            .and_then(|s| String::from_utf16(s).ok())
            .is_some_and(|s| s == mark.quote);
        if valid {
            mark.start_offset = Some(start);
            mark.end_offset = Some(end)
        }
        valid
    });
}
#[cfg(test)]
mod remap_tests {
    use super::*;
    #[test]
    fn untouched_highlights_shift_and_changed_text_is_not_reanchored() {
        let a:Annotation=serde_json::from_value(serde_json::json!({"id":"a","transcriptId":"row","kind":"highlight","quote":"same","label":"note","color":"pink","startOffset":3,"endOffset":7})).unwrap();
        let mut marks = vec![a];
        remap_highlights(&mut marks, "row", "😀 same", "Hi 😀 same");
        assert_eq!(marks[0].start_offset, Some(6));
        assert_eq!(marks[0].quote, "same");
        remap_highlights(&mut marks, "row", "Hi 😀 same", "Hi 😀 changed");
        assert!(marks.is_empty());
    }
}

#[tauri::command]
pub async fn remove_inline_bookmark(state:State<'_,AppState>,meeting_id:String,transcript_id:String)->Result<(),String> {
    let doc=load(state.db_manager.pool(),&meeting_id).await?;
    let Some(mark)=doc.annotations.iter().find(|a|a.kind=="bookmark" && a.transcript_id==transcript_id) else{return Ok(())};
    let edit:Edit=serde_json::from_value(serde_json::json!({"kind":"unannotate","id":mark.id})).map_err(|e|e.to_string())?;
    mutate(state.db_manager.pool(),&meeting_id,doc.revision,&doc.basis,edit).await
}

#[cfg(test)] mod writer_contention_tests {
    use super::*;
    #[tokio::test]
    async fn immediate_writer_waits_for_import_without_snapshot_upgrade_failure() {
        use sqlx::sqlite::{SqliteConnectOptions,SqliteJournalMode,SqlitePoolOptions};
        let dir=tempfile::tempdir().unwrap();
        let pool=SqlitePoolOptions::new().max_connections(3).connect_with(SqliteConnectOptions::new().filename(dir.path().join("test.sqlite")).create_if_missing(true).journal_mode(SqliteJournalMode::Wal).busy_timeout(std::time::Duration::from_secs(2))).await.unwrap();
        sqlx::query("CREATE TABLE busy_test(value INTEGER)").execute(&pool).await.unwrap();
        let mut import=begin_write(&pool).await.unwrap();
        sqlx::query("INSERT INTO busy_test VALUES(1)").execute(&mut *import).await.unwrap();
        let other=pool.clone();let writer=tokio::spawn(async move {let mut tx=begin_write(&other).await.unwrap();let count:i64=sqlx::query_scalar("SELECT COUNT(*) FROM busy_test").fetch_one(&mut *tx).await.unwrap();tx.commit().await.unwrap();count});
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;import.commit().await.unwrap();
        assert_eq!(tokio::time::timeout(std::time::Duration::from_secs(3),writer).await.unwrap().unwrap(),1);
    }
}

#[cfg(test)]
mod group_annotation_tests {
    use super::*;
    #[tokio::test]
    async fn annotations_follow_current_group_membership_and_canonical_segments() {
        let pool=SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::raw_sql("CREATE TABLE meetings(id TEXT,title TEXT,group_id TEXT,created_at TEXT);CREATE TABLE transcripts(id TEXT,meeting_id TEXT,transcript TEXT,speaker TEXT,audio_start_time REAL);CREATE TABLE transcript_annotations(id TEXT,transcript_id TEXT,meeting_id TEXT,kind TEXT,quote TEXT,label TEXT,color TEXT);INSERT INTO meetings VALUES('m','Meeting','g','2026'),('other','Private','elsewhere','2026');INSERT INTO transcripts VALUES('t','m','Canonical words','Host',42.5),('private','other','Other words',NULL,1);INSERT INTO transcript_annotations VALUES('b','t','m','bookmark','','Follow up','yellow'),('h','t','m','highlight','words','','green'),('x','private','other','bookmark','','','yellow'),('orphan','missing','m','bookmark','','','yellow');").execute(&pool).await.unwrap();
        let marks=group_annotations(&pool,"g").await.unwrap();
        assert_eq!(marks.len(),2);
        assert_eq!(marks[0].audio_start_time,Some(42.5));
        assert_eq!(marks[0].transcript,"Canonical words");
        assert!(marks.iter().all(|m|m.meeting_id=="m"));
        sqlx::query("UPDATE meetings SET group_id='elsewhere' WHERE id='m'").execute(&pool).await.unwrap();
        assert!(group_annotations(&pool,"g").await.unwrap().is_empty());
    }
}

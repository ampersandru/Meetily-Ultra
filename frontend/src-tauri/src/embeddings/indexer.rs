use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};
use uuid::Uuid;

use super::config::{save_settings, EmbeddingSettings};
use super::provider::embed_texts;

const TARGET_CHUNK_CHARS: usize = 900;
const CHUNK_OVERLAP_CHARS: usize = 150;
const EMBED_BATCH_SIZE: usize = 16;
pub(crate) static INDEX_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[derive(Debug, Clone)]
struct PendingChunk {
    source_type: &'static str,
    speaker_label: Option<String>,
    chunk_index: i64,
    content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmbeddingIndexStats {
    pub total_meetings: i64,
    pub indexed_meetings: i64,
    pub total_chunks: i64,
    pub active_model_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackfillResult {
    pub indexed_meetings: usize,
    pub total_chunks: usize,
    pub skipped_meetings: usize,
    pub failed_meetings: usize,
    pub first_error: Option<String>,
}

pub fn encode_vector(vec: &[f32]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(vec.len() * 4);
    for &v in vec {
        bytes.extend_from_slice(&v.to_le_bytes());
    }
    bytes
}

pub fn decode_vector(bytes: &[u8]) -> Vec<f32> {
    bytes
        .chunks_exact(4)
        .map(|chunk| f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
        .collect()
}

pub async fn delete_meeting_embeddings(
    pool: &SqlitePool,
    meeting_id: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM embedding_chunks WHERE meeting_id = ?")
        .bind(meeting_id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn get_index_stats(
    pool: &SqlitePool,
    settings: &EmbeddingSettings,
) -> Result<EmbeddingIndexStats, sqlx::Error> {
    let total_meetings: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM meetings")
        .fetch_one(pool)
        .await
        .unwrap_or(0);

    let visual=crate::media_index::load(pool).await.map_err(|e|sqlx::Error::Protocol(e.to_string()))?;
    let active_model_id = settings.active_model_id();
    let (indexed_meetings, total_chunks) = if let Some(ref model_id) = active_model_id {
        let im: i64 = sqlx::query_scalar(
            "SELECT COUNT(DISTINCT meeting_id) FROM embedding_chunks WHERE model_id = ? AND (source_type!='image' OR ?) AND (source_type NOT IN ('video','video_ocr') OR ?) AND (source_type NOT IN ('image_ocr','video_ocr') OR ?)",
        )
        .bind(model_id).bind(settings.image_embeddings_enabled).bind(visual.video_enabled).bind(visual.ocr_enabled)
        .fetch_one(pool)
        .await
        .unwrap_or(0);
        let tc: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM embedding_chunks WHERE model_id = ? AND (source_type!='image' OR ?) AND (source_type NOT IN ('video','video_ocr') OR ?) AND (source_type NOT IN ('image_ocr','video_ocr') OR ?)")
                .bind(model_id).bind(settings.image_embeddings_enabled).bind(visual.video_enabled).bind(visual.ocr_enabled)
                .fetch_one(pool)
                .await
                .unwrap_or(0);
        (im, tc)
    } else {
        (0, 0)
    };

    Ok(EmbeddingIndexStats {
        total_meetings,
        indexed_meetings,
        total_chunks,
        active_model_id,
    })
}

fn chunk_text_blocks(source_type: &'static str, text: &str, start_index: i64) -> Vec<PendingChunk> {
    let cleaned = text.trim();
    if cleaned.is_empty() {
        return Vec::new();
    }

    let mut chunks = Vec::new();
    let mut current = String::new();
    let mut idx = start_index;

    for para in cleaned.split("\n\n") {
        let p = para.trim();
        if p.is_empty() {
            continue;
        }
        if !current.is_empty() && current.len() + p.len() + 2 > TARGET_CHUNK_CHARS {
            chunks.push(PendingChunk {
                source_type,
                speaker_label: None,
                chunk_index: idx,
                content: current.clone(),
            });
            idx += 1;
            let tail: String = current
                .chars()
                .rev()
                .take(CHUNK_OVERLAP_CHARS)
                .collect::<String>()
                .chars()
                .rev()
                .collect();
            current = if tail.is_empty() {
                p.to_string()
            } else {
                format!("{}\n\n{}", tail.trim(), p)
            };
        } else {
            if !current.is_empty() {
                current.push_str("\n\n");
            }
            current.push_str(p);
        }
    }

    if !current.trim().is_empty() {
        chunks.push(PendingChunk {
            source_type,
            speaker_label: None,
            chunk_index: idx,
            content: current.trim().to_string(),
        });
    }

    chunks
}

// A single nonstop speaker turn or note paragraph can exceed the normal buffer
// target. Split before inference so the model never silently loses its tail.
fn bounded_pending_chunks(chunks: Vec<PendingChunk>) -> Vec<PendingChunk> {
    let mut result = Vec::new();
    for chunk in chunks {
        let chars: Vec<char> = chunk.content.chars().collect();
        let mut start = 0;
        while start < chars.len() {
            let mut end = (start + TARGET_CHUNK_CHARS).min(chars.len());
            if end < chars.len() {
                if let Some(space) = chars[start + TARGET_CHUNK_CHARS / 2..end]
                    .iter()
                    .rposition(|c| c.is_whitespace())
                {
                    end = start + TARGET_CHUNK_CHARS / 2 + space + 1;
                }
            }
            result.push(PendingChunk {
                source_type: chunk.source_type,
                speaker_label: chunk.speaker_label.clone(),
                chunk_index: result.len() as i64,
                content: chars[start..end].iter().collect(),
            });
            if end == chars.len() {
                break;
            }
            start = end.saturating_sub(CHUNK_OVERLAP_CHARS).max(start + 1);
        }
    }
    result
}

type SharedIndex=tokio::sync::watch::Sender<Option<Result<usize,String>>>;
static IN_FLIGHT:std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String,SharedIndex>>>=std::sync::OnceLock::new();
fn in_flight()->&'static std::sync::Mutex<std::collections::HashMap<String,SharedIndex>>{IN_FLIGHT.get_or_init(Default::default)}
#[tauri::command]pub fn get_indexing_meetings()->Vec<String>{in_flight().lock().unwrap().keys().cloned().collect()}
struct IndexAdmission(String);
impl Drop for IndexAdmission{fn drop(&mut self){if let Some(sender)=in_flight().lock().unwrap().remove(&self.0){if sender.borrow().is_none(){let _=sender.send(Some(Err("Indexing interrupted".into())));}}}}
pub async fn index_meeting(pool:&SqlitePool,settings:&EmbeddingSettings,meeting_id:&str)->Result<usize>{
 let (sender,mut receiver,owner)={let mut map=in_flight().lock().unwrap();if let Some(s)=map.get(meeting_id){(s.clone(),s.subscribe(),false)}else{if map.len()>=500{return Err(anyhow!("Index queue is full (500 meetings)"));}let(s,r)=tokio::sync::watch::channel(None);map.insert(meeting_id.into(),s.clone());(s,r,true)}};
 if !owner{loop{crate::activity::checkpoint().await?;if let Some(result)=receiver.borrow().clone(){return result.map_err(|e|anyhow!(e));}let _=tokio::time::timeout(std::time::Duration::from_millis(200),receiver.changed()).await;}}
 let _admission=IndexAdmission(meeting_id.into());let result=index_meeting_once(pool,settings,meeting_id).await;let _=sender.send(Some(result.as_ref().copied().map_err(ToString::to_string)));result
}
async fn index_meeting_once(
    pool: &SqlitePool,
    settings: &EmbeddingSettings,
    meeting_id: &str,
) -> Result<usize> {
    crate::activity::track(format!("Indexing: {meeting_id}"), async {
    let _index_guard=loop{crate::activity::checkpoint().await?;let guard=INDEX_LOCK.lock().await;if crate::activity::pause_requested(){drop(guard);continue;}crate::activity::checkpoint().await?;break guard;};
    let model_id = settings
        .active_model_id()
        .ok_or_else(|| anyhow!("Embeddings are not enabled or configured"))?;

    let title: String = sqlx::query_scalar("SELECT title FROM meetings WHERE id = ?")
        .bind(meeting_id)
        .fetch_optional(pool)
        .await?
        .unwrap_or_default();

    let mut pending: Vec<PendingChunk> = Vec::new();

    // 1. Transcript rows -> speaker-aware sliding window chunks
    let rows = sqlx::query(
        "SELECT transcript, speaker FROM transcripts WHERE meeting_id = ? ORDER BY COALESCE(audio_start_time,1e30),timestamp,id",
    )
    .bind(meeting_id)
    .fetch_all(pool)
    .await?;

    let mut buf = String::new();
    let mut last_speaker: Option<String> = None;
    let mut chunk_idx: i64 = 0;

    for row in rows {
        let text: String = row.try_get("transcript").unwrap_or_default();
        let trimmed = text.trim();
        if trimmed.is_empty() {
            continue;
        }
        let speaker: Option<String> = row.try_get("speaker").ok().flatten();
        let line = match speaker.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(s) => {
                last_speaker = Some(s.to_string());
                format!("{}: {}", s, trimmed)
            }
            None => trimmed.to_string(),
        };

        if !buf.is_empty() && buf.len() + line.len() + 1 > TARGET_CHUNK_CHARS {
            pending.push(PendingChunk {
                source_type: "transcript",
                speaker_label: last_speaker.clone(),
                chunk_index: chunk_idx,
                content: buf.clone(),
            });
            chunk_idx += 1;
            let overlap: String = buf
                .chars()
                .rev()
                .take(CHUNK_OVERLAP_CHARS)
                .collect::<String>()
                .chars()
                .rev()
                .collect();
            buf = format!("{}\n{}", overlap.trim(), line);
        } else {
            if !buf.is_empty() {
                buf.push('\n');
            }
            buf.push_str(&line);
        }
    }
    if !buf.trim().is_empty() {
        pending.push(PendingChunk {
            source_type: "transcript",
            speaker_label: last_speaker,
            chunk_index: chunk_idx,
            content: buf.trim().to_string(),
        });
    }

    // 2. Summary markdown (skip raw JSON / hidden caches)
    if let Some(raw_summary) = sqlx::query_scalar::<_, Option<String>>(
        "SELECT result FROM summary_processes WHERE meeting_id = ?",
    )
    .bind(meeting_id)
    .fetch_optional(pool)
    .await?
    .flatten()
    {
        let visible = extract_visible_summary(&raw_summary);
        pending.extend(chunk_text_blocks("summary", &visible, 0));
    }

    // 3. Meeting notes markdown
    if let Some(notes_md) = sqlx::query_scalar::<_, Option<String>>(
        "SELECT notes_markdown FROM meeting_notes WHERE meeting_id = ?",
    )
    .bind(meeting_id)
    .fetch_optional(pool)
    .await?
    .flatten()
    {
        pending.extend(chunk_text_blocks("notes", &notes_md, 0));
    }

    let mut pending = bounded_pending_chunks(pending);
    let annotation_rows=sqlx::query("SELECT a.id,a.kind,a.label,a.quote,t.transcript,t.speaker,t.audio_start_time FROM transcript_annotations a JOIN transcripts t ON t.id=a.transcript_id AND t.meeting_id=a.meeting_id WHERE a.meeting_id=? ORDER BY a.id").bind(meeting_id).fetch_all(pool).await?;
    let mut annotation_sources=std::collections::HashMap::new();
    for row in annotation_rows {
        let kind:String=row.get("kind");
        let source_type=if kind=="bookmark"{"bookmark"}else{"highlight"};
        let quote:String=row.get("quote");
        let text=if quote.is_empty(){row.get::<String,_>("transcript")}else{quote};
        let content=format!("{} {}",row.get::<String,_>("label"),text);
        for mut chunk in chunk_text_blocks(source_type,&content,0) {
            chunk.chunk_index=pending.len() as i64;
            chunk.speaker_label=row.get("speaker");
            annotation_sources.insert(chunk.chunk_index,(row.get::<String,_>("id"),row.get::<Option<f64>,_>("audio_start_time").map(|v|(v*1000.0).round() as i64)));
            pending.push(chunk);
        }
    }

    let images = if settings.image_embeddings_enabled { super::images::vectors(pool,settings,meeting_id).await? } else { Vec::new() };
    let visual_fingerprint=crate::media_index::fingerprint(pool,meeting_id).await?;
    let visual_batch = crate::media_index::visual_chunks(pool,settings,meeting_id).await?;
    let visual=&visual_batch.chunks;
    if pending.is_empty() && images.is_empty() && visual.is_empty() {
        delete_meeting_embeddings(pool, meeting_id).await?;
        return Ok(0);
    }

    // Embed in batches
    let mut vectors: Vec<Vec<f32>> = Vec::with_capacity(pending.len());
    let mut detected_dims: usize = 0;
    let mut detected_ctx: u32 = 0;

    for (batch_index,batch) in pending.chunks(EMBED_BATCH_SIZE).enumerate() {
        crate::activity::report("Embedding transcript and notes",Some(100.0*(batch_index*EMBED_BATCH_SIZE) as f64/(pending.len().max(1) as f64)));
        crate::activity::checkpoint().await?;
        let texts: Vec<String> = batch.iter().map(|c| c.content.clone()).collect();
        let out = embed_texts(settings, &texts, Some(&title), false).await?;
        if out.dimensions > 0 {
            detected_dims = out.dimensions;
        }
        if out.max_context > 0 {
            detected_ctx = out.max_context;
        }
        vectors.extend(out.embeddings);
    }

    if vectors.len() != pending.len() {
        return Err(anyhow!(
            "Embedding count mismatch: expected {}, got {}",
            pending.len(),
            vectors.len()
        ));
    }

    if detected_dims>0 && images.iter().any(|image|image.vector.len()!=detected_dims) {
        return Err(anyhow!("Image and text embedding dimensions differ; previous index retained"));
    }
    if detected_dims>0 && visual.iter().any(|v|v.vector.len()!=detected_dims || v.vector.iter().any(|x|!x.is_finite())) {return Err(anyhow!("Visual/text embedding dimensions differ; previous index retained"));}
    crate::activity::checkpoint().await?;
    // Persist atomically
    let mut tx = pool.begin().await?;
    sqlx::query("DELETE FROM embedding_chunks WHERE meeting_id = ?")
        .bind(meeting_id)
        .execute(&mut *tx)
        .await?;

    for (chunk, vec) in pending.iter().zip(vectors.iter()) {
        let id = Uuid::new_v4().to_string();
        let blob = encode_vector(vec);
        sqlx::query(
            "INSERT INTO embedding_chunks
                (id, meeting_id, source_type, speaker_label, chunk_index, content, model_id, dimensions, vector, source_id, start_ms)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&id)
        .bind(meeting_id)
        .bind(chunk.source_type)
        .bind(&chunk.speaker_label)
        .bind(chunk.chunk_index)
        .bind(&chunk.content)
        .bind(&model_id)
        .bind(vec.len() as i64)
        .bind(&blob)
        .bind(annotation_sources.get(&chunk.chunk_index).map(|v|v.0.as_str()))
        .bind(annotation_sources.get(&chunk.chunk_index).and_then(|v|v.1))
        .execute(&mut *tx)
        .await?;
    }
    for image in &images {
        sqlx::query("INSERT INTO embedding_chunks(id,meeting_id,source_type,source_id,chunk_index,start_ms,content,model_id,dimensions,vector) VALUES(?,?,'image',?,0,?,?,?,?,?)")
            .bind(Uuid::new_v4().to_string()).bind(meeting_id).bind(&image.id)
            .bind((image.time*1000.0) as i64).bind(&image.content)
            .bind(&model_id).bind(image.vector.len() as i64).bind(encode_vector(&image.vector))
            .execute(&mut *tx).await?;
    }
    sqlx::query("DELETE FROM indexed_video_frames WHERE meeting_id=?").bind(meeting_id).execute(&mut *tx).await?;
    for (index,chunk) in visual.iter().enumerate() {
      sqlx::query("INSERT INTO embedding_chunks(id,meeting_id,source_type,source_id,chunk_index,start_ms,content,model_id,dimensions,vector) VALUES(?,?,?,?,?,?,?,?,?,?)")
       .bind(Uuid::new_v4().to_string()).bind(meeting_id).bind(chunk.kind).bind(&chunk.id).bind(index as i64).bind((chunk.time*1000.).round() as i64).bind(&chunk.content).bind(&model_id).bind(chunk.vector.len() as i64).bind(encode_vector(&chunk.vector)).execute(&mut *tx).await?;
      if let Some(path)=&chunk.relative_path {sqlx::query("INSERT INTO indexed_video_frames(id,meeting_id,relative_path,start_ms) VALUES(?,?,?,?)").bind(&chunk.id).bind(meeting_id).bind(path).bind((chunk.time*1000.).round() as i64).execute(&mut *tx).await?;}
    }
    sqlx::query("INSERT INTO visual_index_receipts(meeting_id,model_id,fingerprint) VALUES(?,?,?) ON CONFLICT(meeting_id,model_id) DO UPDATE SET fingerprint=excluded.fingerprint").bind(meeting_id).bind(&model_id).bind(&visual_fingerprint).execute(&mut *tx).await?;
    tx.commit().await?;
    if let Some(directory)=visual_batch.directory{let _=directory.keep();}
    // Remove only generated, unreferenced frame directories after the DB swap.
    let _=crate::media_index::cleanup_frame_cache(pool,meeting_id).await;

    // Update only detected metadata: a long-running backfill must not overwrite newer provider/toggle changes.
    // Update cached dimensions/max_context if newly discovered
    if detected_dims > 0 && (settings.dimensions != detected_dims as i64) {
        let mut updated = super::config::load_settings(pool).await?;
        if updated.active_model_id() != settings.active_model_id() {
            return Ok(pending.len()+images.len()+visual.len());
        }
        updated.dimensions = detected_dims as i64;
        if detected_ctx > 0 {
            updated.max_context = detected_ctx as i64;
        }
        let _ = save_settings(pool, &updated).await;
    }

    Ok(pending.len()+images.len()+visual.len())

    }).await
}

pub async fn backfill_all_meetings(
    pool: &SqlitePool,
    settings: &EmbeddingSettings,
    force: bool,
) -> Result<BackfillResult> {
    let model_id = settings
        .active_model_id()
        .ok_or_else(|| anyhow!("Embeddings are not enabled or configured"))?;

    let meeting_ids: Vec<String> =
        sqlx::query_scalar("SELECT id FROM meetings ORDER BY created_at DESC")
            .fetch_all(pool)
            .await?;

    let mut indexed_meetings = 0usize;
    let mut total_chunks = 0usize;
    let mut skipped_meetings = 0usize;
    let mut failed_meetings = 0usize;
    let mut first_error = None;

    for meeting_id in meeting_ids {
        if !force {
            let existing: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM embedding_chunks WHERE meeting_id = ? AND model_id = ?",
            )
            .bind(&meeting_id)
            .bind(&model_id)
            .fetch_one(pool)
            .await
            .unwrap_or(0);

            let missing_annotations:i64=sqlx::query_scalar("SELECT COUNT(*) FROM transcript_annotations a WHERE a.meeting_id=? AND NOT EXISTS(SELECT 1 FROM embedding_chunks c WHERE c.meeting_id=a.meeting_id AND c.source_id=a.id AND c.source_type=a.kind AND c.model_id=?)").bind(&meeting_id).bind(&model_id).fetch_one(pool).await?;
            let missing_images=if settings.image_embeddings_enabled {
                sqlx::query_scalar::<_,i64>("SELECT COUNT(*) FROM meeting_images i JOIN meetings m ON m.folder_path=i.folder_path WHERE m.id=? AND NOT EXISTS(SELECT 1 FROM embedding_chunks c WHERE c.meeting_id=m.id AND c.source_type='image' AND c.source_id=i.id AND c.model_id=?)")
                    .bind(&meeting_id).bind(&model_id).fetch_one(pool).await?
            }else{0};
            let expected=crate::media_index::fingerprint(pool,&meeting_id).await?;
            let saved:Option<String>=sqlx::query_scalar("SELECT fingerprint FROM visual_index_receipts WHERE meeting_id=? AND model_id=?").bind(&meeting_id).bind(&model_id).fetch_optional(pool).await?;
            let visual_settings=crate::media_index::load(pool).await?;
            let legacy_text_only=saved.is_none()&&!visual_settings.video_enabled&&!visual_settings.ocr_enabled;
            if existing > 0 && missing_annotations==0 && missing_images==0 && (legacy_text_only||saved.as_deref()==Some(expected.as_str())) {
                skipped_meetings += 1;
                continue;
            }
        }

        match index_meeting(pool, settings, &meeting_id).await {
            Ok(n) if n > 0 => {
                indexed_meetings += 1;
                total_chunks += n;
            }
            Ok(_) => skipped_meetings += 1,
            Err(e) => {
                failed_meetings += 1;
                if first_error.is_none() {
                    first_error = Some(e.to_string());
                }
                log::warn!("Failed to index meeting {}: {}", meeting_id, e);
            }
        }
    }

    Ok(BackfillResult {
        indexed_meetings,
        total_chunks,
        skipped_meetings,
        failed_meetings,
        first_error,
    })
}

fn extract_visible_summary(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.starts_with('{') {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(trimmed) {
            if let Some(md) = v.get("markdown").and_then(|x| x.as_str()) {
                return md.to_string();
            }
            if let Some(md) = v.get("original_markdown").and_then(|x| x.as_str()) {
                return md.to_string();
            }
        }
    }
    trimmed.to_string()
}

/// Trigger only after a newly saved summary follows a successful post-call pass.
/// The native task owns indexing if the meeting view is closed.
pub fn schedule_auto_index(pool: SqlitePool, meeting_id: String) {
    tauri::async_runtime::spawn(async move {
        let result: Result<()> = async {
            let settings = super::config::load_settings(&pool).await?;
            if !settings.semantic_search_enabled || !settings.auto_index_after_processing {
                return Ok(());
            }
            let ready = auto_index_ready(&pool, &meeting_id).await?;
            if ready {
                index_meeting(&pool, &settings, &meeting_id).await?;
            }
            Ok(())
        }
        .await;
        if let Err(error) = result {
            log::warn!(
                "Automatic search indexing failed for {}: {}",
                meeting_id,
                error
            );
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    #[tokio::test]
    async fn missing_only_skips_existing_and_failed_force_preserves_index() {
        let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::raw_sql("CREATE TABLE meetings(id TEXT PRIMARY KEY,title TEXT,created_at TEXT);CREATE TABLE transcripts(meeting_id TEXT,transcript TEXT,speaker TEXT,audio_start_time REAL,timestamp TEXT,id TEXT);CREATE TABLE summary_processes(meeting_id TEXT,result TEXT);CREATE TABLE meeting_notes(meeting_id TEXT,notes_markdown TEXT);CREATE TABLE transcript_annotations(id TEXT,meeting_id TEXT,transcript_id TEXT,kind TEXT,label TEXT,quote TEXT);
   INSERT INTO meetings VALUES('a','A','2026'),('b','B','2026');INSERT INTO transcripts VALUES('a','Existing meeting',NULL,0,'now','a-row'),('b','Missing meeting',NULL,0,'now','b-row');").execute(&pool).await.unwrap();
        sqlx::raw_sql(include_str!(
            "../../migrations/20261209000000_add_embeddings_and_mcp.sql"
        ))
        .execute(&pool)
        .await
        .unwrap();
        sqlx::raw_sql(include_str!(
            "../../migrations/20261210000000_search_auto_index.sql"
        ))
        .execute(&pool)
        .await
        .unwrap();
        sqlx::raw_sql(include_str!("../../migrations/20261212000000_image_embeddings.sql")).execute(&pool).await.unwrap();
        sqlx::raw_sql(include_str!("../../migrations/20261212010000_visual_index.sql")).execute(&pool).await.unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            for n in 0..3 {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut data = vec![];
                loop {
                    let mut buf = [0u8; 4096];
                    let count = socket.read(&mut buf).await.unwrap();
                    if count == 0 {
                        break;
                    }
                    data.extend_from_slice(&buf[..count]);
                    if let Some(pos) = data.windows(4).position(|w| w == b"\r\n\r\n") {
                        let header = String::from_utf8_lossy(&data[..pos]);
                        let len = header
                            .lines()
                            .find_map(|l| {
                                l.to_lowercase()
                                    .strip_prefix("content-length:")
                                    .and_then(|s| s.trim().parse::<usize>().ok())
                            })
                            .unwrap_or(0);
                        if data.len() >= pos + 4 + len {
                            break;
                        }
                    }
                }
                let (status, body) = if n == 0 {
                    ("200 OK", r#"{"data":[{"index":0,"embedding":[1.0,0.0]}]}"#)
                } else {
                    ("500 Error", "test failure")
                };
                let response = format!(
                    "HTTP/1.1 {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    status,
                    body.len(),
                    body
                );
                socket.write_all(response.as_bytes()).await.unwrap();
            }
        });
        let settings = EmbeddingSettings {
            provider: "remote".into(),
            remote_base_url: format!("http://{}", addr),
            remote_model: "test".into(),
            dimensions: 2,
            ..Default::default()
        };
        save_settings(&pool, &settings).await.unwrap();
        sqlx::query("INSERT INTO embedding_chunks(id,meeting_id,source_type,chunk_index,content,model_id,dimensions,vector) VALUES('old','a','transcript',0,'original','remote:test',2,?)").bind(encode_vector(&[0.,1.])).execute(&pool).await.unwrap();
        let result = backfill_all_meetings(&pool, &settings, false)
            .await
            .unwrap();
        assert_eq!(result.failed_meetings,0,"{result:?}");
        assert_eq!(result.indexed_meetings, 1);
        assert_eq!(result.skipped_meetings, 1);
        assert_eq!(result.failed_meetings, 0);
        let result = backfill_all_meetings(&pool, &settings, true).await.unwrap();
        assert_eq!(result.failed_meetings, 2);
        assert!(result.first_error.is_some());
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM embedding_chunks")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(count, 2);
        let old: String = sqlx::query_scalar("SELECT content FROM embedding_chunks WHERE id='old'")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(old, "original");
        server.await.unwrap();
    }
}

async fn auto_index_ready(pool: &SqlitePool, meeting_id: &str) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM meetings m JOIN summary_processes s ON s.meeting_id=m.id WHERE m.id=? AND m.search_post_transcribed_at IS NOT NULL AND lower(s.status)='completed' AND julianday(s.start_time)>=julianday(m.search_post_transcribed_at))")
                .bind(meeting_id).fetch_one(pool).await
}

#[cfg(test)]
mod auto_index_tests {
    use super::*;
    #[tokio::test]
    async fn requires_successful_post_call_pass_and_a_newer_completed_summary() {
        let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::raw_sql("CREATE TABLE meetings(id TEXT,search_post_transcribed_at TEXT);CREATE TABLE summary_processes(meeting_id TEXT,status TEXT,start_time TEXT,end_time TEXT);INSERT INTO meetings VALUES('a',NULL);INSERT INTO summary_processes VALUES('a','completed','2026-12-10T12:00:00Z','2026-12-10T12:00:00Z');").execute(&pool).await.unwrap();
        assert!(!auto_index_ready(&pool, "a").await.unwrap());
        sqlx::query("UPDATE meetings SET search_post_transcribed_at='2026-12-10T13:00:00Z'")
            .execute(&pool)
            .await
            .unwrap();
        assert!(!auto_index_ready(&pool, "a").await.unwrap());
        sqlx::query("UPDATE summary_processes SET end_time='2026-12-10T14:00:00Z'")
            .execute(&pool)
            .await
            .unwrap();
        assert!(!auto_index_ready(&pool, "a").await.unwrap());
        sqlx::query("UPDATE summary_processes SET start_time='2026-12-10T13:01:00Z'")
            .execute(&pool)
            .await
            .unwrap();
        assert!(auto_index_ready(&pool, "a").await.unwrap());
        sqlx::query("UPDATE summary_processes SET status='failed'")
            .execute(&pool)
            .await
            .unwrap();
        assert!(!auto_index_ready(&pool, "a").await.unwrap());
    }
}

#[cfg(test)]
mod chunk_bounds_tests {
    use super::*;
    fn chunks(text: String) -> Vec<PendingChunk> {
        bounded_pending_chunks(vec![PendingChunk {
            source_type: "transcript",
            speaker_label: Some("Host".into()),
            chunk_index: 0,
            content: text,
        }])
    }
    #[test]
    fn oversized_speaker_turn_retains_tail_and_label() {
        let out = chunks(format!("{}TAILMARKER", "word ".repeat(6000)));
        assert!(out.len() > 1);
        assert!(out.last().unwrap().content.ends_with("TAILMARKER"));
        assert!(out
            .iter()
            .all(|c| c.content.chars().count() <= TARGET_CHUNK_CHARS
                && c.speaker_label.as_deref() == Some("Host")));
    }
    #[test]
    fn unicode_without_spaces_remains_bounded_and_complete() {
        let out = chunks(format!("{}END", "漢".repeat(3000)));
        assert!(out.len() > 3);
        assert!(out.last().unwrap().content.ends_with("END"));
        assert!(out.iter().all(|c| c.content.chars().count() <= 900));
    }
}
#[cfg(test)]mod single_flight_tests{
 use super::*;
 #[tokio::test]async fn duplicate_request_joins_the_existing_owner_without_reading_the_database(){
  let id=Uuid::new_v4().to_string();let (sender,_receiver)=tokio::sync::watch::channel(None);in_flight().lock().unwrap().insert(id.clone(),sender.clone());
  let pool=SqlitePool::connect("sqlite::memory:").await.unwrap();let meeting=id.clone();
  let task=tokio::spawn(async move{index_meeting(&pool,&EmbeddingSettings::default(),&meeting).await});
  tokio::time::sleep(std::time::Duration::from_millis(25)).await;sender.send(Some(Ok(42))).unwrap();assert_eq!(task.await.unwrap().unwrap(),42);in_flight().lock().unwrap().remove(&id);
 }
}

use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};
use uuid::Uuid;

use super::config::{save_settings, EmbeddingSettings};
use super::provider::embed_texts;

const TARGET_CHUNK_CHARS: usize = 900;
const CHUNK_OVERLAP_CHARS: usize = 150;
const EMBED_BATCH_SIZE: usize = 16;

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

pub async fn delete_meeting_embeddings(pool: &SqlitePool, meeting_id: &str) -> Result<(), sqlx::Error> {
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

    let active_model_id = settings.active_model_id();
    let (indexed_meetings, total_chunks) = if let Some(ref model_id) = active_model_id {
        let im: i64 = sqlx::query_scalar(
            "SELECT COUNT(DISTINCT meeting_id) FROM embedding_chunks WHERE model_id = ?",
        )
        .bind(model_id)
        .fetch_one(pool)
        .await
        .unwrap_or(0);
        let tc: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM embedding_chunks WHERE model_id = ?")
                .bind(model_id)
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

fn chunk_text_blocks(
    source_type: &'static str,
    text: &str,
    start_index: i64,
) -> Vec<PendingChunk> {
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

pub async fn index_meeting(
    pool: &SqlitePool,
    settings: &EmbeddingSettings,
    meeting_id: &str,
) -> Result<usize> {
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
        "SELECT transcript, speaker FROM transcripts WHERE meeting_id = ? ORDER BY rowid ASC",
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

    if pending.is_empty() {
        delete_meeting_embeddings(pool, meeting_id).await?;
        return Ok(0);
    }

    // Embed in batches
    let mut vectors: Vec<Vec<f32>> = Vec::with_capacity(pending.len());
    let mut detected_dims: usize = 0;
    let mut detected_ctx: u32 = 0;

    for batch in pending.chunks(EMBED_BATCH_SIZE) {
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
                (id, meeting_id, source_type, speaker_label, chunk_index, content, model_id, dimensions, vector)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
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
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;

    // Update cached dimensions/max_context if newly discovered
    if detected_dims > 0 && (settings.dimensions != detected_dims as i64) {
        let mut updated = settings.clone();
        updated.dimensions = detected_dims as i64;
        if detected_ctx > 0 {
            updated.max_context = detected_ctx as i64;
        }
        let _ = save_settings(pool, &updated).await;
    }

    Ok(pending.len())
}

pub async fn backfill_all_meetings(
    pool: &SqlitePool,
    settings: &EmbeddingSettings,
    force: bool,
) -> Result<BackfillResult> {
    let model_id = settings
        .active_model_id()
        .ok_or_else(|| anyhow!("Embeddings are not enabled or configured"))?;

    if force {
        sqlx::query("DELETE FROM embedding_chunks")
            .execute(pool)
            .await?;
    }

    let meeting_ids: Vec<String> = sqlx::query_scalar(
        "SELECT id FROM meetings ORDER BY created_at DESC",
    )
    .fetch_all(pool)
    .await?;

    let mut indexed_meetings = 0usize;
    let mut total_chunks = 0usize;
    let mut skipped_meetings = 0usize;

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

            if existing > 0 {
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
                log::warn!("Failed to index meeting {}: {}", meeting_id, e);
            }
        }
    }

    Ok(BackfillResult {
        indexed_meetings,
        total_chunks,
        skipped_meetings,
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

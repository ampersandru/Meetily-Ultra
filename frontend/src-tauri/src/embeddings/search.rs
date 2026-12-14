use anyhow::Result;
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};
use std::collections::HashMap;

use super::config::EmbeddingSettings;
use super::indexer::decode_vector;
use super::provider::embed_texts;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SemanticSearchHit {
    pub meeting_id: String,
    pub meeting_title: String,
    pub source_type: String,
    pub speaker_label: Option<String>,
    pub snippet: String,
    pub score: f32,
    #[serde(default)] pub source_id: Option<String>,
    #[serde(default)] pub audio_start_time: Option<f64>,
}

fn dot_product(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b.iter()).map(|(x, y)| x * y).sum()
}

pub async fn semantic_search(
    pool: &SqlitePool,
    settings: &EmbeddingSettings,
    query: &str,
    limit: usize,
) -> Result<Vec<SemanticSearchHit>> {
    semantic_search_scoped(pool, settings, query, limit, None, true).await
}

pub async fn semantic_search_scoped(
    pool: &SqlitePool,
    settings: &EmbeddingSettings,
    query: &str,
    limit: usize,
    group_ids: Option<&[String]>,
    include_ungrouped: bool,
) -> Result<Vec<SemanticSearchHit>> {
    semantic_search_filtered(pool,settings,query,limit,group_ids,include_ungrouped,None).await
}
pub async fn semantic_search_filtered(pool:&SqlitePool,settings:&EmbeddingSettings,query:&str,limit:usize,group_ids:Option<&[String]>,include_ungrouped:bool,source_types:Option<&[String]>)->Result<Vec<SemanticSearchHit>> {
    if source_types.is_some_and(|types|types.is_empty()){return Ok(vec![]);}
    if !settings.semantic_search_enabled {
        return Ok(Vec::new());
    }
    let Some(model_id) = settings.active_model_id() else {
        return Ok(Vec::new());
    };

    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }

    let query_out = embed_texts(settings, &[trimmed.to_string()], None, true).await?;
    let Some(query_vec) = query_out.embeddings.first() else {
        return Ok(Vec::new());
    };
    if query_vec.is_empty() {
        return Ok(Vec::new());
    }

    let visual=crate::media_index::load(pool).await?;
    let rows = sqlx::query(
        "SELECT c.meeting_id, m.title AS meeting_title, c.source_type, c.speaker_label,
                c.content, c.vector, c.source_id, c.start_ms
         FROM embedding_chunks c
         JOIN meetings m ON m.id = c.meeting_id
         WHERE c.model_id = ? AND (c.source_type!='image' OR ?) AND (c.source_type NOT IN ('video','video_ocr') OR ?) AND (c.source_type NOT IN ('image_ocr','video_ocr') OR ?) AND (? OR CASE c.source_type WHEN 'image_ocr' THEN 'image' WHEN 'video_ocr' THEN 'video' ELSE c.source_type END IN (SELECT value FROM json_each(?))) AND (? OR m.group_id IN (SELECT value FROM json_each(?)) OR (? AND m.group_id IS NULL))",
    )
    .bind(&model_id)
    .bind(settings.image_embeddings_enabled)
    .bind(visual.video_enabled)
    .bind(visual.ocr_enabled)
    .bind(source_types.is_none())
    .bind(serde_json::to_string(&source_types.unwrap_or_default())?)
    .bind(group_ids.is_none())
    .bind(serde_json::to_string(&group_ids.unwrap_or_default())?)
    .bind(include_ungrouped)
    .fetch_all(pool)
    .await?;

    let mut scored: Vec<SemanticSearchHit> = Vec::new();
    let mut calibration=super::ranking::Calibration::default();
    for row in rows {
        let blob: Vec<u8> = row.try_get("vector").unwrap_or_default();
        let vec = decode_vector(&blob);
        if vec.len() != query_vec.len() {
            continue;
        }
        let Some(score)=super::ranking::cosine(query_vec,&vec)else{continue;};
        let content: String = row.try_get("content").unwrap_or_default();
        let source_type:String=row.try_get("source_type").unwrap_or_default();
        if source_type.ends_with("_ocr")&&!super::ranking::useful_ocr(&content,trimmed){continue;}
        calibration.observe(&source_type,&row.get::<String,_>("meeting_id"),score);
        if ["bookmark","highlight"].contains(&source_type.as_str()) {
            let valid:bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM transcript_annotations a JOIN transcripts t ON t.id=a.transcript_id AND t.meeting_id=a.meeting_id WHERE a.id=? AND a.meeting_id=? AND instr(trim(a.label||' '||CASE WHEN a.quote!='' THEN a.quote ELSE t.transcript END),trim(?))>0)").bind(row.try_get::<Option<String>,_>("source_id").ok().flatten()).bind(row.get::<String,_>("meeting_id")).bind(&content).fetch_one(pool).await?;
            if !valid {continue;}
        }

        let snippet: String = content
            .chars()
            .take(if group_ids.is_some() { 1200 } else { 240 })
            .collect();
        scored.push(SemanticSearchHit {
            meeting_id: row.try_get("meeting_id").unwrap_or_default(),
            meeting_title: row.try_get("meeting_title").unwrap_or_default(),
            source_type: row
                .try_get("source_type")
                .unwrap_or_else(|_| "transcript".into()),
            speaker_label: row.try_get("speaker_label").ok().flatten(),
            snippet,
            source_id:row.try_get("source_id").ok().flatten(),
            audio_start_time:row.try_get::<Option<i64>,_>("start_ms").ok().flatten().map(|t|t as f64/1000.0),
            score,
        });
    }

    for hit in &mut scored {hit.score=calibration.score(&hit.source_type,hit.score);}
    scored.retain(|h|h.score>0.);
    scored.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    // Deduplicate by (meeting_id, source_type) keeping the highest-scoring chunk
    let mut seen: HashMap<(String, String), bool> = HashMap::new();
    let mut deduped = Vec::new();
    for hit in scored {
        let key = (if ["image","image_ocr","video","video_ocr","bookmark","highlight"].contains(&hit.source_type.as_str()) {hit.source_id.clone().unwrap_or_else(||hit.snippet.clone())} else {hit.meeting_id.clone()}, match hit.source_type.as_str(){"image_ocr"=>"image".into(),"video_ocr"=>"video".into(),_=>hit.source_type.clone()});
        if seen.insert(key, true).is_none() {
            deduped.push(hit);
            if deduped.len() >= limit {
                break;
            }
        }
    }

    Ok(deduped)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn disabled_semantic_search_never_loads_a_model_or_reads_vectors() {
        let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
        let settings = EmbeddingSettings::default();
        assert!(semantic_search(&pool, &settings, "deadlines", 10)
            .await
            .unwrap()
            .is_empty());
    }
}

use serde_json::{json, Value};
use sqlx::{Row, SqlitePool};

use crate::database::repositories::person::PeopleRepository;

pub fn list_tools_schema() -> Value {
    json!({
        "tools": [
            {"name":"search_attachments","description":"Search indexed meeting/group document passages, images and video frames. Scope before retrieval; omit scope for all attachments.","inputSchema":{"type":"object","properties":{"query":{"type":"string"},"meeting_id":{"type":"string"},"group_id":{"type":"string"},"mode":{"type":"string","enum":["hybrid","semantic","keyword"]}},"required":["query"]}},
            {
                "name": "search_meetings",
                "description": "Search past meeting transcripts, summaries, notes, and people using hybrid semantic + keyword search.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "query": { "type": "string", "description": "Natural language question or keywords to search for." },
                        "limit": { "type": "integer", "description": "Maximum number of results (default 10, max 50)." }
                    },
                    "required": ["query"]
                }
            },
            {
                "name": "list_meetings",
                "description": "List recent meetings with their IDs, titles, and timestamps.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "limit": { "type": "integer", "description": "Maximum number of meetings to return (default 20, max 100)." }
                    }
                }
            },
            {
                "name": "get_meeting_transcript",
                "description": "Get the full speaker-labeled transcript for a specific meeting ID.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "meeting_id": { "type": "string", "description": "The meeting ID." }
                    },
                    "required": ["meeting_id"]
                }
            },
            {
                "name": "get_meeting_summary",
                "description": "Get the AI summary and user notes for a specific meeting ID.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "meeting_id": { "type": "string", "description": "The meeting ID." }
                    },
                    "required": ["meeting_id"]
                }
            },
            {
                "name": "list_people",
                "description": "List known people/contacts identified across meetings.",
                "inputSchema": {
                    "type": "object",
                    "properties": {}
                }
            }
        ]
    })
}

pub async fn call_tool(pool: &SqlitePool, name: &str, args: &Value) -> Result<Value, String> {
    match name {
        "search_attachments"=>{let query=args["query"].as_str().unwrap_or_default();let scope=crate::attachments::Scope{meeting_id:args["meeting_id"].as_str().map(str::to_owned),group_ids:args["group_id"].as_str().map(|g|vec![g.into()]),..Default::default()};let hits=crate::attachments::retrieve(pool,&scope,query,args["mode"].as_str().unwrap_or("hybrid"),30).await.map_err(|e|e.to_string())?;Ok(tool_text_result(serde_json::to_string(&hits).map_err(|e|e.to_string())?))},
        "search_meetings" => {
            let query = args
                .get("query")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            if query.is_empty() {
                return Err("Missing required parameter 'query'".into());
            }
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(10)
                .clamp(1, 50) as usize;

            let lexical = PeopleRepository::global_search(pool, query, Some(limit as i64))
                .await
                .unwrap_or_default();

            let emb_settings = crate::embeddings::config::load_settings(pool)
                .await
                .unwrap_or_default();
            let mut semantic = if emb_settings.active_model_id().is_some() {
                crate::embeddings::search::semantic_search(pool, &emb_settings, query, limit)
                    .await
                    .unwrap_or_default()
            } else {
                Vec::new()
            };

            semantic.extend(crate::media_index::keyword_hits(pool,query,limit,None,true,None).await.map_err(|e|e.to_string())?);
            let payload = json!({
                "query": query,
                "attachment_results": crate::attachments::retrieve(pool,&Default::default(),query,"hybrid",limit).await.map_err(|e|e.to_string())?,
                "semantic_results": semantic,
                "keyword_results": lexical,
            });
            Ok(tool_text_result(serde_json::to_string_pretty(&payload).unwrap_or_default()))
        }
        "list_meetings" => {
            let limit = args
                .get("limit")
                .and_then(Value::as_i64)
                .unwrap_or(20)
                .clamp(1, 100);
            let rows = sqlx::query(
                "SELECT id, title, created_at, updated_at FROM meetings ORDER BY created_at DESC LIMIT ?",
            )
            .bind(limit)
            .fetch_all(pool)
            .await
            .map_err(|e| format!("DB error: {}", e))?;

            let meetings: Vec<Value> = rows
                .into_iter()
                .map(|r| {
                    json!({
                        "id": r.try_get::<String, _>("id").unwrap_or_default(),
                        "title": r.try_get::<String, _>("title").unwrap_or_default(),
                        "created_at": r.try_get::<String, _>("created_at").unwrap_or_default(),
                        "updated_at": r.try_get::<String, _>("updated_at").unwrap_or_default(),
                    })
                })
                .collect();
            Ok(tool_text_result(
                serde_json::to_string_pretty(&json!({ "meetings": meetings })).unwrap_or_default(),
            ))
        }
        "get_meeting_transcript" => {
            let meeting_id = args
                .get("meeting_id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            if meeting_id.is_empty() {
                return Err("Missing required parameter 'meeting_id'".into());
            }
            let title: Option<String> =
                sqlx::query_scalar("SELECT title FROM meetings WHERE id = ?")
                    .bind(meeting_id)
                    .fetch_optional(pool)
                    .await
                    .map_err(|e| format!("DB error: {}", e))?;
            let Some(title) = title else {
                return Err(format!("Meeting '{}' not found", meeting_id));
            };

            let rows = sqlx::query(
                "SELECT timestamp, speaker, transcript FROM transcripts WHERE meeting_id = ? ORDER BY COALESCE(audio_start_time,1e30),timestamp,id",
            )
            .bind(meeting_id)
            .fetch_all(pool)
            .await
            .map_err(|e| format!("DB error: {}", e))?;

            let mut out = format!("# {}\n\n", title);
            for r in rows {
                let ts: String = r.try_get("timestamp").unwrap_or_default();
                let speaker: Option<String> = r.try_get("speaker").ok().flatten();
                let text: String = r.try_get("transcript").unwrap_or_default();
                if let Some(s) = speaker.filter(|s| !s.trim().is_empty()) {
                    out.push_str(&format!("[{}] {}: {}\n", ts, s, text.trim()));
                } else {
                    out.push_str(&format!("[{}] {}\n", ts, text.trim()));
                }
            }
            Ok(tool_text_result(out))
        }
        "get_meeting_summary" => {
            let meeting_id = args
                .get("meeting_id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            if meeting_id.is_empty() {
                return Err("Missing required parameter 'meeting_id'".into());
            }
            let title: Option<String> =
                sqlx::query_scalar("SELECT title FROM meetings WHERE id = ?")
                    .bind(meeting_id)
                    .fetch_optional(pool)
                    .await
                    .map_err(|e| format!("DB error: {}", e))?;
            let Some(title) = title else {
                return Err(format!("Meeting '{}' not found", meeting_id));
            };

            let summary: Option<String> = sqlx::query_scalar(
                "SELECT result FROM summary_processes WHERE meeting_id = ?",
            )
            .bind(meeting_id)
            .fetch_optional(pool)
            .await
            .ok()
            .flatten();

            let notes: Option<String> = sqlx::query_scalar(
                "SELECT notes_markdown FROM meeting_notes WHERE meeting_id = ?",
            )
            .bind(meeting_id)
            .fetch_optional(pool)
            .await
            .ok()
            .flatten();

            let payload = json!({
                "meeting_id": meeting_id,
                "title": title,
                "summary": summary.unwrap_or_default(),
                "notes": notes.unwrap_or_default(),
            });
            Ok(tool_text_result(serde_json::to_string_pretty(&payload).unwrap_or_default()))
        }
        "list_people" => {
            let people = PeopleRepository::list_people(pool)
                .await
                .map_err(|e| format!("DB error: {}", e))?;
            Ok(tool_text_result(
                serde_json::to_string_pretty(&people).unwrap_or_default(),
            ))
        }
        _ => Err(format!("Unknown tool '{}'", name)),
    }
}

fn tool_text_result(text: String) -> Value {
    json!({
        "content": [
            {
                "type": "text",
                "text": text
            }
        ]
    })
}

//! Transcript-only mobile summaries: authenticated inference, no library/audio import.
use crate::{App,ApiError};
use axum::{extract::{State,Query},http::{HeaderMap,StatusCode},routing::{post,get},Json,Router};
use serde::Deserialize;
use serde_json::{Value,json};
use meetily_server_client::library::Content;
#[derive(Deserialize)]
struct SummaryRequest{transcripts:Vec<Value>,#[serde(default)]metadata:Value,source_hash:String}
pub fn routes()->Router<App>{
 Router::new().route("/api/v1/mobile/meetings",get(meetings)).route("/api/v1/mobile/summary",post(summary)).layer(axum::extract::DefaultBodyLimit::max(2*1024*1024))
}
async fn summary(State(app):State<App>,headers:HeaderMap,Json(request):Json<SummaryRequest>)->Result<Json<Value>,ApiError>{
 let(user,_)=app.authenticate(&headers).await?;
 if request.source_hash.len()!=64||!request.source_hash.bytes().all(|v|v.is_ascii_hexdigit())||request.transcripts.is_empty()||request.transcripts.len()>5000{return Err(ApiError(StatusCode::BAD_REQUEST,"invalid_mobile_transcript"))}
 let contacts=crate::post_call::load_account_contacts(&app,&user.id).await?;
 let mut content=Content{transcripts:request.transcripts,notes:Value::Null,summary:Value::Null,metadata:request.metadata};
 if !content.metadata.is_object(){content.metadata=json!({});}
 let text=crate::processing::transcript_with_contacts(&content,&contacts).map_err(|_|ApiError(StatusCode::BAD_REQUEST,"mobile_transcript_limit"))?;
 let raw=crate::processing::complete_prompt(&app,&crate::processing::summary_instructions(&Value::Null),&text).await?;
 crate::post_call::apply_summary_with_actions(&mut content,&raw,&contacts);
 Ok(Json(json!({"source_hash":request.source_hash,"summary":content.summary,"metadata":content.metadata,"title":content.metadata["generated_title"]})))
}

#[derive(Deserialize,Default)]
struct MeetingFilter{#[serde(default)]page:u32,#[serde(default)]sort:String,#[serde(default)]q:String,group:Option<String>,#[serde(default)]tag:String}
async fn meetings(State(app):State<App>,headers:HeaderMap,Query(filter):Query<MeetingFilter>)->Result<Json<Value>,ApiError>{
 use sqlx::Row;
 let(user,_)=app.authenticate(&headers).await?;
 if filter.page>50000||filter.q.len()>256||filter.tag.len()>64{return Err(ApiError(StatusCode::BAD_REQUEST,"invalid_mobile_filter"))}
 let order=match filter.sort.as_str(){"oldest"=>"m.created_at ASC,m.id ASC","title"=>"m.title COLLATE NOCASE ASC,m.id ASC","duration"=>"m.duration DESC,m.id ASC",_=>"m.created_at DESC,m.id DESC"};
 let scope=" FROM library_meetings m WHERE m.owner_id=? AND m.deleted=0 AND (?='' OR instr(lower(m.title),lower(?))>0) AND (? IS NULL OR m.group_id=?) AND (?='' OR EXISTS(SELECT 1 FROM json_each(m.content,'$.metadata.summary_preview.topics.blocks') t WHERE lower(json_extract(t.value,'$.content'))=lower(?)))";
 let count:i64=sqlx::query_scalar(&format!("SELECT count(*){scope}")).bind(&user.id).bind(&filter.q).bind(&filter.q).bind(&filter.group).bind(&filter.group).bind(&filter.tag).bind(&filter.tag).fetch_one(&app.db).await.map_err(crate::internal)?;
 let sql=format!("SELECT m.id,m.title,m.created_at,m.duration,m.group_id,json_extract(m.content,'$.metadata.summary_preview') AS preview,(SELECT g.name FROM library_groups g WHERE g.owner_id=m.owner_id AND g.id=m.group_id) AS group_name{scope} ORDER BY {order} LIMIT 20 OFFSET ?");
 let rows=sqlx::query(&sql).bind(&user.id).bind(&filter.q).bind(&filter.q).bind(&filter.group).bind(&filter.group).bind(&filter.tag).bind(&filter.tag).bind(i64::from(filter.page)*20).fetch_all(&app.db).await.map_err(crate::internal)?;
 let meetings:Vec<Value>=rows.iter().map(|r|{
  let preview=r.get::<Option<String>,_>("preview").and_then(|p|serde_json::from_str::<Value>(&p).ok()).unwrap_or(Value::Null);
  json!({"id":r.get::<String,_>("id"),"title":r.get::<String,_>("title"),"created_at":r.get::<String,_>("created_at"),"duration_seconds":r.get::<f64,_>("duration"),"group_id":r.get::<Option<String>,_>("group_id"),"group_name":r.get::<Option<String>,_>("group_name"),"content":{"metadata":{"summary_preview":preview}}})
 }).collect();
 Ok(Json(json!({"meetings":meetings,"total":count,"page":filter.page,"page_size":20})))
}

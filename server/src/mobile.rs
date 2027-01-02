//! Transcript-only mobile summaries: authenticated inference, no library/audio import.
use crate::{App,ApiError};
use axum::{extract::State,http::{HeaderMap,StatusCode},routing::post,Json,Router};
use serde::Deserialize;
use serde_json::{Value,json};
use meetily_server_client::library::Content;
#[derive(Deserialize)]
struct SummaryRequest{transcripts:Vec<Value>,#[serde(default)]metadata:Value,source_hash:String}
pub fn routes()->Router<App>{
 Router::new().route("/api/v1/mobile/summary",post(summary)).layer(axum::extract::DefaultBodyLimit::max(2*1024*1024))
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

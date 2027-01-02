use axum::{body::{Body,to_bytes},http::{Request,StatusCode},routing::post,Json,Router};
use meetily_server::{App,router};
use serde_json::{Value,json};
use tower::ServiceExt;
async fn send(app:&Router,path:&str,token:&str,body:Body,content_type:&str)->(StatusCode,Value){
 let response=app.clone().oneshot(Request::builder().method("POST").uri(path).header("authorization",format!("Bearer {token}")).header("content-type",content_type).body(body).unwrap()).await.unwrap();
 let status=response.status();let bytes=to_bytes(response.into_body(),3*1024*1024).await.unwrap();
 (status,serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}
#[tokio::test]
async fn summary_inference_never_imports_a_library_meeting_or_audio(){
 let temp=tempfile::tempdir().unwrap();let state=App::open(&temp.path().join("mobile.sqlite3")).await.unwrap();
 state.bootstrap("admin","synthetic-mobile-password".into()).await.unwrap();let app=router(state.clone());
 let token=send(&app,"/api/v1/session","",Body::from(json!({"username":"admin","password":"synthetic-mobile-password"}).to_string()),"application/json").await.1["token"].as_str().unwrap().to_owned();
 let listener=tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();let address=listener.local_addr().unwrap();
 let model=tokio::spawn(async move{axum::serve(listener,Router::new().route("/v1/chat/completions",post(||async{Json(json!({"choices":[{"message":{"content":json!({"title":"Synthetic title","brief":"Brief","markdown":"A synthetic summary.","tags":["test"],"action_items":[]}).to_string()}}]}))}))).await.unwrap()});
 let response=app.clone().oneshot(Request::builder().method("PUT").uri("/api/v1/providers").header("authorization",format!("Bearer {token}")).header("content-type","application/json").body(Body::from(json!({"id":"summary","kind":"summary","protocol":"openai","base_url":format!("http://{address}/v1"),"model":"synthetic"}).to_string())).unwrap()).await.unwrap();
 assert!(response.status().is_success());
 let input=json!({"source_hash":"a".repeat(64),"transcripts":[{"id":"t","speaker":"Alice","transcript":"I will send the notes tomorrow.","audio_start_time":0,"audio_end_time":4}],"metadata":{}});
 assert_eq!(send(&app,"/api/v1/mobile/summary","",Body::from(input.to_string()),"application/json").await.0,StatusCode::UNAUTHORIZED);
 let(status,result)=send(&app,"/api/v1/mobile/summary",&token,Body::from(input.to_string()),"application/json").await;
 assert_eq!(status,StatusCode::OK);assert_eq!(result["title"],"Synthetic title");assert_eq!(result["source_hash"],"a".repeat(64));assert!(result.get("assets").is_none());
 let response=app.clone().oneshot(Request::builder().uri("/api/v1/meetings").header("authorization",format!("Bearer {token}")).body(Body::empty()).unwrap()).await.unwrap();
 let page:Value=serde_json::from_slice(&to_bytes(response.into_body(),1024*1024).await.unwrap()).unwrap();assert_eq!(page["meetings"].as_array().unwrap().len(),0);
 let mut wav=vec![0u8;44+64000*2];let wav_size=wav.len();wav[..4].copy_from_slice(b"RIFF");wav[4..8].copy_from_slice(&((wav_size-8)as u32).to_le_bytes());wav[8..16].copy_from_slice(b"WAVEfmt ");wav[16..20].copy_from_slice(&16u32.to_le_bytes());wav[20..22].copy_from_slice(&1u16.to_le_bytes());wav[22..24].copy_from_slice(&1u16.to_le_bytes());wav[24..28].copy_from_slice(&16000u32.to_le_bytes());wav[28..32].copy_from_slice(&32000u32.to_le_bytes());wav[32..34].copy_from_slice(&2u16.to_le_bytes());wav[34..36].copy_from_slice(&16u16.to_le_bytes());wav[36..40].copy_from_slice(b"data");wav[40..44].copy_from_slice(&(128000u32).to_le_bytes());
 let(status,result)=send(&app,"/api/v1/mobile/voice-match",&token,Body::from(wav),"audio/wav").await;assert_eq!(status,StatusCode::OK);assert_eq!(result["matched"],false);assert_eq!(result["reason"],"no_voice_profiles");
 model.abort();state.close().await;
}

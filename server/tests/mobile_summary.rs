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
async fn mobile_summary_privacy_and_private_library_paging(){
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

 // Server pages are owner-scoped and newest-first, with stable 20-row boundaries.
 let db=sqlx::SqlitePool::connect_with(sqlx::sqlite::SqliteConnectOptions::new().filename(temp.path().join("mobile.sqlite3"))).await.unwrap();
 let owner:String=sqlx::query_scalar("SELECT id FROM users WHERE username='admin'").fetch_one(&db).await.unwrap();
 sqlx::query("INSERT INTO library_groups(id,owner_id,name) VALUES('group',?,'Design')").bind(&owner).execute(&db).await.unwrap();
 for i in 1..=25 {
  let id=format!("page-{i:02}");let content=json!({"transcripts":[],"notes":null,"summary":null,"metadata":{"summary_preview":{"topics":{"blocks":[{"content":"Roadmap"}]}}}});
  sqlx::query("INSERT INTO library_meetings(id,owner_id,recording_id,title,created_at,duration,status,content,manifest_hash,group_id) VALUES(?,?,?,? ,?,?,'ready',?,'synthetic','group')").bind(&id).bind(&owner).bind(&id).bind(format!("Meeting {i}")).bind(format!("2026-01-{i:02}T00:00:00Z")).bind(i as f64).bind(content.to_string()).execute(&db).await.unwrap();
 }
 sqlx::query("INSERT INTO users(id,username,password_hash,role) VALUES('other','other','unused','member')").execute(&db).await.unwrap();
 sqlx::query("INSERT INTO library_meetings(id,owner_id,recording_id,title,created_at,duration,status,content,manifest_hash) VALUES('private','other','private','Other account','2027-01-01',1,'ready','{}','fixture')").execute(&db).await.unwrap();
 for (path,first,len) in [("/api/v1/mobile/meetings","page-25",20),("/api/v1/mobile/meetings?page=1","page-05",5),("/api/v1/mobile/meetings?sort=oldest&tag=Roadmap&group=group","page-01",20)] {
  let reply=app.clone().oneshot(Request::builder().uri(path).header("authorization",format!("Bearer {token}")).body(Body::empty()).unwrap()).await.unwrap();assert_eq!(reply.status(),StatusCode::OK);
  let page:Value=serde_json::from_slice(&to_bytes(reply.into_body(),1024*1024).await.unwrap()).unwrap();
  assert_eq!(page["total"],25);assert_eq!(page["meetings"].as_array().unwrap().len(),len);assert_eq!(page["meetings"][0]["id"],first);assert_eq!(page["meetings"][0]["group_name"],"Design");
 }
 let reply=app.clone().oneshot(Request::builder().uri("/api/v1/mobile/meetings?tag=Missing").header("authorization",format!("Bearer {token}")).body(Body::empty()).unwrap()).await.unwrap();
 let page:Value=serde_json::from_slice(&to_bytes(reply.into_body(),1024*1024).await.unwrap()).unwrap();assert_eq!(page["total"],0);

 // Aggregate over the complete private library, with explicit IDs winning over names.
 for(id,name)in [("alice","Alice"),("bob","Bob"),("dup1","Duplicate"),("dup2","Duplicate"),("speaker","Speaker 1")]{
  sqlx::query("INSERT INTO workspace_documents(owner_id,kind,id,payload,revision) VALUES(?,'contacts',?,?,1)").bind(&owner).bind(id).bind(json!({"displayName":name}).to_string()).execute(&db).await.unwrap();
 }
 sqlx::query("INSERT INTO workspace_documents(owner_id,kind,id,payload,revision) VALUES('other','contacts','private-person','{}',1)").execute(&db).await.unwrap();
 for (id,transcripts,meta) in [
  ("page-25",json!([{"speaker":"Alice","person_id":"alice"},{"speaker":"Alice","personId":"alice"},{"speaker":"Duplicate"},{"speaker":"Speaker 1"}]),json!({})),
  ("page-01",json!([{"speaker":"Alice"},{"speaker":"Bob","person_id":"alice"}]),json!({"person_speakers":[{"speakerLabel":"Bob","personId":"bob"}]})),
 ]{
  sqlx::query("UPDATE library_meetings SET content=? WHERE id=?").bind(json!({"transcripts":transcripts,"metadata":meta}).to_string()).bind(id).execute(&db).await.unwrap();
 }
 for(path,alice,bob)in [("/api/v1/mobile/overview",2,1),("/api/v1/mobile/overview?group=missing",0,0)]{
  let response=app.clone().oneshot(Request::builder().uri(path).header("authorization",format!("Bearer {token}")).body(Body::empty()).unwrap()).await.unwrap();
  assert_eq!(response.status(),StatusCode::OK);
  let stats:Value=serde_json::from_slice(&to_bytes(response.into_body(),1024*1024).await.unwrap()).unwrap();
  assert_eq!(stats["groups"]["group"]["meeting_count"],25);
  assert_eq!(stats["groups"]["group"]["last_meeting"],"2026-01-25T00:00:00Z");
  assert_eq!(stats["contacts"]["alice"]["meeting_count"],alice);
  assert_eq!(stats["contacts"]["bob"]["meeting_count"],bob);
  assert_eq!(stats["contacts"]["dup1"]["meeting_count"],0);
  assert_eq!(stats["contacts"]["speaker"]["meeting_count"],0);
  assert!(stats["contacts"].get("private-person").is_none());
 }
 let reply=app.clone().oneshot(Request::builder().uri("/api/v1/mobile/overview").body(Body::empty()).unwrap()).await.unwrap();
 assert_eq!(reply.status(),StatusCode::UNAUTHORIZED);
 db.close().await;model.abort();state.close().await;
}

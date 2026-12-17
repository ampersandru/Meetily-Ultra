use sha2::Digest;
static DOCUMENT_FIXTURE:tokio::sync::Mutex<()>=tokio::sync::Mutex::const_new(());
use axum::{
    body::{to_bytes, Body},
    http::{Request, StatusCode},
    Json, Router,
};
use meetily_server::{router, App};
use serde_json::{json, Value};
use tower::ServiceExt;
async fn req(
    app: &Router,
    method: &str,
    path: &str,
    token: &str,
    body: Value,
) -> (StatusCode, Value) {
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(method)
                .uri(path)
                .header("authorization", format!("Bearer {token}"))
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

#[tokio::test]
async fn recording_pipeline_preserves_contacts_generates_previews_indexes_and_translates() {
    use axum::routing::post;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}/v1", listener.local_addr().unwrap());
    let provider=Router::new().route("/v1/chat/completions",post(|Json(body):Json<Value>|async move{
  let system=body["messages"][0]["content"].as_str().unwrap_or("");
  let content=if system.starts_with("Translate"){serde_json::from_str::<Vec<Value>>(body["messages"][1]["content"].as_str().unwrap()).unwrap().iter().map(|r|json!({"id":r["id"],"text":"Bonjour"})).collect::<Vec<_>>().into_iter().collect::<Value>().to_string()}else{json!({"title":"Car design review","brief":"Reviewed vehicle design.","tags":["Engineering","Cars"],"markdown":"## Summary\nReviewed the car design."}).to_string()};
  Json(json!({"choices":[{"message":{"content":content}}]}))
 })).route("/v1/embeddings",post(|Json(body):Json<Value>|async move{let inputs=body["input"].as_array().cloned().unwrap_or_else(||vec![body["input"].clone()]);let data=inputs.iter().enumerate().map(|(i,_)|json!({"index":i,"embedding":[1.,0.]})).collect::<Vec<_>>();Json(json!({"data":data}))}));
    let handle = tokio::spawn(async move { axum::serve(listener, provider).await.unwrap() });
    let temp = tempfile::tempdir().unwrap();
    let state = App::open(&temp.path().join("workspace.sqlite3"))
        .await
        .unwrap();
    state
        .bootstrap("admin", "synthetic-password".into())
        .await
        .unwrap();
    let app = router(state.clone());
    let token = req(
        &app,
        "POST",
        "/api/v1/session",
        "",
        json!({"username":"admin","password":"synthetic-password"}),
    )
    .await
    .1["token"]
        .as_str()
        .unwrap()
        .to_owned();
    for kind in ["summary", "embed"] {
        assert_eq!(req(&app,"PUT","/api/v1/providers",&token,json!({"id":kind,"kind":kind,"protocol":"openai","base_url":address,"model":"fixture"})).await.0,StatusCode::OK);
    }
    assert_eq!(req(&app,"PUT","/api/v1/workspace/contacts/p",&token,json!({"revision":0,"data":{"displayName":"Rafal Lolo","notes":"Private note stays private"}})).await.0,StatusCode::OK);
    let meeting=req(&app,"POST","/api/v1/meetings",&token,json!({"recording_id":"desktop:pipeline","title":"Default title","created_at":"2026-12-16","duration_seconds":8.,"content":{"transcripts":[{"id":"t","text":"We discussed car design","speaker":"Rafal Lolo","source":"system","audio_start_time":0.,"audio_end_time":8.}],"metadata":{"remote_post":false,"remote_summary":true,"title_manual":false,"contact_exports":[{"id":"native-person","display_name":"Rafal Lolo","speaker_label":"Rafal Lolo"}]}}})).await.1;
    let id = meeting["id"].as_str().unwrap();
    let path = format!("/api/v1/meetings/{id}");
    for _ in 0..2 {
        assert_eq!(
            req(
                &app,
                "POST",
                &format!("{path}/finalize"),
                &token,
                Value::Null
            )
            .await
            .0,
            StatusCode::OK
        );
    }
    assert!(meetily_server::processing::run_one(&state).await.unwrap());
    let summary = req(&app, "GET", &path, &token, Value::Null).await.1;
    assert_eq!(summary["title"], "Car design review");
    assert_eq!(
        summary["content"]["metadata"]["summary_preview"]["topics"]["blocks"][0]["content"],
        "Engineering"
    );
    assert_eq!(
        summary["content"]["metadata"]["person_speakers"][0]["personId"],
        "p"
    );
    assert_eq!(
        summary["content"]["transcripts"][0]["speaker"],
        "Rafal Lolo"
    );
    assert!(meetily_server::processing::run_one(&state).await.unwrap());
    let hits = req(
        &app,
        "POST",
        "/api/v1/search",
        &token,
        json!({"query":"automobile","mode":"semantic"}),
    )
    .await;
    assert_eq!(hits.0, StatusCode::OK);
    assert!(!hits.1.as_array().unwrap().is_empty());
    for scope in [json!({"question":"What was discussed?","mode":"keyword","meetingId":id}),json!({"question":"What was discussed?","mode":"hybrid"}),json!({"question":"What was discussed?","personId":"p"})]{
      let answer=req(&app,"POST","/api/v1/ask",&token,scope).await;assert_eq!(answer.0,StatusCode::OK,"{answer:?}");assert!(answer.1["answer"].is_string());
    }

    let current = req(&app, "GET", &path, &token, Value::Null).await.1;
    assert_eq!(
        req(
            &app,
            "POST",
            &format!("{path}/jobs"),
            &token,
            json!({"kind":"translation","targetLanguage":"fr","revision":current["revision"]})
        )
        .await
        .0,
        StatusCode::OK
    );
    assert!(meetily_server::processing::run_one(&state).await.unwrap());
    let translated = req(&app, "GET", &path, &token, Value::Null).await.1;
    assert_eq!(
        translated["content"]["metadata"]["translations"]["fr"]["segments"]["t"],
        "Bonjour"
    );
    assert_eq!(
        translated["content"]["transcripts"][0]["text"],
        "We discussed car design"
    );
    let profile = json!({"person_id":"p","name":"Rafal Lolo","model":"wespeaker-resnet34-LM/lda-128","samples":2,"embedding":(0..128).map(|i|if i==0{1.}else{0.}).collect::<Vec<_>>()});
    assert_eq!(
        req(
            &app,
            "PUT",
            "/api/v1/workspace/voice_profiles/p",
            &token,
            json!({"revision":0,"data":profile})
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        req(&app, "GET", "/api/v1/voice-profiles", &token, Value::Null)
            .await
            .1[0]["name"],
        "Rafal Lolo"
    );
    assert_eq!(
        req(
            &app,
            "PUT",
            "/api/v1/mcp-settings",
            &token,
            json!({"enabled":false})
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        req(
            &app,
            "POST",
            "/api/v1/mcp",
            &token,
            json!({"jsonrpc":"2.0","id":1,"method":"tools/list"})
        )
        .await
        .0,
        StatusCode::SERVICE_UNAVAILABLE
    );
    let contacts = req(
        &app,
        "GET",
        "/api/v1/workspace/contacts",
        &token,
        Value::Null,
    )
    .await
    .1;
    assert_eq!(contacts.as_array().unwrap().len(), 1);
    assert_eq!(contacts[0]["data"]["notes"], "Private note stays private");
    handle.abort();
    state.close().await;
}
#[tokio::test]
async fn legacy_attachment_job_is_durable_deduplicated_and_preserves_previous_index_on_failure() {
 let _fixture=DOCUMENT_FIXTURE.lock().await;
    use sha2::{Digest, Sha256};
    let temp = tempfile::tempdir().unwrap();
    let db = temp.path().join("documents.sqlite3");
    let state = App::open(&db).await.unwrap();
    state
        .bootstrap("admin", "synthetic-password".into())
        .await
        .unwrap();
    let app = router(state.clone());
    let token = req(
        &app,
        "POST",
        "/api/v1/session",
        "",
        json!({"username":"admin","password":"synthetic-password"}),
    )
    .await
    .1["token"]
        .as_str()
        .unwrap()
        .to_owned();
    let data = b"name,value\ncaf\xe9,\x93quoted\x94\n";
    let hash = hex::encode(Sha256::digest(data));
    let meeting=req(&app,"POST","/api/v1/meetings",&token,json!({"recording_id":"document-fixture","title":"Document","created_at":"2026-12-16","duration_seconds":0.,"content":{},"assets":[{"key":"attachment:csv","name":"legacy.csv","kind":"attachment","size":data.len(),"sha256":hash}]})).await.1;
    let asset = meeting["assets"][0]["id"].as_str().unwrap();
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri(format!("/api/v1/assets/{asset}/chunks?offset=0"))
                .header("authorization", format!("Bearer {token}"))
                .body(Body::from(data.to_vec()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        req(
            &app,
            "POST",
            &format!("/api/v1/assets/{asset}/finalize"),
            &token,
            Value::Null
        )
        .await
        .0,
        StatusCode::OK
    );
    let path = format!("/api/v1/assets/{asset}/index");
    for _ in 0..2 {
        assert_eq!(
            req(&app, "POST", &path, &token, Value::Null).await.1["queued"],
            true
        );
    }
    // Drop all owners and reopen the persisted queue before running the parser child.
    drop(app);
    state.close().await;
    let state = App::open(&db).await.unwrap();
    let app = router(state.clone());
    std::env::set_var("MEETILY_DOCUMENT_BIN", env!("CARGO_BIN_EXE_meetily-server"));
    assert!(meetily_server::documents::run_one(&state).await.unwrap());
    assert!(!meetily_server::documents::run_one(&state).await.unwrap());
    let detail = req(&app, "GET", &path, &token, Value::Null).await;
    assert_eq!(detail.0, StatusCode::OK);
    assert!(detail.1["chunks"][0]["text"]
        .as_str()
        .unwrap()
        .contains("café,“quoted”"));
    // An unavailable parser fails a new job and retains the prior successful chunks.
    req(&app, "POST", &path, &token, Value::Null).await;
    std::env::set_var("MEETILY_DOCUMENT_BIN", temp.path().join("missing-parser"));
    assert!(meetily_server::documents::run_one(&state).await.unwrap());
    assert_eq!(
        req(&app, "GET", &path, &token, Value::Null).await.1["chunks"],
        detail.1["chunks"]
    );
    std::env::remove_var("MEETILY_DOCUMENT_BIN");
    state.close().await;
}

#[tokio::test]
#[ignore = "Requires ffmpeg; synthetic tone and synthetic endpoint, no voice accuracy assertion"]
async fn generated_audio_server_voice_enrollment_is_durable_and_repeated_meeting_is_counted_once() {
    use axum::routing::post;
    use sha2::{Digest, Sha256};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}/v1", listener.local_addr().unwrap());
    let provider=Router::new().route("/v1/audio/embeddings",post(||async{Json(json!({"model":"wespeaker-resnet34-LM/lda-128","embedding":(0..128).map(|i|if i==0{1.}else{0.}).collect::<Vec<_>>()}))}));
    let handle = tokio::spawn(async move { axum::serve(listener, provider).await.unwrap() });
    let temp = tempfile::tempdir().unwrap();
    let state = App::open(&temp.path().join("voice.sqlite3")).await.unwrap();
    state
        .bootstrap("admin", "synthetic-password".into())
        .await
        .unwrap();
    let app = router(state.clone());
    let token = req(
        &app,
        "POST",
        "/api/v1/session",
        "",
        json!({"username":"admin","password":"synthetic-password"}),
    )
    .await
    .1["token"]
        .as_str()
        .unwrap()
        .to_owned();
    req(
        &app,
        "PUT",
        "/api/v1/workspace/contacts/p",
        &token,
        json!({"revision":0,"data":{"displayName":"Synthetic Voice"}}),
    )
    .await;
    assert_eq!(req(&app,"PUT","/api/v1/workspace/voice_profiles/p",&token,json!({"revision":0,"data":{"person_id":"p","name":"Synthetic Voice","samples":30,"model":"wespeaker-resnet34-LM/lda-128","embedding":(0..128).map(|i|if i==0{1.}else{0.}).collect::<Vec<_>>()}})).await.0,StatusCode::OK);
    assert_eq!(req(&app,"PUT","/api/v1/providers",&token,json!({"id":"voice","kind":"voice","protocol":"voice_embed","base_url":address,"model":"wespeaker-resnet34-LM/lda-128"})).await.0,StatusCode::OK);
    let count = 16000 * 8;
    let mut wav = vec![];
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + count * 2u32).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&16000u32.to_le_bytes());
    wav.extend_from_slice(&32000u32.to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&(count * 2u32).to_le_bytes());
    for i in 0..count {
        wav.extend_from_slice(
            &(((i as f64 * 440. * std::f64::consts::TAU / 16000.).sin() * 5000.) as i16)
                .to_le_bytes(),
        );
    }
    let hash = hex::encode(Sha256::digest(&wav));
    let meeting=req(&app,"POST","/api/v1/meetings",&token,json!({"recording_id":"voice-fixture","title":"Synthetic audio","created_at":"2026-12-16","duration_seconds":8.,"content":{"transcripts":[{"id":"t","speaker":"Synthetic Voice","source":"system","text":"Fixture","audio_start_time":0.,"audio_end_time":8.}],"metadata":{"person_speakers":[{"personId":"p","speakerLabel":"Synthetic Voice","source":"manual"}]}},"assets":[{"key":"system","name":"system.wav","kind":"system","size":wav.len(),"sha256":hash}]})).await.1;
    let id = meeting["id"].as_str().unwrap();
    let asset = meeting["assets"][0]["id"].as_str().unwrap();
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri(format!("/api/v1/assets/{asset}/chunks?offset=0"))
                .header("authorization", format!("Bearer {token}"))
                .body(Body::from(wav))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    req(
        &app,
        "POST",
        &format!("/api/v1/assets/{asset}/finalize"),
        &token,
        Value::Null,
    )
    .await;
    req(
        &app,
        "POST",
        &format!("/api/v1/meetings/{id}/finalize"),
        &token,
        Value::Null,
    )
    .await;
    for _ in 0..2 {
        let current = req(
            &app,
            "GET",
            &format!("/api/v1/meetings/{id}"),
            &token,
            Value::Null,
        )
        .await
        .1;
        assert_eq!(req(&app,"POST",&format!("/api/v1/meetings/{id}/jobs"),&token,json!({"kind":"voice_enroll","revision":current["revision"],"personId":"p","speaker":"Synthetic Voice"})).await.0,StatusCode::OK);
        assert!(meetily_server::processing::run_one(&state).await.unwrap());
        let profiles = req(&app, "GET", "/api/v1/voice-profiles", &token, Value::Null)
            .await
            .1;
        assert_eq!(profiles[0]["samples"], 32);
        assert_eq!(profiles[0]["meetings"], 2);
        assert!(profiles[0].get("source_shares").is_none());
    }
    handle.abort();
    state.close().await;
}

#[tokio::test]
async fn actual_list_contract_exposes_previews_and_contact_membership_without_full_history() {
    let temp = tempfile::tempdir().unwrap();
    let state = App::open(&temp.path().join("list.sqlite3")).await.unwrap();
    state
        .bootstrap("admin", "synthetic-password".into())
        .await
        .unwrap();
    let app = router(state.clone());
    let token = req(
        &app,
        "POST",
        "/api/v1/session",
        "",
        json!({"username":"admin","password":"synthetic-password"}),
    )
    .await
    .1["token"]
        .as_str()
        .unwrap()
        .to_owned();
    for (id, name) in [("p", "Tracy Smith"), ("q", "Sabrina")] {
        req(
            &app,
            "PUT",
            &format!("/api/v1/workspace/contacts/{id}"),
            &token,
            json!({"revision":0,"data":{"displayName":name}}),
        )
        .await;
    }
    let created=req(&app,"POST","/api/v1/meetings",&token,json!({"recording_id":"list-contract","title":"Contract","created_at":"2026-12-16","duration_seconds":8.,"content":{"transcripts":[{"id":"t","speaker":"Tracy Smith","person_id":"p","text":"Full private source","audio_start_time":1.,"audio_end_time":5.}],"summary":{"brief":"Planning complete.","tags":["Roadmap"],"markdown":"## Summary\nPlanning complete."},"metadata":{"person_speakers":[{"personId":"p","speakerLabel":"Tracy Smith"}],"action_items":[{"id":"a","text":"Tracy task","person_id":"p"},{"id":"b","text":"Sabrina task","personId":"q"}]}}})).await.1;
    let list = req(&app, "GET", "/api/v1/meetings", &token, Value::Null).await;
    assert_eq!(list.0, StatusCode::OK);
    let row = &list.1["meetings"][0];
    assert_eq!(row["overview"]["participants"][0]["speaker"], "Tracy Smith");
    assert_eq!(row["overview"]["participants"][0]["messageCount"], 1);
    assert_eq!(
        row["content"]["metadata"]["summary_preview"]["topics"]["blocks"][0]["content"],
        "Roadmap"
    );
    assert!(row["content"]["transcripts"].as_array().unwrap().is_empty());
    for (person, text) in [("p", "Tracy task"), ("q", "Sabrina task")] {
        let rows = req(
            &app,
            "GET",
            &format!("/api/v1/actions?person={person}"),
            &token,
            Value::Null,
        )
        .await
        .1;
        assert_eq!(rows.as_array().unwrap().len(), 1);
        assert_eq!(rows[0]["text"], text);
    }
    let id = created["id"].as_str().unwrap();
    let mark = uuid::Uuid::new_v4().to_string();
    let payload = json!({"recordingId":"list-contract","transcripts":[],"annotations":[]});
    assert_eq!(
        req(
            &app,
            "POST",
            &format!("/api/v1/meetings/{id}/local-metadata"),
            &token,
            payload
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    let recorded=req(&app,"POST","/api/v1/meetings",&token,json!({"recording_id":"desktop:marks","title":"Marks","created_at":"2026-12-16","duration_seconds":8.,"content":{"transcripts":[{"id":"new","speaker":"Guest","text":"Hello world","audio_start_time":0.,"audio_end_time":8.}],"metadata":{}}})).await.1;
    let path = format!(
        "/api/v1/meetings/{}/local-metadata",
        recorded["id"].as_str().unwrap()
    );
    let payload = json!({"recordingId":"desktop:marks","transcripts":[{"id":"old","text":"Hello world","audio_start_time":0.,"audio_end_time":8.}],"annotations":[{"id":mark,"transcriptId":"old","kind":"highlight","quote":"world","label":"Important","color":"yellow","startOffset":6,"endOffset":11}]});
    assert_eq!(
        req(&app, "POST", &path, &token, payload.clone()).await.1["changed"],
        true
    );
    assert_eq!(
        req(&app, "POST", &path, &token, payload).await.1["changed"],
        false
    );
    let detail = req(
        &app,
        "GET",
        &format!("/api/v1/meetings/{}", recorded["id"].as_str().unwrap()),
        &token,
        Value::Null,
    )
    .await
    .1;
    assert_eq!(
        detail["content"]["metadata"]["annotations"][0]["transcriptId"],
        "new"
    );
    assert_eq!(
        detail["content"]["metadata"]["annotations"][0]["startOffset"],
        6
    );
    state.close().await;
}

#[tokio::test]
async fn endpoint_model_discovery_is_bounded_admin_only_and_supports_manual_fallback(){
 use axum::routing::get;
 let listener=tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();let address=format!("http://{}/v1",listener.local_addr().unwrap());
 let provider=Router::new().route("/v1/models",get(||async{Json(json!({"data":[{"id":"beta"},{"id":"alpha"},{"id":"beta"}]}))}));let worker=tokio::spawn(async move{axum::serve(listener,provider).await.unwrap()});
 let temp=tempfile::tempdir().unwrap();let state=App::open(&temp.path().join("test.sqlite3")).await.unwrap();state.bootstrap("admin","synthetic-password".into()).await.unwrap();let app=router(state);
 let token=req(&app,"POST","/api/v1/session","",json!({"username":"admin","password":"synthetic-password"})).await.1["token"].as_str().unwrap().to_owned();
 let input=json!({"id":"test","kind":"summary","protocol":"openai","base_url":address,"model":""});
 assert_eq!(req(&app,"POST","/api/v1/providers/test","",input.clone()).await.0,StatusCode::UNAUTHORIZED);
 let result=req(&app,"POST","/api/v1/providers/test",&token,input).await;assert_eq!(result.0,StatusCode::OK);assert_eq!(result.1["models"],json!(["alpha","beta"]));assert_eq!(result.1["inferenceTested"],false);
 let runtime=req(&app,"GET","/api/v1/voice-runtime",&token,Value::Null).await;assert_eq!(runtime.0,StatusCode::OK);assert_eq!(runtime.1["gpu"],false);assert_eq!(runtime.1["status"]["state"],"not_prepared");
 worker.abort();
}

#[tokio::test]
async fn legacy_schema_migration_enables_attachment_evidence_with_owner_isolation() {
 let _fixture=DOCUMENT_FIXTURE.lock().await;
    use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
    let temp = tempfile::tempdir().unwrap();
    let db_path = temp.path().join("legacy.sqlite3");
    // Create a legacy database missing library_assets.group_id and attachment_passages.embedding.
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(
            SqliteConnectOptions::new()
                .filename(&db_path)
                .create_if_missing(true),
        )
        .await
        .unwrap();
    sqlx::raw_sql(
        "
        CREATE TABLE users (id TEXT PRIMARY KEY, username TEXT NOT NULL UNIQUE, password_hash TEXT NOT NULL, role TEXT NOT NULL, disabled INTEGER NOT NULL DEFAULT 0);
        CREATE TABLE sessions (token_hash TEXT PRIMARY KEY, user_id TEXT NOT NULL, expires_at INTEGER NOT NULL);
        CREATE TABLE library_groups (id TEXT PRIMARY KEY, owner_id TEXT NOT NULL, name TEXT NOT NULL);
        CREATE TABLE library_meetings (id TEXT PRIMARY KEY, owner_id TEXT NOT NULL, recording_id TEXT NOT NULL, title TEXT NOT NULL, created_at TEXT NOT NULL, duration REAL NOT NULL, revision INTEGER NOT NULL DEFAULT 1, group_id TEXT, status TEXT NOT NULL DEFAULT 'ready', content TEXT NOT NULL, manifest_hash TEXT NOT NULL, deleted INTEGER NOT NULL DEFAULT 0);
        CREATE TABLE library_assets (id TEXT PRIMARY KEY, meeting_id TEXT, asset_key TEXT NOT NULL, name TEXT NOT NULL, kind TEXT NOT NULL, size INTEGER NOT NULL, sha256 TEXT NOT NULL, offset INTEGER NOT NULL DEFAULT 0, complete INTEGER NOT NULL DEFAULT 0);
        CREATE TABLE attachment_indexes (asset_id TEXT PRIMARY KEY, owner_id TEXT NOT NULL, text TEXT NOT NULL, enabled INTEGER NOT NULL DEFAULT 1, indexed_at INTEGER NOT NULL);
        CREATE TABLE attachment_passages (asset_id TEXT PRIMARY KEY, passages TEXT NOT NULL);
        ",
    )
    .execute(&pool)
    .await
    .unwrap();
    pool.close().await;

    let state = App::open(&db_path).await.unwrap();
    state
        .bootstrap("admin", "synthetic-password".into())
        .await
        .unwrap();
    let app = router(state.clone());
    let admin_token = req(
        &app,
        "POST",
        "/api/v1/session",
        "",
        json!({"username":"admin","password":"synthetic-password"}),
    )
    .await
    .1["token"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(
        req(
            &app,
            "POST",
            "/api/v1/users",
            &admin_token,
            json!({"username":"member","password":"member-password","role":"member"}),
        )
        .await
        .0,
        StatusCode::CREATED
    );
    let member_token = req(
        &app,
        "POST",
        "/api/v1/session",
        "",
        json!({"username":"member","password":"member-password"}),
    )
    .await
    .1["token"]
        .as_str()
        .unwrap()
        .to_owned();

    // Search on an empty/missing meeting scope must not fail with attachment_evidence_query_failed.
    let empty_search = req(
        &app,
        "POST",
        "/api/v1/search",
        &admin_token,
        json!({"query":"quarterly","meetingId":"missing-id"}),
    )
    .await;
    assert_eq!(empty_search.0, StatusCode::OK);

    // Upload and index an attachment for admin, then verify admin sees it and member does not.
    let data = b"Quarterly budget forecast marker";
    let hash = hex::encode(sha2::Sha256::digest(data));
    let meeting = req(
        &app,
        "POST",
        "/api/v1/meetings",
        &admin_token,
        json!({"recording_id":"legacy-att","title":"Legacy","created_at":"2026-12-16","duration_seconds":0.,"content":{},"assets":[{"key":"att:txt","name":"notes.txt","kind":"attachment","size":data.len(),"sha256":hash}]}),
    )
    .await
    .1;
    let asset = meeting["assets"][0]["id"].as_str().unwrap();
    let _ = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri(format!("/api/v1/assets/{asset}/chunks?offset=0"))
                .header("authorization", format!("Bearer {admin_token}"))
                .body(Body::from(data.to_vec()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(
        req(
            &app,
            "POST",
            &format!("/api/v1/assets/{asset}/finalize"),
            &admin_token,
            Value::Null,
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        req(
            &app,
            "POST",
            &format!("/api/v1/assets/{asset}/index"),
            &admin_token,
            Value::Null,
        )
        .await
        .0,
        StatusCode::OK
    );
    std::env::set_var("MEETILY_DOCUMENT_BIN", env!("CARGO_BIN_EXE_meetily-server"));
    assert!(meetily_server::documents::run_one(&state).await.unwrap());
    std::env::remove_var("MEETILY_DOCUMENT_BIN");

    let detail=req(&app,"GET",&format!("/api/v1/assets/{asset}/index"),&admin_token,Value::Null).await;
    let jobs=req(&app,"GET","/api/v1/attachment-indexes",&admin_token,Value::Null).await;
    assert_eq!(detail.1["status"],"indexed","{detail:?} {jobs:?}");
    let admin_hits = req(
        &app,
        "POST",
        "/api/v1/search",
        &admin_token,
        json!({"query":"forecast"}),
    )
    .await;
    assert_eq!(admin_hits.0, StatusCode::OK);
    assert_eq!(admin_hits.1.as_array().unwrap().len(), 1);

    let member_hits = req(
        &app,
        "POST",
        "/api/v1/search",
        &member_token,
        json!({"query":"forecast"}),
    )
    .await;
    assert_eq!(member_hits.0, StatusCode::OK);
    assert!(member_hits.1.as_array().unwrap().is_empty());
    state.close().await;
}

#[tokio::test]
async fn large_attachment_over_200kb_batches_embeddings_and_is_searchable() {
 let _fixture=DOCUMENT_FIXTURE.lock().await;
    use axum::routing::post;
    use sha2::{Digest, Sha256};
    use std::sync::{atomic::{AtomicUsize, Ordering}, Arc};

    let batch_calls = Arc::new(AtomicUsize::new(0));
    let batch_calls_clone = batch_calls.clone();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}/v1", listener.local_addr().unwrap());
    let provider = Router::new().route(
        "/v1/embeddings",
        post(move |Json(body): Json<Value>| {
            let counter = batch_calls_clone.clone();
            async move {
                let inputs = body["input"].as_array().cloned().unwrap_or_else(|| vec![body["input"].clone()]);
                if inputs.len() > 1 {
                    counter.fetch_add(1, Ordering::SeqCst);
                }
                let data = inputs
                    .iter()
                    .enumerate()
                    .map(|(i, _)| json!({"index": i, "embedding": [1.0, 0.0]}))
                    .collect::<Vec<_>>();
                Json(json!({"data": data}))
            }
        }),
    );
    let handle = tokio::spawn(async move { axum::serve(listener, provider).await.unwrap() });

    let temp = tempfile::tempdir().unwrap();
    let state = App::open(&temp.path().join("large_doc.sqlite3")).await.unwrap();
    state
        .bootstrap("admin", "synthetic-password".into())
        .await
        .unwrap();
    let app = router(state.clone());
    let token = req(
        &app,
        "POST",
        "/api/v1/session",
        "",
        json!({"username":"admin","password":"synthetic-password"}),
    )
    .await
    .1["token"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(
        req(
            &app,
            "PUT",
            "/api/v1/providers",
            &token,
            json!({"id":"embed","kind":"embed","protocol":"openai","base_url":address,"model":"fixture"}),
        )
        .await
        .0,
        StatusCode::OK
    );

    // >250KB text document (>140 passages at 1800 chars each).
    let mut text = "alpha beta gamma delta ".repeat(12_000);
    text.push_str(" unique-tail-marker-2026");
    let data = text.as_bytes();
    assert!(data.len() > 250_000);
    let hash = hex::encode(Sha256::digest(data));
    let meeting = req(
        &app,
        "POST",
        "/api/v1/meetings",
        &token,
        json!({"recording_id":"large-att","title":"Large Doc","created_at":"2026-12-16","duration_seconds":0.,"content":{},"assets":[{"key":"att:large","name":"large.txt","kind":"attachment","size":data.len(),"sha256":hash}]}),
    )
    .await
    .1;
    let asset = meeting["assets"][0]["id"].as_str().unwrap();
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri(format!("/api/v1/assets/{asset}/chunks?offset=0"))
                .header("authorization", format!("Bearer {token}"))
                .body(Body::from(data.to_vec()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        req(
            &app,
            "POST",
            &format!("/api/v1/assets/{asset}/finalize"),
            &token,
            Value::Null,
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        req(
            &app,
            "POST",
            &format!("/api/v1/assets/{asset}/index"),
            &token,
            Value::Null,
        )
        .await
        .0,
        StatusCode::OK
    );
    std::env::set_var("MEETILY_DOCUMENT_BIN", env!("CARGO_BIN_EXE_meetily-server"));
    assert!(meetily_server::documents::run_one(&state).await.unwrap());
    std::env::remove_var("MEETILY_DOCUMENT_BIN");

    assert!(batch_calls.load(Ordering::SeqCst) >= 1, "expected batched embedding requests");
    let detail = req(
        &app,
        "GET",
        &format!("/api/v1/assets/{asset}/index"),
        &token,
        Value::Null,
    )
    .await;
    assert_eq!(detail.0, StatusCode::OK);
    assert!(detail.1["chunks"].as_array().unwrap().len() > 128);
    assert_eq!(detail.1["incompleteCoverage"], false);

    let hits = req(
        &app,
        "POST",
        "/api/v1/search",
        &token,
        json!({"query":"unique-tail-marker-2026"}),
    )
    .await;
    assert_eq!(hits.0, StatusCode::OK);
    assert!(!hits.1.as_array().unwrap().is_empty());

    handle.abort();
    state.close().await;
}


#[tokio::test]
async fn storage_diagnostics_is_admin_only_and_content_free_and_group_scope_is_preserved() {
    let temp = tempfile::tempdir().unwrap();
    let state = App::open(&temp.path().join("diag.sqlite3")).await.unwrap();
    state
        .bootstrap("admin", "synthetic-password".into())
        .await
        .unwrap();
    let app = router(state.clone());
    let admin_token = req(
        &app,
        "POST",
        "/api/v1/session",
        "",
        json!({"username":"admin","password":"synthetic-password"}),
    )
    .await
    .1["token"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(
        req(
            &app,
            "POST",
            "/api/v1/users",
            &admin_token,
            json!({"username":"member","password":"member-password","role":"member"}),
        )
        .await
        .0,
        StatusCode::CREATED
    );
    let member_token = req(
        &app,
        "POST",
        "/api/v1/session",
        "",
        json!({"username":"member","password":"member-password"}),
    )
    .await
    .1["token"]
        .as_str()
        .unwrap()
        .to_owned();

    assert_eq!(
        req(&app, "GET", "/api/v1/admin/storage-diagnostics", &member_token, Value::Null).await.0,
        StatusCode::FORBIDDEN
    );
    let diag = req(&app, "GET", "/api/v1/admin/storage-diagnostics", &admin_token, Value::Null).await;
    assert_eq!(diag.0, StatusCode::OK);
    assert!(diag.1["sqlite_version"].is_string());
    assert_eq!(diag.1["query_checks"]["meeting_evidence"], "ok");
    assert_eq!(diag.1["query_checks"]["attachment_evidence"], "ok");
    assert!(!diag.1.to_string().contains("diag.sqlite3"));

    let g1 = req(&app, "POST", "/api/v1/groups", &admin_token, json!({"name":"Alpha"})).await.1["id"].as_str().unwrap().to_owned();
    let g2 = req(&app, "POST", "/api/v1/groups", &admin_token, json!({"name":"Beta"})).await.1["id"].as_str().unwrap().to_owned();
    for (rec, grp, marker) in [("g1", Some(g1.as_str()), "alpha-unique-token"), ("g2", Some(g2.as_str()), "beta-unique-token"), ("ung", None, "ungrouped-unique-token")] {
        let m = req(&app, "POST", "/api/v1/meetings", &admin_token, json!({"recording_id":rec,"title":rec,"created_at":"2026-12-16","duration_seconds":1.,"group_name":if grp==Some(g1.as_str()){Some("Alpha")}else if grp==Some(g2.as_str()){Some("Beta")}else{None},"content":{"transcripts":[{"id":"t","text":marker,"speaker":"You"}]}})).await.1;
        let id = m["id"].as_str().unwrap();
        assert_eq!(req(&app, "POST", &format!("/api/v1/meetings/{id}/finalize"), &admin_token, Value::Null).await.0, StatusCode::OK);
    }
    let hits_g1 = req(&app, "POST", "/api/v1/search", &admin_token, json!({"query":"unique","groupIds":[g1]})).await;
    assert_eq!(hits_g1.0, StatusCode::OK);
    assert_eq!(hits_g1.1.as_array().unwrap().len(), 1);
    assert!(hits_g1.1[0]["snippet"].as_str().unwrap().contains("alpha-unique-token"));
    state.close().await;
}

#[tokio::test]
async fn interactive_ask_waits_for_busy_inference_and_attachment_jobs_appear_and_cancel_with_owner_isolation() {
    let _fixture = DOCUMENT_FIXTURE.lock().await;
    use axum::routing::post;
    use sha2::{Digest, Sha256};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}/v1", listener.local_addr().unwrap());
    let provider = Router::new()
        .route("/v1/chat/completions", post(|| async {
            Json(json!({"choices":[{"message":{"content":"Answered after wait [1]"}}]}))
        }))
        .route("/v1/embeddings", post(|Json(body): Json<Value>| async move {
            tokio::time::sleep(std::time::Duration::from_millis(120)).await;
            let inputs = body["input"].as_array().cloned().unwrap_or_else(|| vec![body["input"].clone()]);
            let data = inputs.iter().enumerate().map(|(i, _)| json!({"index":i,"embedding":[1.0,0.0]})).collect::<Vec<_>>();
            Json(json!({"data": data}))
        }));
    let handle = tokio::spawn(async move { axum::serve(listener, provider).await.unwrap() });
    let temp = tempfile::tempdir().unwrap();
    let state = App::open(&temp.path().join("busy.sqlite3")).await.unwrap();
    state.bootstrap("admin", "synthetic-password".into()).await.unwrap();
    let app = router(state.clone());
    let admin_token = req(&app, "POST", "/api/v1/session", "", json!({"username":"admin","password":"synthetic-password"})).await.1["token"].as_str().unwrap().to_owned();
    assert_eq!(req(&app, "POST", "/api/v1/users", &admin_token, json!({"username":"member","password":"member-password","role":"member"})).await.0, StatusCode::CREATED);
    let member_token = req(&app, "POST", "/api/v1/session", "", json!({"username":"member","password":"member-password"})).await.1["token"].as_str().unwrap().to_owned();
    for kind in ["summary", "embed"] {
        assert_eq!(req(&app, "PUT", "/api/v1/providers", &admin_token, json!({"id":kind,"kind":kind,"protocol":"openai","base_url":address,"model":"fixture"})).await.0, StatusCode::OK);
    }
    let data = b"column_a,column_b\nvalue1,value2\n";
    let hash = hex::encode(Sha256::digest(data));
    let meeting = req(&app, "POST", "/api/v1/meetings", &admin_token, json!({"recording_id":"busy-rec","title":"Busy","created_at":"2026-12-16","duration_seconds":1.,"content":{"transcripts":[{"id":"t","text":"Quarterly revenue discussed","speaker":"You"}]},"assets":[{"key":"att:csv","name":"report.csv","kind":"attachment","size":data.len(),"sha256":hash}]})).await.1;
    let mid = meeting["id"].as_str().unwrap();
    let asset = meeting["assets"][0]["id"].as_str().unwrap();

    let _ = app.clone().oneshot(Request::builder().method("PUT").uri(format!("/api/v1/assets/{asset}/chunks?offset=0")).header("authorization", format!("Bearer {admin_token}")).body(Body::from(data.to_vec())).unwrap()).await.unwrap();
    assert_eq!(req(&app, "POST", &format!("/api/v1/assets/{asset}/finalize"), &admin_token, Value::Null).await.0, StatusCode::OK);
    assert_eq!(req(&app, "POST", &format!("/api/v1/meetings/{mid}/finalize"), &admin_token, Value::Null).await.0, StatusCode::OK);
    assert_eq!(req(&app, "POST", &format!("/api/v1/assets/{asset}/index"), &admin_token, Value::Null).await.0, StatusCode::OK);

    let admin_jobs = req(&app, "GET", "/api/v1/jobs", &admin_token, Value::Null).await;
    assert_eq!(admin_jobs.0, StatusCode::OK);
    let att_job = admin_jobs.1.as_array().unwrap().iter().find(|j| j["kind"] == "attachment_index").unwrap().clone();
    assert_eq!(att_job["filename"], "report.csv");
    assert_eq!(att_job["stage"], "queued");
    let member_jobs = req(&app, "GET", "/api/v1/jobs", &member_token, Value::Null).await.1;
    assert!(member_jobs.as_array().unwrap().is_empty());

    // Member cannot cancel admin's attachment job.
    let job_id = att_job["id"].as_str().unwrap();
    assert_eq!(req(&app, "POST", &format!("/api/v1/jobs/{job_id}/cancel"), &member_token, Value::Null).await.0, StatusCode::NOT_FOUND);
    // Admin can cancel queued attachment job.
    assert_eq!(req(&app, "POST", &format!("/api/v1/jobs/{job_id}/cancel"), &admin_token, Value::Null).await.0, StatusCode::OK);

    // Re-queue and test concurrent Ask AI while attachment embedding runs.
    assert_eq!(req(&app, "POST", &format!("/api/v1/assets/{asset}/index"), &admin_token, Value::Null).await.0, StatusCode::OK);
    std::env::set_var("MEETILY_DOCUMENT_BIN", env!("CARGO_BIN_EXE_meetily-server"));
    let s_clone = state.clone();
    let bg = tokio::spawn(async move { meetily_server::documents::run_one(&s_clone).await });
    let ask_res = req(&app, "POST", "/api/v1/ask", &admin_token, json!({"question":"What was discussed?"})).await;
    assert_eq!(ask_res.0, StatusCode::OK, "{ask_res:?}");
    assert!(bg.await.unwrap().unwrap());
    std::env::remove_var("MEETILY_DOCUMENT_BIN");
    handle.abort();
    state.close().await;
}
#[tokio::test]
async fn voice_admission_and_profile_list_stay_compact_and_private(){
 let temp=tempfile::tempdir().unwrap();let state=App::open(&temp.path().join("compact.sqlite3")).await.unwrap();state.bootstrap("admin","synthetic-password".into()).await.unwrap();let app=router(state);
 let token=req(&app,"POST","/api/v1/session","",json!({"username":"admin","password":"synthetic-password"})).await.1["token"].as_str().unwrap().to_owned();
 assert_eq!(req(&app,"PUT","/api/v1/workspace/contacts/p",&token,json!({"revision":0,"data":{"displayName":"Alice"}})).await.0,StatusCode::OK);
 let meeting=req(&app,"POST","/api/v1/meetings",&token,json!({"recording_id":"compact","title":"Fixture","created_at":"2026-12-17","duration_seconds":8.,"content":{"transcripts":[{"id":"t","speaker":"Alice","person_id":"p","source":"system","audio_start_time":0.,"audio_end_time":8.,"text":"source ".repeat(30000)}]}})).await.1;let id=meeting["id"].as_str().unwrap();
 assert_eq!(req(&app,"POST",&format!("/api/v1/meetings/{id}/finalize"),&token,Value::Null).await.0,StatusCode::OK);
 let admitted=req(&app,"POST","/api/v1/voice-profiles/admit",&token,json!({"meetingId":id,"personId":"p"})).await;assert_eq!(admitted.0,StatusCode::OK);assert!(admitted.1.to_string().len()<512);assert_eq!(admitted.1["speaker"],"Alice");assert!(admitted.1.get("content").is_none());
 let vector=vec![0.1;128];let shares=(0..12).map(|i|json!({"meeting_id":format!("source-{i}"),"samples":2,"embedding":vector})).collect::<Vec<_>>();
 let profile=json!({"person_id":"p","name":"Alice","model":"wespeaker-resnet34-LM/lda-128","samples":24,"embedding":vector,"source_shares":shares});assert_eq!(req(&app,"PUT","/api/v1/workspace/voice_profiles/p",&token,json!({"revision":0,"data":profile})).await.0,StatusCode::OK);
 let listed=req(&app,"GET","/api/v1/voice-profiles",&token,Value::Null).await;assert_eq!(listed.0,StatusCode::OK);assert!(listed.1[0].get("source_shares").is_none());assert_eq!(listed.1[0]["meetings"],12);assert_eq!(listed.1[0]["embedding"].as_array().unwrap().len(),128);
 assert_eq!(req(&app,"POST","/api/v1/users",&token,json!({"username":"member","password":"synthetic-password","role":"member"})).await.0,StatusCode::CREATED);
 let other=req(&app,"POST","/api/v1/session","",json!({"username":"member","password":"synthetic-password"})).await.1["token"].as_str().unwrap().to_owned();assert_eq!(req(&app,"POST","/api/v1/voice-profiles/admit",&other,json!({"meetingId":id,"personId":"p"})).await.0,StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn server_retrieval_ranking_parity_grounds_passages_filters_ocr_and_is_honest_for_legacy_vectors() {
    use axum::routing::post;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}/v1", listener.local_addr().unwrap());
    let provider = Router::new().route(
        "/v1/embeddings",
        post(|Json(body): Json<Value>| async move {
            let inputs = body["input"]
                .as_array()
                .cloned()
                .unwrap_or_else(|| vec![body["input"].clone()]);
            let data = inputs
                .iter()
                .enumerate()
                .map(|(i, item)| {
                    let text = item.as_str().unwrap_or("").to_lowercase();
                    let vec = if text.contains("quantum") || text.contains("qubit") {
                        vec![1.0, 0.0]
                    } else {
                        vec![0.0, 1.0]
                    };
                    json!({"index": i, "embedding": vec})
                })
                .collect::<Vec<_>>();
            Json(json!({"data": data}))
        }),
    );
    let handle = tokio::spawn(async move { axum::serve(listener, provider).await.unwrap() });
    let temp = tempfile::tempdir().unwrap();
    let state = App::open(&temp.path().join("ranking.sqlite3")).await.unwrap();
    state
        .bootstrap("admin", "synthetic-password".into())
        .await
        .unwrap();
    let app = router(state.clone());
    let token = req(
        &app,
        "POST",
        "/api/v1/session",
        "",
        json!({"username":"admin","password":"synthetic-password"}),
    )
    .await
    .1["token"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(
        req(
            &app,
            "PUT",
            "/api/v1/providers",
            &token,
            json!({"id":"embed","kind":"embed","protocol":"openai","base_url":address,"model":"fixture"}),
        )
        .await
        .0,
        StatusCode::OK
    );
    // Meeting with 1 relevant passage and 3 unrelated passages.
    let m = req(
        &app,
        "POST",
        "/api/v1/meetings",
        &token,
        json!({
            "recording_id": "rank-1",
            "title": "Physics Sync",
            "created_at": "2026-12-17",
            "duration_seconds": 20.0,
            "content": {
                "transcripts": [
                    {"id": "t0", "text": "We reviewed lunch options today.", "speaker": "You", "audio_start_time": 0.0},
                    {"id": "t1", "text": "The qubit coherence time improved significantly.", "speaker": "You", "audio_start_time": 5.0},
                    {"id": "t2", "text": "Parking permits renew next month.", "speaker": "You", "audio_start_time": 10.0},
                    {"id": "t3", "text": "Office chairs arrived yesterday.", "speaker": "You", "audio_start_time": 15.0}
                ]
            }
        }),
    )
    .await
    .1;
    let mid = m["id"].as_str().unwrap();
    assert_eq!(
        req(&app, "POST", &format!("/api/v1/meetings/{mid}/finalize"), &token, Value::Null)
            .await
            .0,
        StatusCode::OK
    );
    let current = req(&app, "GET", &format!("/api/v1/meetings/{mid}"), &token, Value::Null).await.1;
    assert_eq!(
        req(
            &app,
            "POST",
            &format!("/api/v1/meetings/{mid}/jobs"),
            &token,
            json!({"kind":"embed","revision":current["revision"]}),
        )
        .await
        .0,
        StatusCode::OK
    );
    assert!(meetily_server::processing::run_one(&state).await.unwrap());

    let hits = req(
        &app,
        "POST",
        "/api/v1/search",
        &token,
        json!({"query":"quantum","mode":"semantic"}),
    )
    .await;
    assert_eq!(hits.0, StatusCode::OK);
    let arr = hits.1.as_array().unwrap();
    assert_eq!(arr.len(), 1, "only the grounded passage should match: {arr:?}");
    assert_eq!(arr[0]["transcriptId"], "t1");
    assert_eq!(arr[0]["audioStartTime"], 5.0);

    // Legacy whole-meeting vector without passages must not stamp every transcript row.
    let identity = hex::encode(sha2::Sha256::digest(
        format!("openai|{address}|fixture").as_bytes(),
    ));
    let legacy = req(
        &app,
        "POST",
        "/api/v1/meetings",
        &token,
        json!({
            "recording_id": "legacy-vec",
            "title": "Legacy Meeting",
            "created_at": "2026-12-17",
            "duration_seconds": 10.0,
            "content": {
                "transcripts": [
                    {"id": "l0", "text": "First unrelated row", "speaker": "You", "audio_start_time": 0.0},
                    {"id": "l1", "text": "Second unrelated row", "speaker": "You", "audio_start_time": 5.0}
                ],
                "metadata": {
                    "embedding": {
                        "model_identity": identity,
                        "vector": [1.0, 0.0],
                        "text": "Legacy whole-meeting text"
                    }
                }
            }
        }),
    )
    .await
    .1;
    let lid = legacy["id"].as_str().unwrap();
    assert_eq!(
        req(&app, "POST", &format!("/api/v1/meetings/{lid}/finalize"), &token, Value::Null)
            .await
            .0,
        StatusCode::OK
    );
    let legacy_hits = req(
        &app,
        "POST",
        "/api/v1/search",
        &token,
        json!({"query":"quantum","mode":"semantic","meetingId":lid}),
    )
    .await;
    assert_eq!(legacy_hits.0, StatusCode::OK);
    let larr = legacy_hits.1.as_array().unwrap();
    assert_eq!(larr.len(), 1);
    assert_eq!(larr[0]["sourceType"], "meeting");
    assert!(larr[0]["transcriptId"].is_null());

    handle.abort();
    state.close().await;
}


#[tokio::test]
async fn attachment_auto_queue_is_durable_deduplicated_respects_preferences_and_filters_numeric_csv_semantic_noise() {
    let _fixture = DOCUMENT_FIXTURE.lock().await;
    use axum::routing::post;
    use sha2::{Digest, Sha256};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}/v1", listener.local_addr().unwrap());
    let provider = Router::new().route(
        "/v1/embeddings",
        post(|Json(body): Json<Value>| async move {
            let inputs = body["input"]
                .as_array()
                .cloned()
                .unwrap_or_else(|| vec![body["input"].clone()]);
            let data = inputs
                .iter()
                .enumerate()
                .map(|(i, item)| {
                    let text = item.as_str().unwrap_or("").to_lowercase();
                    // Give both semantic prose and numeric CSV distractor high similarity
                    // to verify noise filtering rather than relying on mock vectors.
                    let vec = if text.contains("car") || text.contains("vehicle") || text.contains("cooling") || text.contains("thermal") || text.contains("550e8400") {
                        vec![1.0, 0.0]
                    } else {
                        vec![0.0, 1.0]
                    };
                    json!({"index": i, "embedding": vec})
                })
                .collect::<Vec<_>>();
            Json(json!({"data": data}))
        }),
    );
    let handle = tokio::spawn(async move { axum::serve(listener, provider).await.unwrap() });

    let temp = tempfile::tempdir().unwrap();
    let db = temp.path().join("autoqueue.sqlite3");
    let state = App::open(&db).await.unwrap();
    state.bootstrap("admin", "synthetic-password".into()).await.unwrap();
    let app = router(state.clone());
    let token = req(&app, "POST", "/api/v1/session", "", json!({"username":"admin","password":"synthetic-password"})).await.1["token"].as_str().unwrap().to_owned();
    assert_eq!(
        req(&app, "PUT", "/api/v1/providers", &token, json!({"id":"embed","kind":"embed","protocol":"openai","base_url":address,"model":"fixture"})).await.0,
        StatusCode::OK
    );

    let g = req(&app, "POST", "/api/v1/groups", &token, json!({"name":"Docs"})).await.1;
    let gid = g["id"].as_str().unwrap();

    let prose = b"Electric vehicle battery thermal management improves range in winter conditions.";
    let csv_noise = b"1001,550e8400-e29b-41d4-a716-446655440000,42.50,99.10\n1002,660e8400-e29b-41d4-a716-446655440001,43.75,98.20\n";
    let audio = b"RIFF....WAVE";

    let mut asset_ids = vec![];
    for (key, name, kind, data) in [
        ("att:prose", "thermal-notes.txt", "attachment", prose.as_slice()),
        ("att:csv", "metrics.csv", "attachment", csv_noise.as_slice()),
        ("metadata.json", "metadata.json", "attachment", b"{\"sidecar\":true}".as_slice()),
        ("aud:1", "clip.wav", "audio", audio.as_slice()),
    ] {
        let hash = hex::encode(Sha256::digest(data));
        let a = req(&app, "POST", &format!("/api/v1/groups/{gid}/assets"), &token, json!({"key":key,"name":name,"kind":kind,"size":data.len(),"sha256":hash})).await.1;
        let aid = a["id"].as_str().unwrap().to_owned();
        let status = app.clone().oneshot(Request::builder().method("PUT").uri(format!("/api/v1/assets/{aid}/chunks?offset=0")).header("authorization", format!("Bearer {token}")).body(Body::from(data.to_vec())).unwrap()).await.unwrap().status();
        assert_eq!(status, StatusCode::OK);
        // Finalize twice to verify duplicate finalize does not double-queue.
        for _ in 0..2 {
            assert_eq!(req(&app, "POST", &format!("/api/v1/assets/{aid}/finalize"), &token, Value::Null).await.0, StatusCode::OK);
        }
        asset_ids.push(aid);
    }

    // Only the 2 real attachments should be auto-queued (not sidecar metadata.json or audio).
    let jobs = req(&app, "GET", "/api/v1/jobs", &token, Value::Null).await.1;
    let att_jobs: Vec<_> = jobs.as_array().unwrap().iter().filter(|j| j["kind"] == "attachment_index").collect();
    assert_eq!(att_jobs.len(), 2, "expected exactly 2 auto-queued jobs: {att_jobs:?}");

    // Persist across restart before running worker.
    drop(app);
    state.close().await;
    let state = App::open(&db).await.unwrap();
    let app = router(state.clone());
    std::env::set_var("MEETILY_DOCUMENT_BIN", env!("CARGO_BIN_EXE_meetily-server"));
    assert!(meetily_server::documents::run_one(&state).await.unwrap());
    assert!(meetily_server::documents::run_one(&state).await.unwrap());
    assert!(!meetily_server::documents::run_one(&state).await.unwrap());
    std::env::remove_var("MEETILY_DOCUMENT_BIN");

    // Semantic natural-language query returns prose attachment with filename, not numeric/UUID CSV noise.
    let sem = req(&app, "POST", "/api/v1/search", &token, json!({"query":"car cooling","mode":"semantic","groupIds":[gid]})).await;
    assert_eq!(sem.0, StatusCode::OK);
    let sem_arr = sem.1.as_array().unwrap();
    assert_eq!(sem_arr.len(), 1, "numeric CSV noise should be filtered in semantic mode: {sem_arr:?}");
    assert_eq!(sem_arr[0]["filename"], "thermal-notes.txt");
    assert!(sem_arr[0]["chunkId"].as_str().unwrap().starts_with(&asset_ids[0]));

    // Explicit numeric keyword query still finds the CSV row.
    let kw = req(&app, "POST", "/api/v1/search", &token, json!({"query":"42.50","mode":"keyword","groupIds":[gid]})).await;
    assert_eq!(kw.0, StatusCode::OK);
    let kw_arr = kw.1.as_array().unwrap();
    assert_eq!(kw_arr.len(), 1, "explicit numeric keyword should still match: {kw_arr:?}");
    assert_eq!(kw_arr[0]["filename"], "metrics.csv");

    // Respect explicit user preference disabling auto-indexing.
    assert_eq!(
        req(&app, "PUT", "/api/v1/workspace/preferences/attachment-indexing", &token, json!({"revision":0,"data":{"autoIndex":false}})).await.0,
        StatusCode::OK
    );
    let extra = b"Should not auto queue when disabled.";
    let extra_a = req(&app, "POST", &format!("/api/v1/groups/{gid}/assets"), &token, json!({"key":"att:off","name":"manual.txt","kind":"attachment","size":extra.len(),"sha256":hex::encode(Sha256::digest(extra))})).await.1;
    let extra_id = extra_a["id"].as_str().unwrap();
    let _ = app.clone().oneshot(Request::builder().method("PUT").uri(format!("/api/v1/assets/{extra_id}/chunks?offset=0")).header("authorization", format!("Bearer {token}")).body(Body::from(extra.to_vec())).unwrap()).await.unwrap();
    assert_eq!(req(&app, "POST", &format!("/api/v1/assets/{extra_id}/finalize"), &token, Value::Null).await.0, StatusCode::OK);
    assert!(!meetily_server::documents::run_one(&state).await.unwrap());

    handle.abort();
    state.close().await;
}

#[tokio::test]
async fn summary_persists_action_items_durably_and_action_items_only_preserves_summary_and_isolation() {
    use axum::routing::post;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}/v1", listener.local_addr().unwrap());
    let provider = Router::new().route(
        "/v1/chat/completions",
        post(|Json(body): Json<Value>| async move {
            let system = body["messages"][0]["content"].as_str().unwrap_or("");
            assert!(body["messages"][1]["content"].as_str().unwrap().contains("Jordan Lee: "),"LLM must see explicit saved speaker names");
            if !system.starts_with("Extract only"){assert!(system.contains("action_items (required array"));}
            let content = if system.starts_with("Extract only concrete action items") {
                json!({
                    "action_items": [
                        {"text": "Publish release notes", "owner": "Jordan Lee", "due": "Friday"},
                        {"text": "Audit headings", "owner": "Key Decisions", "due": null}
                    ]
                })
                .to_string()
            } else {
                json!({
                    "title": "Sprint sync",
                    "brief": "Discussed sprint deliverables.",
                    "tags": ["Sprint"],
                    "markdown": "## Summary\nDiscussed sprint deliverables.\n\n## Action Items\n- Jordan Lee: Share roadmap\n- Key Decisions: Review timeline"
                })
                .to_string()
            };
            Json(json!({"choices":[{"message":{"content":content}}]}))
        }),
    );
    let handle = tokio::spawn(async move { axum::serve(listener, provider).await.unwrap() });
    let temp = tempfile::tempdir().unwrap();
    let state = App::open(&temp.path().join("actions_durable.sqlite3")).await.unwrap();
    state.bootstrap("admin", "synthetic-password".into()).await.unwrap();
    let app = router(state.clone());
    let admin_token = req(&app, "POST", "/api/v1/session", "", json!({"username":"admin","password":"synthetic-password"})).await.1["token"].as_str().unwrap().to_owned();
    assert_eq!(req(&app, "POST", "/api/v1/users", &admin_token, json!({"username":"member","password":"member-password","role":"member"})).await.0, StatusCode::CREATED);
    let member_token = req(&app, "POST", "/api/v1/session", "", json!({"username":"member","password":"member-password"})).await.1["token"].as_str().unwrap().to_owned();
    assert_eq!(req(&app, "PUT", "/api/v1/providers", &admin_token, json!({"id":"summary","kind":"summary","protocol":"openai","base_url":address,"model":"fixture"})).await.0, StatusCode::OK);
    assert_eq!(req(&app, "PUT", "/api/v1/workspace/contacts/c-jordan", &admin_token, json!({"revision":0,"data":{"displayName":"Jordan Lee"}})).await.0, StatusCode::OK);
    let meeting = req(&app, "POST", "/api/v1/meetings", &admin_token, json!({
        "recording_id": "durable-actions",
        "title": "Original Title",
        "created_at": "2026-12-18",
        "duration_seconds": 10.0,
        "content": {
            "notes": {"markdown": "My private notes"},
            "transcripts": [{"id": "t1", "speaker": "Jordan Lee", "text": "I will share the roadmap and publish release notes.", "audio_start_time": 0.0}],
            "metadata": {"remote_summary": true, "title_manual": false}
        }
    })).await.1;
    let mid = meeting["id"].as_str().unwrap();
    assert_eq!(req(&app, "POST", &format!("/api/v1/meetings/{mid}/finalize"), &admin_token, Value::Null).await.0, StatusCode::OK);
    assert!(meetily_server::processing::run_one(&state).await.unwrap());

    // Durable server-side extraction without any frontend page open.
    let actions = req(&app, "GET", "/api/v1/actions", &admin_token, Value::Null).await.1;
    let arr = actions.as_array().unwrap();
    assert_eq!(arr.len(), 2);
    assert_eq!(arr[0]["text"], "Share roadmap");
    assert_eq!(arr[0]["personId"], "c-jordan");
    assert_eq!(arr[1]["text"], "Review timeline");
    assert!(arr[1]["personId"].is_null());
    assert_eq!(arr[1]["unresolvedOwnerLabel"], "Key Decisions");

    // Account isolation: member cannot see admin's actions or enqueue action_items job.
    assert!(req(&app, "GET", "/api/v1/actions", &member_token, Value::Null).await.1.as_array().unwrap().is_empty());
    assert_eq!(req(&app, "POST", &format!("/api/v1/meetings/{mid}/jobs"), &member_token, json!({"kind":"action_items"})).await.0, StatusCode::NOT_FOUND);

    // Add a manual task and run action_items-only job; summary, title, notes, and manual task are preserved.
    let mut detail = req(&app, "GET", &format!("/api/v1/meetings/{mid}"), &admin_token, Value::Null).await.1;
    let saved_summary = detail["content"]["summary"].clone();
    let saved_title = detail["title"].clone();
    let saved_notes = detail["content"]["notes"].clone();
    detail["content"]["metadata"]["action_items"].as_array_mut().unwrap().push(json!({"id":"manual-1","text":"Manual task","source":"user","edited":true,"done":false,"position":99}));
    let updated = req(&app, "PUT", &format!("/api/v1/meetings/{mid}"), &admin_token, json!({"revision":detail["revision"],"title":detail["title"],"group_id":detail["group_id"],"content":detail["content"]})).await.1;
    assert_eq!(req(&app, "POST", &format!("/api/v1/meetings/{mid}/jobs"), &admin_token, json!({"kind":"action_items","revision":updated["revision"]})).await.0, StatusCode::OK);
    assert!(meetily_server::processing::run_one(&state).await.unwrap());

    let after = req(&app, "GET", &format!("/api/v1/meetings/{mid}"), &admin_token, Value::Null).await.1;
    assert_eq!(after["content"]["summary"], saved_summary);
    assert_eq!(after["title"], saved_title);
    assert_eq!(after["content"]["notes"], saved_notes);
    let texts: Vec<&str> = after["content"]["metadata"]["action_items"].as_array().unwrap().iter().filter_map(|a| a["text"].as_str()).collect();
    assert!(texts.contains(&"Manual task"));
    assert!(texts.contains(&"Publish release notes"));
    assert!(!texts.contains(&"Share roadmap"));

    handle.abort();
    state.close().await;
}
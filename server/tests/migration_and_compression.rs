use axum::{
    body::{to_bytes, Body},
    http::{Request, StatusCode},
    Router,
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
    let bytes = to_bytes(response.into_body(), 8 * 1024 * 1024)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}
async fn login(app: &Router, name: &str) -> String {
    req(
        app,
        "POST",
        "/api/v1/session",
        "",
        json!({"username":name,"password":"synthetic-password"}),
    )
    .await
    .1["token"]
        .as_str()
        .unwrap()
        .into()
}
fn manifest(recording: &str, title: &str) -> Value {
    json!({"recording_id":recording,"title":title,"created_at":"2026-12-21T12:00:00Z","duration_seconds":10,"content":{"transcripts":[{"id":"t","transcript":"Hello, good morning.","audio_start_time":0,"audio_end_time":3}],"notes":null,"summary":null,"metadata":{"migration_import":true,"remote_summary":false}},"assets":[]})
}
#[tokio::test]
async fn migration_conflicts_are_private_and_replacements_commit_only_after_verification() {
    let tmp = tempfile::tempdir().unwrap();
    let state = App::open(&tmp.path().join("test.sqlite3")).await.unwrap();
    state
        .bootstrap("admin", "synthetic-password".into())
        .await
        .unwrap();
    let api = router(state.clone());
    let admin = login(&api, "admin").await;
    assert_eq!(
        req(
            &api,
            "POST",
            "/api/v1/users",
            &admin,
            json!({"username":"other","password":"synthetic-password","role":"member"})
        )
        .await
        .0,
        StatusCode::CREATED
    );
    let other = login(&api, "other").await;
    let old = req(
        &api,
        "POST",
        "/api/v1/meetings",
        &admin,
        manifest("desktop:local", "Timeline call"),
    )
    .await
    .1;
    let old_id = old["id"].as_str().unwrap();
    let old = req(
        &api,
        "POST",
        &format!("/api/v1/meetings/{old_id}/finalize"),
        &admin,
        json!({}),
    )
    .await
    .1;
    let query = json!({"recordingId":"desktop:local","title":"Timeline call","createdAt":"2026-12-21T12:00:00Z"});
    let found = req(
        &api,
        "POST",
        "/api/v1/migrations/probe",
        &admin,
        query.clone(),
    )
    .await;
    assert_eq!(found.0, StatusCode::OK);
    assert_eq!(found.1["conflicts"].as_array().unwrap().len(), 1);
    assert!(req(
        &api,
        "POST",
        "/api/v1/migrations/probe",
        &other,
        query.clone()
    )
    .await
    .1["conflicts"]
        .as_array()
        .unwrap()
        .is_empty());
    let mut replacement = manifest("migration:generation", "Timeline call");
    replacement["content"]["metadata"]["migration_source_recording_id"] = json!("desktop:local");
    replacement["content"]["metadata"]["migration_replace"] =
        json!({"id":old_id,"revision":old["revision"]});
    assert_eq!(
        req(
            &api,
            "POST",
            "/api/v1/meetings",
            &other,
            replacement.clone()
        )
        .await
        .0,
        StatusCode::CONFLICT
    );
    let new = req(
        &api,
        "POST",
        "/api/v1/meetings",
        &admin,
        replacement.clone(),
    )
    .await;
    assert_eq!(new.0, StatusCode::OK);
    let new_id = new.1["id"].as_str().unwrap();
    assert_eq!(
        req(
            &api,
            "GET",
            &format!("/api/v1/meetings/{old_id}"),
            &admin,
            json!({})
        )
        .await
        .0,
        StatusCode::OK
    );
    // An in-flight edit wins: the migration cannot overwrite it using stale approval.
    assert_eq!(req(&api,"PUT",&format!("/api/v1/meetings/{old_id}"),&admin,json!({"revision":old["revision"],"title":"Timeline call","group_id":null,"content":old["content"]})).await.0,StatusCode::OK);
    assert_eq!(
        req(
            &api,
            "POST",
            &format!("/api/v1/meetings/{new_id}/finalize"),
            &admin,
            json!({})
        )
        .await
        .0,
        StatusCode::CONFLICT
    );
    assert_eq!(
        req(
            &api,
            "GET",
            &format!("/api/v1/meetings/{old_id}"),
            &admin,
            json!({})
        )
        .await
        .0,
        StatusCode::OK
    );
    let refreshed = req(
        &api,
        "GET",
        &format!("/api/v1/meetings/{old_id}"),
        &admin,
        json!({}),
    )
    .await
    .1;
    replacement["recording_id"] = json!("migration:second-generation");
    replacement["content"]["metadata"]["migration_replace"]["revision"] =
        refreshed["revision"].clone();
    // A non-finalized asset blocks replacement even after approval.
    use sha2::{Digest, Sha256};
    replacement["assets"] = json!([{"key":"audio","name":"audio.wav","kind":"audio","size":4,"sha256":format!("{:x}",Sha256::digest(b"test"))}]);
    let pending = req(
        &api,
        "POST",
        "/api/v1/meetings",
        &admin,
        replacement.clone(),
    )
    .await
    .1;
    let pending_id = pending["id"].as_str().unwrap();
    assert_eq!(
        req(
            &api,
            "POST",
            &format!("/api/v1/meetings/{pending_id}/finalize"),
            &admin,
            json!({})
        )
        .await
        .0,
        StatusCode::CONFLICT
    );
    let asset = pending["assets"][0]["id"].as_str().unwrap();
    let response = api
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri(format!("/api/v1/assets/{asset}/chunks?offset=0"))
                .header("authorization", format!("Bearer {admin}"))
                .body(Body::from("test"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        req(
            &api,
            "POST",
            &format!("/api/v1/assets/{asset}/finalize"),
            &admin,
            json!({})
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        req(
            &api,
            "POST",
            &format!("/api/v1/meetings/{pending_id}/finalize"),
            &admin,
            json!({})
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        req(
            &api,
            "GET",
            &format!("/api/v1/meetings/{old_id}"),
            &admin,
            json!({})
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    let trash = req(&api, "GET", "/api/v1/trash", &admin, json!({})).await.1;
    assert!(trash.as_array().unwrap().iter().any(|m| m["id"] == old_id));
    assert_eq!(
        req(
            &api,
            "POST",
            &format!("/api/v1/meetings/{pending_id}/finalize"),
            &admin,
            json!({})
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        req(&api, "POST", "/api/v1/meetings", &admin, replacement)
            .await
            .1["id"],
        pending_id
    );
    assert_eq!(
        req(&api, "POST", "/api/v1/migrations/probe", &admin, query)
            .await
            .1["conflicts"]
            .as_array()
            .unwrap()
            .len(),
        2
    ); // stale pending generation + finalized replacement
    state.close().await;
}
#[tokio::test]
async fn keyword_search_matches_the_displayed_transcript_not_the_meeting_title() {
    let tmp = tempfile::tempdir().unwrap();
    let state = App::open(&tmp.path().join("test.sqlite3")).await.unwrap();
    state
        .bootstrap("admin", "synthetic-password".into())
        .await
        .unwrap();
    let api = router(state.clone());
    let token = login(&api, "admin").await;
    let mut body = manifest("desktop:keyword", "Timeline planning");
    body["content"]["transcripts"] = json!([{"id":"unrelated","transcript":"Hello, good morning.","audio_start_time":0},{"id":"match","transcript":"Review the timeline tomorrow.","audio_start_time":3}]);
    let m = req(&api, "POST", "/api/v1/meetings", &token, body).await.1;
    assert_eq!(
        req(
            &api,
            "POST",
            &format!("/api/v1/meetings/{}/finalize", m["id"].as_str().unwrap()),
            &token,
            json!({})
        )
        .await
        .0,
        StatusCode::OK
    );
    let result=req(&api,"POST","/api/v1/search",&token,json!({"query":"timeline","mode":"keyword","meetingId":m["id"],"sourceKinds":["transcript"],"includeUngrouped":true})).await;
    assert_eq!(result.0, StatusCode::OK);
    let hits = result.1.as_array().unwrap();
    assert_eq!(hits.len(), 1);
    assert!(hits[0]["snippet"]
        .as_str()
        .unwrap()
        .to_lowercase()
        .contains("timeline"));
    state.close().await;
}
#[tokio::test]
async fn compression_preferences_are_validated_private_and_do_not_admit_old_meetings_on_enable() {
    let tmp = tempfile::tempdir().unwrap();
    let state = App::open(&tmp.path().join("test.sqlite3")).await.unwrap();
    state
        .bootstrap("admin", "synthetic-password".into())
        .await
        .unwrap();
    let api = router(state.clone());
    let admin = login(&api, "admin").await;
    let _ = req(
        &api,
        "POST",
        "/api/v1/users",
        &admin,
        json!({"username":"other","password":"synthetic-password","role":"member"}),
    )
    .await;
    let other = login(&api, "other").await;
    assert_eq!(
        req(
            &api,
            "GET",
            "/api/v1/audio-compression/settings",
            &admin,
            json!({})
        )
        .await
        .1["enabled"],
        false
    );
    let options = json!({"enabled":true,"bitrateKbps":48,"channels":1});
    assert_eq!(
        req(
            &api,
            "PUT",
            "/api/v1/audio-compression/settings",
            &admin,
            options.clone()
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        req(
            &api,
            "GET",
            "/api/v1/audio-compression/settings",
            &other,
            json!({})
        )
        .await
        .1["enabled"],
        false
    );
    assert_eq!(
        req(
            &api,
            "PUT",
            "/api/v1/audio-compression/settings",
            &admin,
            json!({"bitrateKbps":1,"channels":9})
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    assert!(req(
        &api,
        "GET",
        "/api/v1/audio-compression/jobs",
        &admin,
        json!({})
    )
    .await
    .1
    .as_array()
    .unwrap()
    .is_empty());
    let m = req(
        &api,
        "POST",
        "/api/v1/meetings",
        &admin,
        manifest("desktop:auto", "Auto"),
    )
    .await
    .1;
    assert_eq!(
        req(
            &api,
            "POST",
            &format!("/api/v1/meetings/{}/finalize", m["id"].as_str().unwrap()),
            &admin,
            json!({})
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        req(
            &api,
            "GET",
            "/api/v1/audio-compression/jobs",
            &admin,
            json!({})
        )
        .await
        .1
        .as_array()
        .unwrap()
        .len(),
        1
    );
    assert!(req(
        &api,
        "GET",
        "/api/v1/audio-compression/jobs",
        &other,
        json!({})
    )
    .await
    .1
    .as_array()
    .unwrap()
    .is_empty());
    assert_eq!(
        req(
            &api,
            "POST",
            "/api/v1/audio-compression/jobs",
            &other,
            json!({})
        )
        .await
        .1["queued"],
        0
    );
    let account = req(
        &api,
        "POST",
        "/api/v1/session",
        "",
        json!({"username":"admin","password":"synthetic-password"}),
    )
    .await
    .1;
    let owner = account["user"]["id"].as_str().unwrap().to_string();
    assert!(!meetily_server::audio_compression::admit(
        &state,
        &owner,
        m["id"].as_str().unwrap(),
        false
    )
    .await
    .unwrap());
    state.close().await;
}

#[tokio::test]
async fn administrator_creates_atomic_account_policy_and_members_cannot_bypass_compression() {
    let tmp = tempfile::tempdir().unwrap();
    let state = App::open(&tmp.path().join("policy.sqlite3")).await.unwrap();
    state
        .bootstrap("admin", "synthetic-password".into())
        .await
        .unwrap();
    let api = router(state.clone());
    let admin = login(&api, "admin").await;
    let (code,created)=req(&api,"POST","/api/v1/users",&admin,json!({"username":"alice","password":"synthetic-password","role":"member","quota_bytes":123456,"require_compression":true})).await;
    assert_eq!(code, StatusCode::CREATED);
    let id = created["id"].as_str().unwrap();
    let alice = login(&api, "alice").await;
    let path = format!("/api/v1/users/{id}/storage-policy");
    let (code, policy) = req(&api, "GET", &path, &admin, Value::Null).await;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(policy["quota_bytes"], 123456);
    assert_eq!(policy["require_compression"], true);
    assert_eq!(
        req(&api, "GET", &path, &alice, Value::Null).await.0,
        StatusCode::FORBIDDEN
    );
    let settings = req(
        &api,
        "GET",
        "/api/v1/audio-compression/settings",
        &alice,
        Value::Null,
    )
    .await
    .1;
    assert_eq!(settings["enabled"], true);
    assert_eq!(settings["required"], true);
    assert_eq!(
        req(
            &api,
            "PUT",
            "/api/v1/audio-compression/settings",
            &alice,
            json!({"enabled":false,"bitrateKbps":32,"channels":1})
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        req(
            &api,
            "PUT",
            "/api/v1/workspace/preferences/audio-compression",
            &alice,
            json!({"revision":0,"data":{"enabled":false,"bitrateKbps":32,"channels":1}})
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(req(&api,"POST","/api/v1/users",&admin,json!({"username":"invalidquota","password":"synthetic-password","role":"member","quota_bytes":u64::MAX})).await.0,StatusCode::BAD_REQUEST);
    assert_eq!(
        req(&api, "GET", "/api/v1/users", &admin, Value::Null)
            .await
            .1
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        req(
            &api,
            "PUT",
            &format!("/api/v1/users/{id}/role"),
            &alice,
            json!({"role":"admin"})
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        req(
            &api,
            "PUT",
            &path,
            &admin,
            json!({"quota_bytes":0,"require_compression":false})
        )
        .await
        .0,
        StatusCode::OK
    );
    let policy = req(&api, "GET", &path, &admin, Value::Null).await.1;
    assert_eq!(policy["quota_bytes"], 0);
    assert_eq!(policy["require_compression"], false);
    assert_eq!(
        req(
            &api,
            "PUT",
            &format!("/api/v1/users/{id}/role"),
            &admin,
            json!({"role":"admin"})
        )
        .await
        .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        req(&api, "GET", "/api/v1/me", &alice, Value::Null).await.0,
        StatusCode::UNAUTHORIZED
    );
    let alice = login(&api, "alice").await;
    assert_eq!(
        req(
            &api,
            "PUT",
            &format!("/api/v1/users/{id}/role"),
            &alice,
            json!({"role":"member"})
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        req(
            &api,
            "POST",
            &format!("/api/v1/users/{id}/password"),
            &admin,
            json!({"password":"new-synthetic-password"})
        )
        .await
        .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        req(&api, "GET", "/api/v1/me", &alice, Value::Null).await.0,
        StatusCode::UNAUTHORIZED
    );
    state.close().await;
}
#[tokio::test]
async fn endpoint_selection_is_task_checked_and_meeting_status_is_private() {
    let tmp = tempfile::tempdir().unwrap();
    let state = App::open(&tmp.path().join("status.sqlite3")).await.unwrap();
    state
        .bootstrap("admin", "synthetic-password".into())
        .await
        .unwrap();
    let api = router(state.clone());
    let admin = login(&api, "admin").await;
    req(
        &api,
        "POST",
        "/api/v1/users",
        &admin,
        json!({"username":"alice","password":"synthetic-password","role":"member"}),
    )
    .await;
    let alice = login(&api, "alice").await;
    let provider = json!({"id":"summary-test","kind":"summary","protocol":"openai","base_url":"http://127.0.0.1:9876/v1","model":"fixture-model","api_key":"synthetic-key","idle_seconds":0,"options":{}});
    assert_eq!(
        req(&api, "PUT", "/api/v1/providers", &admin, provider.clone())
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(
        req(
            &api,
            "PUT",
            "/api/v1/model-defaults/embed",
            &admin,
            json!({"providerId":"summary-test"})
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        req(
            &api,
            "PUT",
            "/api/v1/model-defaults/summary",
            &alice,
            json!({"providerId":"summary-test"})
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        req(
            &api,
            "PUT",
            "/api/v1/model-defaults/summary",
            &admin,
            json!({"providerId":"summary-test"})
        )
        .await
        .0,
        StatusCode::OK
    );
    let models = req(&api, "GET", "/api/v1/model-settings", &alice, Value::Null)
        .await
        .1;
    assert_eq!(models["summary"]["id"], "summary-test");
    assert!(!models.to_string().contains("synthetic-key"));
    let m = req(
        &api,
        "POST",
        "/api/v1/meetings",
        &admin,
        manifest("status-fixture", "Status fixture"),
    )
    .await
    .1;
    let id = m["id"].as_str().unwrap();
    req(
        &api,
        "POST",
        &format!("/api/v1/meetings/{id}/finalize"),
        &admin,
        Value::Null,
    )
    .await;
    assert_eq!(
        req(
            &api,
            "GET",
            &format!("/api/v1/meetings/{id}/status"),
            &alice,
            Value::Null
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    let status = req(
        &api,
        "GET",
        &format!("/api/v1/meetings/{id}/status"),
        &admin,
        Value::Null,
    )
    .await
    .1;
    assert!(status["totalBytes"].as_u64().unwrap() > 0);
    assert_eq!(
        status["actions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["kind"] == "stt")
            .unwrap()["state"],
        "done"
    );
    assert_eq!(
        req(
            &api,
            "POST",
            &format!("/api/v1/meetings/{id}/compress"),
            &alice,
            Value::Null
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        req(
            &api,
            "POST",
            &format!("/api/v1/meetings/{id}/compress"),
            &admin,
            Value::Null
        )
        .await
        .0,
        StatusCode::OK
    );
    let status = req(
        &api,
        "GET",
        &format!("/api/v1/meetings/{id}/status"),
        &admin,
        Value::Null,
    )
    .await
    .1;
    assert_eq!(
        status["actions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["kind"] == "compress")
            .unwrap()["state"],
        "queued"
    );
    assert_eq!(
        req(
            &api,
            "POST",
            "/api/v1/batch",
            &admin,
            json!({"meetingIds":[id],"options":{"compress":true}})
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        req(
            &api,
            "DELETE",
            "/api/v1/providers/summary-test",
            &alice,
            Value::Null
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        req(
            &api,
            "DELETE",
            "/api/v1/providers/summary-test",
            &admin,
            Value::Null
        )
        .await
        .0,
        StatusCode::OK
    );
    state.close().await;
}
#[tokio::test]
async fn durable_title_job_preserves_summary_and_reports_completed_status() {
    let tmp = tempfile::tempdir().unwrap();
    let state = App::open(&tmp.path().join("title.sqlite3")).await.unwrap();
    state
        .bootstrap("admin", "synthetic-password".into())
        .await
        .unwrap();
    let api = router(state.clone());
    let token = login(&api, "admin").await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/v1", listener.local_addr().unwrap());
    let mock = axum::Router::new().route(
        "/v1/chat/completions",
        axum::routing::post(|| async {
            axum::Json(json!({"choices":[{"message":{"content":"Durable synthetic title"}}]}))
        }),
    );
    let server = tokio::spawn(async move {
        axum::serve(listener, mock).await.unwrap();
    });
    req(&api,"PUT","/api/v1/providers",&token,json!({"id":"title-llm","kind":"summary","protocol":"openai","base_url":url,"model":"fixture","idle_seconds":0})).await;
    let mut plan = manifest("title-fixture", "Before");
    plan["content"]["summary"] = json!("Keep my existing summary");
    let m = req(&api, "POST", "/api/v1/meetings", &token, plan).await.1;
    let id = m["id"].as_str().unwrap();
    req(
        &api,
        "POST",
        &format!("/api/v1/meetings/{id}/finalize"),
        &token,
        Value::Null,
    )
    .await;
    let queued = req(
        &api,
        "POST",
        &format!("/api/v1/meetings/{id}/jobs"),
        &token,
        json!({"kind":"title","revision":m["revision"]}),
    )
    .await;
    assert_eq!(queued.0, StatusCode::OK);
    assert_eq!(
        req(
            &api,
            "DELETE",
            "/api/v1/providers/title-llm",
            &token,
            Value::Null
        )
        .await
        .0,
        StatusCode::OK
    );
    assert!(meetily_server::processing::run_one(&state).await.unwrap());
    let saved = req(
        &api,
        "GET",
        &format!("/api/v1/meetings/{id}"),
        &token,
        Value::Null,
    )
    .await
    .1;
    assert_eq!(saved["title"], "Durable synthetic title");
    assert_eq!(saved["content"]["summary"], "Keep my existing summary");
    let status = req(
        &api,
        "GET",
        &format!("/api/v1/meetings/{id}/status"),
        &token,
        Value::Null,
    )
    .await
    .1;
    assert_eq!(
        status["actions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["kind"] == "title")
            .unwrap()["state"],
        "done"
    );
    server.abort();
    let _ = server.await;
    state.close().await;
}

#[tokio::test]
async fn group_actions_project_native_owner_fields_and_current_contact_names() {
 let tmp=tempfile::tempdir().unwrap();let state=App::open(&tmp.path().join("test.sqlite3")).await.unwrap();state.bootstrap("admin","synthetic-password".into()).await.unwrap();let api=router(state);let token=login(&api,"admin").await;
 let mut input=manifest("native-owner","Owner test");input["group_name"]=json!("Imported group");input["content"]["metadata"]["contact_exports"]=json!([{"id":"local-person","display_name":"Ari Test","speaker_label":"Ari Test"}]);input["content"]["metadata"]["action_items"]=json!([{"id":"a","text":"Follow up","person_id":"local-person","owner_label":null,"due_text":"Friday","source":"ai","done":0,"edited":1}]);
 let (status,m)=req(&api,"POST","/api/v1/meetings",&token,input).await;assert_eq!(status,StatusCode::OK);
 assert_eq!(req(&api,"POST",&format!("/api/v1/meetings/{}/finalize",m["id"].as_str().unwrap()),&token,Value::Null).await.0,StatusCode::OK);
 let (_,actions)=req(&api,"GET",&format!("/api/v1/actions?group={}",m["group_id"].as_str().unwrap()),&token,Value::Null).await;
 assert_eq!(actions[0]["personName"],"Ari Test");assert_ne!(actions[0]["personId"],"local-person");assert_eq!(actions[0]["dueText"],"Friday");assert_eq!(actions[0]["edited"],true);assert_eq!(actions[0]["done"],false);
}

#[tokio::test]
async fn merge_preserves_server_edits_combines_notes_and_retains_verified_assets() {
 use sha2::{Digest,Sha256};
 let tmp=tempfile::tempdir().unwrap();let path=tmp.path().join("test.sqlite3");let state=App::open(&path).await.unwrap();state.bootstrap("admin","synthetic-password".into()).await.unwrap();let api=router(state);let token=login(&api,"admin").await;
 let mut original=manifest("old-merge","Server meeting");original["content"]["transcripts"][0]["transcript"]=json!("Server edited text");original["content"]["notes"]=json!([{"id":"server-note","text":"Keep"}]);original["assets"]=json!([{"key":"attachment:old","name":"old.txt","kind":"attachment","size":3,"sha256":format!("{:x}",Sha256::digest(b"abc"))}]);
 let (_,old)=req(&api,"POST","/api/v1/meetings",&token,original).await;let oid=old["id"].as_str().unwrap();let asset=old["assets"][0]["id"].as_str().unwrap();
 let db=sqlx::SqlitePool::connect(&format!("sqlite://{}",path.display())).await.unwrap();sqlx::query("UPDATE library_assets SET complete=1,offset=3 WHERE id=?").bind(asset).execute(&db).await.unwrap();tokio::fs::write(tmp.path().join("media").join(asset),b"abc").await.unwrap();
 let (_,old)=req(&api,"POST",&format!("/api/v1/meetings/{oid}/finalize"),&token,Value::Null).await;
 let mut incoming=manifest("migration:merge-case","Local meeting");incoming["content"]["notes"]=json!([{"id":"local-note","text":"Add"}]);incoming["content"]["metadata"]["migration_replace"]=json!({"id":oid,"revision":old["revision"],"merge":true});
 let (status,new)=req(&api,"POST","/api/v1/meetings",&token,incoming).await;assert_eq!(status,StatusCode::OK);let nid=new["id"].as_str().unwrap();
 let (status,merged)=req(&api,"POST",&format!("/api/v1/meetings/{nid}/finalize"),&token,Value::Null).await;assert_eq!(status,StatusCode::OK,"{merged}");assert_eq!(merged["content"]["transcripts"][0]["transcript"],"Server edited text");assert_eq!(merged["content"]["notes"].as_array().unwrap().len(),2);assert_eq!(merged["assets"].as_array().unwrap().len(),1);
 let clone=merged["assets"][0]["id"].as_str().unwrap();assert_eq!(tokio::fs::read(tmp.path().join("media").join(clone)).await.unwrap(),b"abc");assert!(tmp.path().join("media").join(asset).exists());
 let (status,again)=req(&api,"POST",&format!("/api/v1/meetings/{nid}/finalize"),&token,Value::Null).await;assert_eq!(status,StatusCode::OK);assert_eq!(again["assets"].as_array().unwrap().len(),1);
}

#[tokio::test]
async fn verified_group_upload_survives_optional_index_admission_failure_and_can_retry() {
 use sha2::{Digest,Sha256};
 let tmp=tempfile::tempdir().unwrap();let path=tmp.path().join("test.sqlite3");let state=App::open(&path).await.unwrap();state.bootstrap("admin","synthetic-password".into()).await.unwrap();let api=router(state);let token=login(&api,"admin").await;
 let (_,g)=req(&api,"POST","/api/v1/groups",&token,json!({"name":"Group fixture"})).await;
 let (_,a)=req(&api,"POST",&format!("/api/v1/groups/{}/assets",g["id"].as_str().unwrap()),&token,json!({"key":"fixture","name":"fixture.txt","kind":"attachment","size":3,"sha256":format!("{:x}",Sha256::digest(b"abc"))})).await;
 let id=a["id"].as_str().unwrap();let db=sqlx::SqlitePool::connect(&format!("sqlite://{}",path.display())).await.unwrap();sqlx::query("UPDATE library_assets SET offset=3 WHERE id=?").bind(id).execute(&db).await.unwrap();tokio::fs::write(tmp.path().join("media").join(format!("{id}.part")),b"abc").await.unwrap();
 sqlx::raw_sql("CREATE TRIGGER fail_optional_index BEFORE INSERT ON attachment_jobs WHEN NEW.state='queued' BEGIN SELECT RAISE(ABORT,'synthetic index admission failure'); END;").execute(&db).await.unwrap();
 let (status,receipt)=req(&api,"POST",&format!("/api/v1/assets/{id}/finalize"),&token,Value::Null).await;assert_eq!(status,StatusCode::OK);assert_eq!(receipt["complete"],true);assert_eq!(receipt["sha256"],a["sha256"]);
 let state:String=sqlx::query_scalar("SELECT state FROM attachment_jobs WHERE asset_id=?").bind(id).fetch_one(&db).await.unwrap();assert_eq!(state,"failed");
 sqlx::query("DROP TRIGGER fail_optional_index").execute(&db).await.unwrap();assert_eq!(req(&api,"POST",&format!("/api/v1/assets/{id}/finalize"),&token,Value::Null).await.0,StatusCode::OK);
 let count:i64=sqlx::query_scalar("SELECT count(*) FROM attachment_jobs WHERE asset_id=? AND state='queued'").bind(id).fetch_one(&db).await.unwrap();assert_eq!(count,1);
}

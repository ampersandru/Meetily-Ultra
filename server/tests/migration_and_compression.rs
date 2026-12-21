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
    assert_eq!(req(&api,"POST",&format!("/api/v1/meetings/{}/finalize",m["id"].as_str().unwrap()),&token,json!({})).await.0,StatusCode::OK);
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

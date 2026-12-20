use axum::{
    body::{to_bytes, Body},
    http::{Request, StatusCode},
    Router,
};
use meetily_server::{router, App};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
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
    let data = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
    (status, serde_json::from_slice(&data).unwrap_or(Value::Null))
}
async fn login(app: &Router, name: &str, password: &str) -> (StatusCode, Value) {
    req(
        app,
        "POST",
        "/api/v1/session",
        "",
        json!({"username":name,"password":password}),
    )
    .await
}

#[tokio::test]
async fn preferences_merge_isolate_validate_and_survive_restart() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("db.sqlite3");
    let state = App::open(&path).await.unwrap();
    state
        .bootstrap("admin", "synthetic-password".into())
        .await
        .unwrap();
    let app = router(state.clone());
    let admin = login(&app, "admin", "synthetic-password").await.1["token"]
        .as_str()
        .unwrap()
        .to_string();
    for name in ["alice", "bob"] {
        assert_eq!(
            req(
                &app,
                "POST",
                "/api/v1/users",
                &admin,
                json!({"username":name,"password":"synthetic-password","role":"member"})
            )
            .await
            .0,
            StatusCode::CREATED
        );
    }
    let alice = login(&app, "alice", "synthetic-password").await.1["token"]
        .as_str()
        .unwrap()
        .to_string();
    let bob = login(&app, "bob", "synthetic-password").await.1["token"]
        .as_str()
        .unwrap()
        .to_string();
    let (a, b) = tokio::join!(
        req(
            &app,
            "PATCH",
            "/api/v1/account-preferences",
            &alice,
            json!({"theme":"vanilla","summaryLanguage":"es"})
        ),
        req(
            &app,
            "PATCH",
            "/api/v1/account-preferences",
            &alice,
            json!({"hideGuest":true,"transcriptScrubbing":false})
        )
    );
    assert_eq!(a.0, StatusCode::OK);
    assert_eq!(b.0, StatusCode::OK);
    let saved = req(
        &app,
        "GET",
        "/api/v1/account-preferences",
        &alice,
        Value::Null,
    )
    .await
    .1;
    assert_eq!(saved["data"]["theme"], "vanilla");
    assert_eq!(saved["data"]["hideGuest"], true);
    assert_eq!(saved["revision"], 2);
    assert_eq!(
        req(
            &app,
            "GET",
            "/api/v1/account-preferences",
            &bob,
            Value::Null
        )
        .await
        .1["data"],
        json!({})
    );
    for invalid in [
        json!({"theme":"unknown"}),
        json!({"hideGuest":"false"}),
        json!({"parakeetGpu":true}),
        json!({"summaryLanguage":"es;bad"}),
    ] {
        assert_eq!(
            req(
                &app,
                "PATCH",
                "/api/v1/account-preferences",
                &alice,
                invalid
            )
            .await
            .0,
            StatusCode::BAD_REQUEST
        );
    }
    let legacy = req(
        &app,
        "PUT",
        "/api/v1/workspace/preferences/profile",
        &alice,
        json!({"revision":2,"data":{"userName":"Alice","leftAligned":true}}),
    )
    .await;
    assert_eq!(legacy.0, StatusCode::OK);
    assert_eq!(legacy.1["data"]["theme"], "vanilla");
    assert_eq!(legacy.1["data"]["summaryLanguage"], "es");
    state.close().await;
    let reopened = App::open(&path).await.unwrap();
    let persisted = req(
        &router(reopened.clone()),
        "GET",
        "/api/v1/account-preferences",
        &alice,
        Value::Null,
    )
    .await;
    assert_eq!(persisted.1["data"]["userName"], "Alice");
    assert_eq!(persisted.1["data"]["hideGuest"], true);
    reopened.close().await;
}
#[tokio::test]
async fn quota_counts_pending_group_and_meeting_reservations_without_deleting_existing_data() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("quota.sqlite3");
    let state = App::open(&path).await.unwrap();
    state
        .bootstrap("admin", "synthetic-password".into())
        .await
        .unwrap();
    let app = router(state.clone());
    let admin = login(&app, "admin", "synthetic-password").await.1["token"]
        .as_str()
        .unwrap()
        .to_string();
    let user = req(
        &app,
        "POST",
        "/api/v1/users",
        &admin,
        json!({"username":"alice","password":"synthetic-password","role":"member"}),
    )
    .await
    .1;
    let id = user["id"].as_str().unwrap();
    let alice = login(&app, "alice", "synthetic-password").await.1["token"]
        .as_str()
        .unwrap()
        .to_string();
    let policy = format!("/api/v1/users/{id}/storage-policy");
    assert_eq!(
        req(&app, "PUT", &policy, &alice, json!({"quota_bytes":40}))
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        req(&app, "PUT", &policy, &admin, json!({"quota_bytes":40}))
            .await
            .1["quota_bytes"],
        40
    );
    let group = req(
        &app,
        "POST",
        "/api/v1/groups",
        &alice,
        json!({"name":"Owned"}),
    )
    .await
    .1;
    let group_path = format!("/api/v1/groups/{}/assets", group["id"].as_str().unwrap());
    let plan = json!({"key":"one","name":"one.txt","kind":"attachment","size":32,"sha256":hex::encode(Sha256::digest([0u8;32]))});
    let asset = req(&app, "POST", &group_path, &alice, plan.clone()).await;
    assert_eq!(asset.0, StatusCode::OK);
    let rejected=req(&app,"POST","/api/v1/meetings",&alice,json!({"recording_id":"too-large","title":"Test","created_at":"2026-12-20","duration_seconds":0,"content":{"transcripts":[],"notes":{},"summary":null,"metadata":{}},"assets":[{"key":"new","name":"new.txt","kind":"attachment","size":9,"sha256":hex::encode(Sha256::digest([0u8;9]))}]})).await;
    assert_eq!(rejected.0, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(
        req(&app, "PUT", &policy, &admin, json!({"quota_bytes":0}))
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(
        req(&app, "POST", &group_path, &alice, plan).await.1["id"],
        asset.1["id"]
    );
    let asset_id = asset.1["id"].as_str().unwrap();
    let partial = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri(format!("/api/v1/assets/{asset_id}/chunks?offset=0"))
                .header("authorization", format!("Bearer {alice}"))
                .body(Body::from(vec![0u8; 16]))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(partial.status(), StatusCode::OK);
    let usage = req(&app, "GET", "/api/v1/storage-usage", &alice, Value::Null)
        .await
        .1;
    assert_eq!(usage["reserved_bytes"], 32);
    assert_eq!(usage["pending_bytes"], 16);
    assert_eq!(usage["quota_bytes"], 0);
    state.close().await;
    let reopened = App::open(&path).await.unwrap();
    let api = router(reopened.clone());
    let resumed = api
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri(format!("/api/v1/assets/{asset_id}/chunks?offset=16"))
                .header("authorization", format!("Bearer {alice}"))
                .body(Body::from(vec![0u8; 16]))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resumed.status(), StatusCode::OK);
    assert_eq!(
        req(
            &api,
            "POST",
            &format!("/api/v1/assets/{asset_id}/finalize"),
            &alice,
            Value::Null
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        req(&api, "GET", "/api/v1/storage-usage", &alice, Value::Null)
            .await
            .1["uploaded_bytes"],
        32
    );

    assert_eq!(
        req(&api, "GET", &policy, &admin, Value::Null).await.1["quota_bytes"],
        0
    );
    assert_eq!(
        req(&api, "PUT", &policy, &admin, json!({"quota_bytes":null}))
            .await
            .1["quota_bytes"],
        50u64 * 1024 * 1024 * 1024
    );
    req(&api, "PUT", &policy, &admin, json!({"quota_bytes":40})).await;
    let make = |key: &str| json!({"key":key,"name":"new.txt","kind":"attachment","size":8,"sha256":hex::encode(Sha256::digest([0u8;8]))});
    let (a, b) = tokio::join!(
        req(&api, "POST", &group_path, &alice, make("two")),
        req(&api, "POST", &group_path, &alice, make("three"))
    );
    assert!(
        (a.0 == StatusCode::OK && b.0 == StatusCode::PAYLOAD_TOO_LARGE)
            || (b.0 == StatusCode::OK && a.0 == StatusCode::PAYLOAD_TOO_LARGE)
    );
    reopened.close().await;
}

#[tokio::test]
async fn native_client_can_patch_account_preferences_without_exposing_credentials() {
    let tmp = tempfile::tempdir().unwrap();
    let state = App::open(&tmp.path().join("native.sqlite3")).await.unwrap();
    state
        .bootstrap("admin", "synthetic-password".into())
        .await
        .unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}/", listener.local_addr().unwrap());
    let app = router(state.clone());
    let serving = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let client = meetily_server_client::Client::default();
    let connection = client
        .connect(&address, "admin".into(), "synthetic-password".into())
        .await
        .unwrap();
    let scope = meetily_server_client::scope(&connection);
    let result = client
        .request(
            &scope,
            "PATCH",
            "api/v1/account-preferences",
            Some(json!({"theme":"charcoal","hideGuest":true})),
        )
        .await
        .unwrap();
    assert_eq!(result["data"]["theme"], "charcoal");
    assert_eq!(
        client
            .request(&scope, "GET", "api/v1/account-preferences", None)
            .await
            .unwrap()["data"]["hideGuest"],
        true
    );
    assert!(client
        .request(
            "different-account",
            "PATCH",
            "api/v1/account-preferences",
            Some(json!({"theme":"vanilla"}))
        )
        .await
        .is_err());
    client.disconnect().await.unwrap();
    serving.abort();
    state.close().await;
}

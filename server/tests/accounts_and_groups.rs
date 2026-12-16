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
async fn group_attachments_cannot_be_read_written_or_finalized_by_other_users_or_admin() {
    let tmp = tempfile::tempdir().unwrap();
    let state = App::open(&tmp.path().join("db.sqlite3")).await.unwrap();
    state
        .bootstrap("admin", "synthetic-password".into())
        .await
        .unwrap();
    let app = router(state.clone());
    let admin = login(&app, "admin", "synthetic-password").await.1["token"]
        .as_str()
        .unwrap()
        .to_string();
    let alice = req(
        &app,
        "POST",
        "/api/v1/users",
        &admin,
        json!({"username":"alice","password":"synthetic-password","role":"member"}),
    )
    .await
    .1;
    let token = login(&app, "alice", "synthetic-password").await.1["token"]
        .as_str()
        .unwrap()
        .to_owned();
    let group = req(
        &app,
        "POST",
        "/api/v1/groups",
        &token,
        json!({"name":"Private group","owner_id":"admin"}),
    )
    .await
    .1;
    let id = group["id"].as_str().unwrap();
    let update = json!({"name":"Private group","metadata":{"color":"violet","kind":"team","layout":[{"id":"notes"}]}});
    assert_eq!(
        req(
            &app,
            "PUT",
            &format!("/api/v1/groups/{id}"),
            &admin,
            update.clone()
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        req(
            &app,
            "PUT",
            &format!("/api/v1/groups/{id}"),
            &token,
            update.clone()
        )
        .await
        .1["metadata"],
        update["metadata"]
    );
    assert_eq!(
        req(
            &app,
            "GET",
            &format!("/api/v1/groups/{id}"),
            &token,
            Value::Null
        )
        .await
        .1["metadata"],
        update["metadata"]
    );
    let imported=req(&app,"POST","/api/v1/meetings",&token,json!({"recording_id":"actions-fixture","title":"Private actions","created_at":"2026-12-16","duration_seconds":0,"content":{"metadata":{"action_items":[{"id":"private-item","text":"Synthetic private action","done":false}]}}})).await.1;
    assert!(imported["id"].is_string());
    assert_eq!(
        req(&app, "GET", "/api/v1/actions", &admin, Value::Null)
            .await
            .1,
        json!([])
    );
    assert_eq!(
        req(
            &app,
            "GET",
            "/api/v1/actions?id=private-item",
            &token,
            Value::Null
        )
        .await
        .1[0]["meetingId"],
        imported["id"]
    );
    let plan = json!({"key":"doc","name":"empty.txt","kind":"attachment","size":0,"sha256":hex::encode(Sha256::digest([]))});
    assert_eq!(
        req(
            &app,
            "POST",
            &format!("/api/v1/groups/{id}/assets"),
            &admin,
            plan.clone()
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    let asset = req(
        &app,
        "POST",
        &format!("/api/v1/groups/{id}/assets"),
        &token,
        plan.clone(),
    )
    .await
    .1;
    let asset_id = asset["id"].as_str().unwrap();
    assert_eq!(
        req(&app, "GET", "/api/v1/assets", &admin, Value::Null)
            .await
            .1,
        json!([])
    );
    assert_eq!(
        req(
            &app,
            "GET",
            &format!("/api/v1/assets/{asset_id}"),
            &admin,
            Value::Null
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        req(
            &app,
            "GET",
            &format!("/api/v1/assets/{asset_id}"),
            &token,
            Value::Null
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        req(
            &app,
            "DELETE",
            &format!("/api/v1/groups/{id}"),
            &token,
            Value::Null
        )
        .await
        .0,
        StatusCode::CONFLICT
    );

    assert_eq!(
        req(
            &app,
            "POST",
            &format!("/api/v1/groups/{id}/assets"),
            &token,
            plan
        )
        .await
        .1["id"],
        asset_id
    );
    assert_eq!(
        req(
            &app,
            "POST",
            &format!("/api/v1/assets/{asset_id}/finalize"),
            &admin,
            Value::Null
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        req(
            &app,
            "POST",
            &format!("/api/v1/assets/{asset_id}/finalize"),
            &token,
            Value::Null
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        req(
            &app,
            "GET",
            &format!("/api/v1/groups/{id}"),
            &token,
            Value::Null
        )
        .await
        .1["assets"][0]["complete"],
        true
    );
    assert_eq!(
        req(
            &app,
            "GET",
            &format!("/api/v1/groups/{id}"),
            &admin,
            Value::Null
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        req(
            &app,
            "GET",
            &format!("/api/v1/assets/{asset_id}/content"),
            &admin,
            Value::Null
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    // Administrative password reset revokes the previous user's session.
    let user_id = alice["id"].as_str().unwrap();
    assert_eq!(
        req(
            &app,
            "POST",
            &format!("/api/v1/users/{user_id}/password"),
            &admin,
            json!({"password":"new-synthetic-password"})
        )
        .await
        .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        req(&app, "GET", "/api/v1/me", &token, Value::Null).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        login(&app, "alice", "synthetic-password").await.0,
        StatusCode::UNAUTHORIZED
    );
    let token = login(&app, "alice", "new-synthetic-password").await.1["token"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(
        req(
            &app,
            "POST",
            "/api/v1/me/password",
            &token,
            json!({"current_password":"wrong","password":"another-synthetic-password"})
        )
        .await
        .0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(req(&app,"POST","/api/v1/me/password",&token,json!({"current_password":"new-synthetic-password","password":"another-synthetic-password"})).await.0,StatusCode::NO_CONTENT);
    assert_eq!(
        req(&app, "GET", "/api/v1/me", &token, Value::Null).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        login(&app, "alice", "another-synthetic-password").await.0,
        StatusCode::OK
    );
    state.close().await;
}

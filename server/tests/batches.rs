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
    let bytes = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

#[tokio::test]
async fn batches_are_account_scoped_validate_all_targets_and_keep_empty_libraries_private() {
    let temp = tempfile::tempdir().unwrap();
    let state = App::open(&temp.path().join("batch.sqlite3")).await.unwrap();
    state
        .bootstrap("admin", "synthetic-test-password".into())
        .await
        .unwrap();
    let app = router(state.clone());
    let token = req(
        &app,
        "POST",
        "/api/v1/session",
        "",
        json!({"username":"admin","password":"synthetic-test-password"}),
    )
    .await
    .1["token"]
        .as_str()
        .unwrap()
        .to_owned();
    req(
        &app,
        "POST",
        "/api/v1/users",
        &token,
        json!({"username":"other","password":"synthetic-test-password","role":"member"}),
    )
    .await;
    let other = req(
        &app,
        "POST",
        "/api/v1/session",
        "",
        json!({"username":"other","password":"synthetic-test-password"}),
    )
    .await
    .1["token"]
        .as_str()
        .unwrap()
        .to_owned();
    let meeting=req(&app,"POST","/api/v1/meetings",&token,json!({"recording_id":"test","title":"Test","created_at":"2026-01-01","duration_seconds":1,"content":{"transcripts":[{"text":"Test"}],"notes":{},"summary":null,"metadata":{}}})).await.1;
    let id = meeting["id"].as_str().unwrap();
    req(
        &app,
        "POST",
        &format!("/api/v1/meetings/{id}/finalize"),
        &token,
        Value::Null,
    )
    .await;
    let plan = json!({"meetingIds":[id],"options":{"summary":true,"reindex":true}});
    assert_eq!(
        req(&app, "POST", "/api/v1/batch", &other, plan.clone())
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        req(&app, "POST", "/api/v1/batch", &token, plan).await.0,
        StatusCode::OK
    );
    assert_eq!(
        req(&app, "GET", "/api/v1/batch", &token, Value::Null)
            .await
            .1["entries"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        req(&app, "GET", "/api/v1/batch", &other, Value::Null)
            .await
            .1["entries"],
        json!([])
    );
    assert_eq!(
        req(&app, "POST", "/api/v1/reindex-all", &token, Value::Null)
            .await
            .0,
        StatusCode::CONFLICT
    );
    assert_eq!(
        req(&app, "POST", "/api/v1/reindex-all", &other, Value::Null)
            .await
            .0,
        StatusCode::OK
    );
    // Fresh account with an empty library never receives another account's IDs.
    assert_eq!(
        req(&app, "GET", "/api/v1/batch", &other, Value::Null)
            .await
            .1["entries"],
        json!([])
    );
    // The client uses POST so reverse proxies need not allow DELETE for history.
    assert_eq!(req(&app,"POST","/api/v1/batch/clear",&token,Value::Null).await.0,StatusCode::OK);
    assert_eq!(req(&app,"GET","/api/v1/batch",&token,Value::Null).await.1["entries"].as_array().unwrap().len(),1);
    state.close().await;
}

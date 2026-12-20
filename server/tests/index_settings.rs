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
async fn indexing_preferences_are_shared_revisioned_account_private_and_validated() {
    let temp = tempfile::tempdir().unwrap();
    let app_state = App::open(&temp.path().join("settings.sqlite3"))
        .await
        .unwrap();
    app_state
        .bootstrap("admin", "synthetic-test-password".into())
        .await
        .unwrap();
    let app = router(app_state.clone());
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
    let path = "/api/v1/workspace/preferences/indexing";
    assert_eq!(
        req(
            &app,
            "PUT",
            path,
            &token,
            json!({"revision":0,"data":{"intervalSeconds":0}})
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        req(
            &app,
            "PUT",
            path,
            &token,
            json!({"revision":0,"data":{"gpuDevice":"0;exec"}})
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    let data = json!({"videoEnabled":true,"intervalSeconds":12,"documentEnabled":false,"ocrEnabled":true,"defaultSearchMode":"semantic"});
    assert_eq!(
        req(&app, "PUT", path, &token, json!({"revision":0,"data":data}))
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(
        req(&app, "GET", path, &token, Value::Null).await.1["data"],
        data
    );
    assert_eq!(
        req(&app, "GET", path, &other, Value::Null).await.1["revision"],
        0
    );
    assert_eq!(
        req(&app, "PUT", path, &token, json!({"revision":0,"data":data}))
            .await
            .0,
        StatusCode::CONFLICT
    );
    app_state.close().await;
}

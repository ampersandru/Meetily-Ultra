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
async fn provider_rename_preserves_secret_defaults_and_rejects_collisions() {
    let tmp = tempfile::tempdir().unwrap();
    let state = App::open(&tmp.path().join("db.sqlite3")).await.unwrap();
    state
        .bootstrap("admin", "synthetic-password".into())
        .await
        .unwrap();
    let db = sqlx::SqlitePool::connect(&format!(
        "sqlite://{}",
        tmp.path().join("db.sqlite3").display()
    ))
    .await
    .unwrap();
    let app = router(state.clone());
    let login = req(
        &app,
        "POST",
        "/api/v1/session",
        "",
        json!({"username":"admin","password":"synthetic-password"}),
    )
    .await
    .1;
    let token = login["token"].as_str().unwrap();
    let p = json!({"id":"old","kind":"summary","protocol":"openai","base_url":"http://localhost:1234/v1","model":"demo","api_key":"synthetic-key"});
    assert_eq!(
        req(&app, "PUT", "/api/v1/providers", token, p.clone())
            .await
            .0,
        StatusCode::OK
    );
    let mut edit = p.clone();
    edit["previous_id"] = json!("old");
    edit["id"] = json!("new");
    edit["api_key"] = Value::Null;
    assert_eq!(
        req(&app, "PUT", "/api/v1/providers", token, edit.clone())
            .await
            .0,
        StatusCode::OK
    );
    let raw: String = sqlx::query_scalar("SELECT config FROM model_providers WHERE id='new'")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&raw).unwrap()["api_key"],
        "synthetic-key"
    );
    let selected: String =
        sqlx::query_scalar("SELECT provider_id FROM model_defaults WHERE kind='summary'")
            .fetch_one(&db)
            .await
            .unwrap();
    assert_eq!(selected, "new");
    assert_eq!(
        req(&app, "GET", "/api/v1/providers", token, Value::Null)
            .await
            .1
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        req(&app, "PUT", "/api/v1/providers", token, p.clone())
            .await
            .0,
        StatusCode::OK
    );
    edit["previous_id"] = json!("old");
    assert_eq!(
        req(&app, "PUT", "/api/v1/providers", token, edit.clone())
            .await
            .0,
        StatusCode::CONFLICT
    );
    edit["previous_id"] = json!("new");
    edit["id"] = json!("changed");
    edit["base_url"] = json!("http://localhost:4321/v1");
    assert_eq!(
        req(&app, "PUT", "/api/v1/providers", token, edit).await.0,
        StatusCode::OK
    );
    let raw: String = sqlx::query_scalar("SELECT config FROM model_providers WHERE id='changed'")
        .fetch_one(&db)
        .await
        .unwrap();
    assert!(serde_json::from_str::<Value>(&raw).unwrap()["api_key"].is_null());
}
#[tokio::test]
async fn delete_account_hides_revokes_blocks_reenable_and_preserves_identity() {
    let tmp = tempfile::tempdir().unwrap();
    let state = App::open(&tmp.path().join("db.sqlite3")).await.unwrap();
    state
        .bootstrap("admin", "synthetic-password".into())
        .await
        .unwrap();
    let db = sqlx::SqlitePool::connect(&format!(
        "sqlite://{}",
        tmp.path().join("db.sqlite3").display()
    ))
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
    let u = req(
        &app,
        "POST",
        "/api/v1/users",
        &token,
        json!({"username":"alice","password":"synthetic-password","role":"member"}),
    )
    .await
    .1;
    let id = u["id"].as_str().unwrap();
    let alice = req(
        &app,
        "POST",
        "/api/v1/session",
        "",
        json!({"username":"alice","password":"synthetic-password"}),
    )
    .await
    .1["token"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(
        req(
            &app,
            "DELETE",
            &format!("/api/v1/users/{id}"),
            &alice,
            Value::Null
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    let admin = req(&app, "GET", "/api/v1/me", &token, Value::Null).await.1;
    assert_eq!(
        req(
            &app,
            "DELETE",
            &format!("/api/v1/users/{}", admin["id"].as_str().unwrap()),
            &token,
            Value::Null
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        req(
            &app,
            "DELETE",
            &format!("/api/v1/users/{id}"),
            &token,
            Value::Null
        )
        .await
        .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        req(&app, "GET", "/api/v1/me", &alice, Value::Null).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        req(
            &app,
            "POST",
            &format!("/api/v1/users/{id}/enable"),
            &token,
            Value::Null
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    let users = req(&app, "GET", "/api/v1/users", &token, Value::Null)
        .await
        .1;
    assert_eq!(users.as_array().unwrap().len(), 1);
    let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM users WHERE id=?)")
        .bind(id)
        .fetch_one(&db)
        .await
        .unwrap();
    assert!(exists);
}

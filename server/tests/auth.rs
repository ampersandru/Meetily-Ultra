use axum::{
    body::{to_bytes, Body},
    http::{Request, StatusCode},
    Router,
};
use meetily_server::{router, App};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sqlx::Row;
use tower::ServiceExt;

const PASSWORD: &str = "test-only-secret-12345";

async fn request(
    app: &Router,
    method: &str,
    path: &str,
    token: Option<&str>,
    body: Value,
) -> (StatusCode, Value) {
    let mut req = Request::builder()
        .method(method)
        .uri(path)
        .header("content-type", "application/json");
    if let Some(token) = token {
        req = req.header("authorization", format!("Bearer {token}"));
    }
    let response = app
        .clone()
        .oneshot(req.body(Body::from(body.to_string())).unwrap())
        .await
        .unwrap();
    assert_eq!(response.headers()["cache-control"], "no-store");
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 32 * 1024).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}
async fn setup() -> (tempfile::TempDir, App, Router) {
    let dir = tempfile::tempdir().unwrap();
    let state = App::open(&dir.path().join("test.sqlite3")).await.unwrap();
    state.bootstrap("Admin", PASSWORD.into()).await.unwrap();
    let app = router(state.clone());
    (dir, state, app)
}
async fn login(app: &Router, name: &str) -> Value {
    let (status, result) = request(
        app,
        "POST",
        "/api/v1/session",
        None,
        json!({"username":name,"password":PASSWORD}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{result}");
    result
}
async fn add(app: &Router, token: &str, name: &str) -> Value {
    let (status, result) = request(
        app,
        "POST",
        "/api/v1/users",
        Some(token),
        json!({"username":name,"password":PASSWORD,"role":"member"}),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{result}");
    result
}

#[tokio::test]
async fn multi_user_login_scopes_and_admin_permissions() {
    let (_dir, state, app) = setup().await;
    assert_eq!(
        request(&app, "GET", "/api/v1/me", None, Value::Null)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        request(&app, "GET", "/api/v1/capabilities", None, Value::Null)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    let admin = login(&app, " ADMIN ").await;
    let token = admin["token"].as_str().unwrap();
    let alice = add(&app, token, "Alice").await;
    let bob = add(&app, token, "Bob").await;
    assert!(alice.get("password_hash").is_none());
    let a = login(&app, "alice").await;
    let b = login(&app, "bob").await;
    assert_eq!(a["user"]["id"], alice["id"]);
    assert_eq!(b["user"]["id"], bob["id"]);
    let at = a["token"].as_str().unwrap();
    let bt = b["token"].as_str().unwrap();
    let ac = request(&app, "GET", "/api/v1/capabilities", Some(at), Value::Null)
        .await
        .1;
    let bc = request(&app, "GET", "/api/v1/capabilities", Some(bt), Value::Null)
        .await
        .1;
    assert_ne!(ac["library_scope"], bc["library_scope"]);
    assert_eq!(ac["features"]["remote_library"], false);
    for method in ["GET", "POST"] {
        assert_eq!(
            request(
                &app,
                method,
                "/api/v1/users",
                Some(at),
                json!({"username":"eve","password":PASSWORD,"role":"admin"})
            )
            .await
            .0,
            StatusCode::FORBIDDEN
        );
    }
    assert_eq!(
        request(&app, "GET", "/api/v1/users", Some(token), Value::Null)
            .await
            .1
            .as_array()
            .unwrap()
            .len(),
        3
    );
    assert_eq!(
        request(
            &app,
            "POST",
            "/api/v1/users",
            Some(token),
            json!({"username":"ALICE","password":PASSWORD,"role":"member"})
        )
        .await
        .0,
        StatusCode::CONFLICT
    );
    let path = format!("/api/v1/users/{}/disable", bob["id"].as_str().unwrap());
    assert_eq!(
        request(&app, "POST", &path, Some(at), Value::Null).await.0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        request(&app, "POST", &path, Some(token), Value::Null)
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        request(&app, "GET", "/api/v1/me", Some(bt), Value::Null)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        request(
            &app,
            "POST",
            "/api/v1/session",
            None,
            json!({"username":"bob","password":PASSWORD})
        )
        .await
        .0,
        StatusCode::UNAUTHORIZED
    );
    let own = format!(
        "/api/v1/users/{}/disable",
        admin["user"]["id"].as_str().unwrap()
    );
    assert_eq!(
        request(&app, "POST", &own, Some(token), Value::Null)
            .await
            .0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        request(&app, "DELETE", "/api/v1/session", Some(at), Value::Null)
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        request(&app, "GET", "/api/v1/me", Some(at), Value::Null)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    state.close().await;
}

#[tokio::test]
async fn credentials_and_sessions_are_hashed_persistent_expiring_and_bounded() {
    let (dir, state, app) = setup().await;
    let first = login(&app, "admin").await;
    let old = first["token"].as_str().unwrap().to_owned();
    state.close().await;
    drop(app);
    let path = dir.path().join("test.sqlite3");
    let state = App::open(&path).await.unwrap();
    // Re-running bootstrap cannot create a second administrator or reset a password.
    state
        .bootstrap("another-admin", "different-test-secret".into())
        .await
        .unwrap();
    let app = router(state.clone());
    assert_eq!(
        request(&app, "GET", "/api/v1/me", Some(&old), Value::Null)
            .await
            .0,
        StatusCode::OK
    );
    let db =
        sqlx::SqlitePool::connect_with(sqlx::sqlite::SqliteConnectOptions::new().filename(&path))
            .await
            .unwrap();
    let hash: String = sqlx::query_scalar("SELECT password_hash FROM users")
        .fetch_one(&db)
        .await
        .unwrap();
    assert!(hash.starts_with("$argon2id$"));
    assert!(!hash.contains(PASSWORD));
    let digest: String = sqlx::query_scalar("SELECT token_hash FROM sessions")
        .fetch_one(&db)
        .await
        .unwrap();
    assert_ne!(digest, old);
    assert_eq!(digest, hex::encode(Sha256::digest(old.as_bytes())));
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM users")
            .fetch_one(&db)
            .await
            .unwrap(),
        1
    );
    sqlx::query("UPDATE sessions SET expires_at = 0")
        .execute(&db)
        .await
        .unwrap();
    assert_eq!(
        request(&app, "GET", "/api/v1/me", Some(&old), Value::Null)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    for _ in 0..12 {
        login(&app, "admin").await;
    }
    let rows = sqlx::query("SELECT token_hash FROM sessions")
        .fetch_all(&db)
        .await
        .unwrap();
    assert_eq!(rows.len(), 10);
    assert!(rows
        .iter()
        .all(|r| r.get::<String, _>("token_hash") != digest));
    db.close().await;
    state.close().await;
}

#[tokio::test]
async fn invalid_logins_validation_and_request_limits() {
    let (_dir, state, app) = setup().await;
    let invalid = request(
        &app,
        "POST",
        "/api/v1/session",
        None,
        json!({"username":"admin","password":"wrong"}),
    )
    .await;
    let missing = request(
        &app,
        "POST",
        "/api/v1/session",
        None,
        json!({"username":"missing","password":"wrong"}),
    )
    .await;
    assert_eq!(invalid, missing);
    let admin = login(&app, "admin").await;
    let token = admin["token"].as_str().unwrap();
    for input in [
        json!({"username":"../escape","password":PASSWORD,"role":"member"}),
        json!({"username":"valid","password":"short","role":"member"}),
        json!({"username":"valid","password":PASSWORD,"role":"owner"}),
    ] {
        assert_eq!(
            request(&app, "POST", "/api/v1/users", Some(token), input)
                .await
                .0,
            StatusCode::BAD_REQUEST
        );
    }
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/session")
                .header("content-type", "application/json")
                .body(Body::from("x".repeat(17 * 1024)))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    for _ in 0..27 {
        // Oversized passwords consume the rate budget without doing costly hashes.
        assert_eq!(
            request(
                &app,
                "POST",
                "/api/v1/session",
                None,
                json!({"username":"admin","password":"x".repeat(1025)})
            )
            .await
            .0,
            StatusCode::UNAUTHORIZED
        );
    }
    assert_eq!(
        request(
            &app,
            "POST",
            "/api/v1/session",
            None,
            json!({"username":"admin","password":PASSWORD})
        )
        .await
        .0,
        StatusCode::TOO_MANY_REQUESTS
    );
    state.close().await;
}

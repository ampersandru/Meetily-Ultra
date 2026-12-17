use meetily_server::{router, App};
use meetily_server_client::Client;

#[tokio::test]
async fn native_client_signs_in_manages_users_and_revokes_sessions_over_http() {
    let dir = tempfile::tempdir().unwrap();
    let state = App::open(&dir.path().join("test.sqlite3")).await.unwrap();
    state
        .bootstrap("admin", "test-admin-secret-1234".into())
        .await
        .unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let app = router(state.clone());
    let server = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    let admin = Client::default();
    assert!(admin.status().await.unwrap().is_none());
    assert!(admin
        .connect(&address, "admin".into(), "wrong".into())
        .await
        .is_err());
    let session = admin
        .connect(&address, "admin".into(), "test-admin-secret-1234".into())
        .await
        .unwrap();
    assert!(session.capabilities.features.user_admin);
    // Public metadata has no token or password, including in its debug representation.
    let public = serde_json::to_string(&session).unwrap();
    assert!(!public.contains("token"));
    assert!(!public.contains("password"));
    let alice = admin
        .create_user(
            "alice".into(),
            "test-alice-secret-1234".into(),
            "member".into(),
        )
        .await
        .unwrap();
    let member = Client::default();
    let other = member
        .connect(&address, "alice".into(), "test-alice-secret-1234".into())
        .await
        .unwrap();
    assert_ne!(
        other.capabilities.library_scope,
        session.capabilities.library_scope
    );
    assert!(!other.capabilities.features.user_admin);
    assert!(member.users().await.is_err());
    assert!(member
        .create_user(
            "evil".into(),
            "test-evil-secret-1234".into(),
            "admin".into()
        )
        .await
        .is_err());
    assert_eq!(admin.users().await.unwrap().len(), 2);
    admin.disable_user(alice.id).await.unwrap();
    assert!(member.status().await.unwrap().is_none());
    admin.disconnect().await.unwrap();
    assert!(admin.status().await.unwrap().is_none());
    server.abort();
    let _ = server.await;
    state.close().await;
}

#[tokio::test]
async fn client_does_not_follow_login_redirects() {
    use axum::{routing::post, Router};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        axum::serve(
            listener,
            Router::new().route(
                "/api/v1/session",
                post(|| async {
                    axum::response::Redirect::temporary("https://untrusted.invalid/stolen")
                }),
            ),
        )
        .await
        .unwrap();
    });
    let error = Client::default()
        .connect(&address, "admin".into(), "test-only-password".into())
        .await
        .unwrap_err();
    assert_eq!(error, "Server request failed (HTTP 307).");
    server.abort();
    let _ = server.await;
}

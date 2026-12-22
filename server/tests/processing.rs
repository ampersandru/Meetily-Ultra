use axum::{
    body::{to_bytes, Body},
    http::{Request, StatusCode},
    routing::post,
    Json, Router,
};
use meetily_server::{processing::run_one, router, App};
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
async fn processing_uses_selected_endpoint_retains_revisions_and_never_overwrites_newer_edits() {
    let entered = std::sync::Arc::new(tokio::sync::Notify::new());
    let release = std::sync::Arc::new(tokio::sync::Notify::new());
    let provider = Router::new().route(
        "/v1/chat/completions",
        post({
            let entered = entered.clone();
            let release = release.clone();
            move || {
                let entered = entered.clone();
                let release = release.clone();
                async move {
                    entered.notify_one();
                    release.notified().await;
                    Json(json!({"choices":[{"message":{"content":"Synthetic summary"}}]}))
                }
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}/v1", listener.local_addr().unwrap());
    let provider = tokio::spawn(async move { axum::serve(listener, provider).await.unwrap() });
    let temp = tempfile::tempdir().unwrap();
    let state = App::open(&temp.path().join("server.sqlite3"))
        .await
        .unwrap();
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
    let p = json!({"id":"summary","kind":"summary","protocol":"openai","base_url":address,"model":"fake-model","api_key":"test-only-key","idle_seconds":0});
    assert_eq!(
        req(&app, "PUT", "/api/v1/providers", &token, p).await.0,
        StatusCode::OK
    );
    assert!(!req(&app, "GET", "/api/v1/providers", &token, Value::Null)
        .await
        .1
        .to_string()
        .contains("test-only-key"));
    req(
        &app,
        "POST",
        "/api/v1/users",
        &token,
        json!({"username":"member","password":"synthetic-test-password","role":"member"}),
    )
    .await;
    let member = req(
        &app,
        "POST",
        "/api/v1/session",
        "",
        json!({"username":"member","password":"synthetic-test-password"}),
    )
    .await
    .1["token"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(
        req(&app, "GET", "/api/v1/model-settings", &member, Value::Null)
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(
        req(&app, "GET", "/api/v1/providers", &member, Value::Null)
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    let public = req(&app, "GET", "/api/v1/model-settings", &token, Value::Null).await;
    assert_eq!(public.0, StatusCode::OK);
    assert_eq!(public.1["summary"]["model"], "fake-model");
    assert!(!public.1.to_string().contains("test-only-key"));
    assert!(!public.1.to_string().contains("base_url"));
    assert_eq!(
        req(&app, "GET", "/api/v1/model-settings", "", Value::Null)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    let content = json!({"transcripts":[{"id":"original","text":"Synthetic words","speaker":"You + Speaker 1","audio_start_time":1.25,"words":[{"wordID":"a","startTime":1250,"endTime":1500}]}],"notes":{"markdown":"private notes"},"summary":"old summary","metadata":{"source":"microphone"}});
    let meeting=req(&app,"POST","/api/v1/meetings",&token,json!({"recording_id":"one","title":"Fixture","created_at":"2026-12-15","duration_seconds":4.0,"content":content})).await.1;
    let id = meeting["id"].as_str().unwrap();
    let detail = format!("/api/v1/meetings/{id}");
    req(
        &app,
        "POST",
        &format!("{detail}/finalize"),
        &token,
        Value::Null,
    )
    .await;
    assert_eq!(
        req(
            &app,
            "POST",
            &format!("{detail}/jobs"),
            &token,
            json!({"kind":"summary"})
        )
        .await
        .0,
        StatusCode::OK
    );
    let work = tokio::spawn({
        let state = state.clone();
        async move {
            run_one(&state).await.unwrap();
        }
    });
    entered.notified().await;
    release.notify_one();
    work.await.unwrap();
    let result = req(&app, "GET", &detail, &token, Value::Null).await.1;
    assert_eq!(result["content"]["summary"], "Synthetic summary");
    assert_eq!(result["content"]["transcripts"], content["transcripts"]);
    assert_eq!(result["content"]["notes"], content["notes"]);
    assert_eq!(
        req(
            &app,
            "GET",
            &format!("{detail}/revisions"),
            &token,
            Value::Null
        )
        .await
        .1[0]["revision"],
        1
    );
    req(
        &app,
        "POST",
        &format!("{detail}/jobs"),
        &token,
        json!({"kind":"summary"}),
    )
    .await;
    let work = tokio::spawn({
        let state = state.clone();
        async move {
            run_one(&state).await.unwrap();
        }
    });
    entered.notified().await;
    let mut edited = result["content"].clone();
    edited["notes"] = json!({"markdown":"newer user edit"});
    assert_eq!(
        req(
            &app,
            "PUT",
            &detail,
            &token,
            json!({"revision":result["revision"],"title":"Edited","group_id":null,"content":edited})
        )
        .await
        .0,
        StatusCode::OK
    );
    release.notify_one();
    work.await.unwrap();
    let result = req(&app, "GET", &detail, &token, Value::Null).await.1;
    assert_eq!(result["content"], edited);
    let jobs = req(&app, "GET", "/api/v1/jobs", &token, Value::Null)
        .await
        .1;
    assert!(jobs
        .as_array()
        .unwrap()
        .iter()
        .any(|j| j["error"] == "meeting_changed_during_processing"));
    assert_eq!(
        req(
            &app,
            "PUT",
            &format!("{detail}/restore"),
            &token,
            json!({"revision":1,"current_revision":result["revision"]})
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        req(&app, "GET", &detail, &token, Value::Null).await.1["content"],
        content
    );
    provider.abort();
    let _ = provider.await;
    state.close().await;
}

#[tokio::test]
async fn remote_live_is_bounded_and_uses_real_http_wav_contract() {
    let provider = Router::new().route(
        "/v1/audio/transcriptions",
        post(|body: axum::body::Bytes| async move {
            assert!(body.windows(4).any(|b| b == b"RIFF"));
            Json(json!({"text":"Synthetic remote caption"}))
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}/v1", listener.local_addr().unwrap());
    let provider = tokio::spawn(async move { axum::serve(listener, provider).await.unwrap() });
    let temp = tempfile::tempdir().unwrap();
    let state = App::open(&temp.path().join("server.sqlite3"))
        .await
        .unwrap();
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
    assert_eq!(req(&app,"PUT","/api/v1/providers",&token,json!({"id":"stt","kind":"stt","protocol":"openai","base_url":address,"model":"synthetic","idle_seconds":0})).await.0,StatusCode::OK);
    assert_eq!(req(&app,"PUT","/api/v1/providers",&token,json!({"id":"other-stt","kind":"stt","protocol":"openai","base_url":"http://127.0.0.1:1/v1","model":"different","idle_seconds":0})).await.0,StatusCode::OK);
    assert_eq!(req(&app,"PUT","/api/v1/workspace/preferences/stt-routing",&token,json!({"revision":0,"data":{"live":"stt","post":"other-stt"}})).await.0,StatusCode::OK);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let client = meetily_server_client::Client::default();
    client
        .connect(&address, "admin".into(), "synthetic-test-password".into())
        .await
        .unwrap();
    let identity = client.identity().await.unwrap();
    let text = client
        .transcribe_live(&identity, &vec![0.0; 31 * 16000])
        .await
        .unwrap();
    assert_eq!(text, "Synthetic remote caption Synthetic remote caption");
    let explicit=client.transcribe_live_with_provider(&identity,&vec![0.0;16000],Some("stt")).await.unwrap();assert_eq!(explicit,"Synthetic remote caption");
    assert!(client.transcribe_live_with_provider(&identity,&vec![0.0;16000],Some("other-stt")).await.is_err(),"A selected failing endpoint must not fall back to the account live model");
    server.abort();
    provider.abort();
    let _ = server.await;
    let _ = provider.await;
    state.close().await;
}

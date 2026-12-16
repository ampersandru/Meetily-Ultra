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
async fn workspace_records_are_private_revisioned_and_mcp_tokens_cannot_call_general_apis() {
    let temp = tempfile::tempdir().unwrap();
    let state = App::open(&temp.path().join("workspace.sqlite3"))
        .await
        .unwrap();
    state
        .bootstrap("admin", "synthetic-private-password".into())
        .await
        .unwrap();
    let app = router(state.clone());
    let admin = req(
        &app,
        "POST",
        "/api/v1/session",
        "",
        json!({"username":"admin","password":"synthetic-private-password"}),
    )
    .await
    .1["token"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        req(
            &app,
            "POST",
            "/api/v1/users",
            &admin,
            json!({"username":"member","password":"synthetic-member-password","role":"member"})
        )
        .await
        .0,
        StatusCode::CREATED
    );
    let member = req(
        &app,
        "POST",
        "/api/v1/session",
        "",
        json!({"username":"member","password":"synthetic-member-password","remember":true}),
    )
    .await
    .1["token"]
        .as_str()
        .unwrap()
        .to_string();
    let path = "/api/v1/workspace/contacts/contact-1";
    assert_eq!(req(&app,"PUT",path,&member,json!({"revision":0,"data":{"displayName":"Private member contact","notes":"Never used as AI evidence"}})).await.0,StatusCode::OK);
    assert_eq!(
        req(&app, "GET", path, &admin, Value::Null).await.1["data"],
        Value::Null
    );
    assert_eq!(
        req(
            &app,
            "PUT",
            path,
            &member,
            json!({"revision":0,"data":{"displayName":"stale write"}})
        )
        .await
        .0,
        StatusCode::CONFLICT
    );
    assert_eq!(
        req(&app, "GET", path, &member, Value::Null).await.1["data"]["displayName"],
        "Private member contact"
    );
    req(
        &app,
        "PUT",
        "/api/v1/workspace/contacts/contact-2",
        &member,
        json!({"revision":0,"data":{"displayName":"Target contact","notes":"Target notes"}}),
    )
    .await;
    assert_eq!(
        req(
            &app,
            "POST",
            "/api/v1/contacts/merge",
            &member,
            json!({"sourceId":"contact-1","targetId":"contact-2"})
        )
        .await
        .0,
        StatusCode::OK
    );
    assert!(req(
        &app,
        "GET",
        "/api/v1/workspace/contacts/contact-2",
        &member,
        Value::Null
    )
    .await
    .1["data"]["notes"]
        .as_str()
        .unwrap()
        .contains("Never used as AI evidence"));
    let answer = req(
        &app,
        "POST",
        "/api/v1/ask",
        &member,
        json!({"question":"What are the private contact notes?","personId":"contact-2"}),
    )
    .await
    .1;
    assert_eq!(answer["sources"], json!([]));
    let token = req(
        &app,
        "POST",
        "/api/v1/integrations/token",
        &member,
        Value::Null,
    )
    .await
    .1["token"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        req(&app, "GET", "/api/v1/me", &token, Value::Null).await.0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        req(
            &app,
            "POST",
            "/api/v1/mcp",
            &token,
            json!({"jsonrpc":"2.0","id":1,"method":"tools/list"})
        )
        .await
        .1["result"]["tools"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        req(
            &app,
            "POST",
            "/api/v1/mcp",
            &token,
            json!({"jsonrpc":"2.0","method":"notifications/initialized"})
        )
        .await
        .0,
        StatusCode::ACCEPTED
    );
    let batch=req(&app,"POST","/api/v1/mcp",&token,json!([{"jsonrpc":"2.0","id":3,"method":"ping"},{"jsonrpc":"2.0","method":"notifications/initialized"}])).await;
    assert_eq!(batch.1.as_array().unwrap().len(), 1);
    req(
        &app,
        "DELETE",
        "/api/v1/integrations/token",
        &member,
        Value::Null,
    )
    .await;
    assert_eq!(
        req(
            &app,
            "POST",
            "/api/v1/mcp",
            &token,
            json!({"jsonrpc":"2.0","id":2,"method":"ping"})
        )
        .await
        .0,
        StatusCode::UNAUTHORIZED
    );
    state.close().await;
}
#[tokio::test]
async fn finalizing_local_transcription_queues_one_server_summary_and_accepts_internal_sidecars() {
    let temp = tempfile::tempdir().unwrap();
    let state = App::open(&temp.path().join("handoff.sqlite3"))
        .await
        .unwrap();
    state
        .bootstrap("admin", "synthetic-private-password".into())
        .await
        .unwrap();
    let app = router(state.clone());
    let token = req(
        &app,
        "POST",
        "/api/v1/session",
        "",
        json!({"username":"admin","password":"synthetic-private-password"}),
    )
    .await
    .1["token"]
        .as_str()
        .unwrap()
        .to_string();
    req(&app,"PUT","/api/v1/providers",&token,json!({"id":"summary","kind":"summary","protocol":"openai","base_url":"http://127.0.0.1:9/v1","model":"synthetic-no-network-call"})).await;
    let meeting=req(&app,"POST","/api/v1/meetings",&token,json!({"recording_id":"desktop:local-fixture","title":"Fixture","created_at":"2026-12-16","duration_seconds":2.0,"content":{"transcripts":[{"id":"t","text":"Generated fixture text","source":"microphone"}],"metadata":{"remote_summary":true,"remote_post":false}}})).await.1;
    let path = format!(
        "/api/v1/meetings/{}/finalize",
        meeting["id"].as_str().unwrap()
    );
    for _ in 0..2 {
        assert_eq!(
            req(&app, "POST", &path, &token, Value::Null).await.0,
            StatusCode::OK
        );
    }
    let jobs = req(&app, "GET", "/api/v1/jobs", &token, Value::Null)
        .await
        .1;
    assert_eq!(
        jobs.as_array()
            .unwrap()
            .iter()
            .filter(|job| job["kind"] == "summary")
            .count(),
        1
    );
    let imported=req(&app,"POST","/api/v1/meetings",&token,json!({"recording_id":"desktop:sidecar-fixture","title":"Sidecar","created_at":"2026-12-16","duration_seconds":0.0,"content":{},"assets":[{"key":"metadata.json","name":"metadata.json","kind":"recording_metadata","size":0,"sha256":"e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"}]})).await;
    assert_eq!(imported.0, StatusCode::OK);
    state.close().await;
}

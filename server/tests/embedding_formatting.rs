use axum::{
    body::{to_bytes, Body},
    http::{Request, StatusCode},
    routing::post,
    Json, Router,
};
use meetily_server::{router, App};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::sync::{Arc, Mutex};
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
async fn embeddinggemma_formats_documents_and_queries_with_versioned_identity_while_generic_stays_raw() {
    let recorded_inputs: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let recorded_clone = recorded_inputs.clone();

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}/v1", listener.local_addr().unwrap());
    let provider = Router::new().route(
        "/v1/embeddings",
        post(move |Json(body): Json<Value>| {
            let log = recorded_clone.clone();
            async move {
                let inputs = body["input"]
                    .as_array()
                    .cloned()
                    .unwrap_or_else(|| vec![body["input"].clone()]);
                {
                    let mut guard = log.lock().unwrap();
                    for item in &inputs {
                        if let Some(s) = item.as_str() {
                            guard.push(s.to_string());
                        }
                    }
                }
                let data = inputs
                    .iter()
                    .enumerate()
                    .map(|(i, _)| json!({"index": i, "embedding": [1.0, 0.0]}))
                    .collect::<Vec<_>>();
                Json(json!({"data": data}))
            }
        }),
    );
    let handle = tokio::spawn(async move { axum::serve(listener, provider).await.unwrap() });

    let temp = tempfile::tempdir().unwrap();
    let state = App::open(&temp.path().join("embed_fmt.sqlite3"))
        .await
        .unwrap();
    state
        .bootstrap("admin", "synthetic-password".into())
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

    // Invalid input_format option is rejected.
    assert_eq!(
        req(
            &app,
            "PUT",
            "/api/v1/providers",
            &token,
            json!({"id":"embed","kind":"embed","protocol":"openai","base_url":address,"model":"embeddinggemma2","options":{"input_format":"invalid"}}),
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );

    // 1. Auto-detected EmbeddingGemma model formats documents & queries and versions identity.
    assert_eq!(
        req(
            &app,
            "PUT",
            "/api/v1/providers",
            &token,
            json!({"id":"embed","kind":"embed","protocol":"openai","base_url":address,"model":"embeddinggemma2"}),
        )
        .await
        .0,
        StatusCode::OK
    );

    let m = req(
        &app,
        "POST",
        "/api/v1/meetings",
        &token,
        json!({
            "recording_id": "gemma-1",
            "title": "Architecture Review",
            "created_at": "2026-12-17",
            "duration_seconds": 10.0,
            "content": {
                "transcripts": [
                    {"id": "t1", "text": "We migrated the storage engine.", "speaker": "You", "audio_start_time": 1.5}
                ]
            }
        }),
    )
    .await
    .1;
    let mid = m["id"].as_str().unwrap();
    assert_eq!(
        req(&app, "POST", &format!("/api/v1/meetings/{mid}/finalize"), &token, Value::Null)
            .await
            .0,
        StatusCode::OK
    );
    let current = req(&app, "GET", &format!("/api/v1/meetings/{mid}"), &token, Value::Null)
        .await
        .1;
    assert_eq!(
        req(
            &app,
            "POST",
            &format!("/api/v1/meetings/{mid}/jobs"),
            &token,
            json!({"kind":"embed","revision":current["revision"]}),
        )
        .await
        .0,
        StatusCode::OK
    );
    assert!(meetily_server::processing::run_one(&state).await.unwrap());

    let after_embed = req(&app, "GET", &format!("/api/v1/meetings/{mid}"), &token, Value::Null)
        .await
        .1;
    let emb = &after_embed["content"]["metadata"]["embedding"];
    assert_eq!(emb["input_format"], "embeddinggemma");
    assert_eq!(
        emb["passages"][0]["text"],
        "We migrated the storage engine."
    );
    let expected_gemma_identity = hex::encode(Sha256::digest(
        format!("openai|{address}|embeddinggemma2|input_format:embeddinggemma:v1").as_bytes(),
    ));
    let raw_gemma_identity = hex::encode(Sha256::digest(
        format!("openai|{address}|embeddinggemma2").as_bytes(),
    ));
    assert_eq!(emb["model_identity"], expected_gemma_identity);
    let stats=req(&app,"GET","/api/v1/index-stats",&token,Value::Null).await;
    assert_eq!(stats.0,StatusCode::OK);assert_eq!(stats.1["indexedMeetings"],1);assert_eq!(stats.1["totalChunks"],1);

    assert_ne!(emb["model_identity"], raw_gemma_identity);

    let hits = req(
        &app,
        "POST",
        "/api/v1/search",
        &token,
        json!({"query":"storage migration","mode":"semantic"}),
    )
    .await;
    assert_eq!(hits.0, StatusCode::OK);
    assert_eq!(hits.1.as_array().unwrap().len(), 1);

    {
        let log = recorded_inputs.lock().unwrap();
        assert_eq!(
            log[0],
            "title: Architecture Review | text: We migrated the storage engine."
        );
        assert_eq!(log[1], "task: search result | query: storage migration");
    }

    // 2. Generic OpenAI embedding model sends raw strings and preserves legacy identity.
    recorded_inputs.lock().unwrap().clear();
    assert_eq!(
        req(
            &app,
            "PUT",
            "/api/v1/providers",
            &token,
            json!({"id":"embed","kind":"embed","protocol":"openai","base_url":address,"model":"text-embedding-3-small"}),
        )
        .await
        .0,
        StatusCode::OK
    );
    let current2 = req(&app, "GET", &format!("/api/v1/meetings/{mid}"), &token, Value::Null)
        .await
        .1;
    assert_eq!(
        req(
            &app,
            "POST",
            &format!("/api/v1/meetings/{mid}/jobs"),
            &token,
            json!({"kind":"embed","revision":current2["revision"]}),
        )
        .await
        .0,
        StatusCode::OK
    );
    assert!(meetily_server::processing::run_one(&state).await.unwrap());

    let after_generic = req(&app, "GET", &format!("/api/v1/meetings/{mid}"), &token, Value::Null)
        .await
        .1;
    let emb2 = &after_generic["content"]["metadata"]["embedding"];
    assert_eq!(emb2["input_format"], "plain");
    let expected_generic_identity = hex::encode(Sha256::digest(
        format!("openai|{address}|text-embedding-3-small").as_bytes(),
    ));
    assert_eq!(emb2["model_identity"], expected_generic_identity);

    let hits2 = req(
        &app,
        "POST",
        "/api/v1/search",
        &token,
        json!({"query":"storage migration","mode":"semantic"}),
    )
    .await;
    assert_eq!(hits2.0, StatusCode::OK);
    assert_eq!(hits2.1.as_array().unwrap().len(), 1);

    {
        let log = recorded_inputs.lock().unwrap();
        assert_eq!(log[0], "We migrated the storage engine.");
        assert_eq!(log[1], "storage migration");
    }

    // 3. Explicit plain override on embeddinggemma2 sends raw strings.
    recorded_inputs.lock().unwrap().clear();
    assert_eq!(
        req(
            &app,
            "PUT",
            "/api/v1/providers",
            &token,
            json!({"id":"embed","kind":"embed","protocol":"openai","base_url":address,"model":"embeddinggemma2","options":{"input_format":"plain"}}),
        )
        .await
        .0,
        StatusCode::OK
    );
    let _ = req(
        &app,
        "POST",
        "/api/v1/search",
        &token,
        json!({"query":"override check","mode":"semantic"}),
    )
    .await;
    {
        let log = recorded_inputs.lock().unwrap();
        assert_eq!(log[0], "override check");
    }

    handle.abort();
    state.close().await;
}

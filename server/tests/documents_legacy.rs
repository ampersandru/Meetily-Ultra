use axum::{
    body::{to_bytes, Body},
    http::{Request, StatusCode},
    routing::post,
    Json, Router,
};
use meetily_server::{router, App};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};
use tower::ServiceExt;

static LEGACY_DOC_ENV: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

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

async fn upload_and_queue(
    app: &Router,
    token: &str,
    recording_id: &str,
    name: &str,
    data: &[u8],
) -> String {
    let hash = hex::encode(Sha256::digest(data));
    let meeting = req(
        app,
        "POST",
        "/api/v1/meetings",
        token,
        json!({
            "recording_id": recording_id,
            "title": "Legacy Doc Fixture",
            "created_at": "2026-12-17",
            "duration_seconds": 0.0,
            "content": {},
            "assets": [{
                "key": format!("att:{name}"),
                "name": name,
                "kind": "attachment",
                "size": data.len(),
                "sha256": hash
            }]
        }),
    )
    .await
    .1;
    let asset = meeting["assets"][0]["id"].as_str().unwrap().to_owned();
    let put = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri(format!("/api/v1/assets/{asset}/chunks?offset=0"))
                .header("authorization", format!("Bearer {token}"))
                .body(Body::from(data.to_vec()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(put.status(), StatusCode::OK);
    assert_eq!(
        req(
            app,
            "POST",
            &format!("/api/v1/assets/{asset}/finalize"),
            token,
            Value::Null,
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        req(
            app,
            "POST",
            &format!("/api/v1/assets/{asset}/index"),
            token,
            Value::Null,
        )
        .await
        .0,
        StatusCode::OK
    );
    asset
}

fn create_fake_antiword(dir: &std::path::Path, script_name: &str, succeed: bool) -> std::path::PathBuf {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join(script_name);
        let body = if succeed {
            "#!/bin/sh\nprintf 'Synthetic legacy Word contract clause\\n'\n"
        } else {
            "#!/bin/sh\nexit 2\n"
        };
        std::fs::write(&path, body).unwrap();
        let mut perms = std::fs::metadata(&path).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&path, perms).unwrap();
        path
    }
    #[cfg(windows)]
    {
        let path = dir.join(format!("{script_name}.cmd"));
        let body = if succeed {
            "@echo off\r\necho Synthetic legacy Word contract clause\r\n"
        } else {
            "@echo off\r\nexit /b 2\r\n"
        };
        std::fs::write(&path, body).unwrap();
        path
    }
}

#[tokio::test]
async fn legacy_doc_unavailable_uses_original_filename_skips_embedding_and_keeps_keyword_search() {
    let _guard = LEGACY_DOC_ENV.lock().await;
    let embed_calls = Arc::new(AtomicUsize::new(0));
    let embed_calls_clone = embed_calls.clone();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}/v1", listener.local_addr().unwrap());
    let provider = Router::new().route(
        "/v1/embeddings",
        post(move |Json(body): Json<Value>| {
            let counter = embed_calls_clone.clone();
            async move {
                counter.fetch_add(1, Ordering::SeqCst);
                let inputs = body["input"]
                    .as_array()
                    .cloned()
                    .unwrap_or_else(|| vec![body["input"].clone()]);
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
    let state = App::open(&temp.path().join("legacy_unavailable.sqlite3"))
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
        json!({"username": "admin", "password": "synthetic-password"}),
    )
    .await
    .1["token"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(
        req(
            &app,
            "PUT",
            "/api/v1/providers",
            &token,
            json!({"id": "embed", "kind": "embed", "protocol": "openai", "base_url": address, "model": "fixture"}),
        )
        .await
        .0,
        StatusCode::OK
    );

    let asset = upload_and_queue(
        &app,
        &token,
        "rec-doc-unavail",
        "original.doc",
        b"\xd0\xcf\x11\xe0synthetic-non-zip-doc",
    )
    .await;

    std::env::set_var("MEETILY_DOCUMENT_BIN", env!("CARGO_BIN_EXE_meetily-server"));
    std::env::set_var("MEETILY_ANTIWORD", temp.path().join("missing-antiword"));
    assert!(meetily_server::documents::run_one(&state).await.unwrap());
    std::env::remove_var("MEETILY_ANTIWORD");
    std::env::remove_var("MEETILY_DOCUMENT_BIN");

    assert_eq!(
        embed_calls.load(Ordering::SeqCst),
        0,
        "filename-only fallback must not be semantically embedded"
    );

    let detail = req(
        &app,
        "GET",
        &format!("/api/v1/assets/{asset}/index"),
        &token,
        Value::Null,
    )
    .await;
    assert_eq!(detail.0, StatusCode::OK);
    let chunk = &detail.1["chunks"][0];
    assert_eq!(chunk["text"], "original.doc");
    assert!(!chunk["text"].as_str().unwrap().contains(&asset));
    assert_eq!(chunk["filename_only"], true);
    assert!(chunk["location"]
        .as_str()
        .unwrap()
        .contains("legacy .doc converter unavailable"));

    let kw_hits = req(
        &app,
        "POST",
        "/api/v1/search",
        &token,
        json!({"query": "original.doc", "mode": "keyword"}),
    )
    .await;
    assert_eq!(kw_hits.0, StatusCode::OK);
    assert_eq!(kw_hits.1.as_array().unwrap().len(), 1);

    let sem_hits = req(
        &app,
        "POST",
        "/api/v1/search",
        &token,
        json!({"query": "original.doc", "mode": "semantic"}),
    )
    .await;
    assert_eq!(sem_hits.0, StatusCode::OK);
    assert!(sem_hits.1.as_array().unwrap().is_empty());

    handle.abort();
    state.close().await;
}

#[tokio::test]
async fn legacy_doc_antiword_succeeds_and_malformed_failure_preserves_previous_index() {
    let _guard = LEGACY_DOC_ENV.lock().await;
    let temp = tempfile::tempdir().unwrap();
    let state = App::open(&temp.path().join("legacy_antiword.sqlite3"))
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
        json!({"username": "admin", "password": "synthetic-password"}),
    )
    .await
    .1["token"]
        .as_str()
        .unwrap()
        .to_owned();

    let asset = upload_and_queue(
        &app,
        &token,
        "rec-doc-antiword",
        "contract.doc",
        b"\xd0\xcf\x11\xe0synthetic-legacy-doc",
    )
    .await;

    let ok_bin = create_fake_antiword(temp.path(), "fake-antiword-ok", true);
    std::env::set_var("MEETILY_DOCUMENT_BIN", env!("CARGO_BIN_EXE_meetily-server"));
    std::env::set_var("MEETILY_ANTIWORD", &ok_bin);
    assert!(meetily_server::documents::run_one(&state).await.unwrap());

    let detail = req(
        &app,
        "GET",
        &format!("/api/v1/assets/{asset}/index"),
        &token,
        Value::Null,
    )
    .await;
    assert_eq!(detail.0, StatusCode::OK);
    assert_eq!(detail.1["chunks"][0]["location"], "Legacy Word (.doc)");
    assert!(detail.1["chunks"][0]["text"]
        .as_str()
        .unwrap()
        .contains("Synthetic legacy Word contract clause"));

    // Re-index with a failing converter (malformed .doc): job fails and prior index survives.
    assert_eq!(
        req(
            &app,
            "POST",
            &format!("/api/v1/assets/{asset}/index"),
            &token,
            Value::Null,
        )
        .await
        .0,
        StatusCode::OK
    );
    let bad_bin = create_fake_antiword(temp.path(), "fake-antiword-fail", false);
    std::env::set_var("MEETILY_ANTIWORD", &bad_bin);
    assert!(meetily_server::documents::run_one(&state).await.unwrap());
    std::env::remove_var("MEETILY_ANTIWORD");
    std::env::remove_var("MEETILY_DOCUMENT_BIN");

    let after = req(
        &app,
        "GET",
        &format!("/api/v1/assets/{asset}/index"),
        &token,
        Value::Null,
    )
    .await;
    assert_eq!(after.0, StatusCode::OK);
    assert_eq!(after.1["chunks"], detail.1["chunks"]);
    state.close().await;
}

#[tokio::test]
async fn mislabeled_docx_with_doc_extension_extracts_without_antiword() {
    let _guard = LEGACY_DOC_ENV.lock().await;
    let temp = tempfile::tempdir().unwrap();
    let state = App::open(&temp.path().join("mislabeled_docx.sqlite3"))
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
        json!({"username": "admin", "password": "synthetic-password"}),
    )
    .await
    .1["token"]
        .as_str()
        .unwrap()
        .to_owned();

    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut buf);
        zip.start_file("word/document.xml", zip::write::SimpleFileOptions::default())
            .unwrap();
        use std::io::Write;
        zip.write_all(
            b"<w:document xmlns:w='w'><w:p><w:t>Mislabeled DOCX XML content</w:t></w:p></w:document>",
        )
        .unwrap();
        zip.finish().unwrap();
    }
    let docx_bytes = buf.into_inner();

    let asset = upload_and_queue(
        &app,
        &token,
        "rec-mislabeled",
        "actually-docx.doc",
        &docx_bytes,
    )
    .await;

    std::env::set_var("MEETILY_DOCUMENT_BIN", env!("CARGO_BIN_EXE_meetily-server"));
    std::env::set_var("MEETILY_ANTIWORD", temp.path().join("missing-antiword"));
    assert!(meetily_server::documents::run_one(&state).await.unwrap());
    std::env::remove_var("MEETILY_ANTIWORD");
    std::env::remove_var("MEETILY_DOCUMENT_BIN");

    let detail = req(
        &app,
        "GET",
        &format!("/api/v1/assets/{asset}/index"),
        &token,
        Value::Null,
    )
    .await;
    assert_eq!(detail.0, StatusCode::OK);
    assert!(detail.1["chunks"][0]["text"]
        .as_str()
        .unwrap()
        .contains("Mislabeled DOCX XML content"));
    state.close().await;
}

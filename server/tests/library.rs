use axum::{
    body::{to_bytes, Body},
    http::{Request, StatusCode},
    Router,
};
use meetily_server::{router, App};
use meetily_server_client::{
    library::{AssetPlan, Content, ImportMeeting},
    transfer::{LocalAsset, Queue},
    Client,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tower::ServiceExt;

async fn req(
    app: &Router,
    method: &str,
    path: &str,
    token: &str,
    value: Value,
) -> (StatusCode, Value) {
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(method)
                .uri(path)
                .header("authorization", format!("Bearer {token}"))
                .header("content-type", "application/json")
                .body(Body::from(value.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let body = to_bytes(response.into_body(), 10 * 1024 * 1024)
        .await
        .unwrap();
    (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
}
async fn login(app: &Router, name: &str) -> String {
    req(
        app,
        "POST",
        "/api/v1/session",
        "",
        json!({"username":name,"password":"synthetic-test-password"}),
    )
    .await
    .1["token"]
        .as_str()
        .unwrap()
        .into()
}
fn manifest(data: &[u8]) -> Value {
    json!({"recording_id":"device:one","title":"Synthetic call","created_at":"2026-12-15T00:00:00Z","duration_seconds":12.5,"group_name":"Tests","content":{"transcripts":[{"id":"stable-row","transcript":" Original punctuation. ","audio_start_time":1.25,"audio_end_time":3.7,"speaker":"You + Speaker 1","source":"microphone","words":"[{\"wordID\":\"w1\",\"text\":\"Original\",\"startTime\":1250,\"endTime\":1750}]"}],"notes":{"notes_markdown":"notes"},"summary":"summary","metadata":{"provenance":"source tracks"}},"assets":[{"key":"audio","name":"audio.wav","kind":"audio","size":data.len(),"sha256":hex::encode(Sha256::digest(data))}]})
}

#[tokio::test]
async fn private_library_resumes_upload_preserves_content_and_serves_authorized_ranges() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("server.sqlite3");
    let state = App::open(&path).await.unwrap();
    state
        .bootstrap("admin", "synthetic-test-password".into())
        .await
        .unwrap();
    let app = router(state.clone());
    let admin = login(&app, "admin").await;
    for name in ["alice", "bob"] {
        assert_eq!(
            req(
                &app,
                "POST",
                "/api/v1/users",
                &admin,
                json!({"username":name,"password":"synthetic-test-password","role":"member"})
            )
            .await
            .0,
            StatusCode::CREATED
        );
    }
    let alice = login(&app, "alice").await;
    let bob = login(&app, "bob").await;
    let data = b"0123456789-synthetic-audio";
    let input = manifest(data);
    let (status, meeting) = req(&app, "POST", "/api/v1/meetings", &alice, input.clone()).await;
    assert_eq!(status, StatusCode::OK);
    let id = meeting["id"].as_str().unwrap();
    let a = meeting["assets"][0]["id"].as_str().unwrap();
    assert_eq!(
        req(&app, "POST", "/api/v1/meetings", &alice, input.clone())
            .await
            .1["id"],
        id
    );
    assert_eq!(
        req(
            &app,
            "POST",
            &format!("/api/v1/meetings/{id}/finalize"),
            &alice,
            Value::Null
        )
        .await
        .0,
        StatusCode::CONFLICT
    );
    for token in [&admin, &bob] {
        assert_eq!(
            req(&app, "GET", "/api/v1/meetings", token, Value::Null)
                .await
                .1["meetings"],
            json!([])
        );
        assert_eq!(
            req(
                &app,
                "GET",
                &format!("/api/v1/meetings/{id}"),
                token,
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
                &format!("/api/v1/assets/{a}/content"),
                token,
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
                &format!("/api/v1/assets/{a}/finalize"),
                token,
                Value::Null
            )
            .await
            .0,
            StatusCode::NOT_FOUND
        );
    }
    let upload = |app: Router, token: String, offset: usize, bytes: Vec<u8>| {
        let path = format!("/api/v1/assets/{a}/chunks?offset={offset}");
        async move {
            app.oneshot(
                Request::builder()
                    .method("PUT")
                    .uri(path)
                    .header("authorization", format!("Bearer {token}"))
                    .body(Body::from(bytes))
                    .unwrap(),
            )
            .await
            .unwrap()
            .status()
        }
    };
    assert_eq!(
        upload(app.clone(), alice.clone(), 0, data[..10].to_vec()).await,
        StatusCode::OK
    );
    assert_eq!(
        upload(app.clone(), alice.clone(), 0, data[..10].to_vec()).await,
        StatusCode::CONFLICT
    );
    // Simulate a process dying after file flush but before its DB acknowledgment.
    std::fs::OpenOptions::new()
        .append(true)
        .open(temp.path().join("media").join(format!("{a}.part")))
        .unwrap()
        .write_all(b"uncommitted tail")
        .unwrap();
    use std::io::Write;
    assert_eq!(
        upload(app.clone(), alice.clone(), 10, data[10..].to_vec()).await,
        StatusCode::OK
    );
    assert_eq!(
        req(
            &app,
            "POST",
            &format!("/api/v1/assets/{a}/finalize"),
            &alice,
            Value::Null
        )
        .await
        .0,
        StatusCode::OK
    );
    let ready = req(
        &app,
        "POST",
        &format!("/api/v1/meetings/{id}/finalize"),
        &alice,
        Value::Null,
    )
    .await
    .1;
    assert_eq!(ready["content"], input["content"]);
    assert_eq!(ready["status"], "ready");
    for (range, expected) in [
        ("bytes=2-5", &data[2..6]),
        ("bytes=-4", &data[data.len() - 4..]),
        ("bytes=10-", &data[10..]),
    ] {
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/api/v1/assets/{a}/content"))
                    .header("authorization", format!("Bearer {alice}"))
                    .header("range", range)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(
            to_bytes(response.into_body(), 1024).await.unwrap().as_ref(),
            expected
        );
    }
    let edit = json!({"revision":ready["revision"],"title":"Edited title","group_id":ready["group_id"],"content":ready["content"]});
    assert_eq!(
        req(
            &app,
            "PUT",
            &format!("/api/v1/meetings/{id}"),
            &alice,
            edit.clone()
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        req(&app, "PUT", &format!("/api/v1/meetings/{id}"), &alice, edit)
            .await
            .0,
        StatusCode::CONFLICT
    );
    assert_eq!(
        req(
            &app,
            "DELETE",
            &format!("/api/v1/meetings/{id}"),
            &bob,
            Value::Null
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    state.close().await;
    drop(app);
    let state = App::open(&path).await.unwrap();
    let app = router(state.clone());
    assert_eq!(
        req(
            &app,
            "GET",
            &format!("/api/v1/meetings/{id}"),
            &alice,
            Value::Null
        )
        .await
        .1["title"],
        "Edited title"
    );
    assert_eq!(
        req(
            &app,
            "DELETE",
            &format!("/api/v1/meetings/{id}"),
            &alice,
            Value::Null
        )
        .await
        .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        req(
            &app,
            "GET",
            &format!("/api/v1/assets/{a}/content"),
            &alice,
            Value::Null
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        req(&app, "GET", "/api/v1/trash", &alice, Value::Null)
            .await
            .1[0]["id"],
        id
    );
    assert_eq!(
        req(
            &app,
            "POST",
            &format!("/api/v1/trash/{id}/restore"),
            &bob,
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
            &format!("/api/v1/trash/{id}/restore"),
            &alice,
            Value::Null
        )
        .await
        .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        req(
            &app,
            "GET",
            &format!("/api/v1/assets/{a}/content"),
            &alice,
            Value::Null
        )
        .await
        .0,
        StatusCode::OK
    );
    state.close().await;
}

#[tokio::test]
async fn immutable_native_queue_survives_restart_and_refuses_a_different_account() {
    let temp = tempfile::tempdir().unwrap();
    let state = App::open(&temp.path().join("server.sqlite3"))
        .await
        .unwrap();
    state
        .bootstrap("admin", "synthetic-test-password".into())
        .await
        .unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let app = router(state.clone());
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let client = Client::default();
    client
        .connect(&address, "admin".into(), "synthetic-test-password".into())
        .await
        .unwrap();
    let destination = client.identity().await.unwrap();
    let original = vec![7u8; 5 * 1024 * 1024 + 13];
    let source = temp.path().join("fixture.wav");
    std::fs::write(&source, &original).unwrap();
    let input = ImportMeeting {
        recording_id: "fixture:one".into(),
        title: "Fixture meeting".into(),
        created_at: "2026-12-15".into(),
        duration_seconds: 2.0,
        group_name: None,
        content: Content::default(),
        assets: vec![AssetPlan {
            key: "audio".into(),
            name: "audio.wav".into(),
            kind: "audio".into(),
            size: 0,
            sha256: String::new(),
            audio_time: None,
        }],
    };
    let queue = Queue::new(temp.path().join("spool"));
    let transfer = queue
        .enqueue(
            destination.clone(),
            input,
            vec![LocalAsset {
                key: "audio".into(),
                path: source.clone(),
            }],
        )
        .await
        .unwrap();
    assert!(queue.release_uploaded_payload(&transfer.id).await.is_err());
    assert!(temp
        .path()
        .join("spool")
        .join(&transfer.id)
        .join("asset-0")
        .exists());
    std::fs::write(source, b"changed local original").unwrap();
    client.disconnect().await.unwrap();
    assert!(queue.run(&client, &transfer.id).await.is_err());
    let queue = Queue::new(temp.path().join("spool"));
    assert_eq!(queue.list().await.unwrap()[0].state, "failed");
    client
        .connect(&address, "admin".into(), "synthetic-test-password".into())
        .await
        .unwrap();
    let completed = queue.run(&client, &transfer.id).await.unwrap();
    assert_eq!(completed.state, "uploaded");
    queue.release_uploaded_payload(&transfer.id).await.unwrap();
    assert!(!temp
        .path()
        .join("spool")
        .join(&transfer.id)
        .join("asset-0")
        .exists());
    assert!(temp
        .path()
        .join("spool")
        .join(&transfer.id)
        .join("state.json")
        .exists());
    queue.release_uploaded_payload(&transfer.id).await.unwrap();

    assert_eq!(
        queue.run(&client, &transfer.id).await.unwrap().meeting_id,
        completed.meeting_id
    );
    let meeting = client
        .request(
            &destination,
            "GET",
            &format!("api/v1/meetings/{}", completed.meeting_id.unwrap()),
            None,
        )
        .await
        .unwrap();
    let asset = serde_json::from_value(meeting["assets"][0].clone()).unwrap();
    let cached = client
        .cache_asset(&destination, &asset, &temp.path().join("cache"))
        .await
        .unwrap();
    assert_eq!(std::fs::read(cached).unwrap(), original);
    server.abort();
    let _ = server.await;
    state.close().await;
}

#[tokio::test]
async fn browser_sessions_are_http_only_and_mutations_require_same_origin_csrf_header() {
    let temp = tempfile::tempdir().unwrap();
    let state = App::open(&temp.path().join("server.sqlite3"))
        .await
        .unwrap();
    state
        .bootstrap("admin", "synthetic-test-password".into())
        .await
        .unwrap();
    let app = router(state.clone());
    let body = json!({"username":"admin","password":"synthetic-test-password"}).to_string();
    let request = |origin: &str, csrf: bool| {
        let mut r = Request::builder()
            .method("POST")
            .uri("/api/v1/browser/session")
            .header("host", "localhost:8179")
            .header("origin", origin)
            .header("content-type", "application/json");
        if csrf {
            r = r.header("x-meetily-csrf", "1");
        }
        r.body(Body::from(body.clone())).unwrap()
    };
    assert_eq!(
        app.clone()
            .oneshot(request("http://evil.example", true))
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        app.clone()
            .oneshot(request("http://localhost:8179", false))
            .await
            .unwrap()
            .status(),
        StatusCode::FORBIDDEN
    );
    let response = app
        .clone()
        .oneshot(request("http://localhost:8179", true))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let cookie = response.headers()["set-cookie"]
        .to_str()
        .unwrap()
        .to_string();
    assert!(cookie.contains("HttpOnly"));
    assert!(cookie.contains("SameSite=Strict"));
    let result: Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 10240).await.unwrap()).unwrap();
    assert!(result.get("token").is_none());
    let cookie = cookie.split(';').next().unwrap();
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/me")
                .header("cookie", cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/groups")
                .header("cookie", cookie)
                .header("content-type", "application/json")
                .body(Body::from("{\"name\":\"evil\"}"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    state.close().await;
}

#[tokio::test]
async fn storage_usage_is_account_scoped_and_tracks_pending_complete_trash_and_group_assets() {
    let temp = tempfile::tempdir().unwrap();
    let state = App::open(&temp.path().join("server.sqlite3"))
        .await
        .unwrap();
    state
        .bootstrap("admin", "synthetic-test-password".into())
        .await
        .unwrap();
    let app = router(state.clone());
    assert_eq!(
        req(&app, "GET", "/api/v1/storage-usage", "", Value::Null)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    let admin = login(&app, "admin").await;
    for name in ["alice", "bob"] {
        assert_eq!(
            req(
                &app,
                "POST",
                "/api/v1/users",
                &admin,
                json!({"username":name,"password":"synthetic-test-password","role":"member"})
            )
            .await
            .0,
            StatusCode::CREATED
        );
    }
    let alice = login(&app, "alice").await;
    let bob = login(&app, "bob").await;
    let quota: u64 = 50 * 1024 * 1024 * 1024;
    let (status, empty) = req(&app, "GET", "/api/v1/storage-usage", &alice, Value::Null).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        empty,
        json!({"reserved_bytes":0,"uploaded_bytes":0,"pending_bytes":0,"trashed_bytes":0,"quota_bytes":quota,"recordings_bytes":0,"attachments_bytes":0,"other_files_bytes":0})
    );

    let data = b"0123456789-synthetic-audio";
    let (_, meeting) = req(&app, "POST", "/api/v1/meetings", &alice, manifest(data)).await;
    let meeting_id = meeting["id"].as_str().unwrap();
    let asset_id = meeting["assets"][0]["id"].as_str().unwrap();
    assert_eq!(
        req(&app, "GET", "/api/v1/storage-usage", &alice, Value::Null).await.1,
        json!({"reserved_bytes":data.len(),"uploaded_bytes":0,"pending_bytes":data.len(),"trashed_bytes":0,"quota_bytes":quota,"recordings_bytes":data.len(),"attachments_bytes":0,"other_files_bytes":0})
    );
    assert_eq!(
        req(&app, "GET", "/api/v1/storage-usage", &bob, Value::Null).await.1,
        json!({"reserved_bytes":0,"uploaded_bytes":0,"pending_bytes":0,"trashed_bytes":0,"quota_bytes":quota,"recordings_bytes":0,"attachments_bytes":0,"other_files_bytes":0})
    );

    let upload = |app: Router, token: String, id: String, offset: usize, bytes: Vec<u8>| async move {
        app.oneshot(
            Request::builder()
                .method("PUT")
                .uri(format!("/api/v1/assets/{id}/chunks?offset={offset}"))
                .header("authorization", format!("Bearer {token}"))
                .body(Body::from(bytes))
                .unwrap(),
        )
        .await
        .unwrap()
        .status()
    };
    assert_eq!(
        upload(app.clone(), alice.clone(), asset_id.into(), 0, data[..10].to_vec()).await,
        StatusCode::OK
    );
    assert_eq!(
        req(&app, "GET", "/api/v1/storage-usage", &alice, Value::Null).await.1,
        json!({"reserved_bytes":data.len(),"uploaded_bytes":10,"pending_bytes":data.len()-10,"trashed_bytes":0,"quota_bytes":quota,"recordings_bytes":data.len(),"attachments_bytes":0,"other_files_bytes":0})
    );
    assert_eq!(
        upload(app.clone(), alice.clone(), asset_id.into(), 10, data[10..].to_vec()).await,
        StatusCode::OK
    );
    assert_eq!(
        req(&app, "POST", &format!("/api/v1/assets/{asset_id}/finalize"), &alice, Value::Null)
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(
        req(&app, "GET", "/api/v1/storage-usage", &alice, Value::Null).await.1,
        json!({"reserved_bytes":data.len(),"uploaded_bytes":data.len(),"pending_bytes":0,"trashed_bytes":0,"quota_bytes":quota,"recordings_bytes":data.len(),"attachments_bytes":0,"other_files_bytes":0})
    );

    let group_data = b"group-attach";
    let (_, group) = req(&app, "POST", "/api/v1/groups", &alice, json!({"name":"Project"})).await;
    let group_id = group["id"].as_str().unwrap();
    let (_, group_asset) = req(
        &app,
        "POST",
        &format!("/api/v1/groups/{group_id}/assets"),
        &alice,
        json!({"key":"doc","name":"notes.txt","kind":"attachment","size":group_data.len(),"sha256":hex::encode(Sha256::digest(group_data))}),
    )
    .await;
    let group_asset_id = group_asset["id"].as_str().unwrap();
    assert_eq!(
        upload(app.clone(), alice.clone(), group_asset_id.into(), 0, group_data[..5].to_vec()).await,
        StatusCode::OK
    );
    assert_eq!(
        req(&app, "GET", "/api/v1/storage-usage", &alice, Value::Null).await.1,
        json!({"reserved_bytes":data.len()+group_data.len(),"uploaded_bytes":data.len()+5,"pending_bytes":group_data.len()-5,"trashed_bytes":0,"quota_bytes":quota,"recordings_bytes":data.len(),"attachments_bytes":group_data.len(),"other_files_bytes":0})
    );

    assert_eq!(
        req(&app, "DELETE", &format!("/api/v1/meetings/{meeting_id}"), &alice, Value::Null)
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        req(&app, "GET", "/api/v1/storage-usage", &alice, Value::Null).await.1,
        json!({"reserved_bytes":data.len()+group_data.len(),"uploaded_bytes":data.len()+5,"pending_bytes":group_data.len()-5,"trashed_bytes":data.len(),"quota_bytes":quota,"recordings_bytes":data.len(),"attachments_bytes":group_data.len(),"other_files_bytes":0})
    );
    assert_eq!(
        req(&app, "POST", &format!("/api/v1/trash/{meeting_id}/restore"), &alice, Value::Null)
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        req(&app, "GET", "/api/v1/storage-usage", &alice, Value::Null).await.1["trashed_bytes"],
        0
    );
    state.close().await;
}

#[tokio::test]
async fn default_layout_is_atomic_private_and_keeps_existing_inheritance(){
    let temp=tempfile::tempdir().unwrap();let state=App::open(&temp.path().join("layout.sqlite3")).await.unwrap();
    state.bootstrap("admin","synthetic-test-password".into()).await.unwrap();let app=router(state.clone());let token=login(&app,"admin").await;
    let g=req(&app,"POST","/api/v1/groups",&token,json!({"name":"Existing","metadata":{"other":"kept"}})).await.1;let id=g["id"].as_str().unwrap();
    let save=|revision,layout,apply|json!({"revision":revision,"layout":layout,"applyToExisting":apply});
    assert_eq!(req(&app,"POST","/api/v1/group-layout/default",&token,save(0,json!(["first"]),false)).await.0,StatusCode::OK);
    let path=format!("/api/v1/groups/{id}");let old=req(&app,"GET",&path,&token,Value::Null).await.1;
    assert_eq!(old["metadata"]["layout"],json!([]));assert_eq!(old["metadata"]["other"],"kept");
    assert_eq!(req(&app,"POST","/api/v1/group-layout/default",&token,save(0,json!(["conflicting"]),true)).await.0,StatusCode::CONFLICT);
    assert_eq!(req(&app,"GET",&path,&token,Value::Null).await.1["metadata"]["layout"],json!([]));
    assert_eq!(req(&app,"POST","/api/v1/group-layout/default",&token,save(1,json!(["all"]),true)).await.0,StatusCode::OK);
    assert_eq!(req(&app,"GET",&path,&token,Value::Null).await.1["metadata"]["layout"],json!(["all"]));
    req(&app,"POST","/api/v1/users",&token,json!({"username":"other","password":"synthetic-test-password","role":"member"})).await;
    let other=login(&app,"other").await;
    assert!(req(&app,"GET","/api/v1/workspace/preferences/group-default-layout",&other,Value::Null).await.1["data"].is_null());
    assert_eq!(req(&app,"POST","/api/v1/group-layout/default",&other,save(0,json!(["private"]),true)).await.0,StatusCode::OK);
    assert_eq!(req(&app,"GET",&path,&token,Value::Null).await.1["metadata"]["layout"],json!(["all"]));
    state.close().await;
}

#[tokio::test]
async fn content_disposition_includes_safe_ascii_and_rfc5987_unicode_filenames_and_preserves_media_inline() {
    let temp = tempfile::tempdir().unwrap();
    let state = App::open(&temp.path().join("disp.sqlite3")).await.unwrap();
    state
        .bootstrap("admin", "synthetic-test-password".into())
        .await
        .unwrap();
    let app = router(state.clone());
    let admin = login(&app, "admin").await;
    assert_eq!(
        req(
            &app,
            "POST",
            "/api/v1/users",
            &admin,
            json!({"username":"other","password":"synthetic-test-password","role":"member"}),
        )
        .await
        .0,
        StatusCode::CREATED
    );
    let other = login(&app, "other").await;
    let g = req(&app, "POST", "/api/v1/groups", &admin, json!({"name":"Files"})).await.1;
    let gid = g["id"].as_str().unwrap();

    for (key, name, kind, expected_disp, expected_rfc5987) in [
        (
            "csv",
            "report.csv",
            "attachment",
            "attachment; filename=\"report.csv\"",
            "filename*=UTF-8''report.csv",
        ),
        (
            "unicode",
            "café \"quoted\" résumé.csv",
            "attachment",
            "attachment; filename=\"caf_ _quoted_ r_sum_.csv\"",
            "filename*=UTF-8''caf%C3%A9%20%22quoted%22%20r%C3%A9sum%C3%A9.csv",
        ),
        (
            "media",
            "clip.wav",
            "audio",
            "inline; filename=\"clip.wav\"",
            "filename*=UTF-8''clip.wav",
        ),
    ] {
        let data = b"synthetic-content-bytes";
        let hash = hex::encode(Sha256::digest(data));
        let asset = req(
            &app,
            "POST",
            &format!("/api/v1/groups/{gid}/assets"),
            &admin,
            json!({"key":key,"name":name,"kind":kind,"size":data.len(),"sha256":hash}),
        )
        .await
        .1;
        let aid = asset["id"].as_str().unwrap();
        let put_status = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("PUT")
                    .uri(format!("/api/v1/assets/{aid}/chunks?offset=0"))
                    .header("authorization", format!("Bearer {admin}"))
                    .body(Body::from(data.to_vec()))
                    .unwrap(),
            )
            .await
            .unwrap()
            .status();
        assert_eq!(put_status, StatusCode::OK);
        assert_eq!(
            req(&app, "POST", &format!("/api/v1/assets/{aid}/finalize"), &admin, Value::Null).await.0,
            StatusCode::OK
        );
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/api/v1/assets/{aid}/content"))
                    .header("authorization", format!("Bearer {admin}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let cd = resp.headers()["content-disposition"].to_str().unwrap().to_owned();
        assert!(cd.contains(expected_disp), "got: {cd}");
        assert!(cd.contains(expected_rfc5987), "got: {cd}");
        assert!(!cd.contains('\r') && !cd.contains('\n'));

        // Other account cannot read.
        assert_eq!(
            req(&app, "GET", &format!("/api/v1/assets/{aid}/content"), &other, Value::Null).await.0,
            StatusCode::NOT_FOUND
        );
    }
    state.close().await;
}

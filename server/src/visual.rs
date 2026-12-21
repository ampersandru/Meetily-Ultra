//! Visual embeddings use the same selected provider/space as text. OCR is separate.
use crate::{
    internal,
    processing::{self, Provider},
    ApiError, App,
};
use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    routing::get,
    Json, Router,
};
use base64::Engine;
use serde_json::{json, Value};
use sqlx::Row;
use std::{path::Path as FilePath, time::Duration};
const PNGS:[&str;2]=["iVBORw0KGgoAAAANSUhEUgAAAEAAAABACAIAAAAlC+aJAAAAe0lEQVR4nO3PQQkAMAzAwIqof42TMBF7HINABFzm7H7dcEEDWtCAFjSgBQ1oQQNa0IAWNKAFDWhBA1rQgBY0oAUNaEEDWtCAFjSgBQ1oQQNa0IAWNKAFDWhBA1rQgBY0oAUNaEEDWtCAFjSgBQ1oQQNa0IAWNLAe8TJwAa9KgQAX3Do+AAAAAElFTkSuQmCC","iVBORw0KGgoAAAANSUhEUgAAAEAAAABACAIAAAAlC+aJAAAAe0lEQVR4nO3PQQkAMAzAwIqof42TMBF7HINABFxm93zdcEEDWtCAFjSgBQ1oQQNa0IAWNKAFDWhBA1rQgBY0oAUNaEEDWtCAFjSgBQ1oQQNa0IAWNKAFDWhBA1rQgBY0oAUNaEEDWtCAFjSgBQ1oQQNa0IAWNLAe8TJwAS21gQCYySA8AAAAAElFTkSuQmCC"];
pub(crate) const ASSET_SQL:&str="(a.kind IN ('image','video') OR lower(a.name) GLOB '*.jpg' OR lower(a.name) GLOB '*.jpeg' OR lower(a.name) GLOB '*.png' OR lower(a.name) GLOB '*.webp' OR lower(a.name) GLOB '*.avif' OR lower(a.name) GLOB '*.gif' OR lower(a.name) GLOB '*.heic' OR lower(a.name) GLOB '*.heif' OR lower(a.name) GLOB '*.tif' OR lower(a.name) GLOB '*.tiff' OR lower(a.name) GLOB '*.bmp' OR lower(a.name) GLOB '*.mp4' OR lower(a.name) GLOB '*.webm' OR lower(a.name) GLOB '*.mkv' OR lower(a.name) GLOB '*.mov' OR lower(a.name) GLOB '*.avi')";
pub fn is_image(name: &str, kind: &str) -> bool {
    kind == "image"
        || [
            "png", "jpg", "jpeg", "webp", "avif", "gif", "heic", "heif", "tif", "tiff", "bmp",
        ]
        .contains(
            &name
                .rsplit('.')
                .next()
                .unwrap_or("")
                .to_ascii_lowercase()
                .as_str(),
        )
}
fn vector(v: &Value, dimensions: Option<usize>) -> Result<Vec<f64>, String> {
    let values = v
        .as_array()
        .ok_or("visual_embedding_missing_vector")?
        .iter()
        .map(|n| {
            n.as_f64()
                .filter(|n| n.is_finite())
                .ok_or_else(|| "visual_embedding_nonfinite".to_string())
        })
        .collect::<Result<Vec<_>, _>>()?;
    if values.is_empty()
        || values.len() > 4096
        || dimensions.is_some_and(|d| d != values.len())
        || !values.iter().map(|v| v * v).sum::<f64>().is_finite()
        || values.iter().map(|v| v * v).sum::<f64>() <= 1e-12
    {
        return Err("visual_embedding_invalid_dimensions_or_norm".into());
    }
    let norm = values.iter().map(|v| v * v).sum::<f64>().sqrt();
    Ok(values.into_iter().map(|v| v / norm).collect())
}
async fn image(p: &Provider, bytes: &[u8], dimensions: Option<usize>) -> Result<Vec<f64>, String> {
    if p.protocol == "ollama" {
        return Err("selected_protocol_has_no_qualified_image_embeddings".into());
    }
    if bytes.len() > 8 * 1024 * 1024 {
        return Err("visual_input_exceeds_8mb".into());
    }
    let data = format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    );
    let value=processing::json_response(processing::request(&processing::http()?,p,"embeddings").timeout(Duration::from_secs(90)).json(&json!({"model":p.model,"input":[{"content":[{"type":"image_url","image_url":{"url":data}}]}],"encoding_format":"float"})).send().await.map_err(|_|"visual_provider_unreachable")?).await?;
    let rows = value["data"]
        .as_array()
        .ok_or("visual_embedding_missing_data")?;
    if rows.len() != 1 || rows[0]["index"].as_u64() != Some(0) {
        return Err("visual_embedding_invalid_indices".into());
    }
    vector(&rows[0]["embedding"], dimensions)
}
/// Actual images must differ and malformed bytes must fail, just as in desktop.
/// The selected provider is never replaced with OCR/text after a failed probe.
pub(crate) async fn probe(p: &Provider) -> Result<usize, String> {
    let value=processing::json_response(processing::request(&processing::http()?,p,"embeddings").timeout(Duration::from_secs(30)).json(&json!({"model":p.model,"input":["visual capability reference"],"encoding_format":"float"})).send().await.map_err(|_|"visual_probe_unreachable")?).await?;
    let dimensions = vector(&value["data"][0]["embedding"], None)?.len();
    let a = image(
        p,
        &base64::engine::general_purpose::STANDARD
            .decode(PNGS[0])
            .map_err(|_| "visual_probe_fixture")?,
        Some(dimensions),
    )
    .await?;
    let b = image(
        p,
        &base64::engine::general_purpose::STANDARD
            .decode(PNGS[1])
            .map_err(|_| "visual_probe_fixture")?,
        Some(dimensions),
    )
    .await?;
    if !a.iter().zip(b).any(|(a, b)| (a - b).abs() > 1e-5) {
        return Err("visual_provider_ignores_image_differences".into());
    }
    if image(p, b"invalid image capability probe", Some(dimensions))
        .await
        .is_ok()
    {
        return Err("visual_provider_accepts_invalid_image_data".into());
    }
    Ok(dimensions)
}
pub(crate) async fn provider(app: &App) -> Result<(Provider, usize), String> {
    let _permit = processing::acquire_inference(app, false)
        .await
        .map_err(|_| "visual_inference_busy")?;
    let raw:String=sqlx::query_scalar("SELECT config FROM model_providers WHERE kind='embed' ORDER BY (id=(SELECT provider_id FROM model_defaults WHERE kind=model_providers.kind)) DESC,id LIMIT 1").fetch_optional(&app.db).await.map_err(|_|"visual_provider_lookup")?.ok_or("visual_provider_not_configured")?;
    let p: Provider = serde_json::from_str(&raw).map_err(|_| "visual_provider_invalid")?;
    let _lease = app.runtimes.acquire(&p).await?;
    let dimensions = probe(&p).await?;
    Ok((p, dimensions))
}
pub(crate) async fn embed(
    app: &App,
    p: &Provider,
    bytes: &[u8],
    dimensions: usize,
) -> Result<Vec<f64>, String> {
    let _permit = processing::acquire_inference(app, false)
        .await
        .map_err(|_| "visual_inference_busy")?;
    let _lease = app.runtimes.acquire(p).await?;
    image(p, bytes, Some(dimensions)).await
}
pub(crate) async fn normalize(
    app: &App,
    id: &str,
    work: &FilePath,
) -> Result<std::path::PathBuf, String> {
    let target = work.join("image-visual.png");
    crate::documents::command(
        crate::audio::ffmpeg(),
        vec![
            "-nostdin".into(),
            "-y".into(),
            "-v".into(),
            "error".into(),
            "-i".into(),
            app.media.join(id).into_os_string(),
            "-frames:v".into(),
            "1".into(),
            "-vf".into(),
            "scale=1280:1280:force_original_aspect_ratio=decrease".into(),
            target.as_os_str().into(),
        ],
        30,
    )
    .await?;
    Ok(target)
}
pub(crate) fn frame_time(part:&Value)->Option<f64>{
 part["time"].as_f64().or_else(||part["location"].as_str().and_then(|s|s.strip_prefix("Video ")).and_then(|s|s.strip_suffix('s')).and_then(|s|s.parse().ok())).filter(|v|v.is_finite()&&*v>=0.)
}
pub(crate) fn frame_index(part:&Value,index:usize,embedding:Option<&Value>)->u64{
 part["frame_index"].as_u64().unwrap_or_else(||frame_time(part).and_then(|time|embedding.and_then(|m|m["video_coverage"]["interval_seconds"].as_f64()).filter(|i|*i>0.).map(|interval|(time/interval).round()as u64+1)).unwrap_or(index as u64))
}
pub fn routes() -> Router<App> {
    Router::new().route("/api/v1/assets/{id}/frames/{frame}", get(preview))
}
async fn preview(
    State(app): State<App>,
    headers: HeaderMap,
    Path((id, frame)): Path<(String, usize)>,
) -> Result<Json<Value>, ApiError> {
    static PREVIEWS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
    let (user, _) = app.authenticate(&headers).await?;
    let asset = crate::library::own_asset(&app, &user.id, &id).await?;
    let saved =
        sqlx::query("SELECT passages,embedding FROM attachment_passages WHERE asset_id=?")
            .bind(&id)
            .fetch_optional(&app.db)
            .await
            .map_err(internal)?
            .ok_or(ApiError(StatusCode::NOT_FOUND, "frame_not_indexed"))?;
    let raw:String=saved.get("passages");
    let embedding=saved.get::<Option<String>,_>("embedding").and_then(|s|serde_json::from_str::<Value>(&s).ok());
    let parts: Vec<Value> = serde_json::from_str(&raw).map_err(internal)?;
    let part = parts.iter().enumerate().find(|(index,p)|frame_time(p).is_some()&&frame_index(p,*index,embedding.as_ref())==frame as u64).map(|(_,p)|p).ok_or(ApiError(StatusCode::NOT_FOUND,"frame_not_indexed"))?;
    let time=frame_time(part).ok_or(ApiError(StatusCode::NOT_FOUND,"frame_not_indexed"))?;
    if !crate::documents::is_video(&asset.name, &asset.kind) {
        return Err(ApiError(StatusCode::NOT_FOUND, "frame_not_indexed"));
    }
    let _permit = PREVIEWS
        .try_acquire()
        .map_err(|_| ApiError(StatusCode::TOO_MANY_REQUESTS, "frame_preview_busy"))?;
    let bytes = crate::documents::command(
        crate::audio::ffmpeg(),
        vec![
            "-nostdin".into(),
            "-v".into(),
            "error".into(),
            "-ss".into(),
            time.to_string().into(),
            "-i".into(),
            app.media.join(id).into_os_string(),
            "-frames:v".into(),
            "1".into(),
            "-vf".into(),
            "scale=480:480:force_original_aspect_ratio=decrease".into(),
            "-f".into(),
            "image2pipe".into(),
            "-vcodec".into(),
            "png".into(),
            "pipe:1".into(),
        ],
        15,
    )
    .await
    .map_err(|_| ApiError(StatusCode::BAD_GATEWAY, "frame_preview_failed"))?;
    Ok(Json(
        json!({"dataUrl":format!("data:image/png;base64,{}",base64::engine::general_purpose::STANDARD.encode(bytes))}),
    ))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn vectors_require_dimensions_and_finite_nonzero_values() {
        assert!(vector(&json!([1., 0.]), Some(2)).is_ok());
        assert!(vector(&json!([1., 0.]), Some(3)).is_err());
        assert!(vector(&json!([0., 0.]), None).is_err());
        assert!(is_image("x.avif", "attachment"));
    }
    #[tokio::test]
    #[ignore = "requires explicitly supplied test endpoint"]
    async fn live_visual_endpoint() {
        let p = Provider {
            id: "test".into(),
            kind: "embed".into(),
            protocol: "openai".into(),
            base_url: std::env::var("MEETILY_VISUAL_TEST_URL").unwrap(),
            model: "embedding".into(),
            api_key: Some(std::env::var("MEETILY_VISUAL_TEST_KEY").unwrap()),
            idle_seconds: 0,
            options: json!({}),
            request: Value::Null,
        };
        assert_eq!(probe(&p).await.unwrap(), 768);
    }
}

#[cfg(test)]
mod live_retrieval_tests {
    use super::*;
    use axum::body::{to_bytes, Body};
    use axum::http::Request;
    use sha2::{Digest, Sha256};
    use tower::ServiceExt;
    #[tokio::test]
    #[ignore = "requires explicitly supplied endpoint and private diagnostic fixtures"]
    async fn live_photos_and_video_retrieve_by_visual_content() {
        let fixtures =
            std::path::PathBuf::from(std::env::var("MEETILY_VISUAL_TEST_FIXTURES").unwrap());
        let temp = tempfile::tempdir().unwrap();
        let app = App::open(&temp.path().join("visual.sqlite3"))
            .await
            .unwrap();
        app.bootstrap("admin", "synthetic-visual-password".into())
            .await
            .unwrap();
        let owner: String = sqlx::query_scalar("SELECT id FROM users WHERE username='admin'")
            .fetch_one(&app.db)
            .await
            .unwrap();
        let p = Provider {
            id: "embed".into(),
            kind: "embed".into(),
            protocol: "openai".into(),
            base_url: std::env::var("MEETILY_VISUAL_TEST_URL").unwrap(),
            model: "embedding".into(),
            api_key: Some(std::env::var("MEETILY_VISUAL_TEST_KEY").unwrap()),
            idle_seconds: 0,
            options: json!({}),
            request: Value::Null,
        };
        sqlx::query("INSERT INTO model_providers(id,kind,config) VALUES('embed','embed',?)")
            .bind(serde_json::to_string(&p).unwrap())
            .execute(&app.db)
            .await
            .unwrap();
        sqlx::query("INSERT INTO workspace_documents(owner_id,kind,id,payload,revision) VALUES(?,'preferences','indexing',?,1)").bind(&owner).bind(json!({"imageEnabled":true,"videoEnabled":true,"ocrEnabled":false,"intervalSeconds":1,"decodeDevice":"cpu"}).to_string()).execute(&app.db).await.unwrap();
        sqlx::query("INSERT INTO library_meetings(id,owner_id,recording_id,title,created_at,duration,status,content,manifest_hash) VALUES('m',?,'r','Visual test','2026-01-01',4,'ready',?,'hash')").bind(&owner).bind(json!({"transcripts":[],"notes":{},"summary":null,"metadata":{}}).to_string()).execute(&app.db).await.unwrap();
        for (id, file, name, kind) in [
            ("feline", "preview-0.png", "photo.png", "attachment"),
            ("canine", "preview-4.png", "photo.png", "attachment"),
            ("vehicle", "input-2.avif", "photo.avif", "attachment"),
            ("clip", "clip.mp4", "clip.mp4", "video"),
        ] {
            let source = fixtures.join(file);
            let bytes = tokio::fs::read(source).await.unwrap();
            tokio::fs::write(app.media.join(id), &bytes).await.unwrap();
            sqlx::query("INSERT INTO library_assets(id,meeting_id,asset_key,name,kind,size,sha256,offset,complete) VALUES(?,'m',?,?,?,?, 'fixture',?,1)").bind(id).bind(id).bind(name).bind(kind).bind(bytes.len() as i64).bind(bytes.len() as i64).execute(&app.db).await.unwrap();
            crate::documents::enqueue(&app, &owner, id).await.unwrap();
            assert!(crate::documents::run_one(&app).await.unwrap());
            let row = sqlx::query("SELECT state,error FROM attachment_jobs WHERE asset_id=?")
                .bind(id)
                .fetch_one(&app.db)
                .await
                .unwrap();
            assert_eq!(
                row.get::<String, _>("state"),
                "done",
                "{}",
                row.get::<Option<String>, _>("error").unwrap_or_default()
            );
        }
        let token = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        sqlx::query("INSERT INTO sessions(token_hash,user_id,expires_at) VALUES(?,?,?)")
            .bind(hex::encode(Sha256::digest(token.as_bytes())))
            .bind(&owner)
            .bind(crate::now() + 300)
            .execute(&app.db)
            .await
            .unwrap();
        let routes = crate::router(app.clone());
        for (query, kind, expected) in [
            ("cat", "image", "feline"),
            ("dog", "image", "canine"),
            ("car", "image", "vehicle"),
            ("dog", "video", "clip"),
        ] {
            let response=routes.clone().oneshot(Request::builder().method("POST").uri("/api/v1/search").header("authorization",format!("Bearer {token}")).header("content-type","application/json").body(Body::from(json!({"query":query,"mode":"hybrid","meetingId":"m","sourceKinds":[kind]}).to_string())).unwrap()).await.unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            let body: Value = serde_json::from_slice(
                &to_bytes(response.into_body(), 4 * 1024 * 1024)
                    .await
                    .unwrap(),
            )
            .unwrap();
            assert_eq!(
                body[0]["attachmentId"], expected,
                "visual query {query}/{kind} did not rank its real fixture first"
            );
            if kind == "video" {
                assert!(body[0]["audioStartTime"].as_f64().unwrap() >= 1.);
                let index = body[0]["chunkId"]
                    .as_str()
                    .unwrap()
                    .rsplit(':')
                    .next()
                    .unwrap();
                let preview = routes
                    .clone()
                    .oneshot(
                        Request::builder()
                            .uri(format!("/api/v1/assets/clip/frames/{index}"))
                            .header("authorization", format!("Bearer {token}"))
                            .body(Body::empty())
                            .unwrap(),
                    )
                    .await
                    .unwrap();
                assert_eq!(preview.status(), StatusCode::OK);
                let preview: Value = serde_json::from_slice(
                    &to_bytes(preview.into_body(), 4 * 1024 * 1024)
                        .await
                        .unwrap(),
                )
                .unwrap();
                assert!(preview["dataUrl"]
                    .as_str()
                    .unwrap()
                    .starts_with("data:image/png;base64,"));
            }
        }
        app.close().await;
    }
}

#[cfg(test)]
mod frame_identity_tests {
    use super::*;
    #[test]
    fn search_and_preview_share_explicit_and_legacy_frame_identity() {
        let meta=serde_json::json!({"video_coverage":{"interval_seconds":5.0}});
        let explicit=serde_json::json!({"frame_index":7,"time":30.0});
        assert_eq!(frame_index(&explicit,99,Some(&meta)),7);
        let legacy=serde_json::json!({"location":"Video 15s"});
        assert_eq!(frame_time(&legacy),Some(15.0));
        // Multiple OCR passages for the same sampled image seek the same frame.
        assert_eq!(frame_index(&legacy,99,Some(&meta)),4);
        assert_eq!(frame_index(&legacy,100,Some(&meta)),4);
        assert_eq!(frame_time(&serde_json::json!({"time":-1})),None);
        assert_eq!(frame_time(&serde_json::json!({"location":"Page 2"})),None);
    }
}

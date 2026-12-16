//! Durable serial attachment work. Originals and a previous successful index survive failure.
use crate::{internal, now, ApiError, App};
use axum::http::StatusCode;
use serde_json::{json, Value};
use sqlx::Row;
use std::{
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::io::AsyncReadExt;
pub fn child_main() -> bool {
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() != Some(std::ffi::OsStr::new("--meetily-extract-document")) {
        return false;
    }
    let result = (|| -> anyhow::Result<_> {
        let file = args
            .next()
            .ok_or_else(|| anyhow::anyhow!("Missing document"))?;
        let name = args
            .next()
            .ok_or_else(|| anyhow::anyhow!("Missing document name"))?;
        crate::document_parser::extract_named(Path::new(&file), Path::new(&name))
    })();
    let out = match result {
        Ok(parts) => json!({"parts":parts}),
        Err(_) => json!({"error":"document_extraction_failed"}),
    };
    println!("{out}");
    true
}
pub async fn enqueue(app: &App, owner: &str, id: &str) -> Result<(), ApiError> {
    let _lock = app.storage.lock().await;
    let a = crate::library::own_asset(app, owner, id).await?;
    if !a.complete
        || a.size > 64 * 1024 * 1024
        || !["attachment", "image", "video"].contains(&a.kind.as_str())
        || a.key == a.name
            && [
                "metadata.json",
                "transcript.json",
                "transcripts.json",
                "transcript.txt",
            ]
            .contains(&a.name.as_str())
    {
        return Err(ApiError(
            StatusCode::UNPROCESSABLE_ENTITY,
            "attachment_not_ready_or_exceeds_64mb",
        ));
    }
    sqlx::query("INSERT INTO attachment_indexes(asset_id,owner_id,text,enabled,indexed_at) VALUES(?,?,'',1,0) ON CONFLICT(asset_id) DO NOTHING").bind(id).bind(owner).execute(&app.db).await.map_err(internal)?;
    sqlx::query(
        "INSERT OR IGNORE INTO attachment_jobs(id,owner_id,asset_id,created_at) VALUES(?,?,?,?)",
    )
    .bind(uuid::Uuid::new_v4().to_string())
    .bind(owner)
    .bind(id)
    .bind(now())
    .execute(&app.db)
    .await
    .map_err(internal)?;
    Ok(())
}
/// All external parsers are kill-on-drop children with bounded stdout and wall time.
async fn command(
    program: PathBuf,
    args: Vec<std::ffi::OsString>,
    seconds: u64,
) -> Result<Vec<u8>, String> {
    let mut cmd = tokio::process::Command::new(program);
    cmd.args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    {
        cmd.creation_flags(0x08000000);
    }
    let mut child = cmd.spawn().map_err(|_| "document_tool_unavailable")?;
    let mut stdout = child.stdout.take().ok_or("document_stdout_unavailable")?;
    let result = tokio::time::timeout(Duration::from_secs(seconds), async {
        let mut bytes = vec![];
        (&mut stdout)
            .take(32 * 1024 * 1024 + 1)
            .read_to_end(&mut bytes)
            .await
            .map_err(|_| "document_output_failed")?;
        if bytes.len() > 32 * 1024 * 1024 {
            return Err("document_output_limit");
        };
        let status = child.wait().await.map_err(|_| "document_wait_failed")?;
        if !status.success() {
            return Err("document_tool_failed");
        };
        Ok(bytes)
    })
    .await;
    match result {
        Ok(Ok(bytes)) => Ok(bytes),
        Ok(Err(e)) => {
            let _ = child.kill().await;
            let _ = child.wait().await;
            Err(e.into())
        }
        Err(_) => {
            let _ = child.kill().await;
            let _ = child.wait().await;
            Err("document_tool_timeout".into())
        }
    }
}
async fn ocr(path: &Path) -> Result<String, String> {
    let bytes = command(
        std::env::var_os("MEETILY_TESSERACT")
            .map(PathBuf::from)
            .unwrap_or_else(|| "tesseract".into()),
        vec![
            path.as_os_str().into(),
            "stdout".into(),
            "-l".into(),
            std::env::var_os("MEETILY_OCR_LANGUAGES").unwrap_or_else(|| "eng".into()),
        ],
        30,
    )
    .await?;
    String::from_utf8(bytes).map_err(|_| "ocr_output_not_utf8".into())
}
async fn extract(
    app: &App,
    id: &str,
    name: &str,
    work: &Path,
) -> Result<Vec<crate::document_parser::Part>, String> {
    let began = std::time::Instant::now();
    let source = app.media.join(id);
    let ext = name.rsplit('.').next().unwrap_or("").to_lowercase();
    if ["png", "jpg", "jpeg", "webp", "tif", "tiff", "bmp"].contains(&ext.as_str()) {
        return Ok(vec![crate::document_parser::Part {
            location: "Image OCR".into(),
            text: ocr(&source).await?,
        }]);
    }
    if ["mp4", "webm", "mkv", "mov", "avi"].contains(&ext.as_str()) {
        let ffmpeg = crate::audio::ffmpeg();
        command(
            ffmpeg,
            vec![
                "-nostdin".into(),
                "-v".into(),
                "error".into(),
                "-i".into(),
                source.as_os_str().into(),
                "-vf".into(),
                "fps=1/30,scale=1280:-2".into(),
                "-frames:v".into(),
                "120".into(),
                work.join("frame-%03d.png").into_os_string(),
            ],
            120,
        )
        .await?;
        let mut parts = vec![];
        for i in 1..=120 {
            if began.elapsed() > Duration::from_secs(600) {
                return Err("attachment_ocr_time_budget".into());
            }
            let file = work.join(format!("frame-{i:03}.png"));
            if !file.exists() {
                break;
            }
            parts.push(crate::document_parser::Part {
                location: format!("Video {}s", (i - 1) * 30),
                text: ocr(&file).await?,
            });
        }
        return Ok(parts);
    }
    let bytes = command(
        std::env::var_os("MEETILY_DOCUMENT_BIN")
            .map(PathBuf::from)
            .map(Ok)
            .unwrap_or_else(std::env::current_exe)
            .map_err(|_| "server_executable_unavailable")?,
        vec![
            "--meetily-extract-document".into(),
            source.into_os_string(),
            name.into(),
        ],
        60,
    )
    .await?;
    let value: Value = serde_json::from_slice(&bytes).map_err(|_| "document_output_invalid")?;
    if value.get("error").is_some() {
        return Err("document_extraction_failed".into());
    }
    let parts: Vec<crate::document_parser::Part> =
        serde_json::from_value(value["parts"].clone()).map_err(|_| "document_passages_invalid")?;
    if ext == "pdf" && parts.iter().all(|p| p.text.trim().is_empty()) {
        command(
            "pdftoppm".into(),
            vec![
                "-f".into(),
                "1".into(),
                "-l".into(),
                "50".into(),
                "-scale-to".into(),
                "1600".into(),
                "-png".into(),
                app.media.join(id).into_os_string(),
                work.join("page").into_os_string(),
            ],
            120,
        )
        .await?;
        let mut files = tokio::fs::read_dir(work)
            .await
            .map_err(|_| "pdf_pages_unavailable")?;
        let mut paths = vec![];
        while let Some(entry) = files
            .next_entry()
            .await
            .map_err(|_| "pdf_page_unavailable")?
        {
            if entry.path().extension().is_some_and(|e| e == "png") {
                paths.push(entry.path())
            }
        }
        paths.sort();
        let mut result = vec![];
        for path in paths {
            if began.elapsed() > Duration::from_secs(600) {
                return Err("attachment_ocr_time_budget".into());
            }
            result.push(crate::document_parser::Part {
                location: format!(
                    "Page {} (OCR)",
                    path.file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .trim_start_matches("page-")
                ),
                text: ocr(&path).await?,
            });
        }
        return Ok(result);
    }
    Ok(parts)
}
pub async fn worker(app: App) {
    let _ = sqlx::query("UPDATE attachment_jobs SET state='queued' WHERE state='running'")
        .execute(&app.db)
        .await;
    loop {
        match run_one(&app).await {
            Ok(true) => {}
            _ => tokio::time::sleep(Duration::from_millis(500)).await,
        }
    }
}
pub async fn run_one(app: &App) -> Result<bool, ApiError> {
    let Some(row)=sqlx::query("SELECT id,owner_id,asset_id FROM attachment_jobs WHERE state='queued' ORDER BY created_at,rowid LIMIT 1").fetch_optional(&app.db).await.map_err(internal)?else{return Ok(false)};
    let job: String = row.get("id");
    let owner: String = row.get("owner_id");
    let asset: String = row.get("asset_id");
    if sqlx::query(
        "UPDATE attachment_jobs SET state='running',error=NULL WHERE id=? AND state='queued'",
    )
    .bind(&job)
    .execute(&app.db)
    .await
    .map_err(internal)?
    .rows_affected()
        == 0
    {
        return Ok(true);
    }
    let work = app.media.join(format!("extract-{}", uuid::Uuid::new_v4()));
    let result: Result<(String, String, Option<String>), String> = async {
        let a = crate::library::own_asset(app, &owner, &asset)
            .await
            .map_err(|_| "attachment_unavailable")?;
        tokio::fs::create_dir(&work)
            .await
            .map_err(|_| "document_scratch_unavailable")?;
        let parts = extract(app, &asset, &a.name, &work).await?;
        let text = parts
            .iter()
            .map(|p| format!("{}: {}", p.location, p.text))
            .collect::<Vec<_>>()
            .join("\n");
        if text.len() > 200000 {
            return Err("attachment_extracted_text_exceeds_200kb".into());
        }
        let configured: bool =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM model_providers WHERE kind='embed')")
                .fetch_one(&app.db)
                .await
                .map_err(|_| "provider_lookup_failed")?;
        let began = std::time::Instant::now();
        let mut encoded = vec![];
        let mut aggregate: Vec<f64> = vec![];
        let mut model_identity = None;
        let mut count = 0;
        for part in &parts {
            let chars = part.text.chars().collect::<Vec<_>>();
            for chunk in chars.chunks(1800) {
                if began.elapsed() > Duration::from_secs(900) {
                    return Err("attachment_embedding_time_budget".into());
                }
                if encoded.len() >= 128 {
                    return Err("attachment_passage_limit_128".into());
                }
                let text = chunk.iter().collect::<String>();
                let mut value = json!({"location":part.location,"text":text});
                if configured && !text.trim().is_empty() {
                    let (identity, vector) = crate::processing::embed_query(app, &text)
                        .await
                        .map_err(|_| "attachment_embedding_failed")?;
                    if vector.len() > 4096 {
                        return Err("attachment_embedding_dimension_limit_4096".into());
                    }
                    if model_identity.as_ref().is_some_and(|old| old != &identity)
                        || !aggregate.is_empty() && aggregate.len() != vector.len()
                    {
                        return Err("attachment_embedding_model_changed".into());
                    }
                    if aggregate.is_empty() {
                        aggregate = vec![0.; vector.len()]
                    }
                    for (sum, v) in aggregate.iter_mut().zip(&vector) {
                        *sum += v
                    }
                    count += 1;
                    model_identity = Some(identity);
                    value["embedding"] = json!(vector);
                }
                encoded.push(value);
            }
        }
        let embedding = model_identity.map(|identity| {
            for v in &mut aggregate {
                *v /= count.max(1) as f64
            }
            json!({"model_identity":identity,"vector":aggregate}).to_string()
        });
        Ok((text, json!(encoded).to_string(), embedding))
    }
    .await;
    // Scratch path is generated here beneath media, never supplied by clients.
    let _ = tokio::fs::remove_dir_all(&work).await;
    let _lock = app.storage.lock().await;
    match result {
        Ok((text, parts, embedding)) => {
            let mut tx = app.db.begin().await.map_err(internal)?;
            let exists: bool =
                sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM library_assets WHERE id=?)")
                    .bind(&asset)
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(internal)?;
            if !exists {
                return Ok(true);
            }
            sqlx::query(
                "UPDATE attachment_indexes SET text=?,indexed_at=? WHERE asset_id=? AND owner_id=?",
            )
            .bind(text)
            .bind(now())
            .bind(&asset)
            .bind(&owner)
            .execute(&mut *tx)
            .await
            .map_err(internal)?;
            sqlx::query("INSERT INTO attachment_passages(asset_id,passages,embedding) VALUES(?,?,?) ON CONFLICT(asset_id) DO UPDATE SET passages=excluded.passages,embedding=excluded.embedding").bind(&asset).bind(parts).bind(embedding).execute(&mut *tx).await.map_err(internal)?;
            sqlx::query("UPDATE attachment_jobs SET state='done' WHERE id=?")
                .bind(job)
                .execute(&mut *tx)
                .await
                .map_err(internal)?;
            tx.commit().await.map_err(internal)?;
        }
        Err(e) => {
            sqlx::query("UPDATE attachment_jobs SET state='failed',error=? WHERE id=?")
                .bind(e)
                .bind(job)
                .execute(&app.db)
                .await
                .map_err(internal)?;
        }
    }
    Ok(true)
}

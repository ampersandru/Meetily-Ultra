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
pub(crate) const VIDEO_SQL:&str="(a.kind='video' OR lower(a.name) LIKE '%.mp4' OR lower(a.name) LIKE '%.webm' OR lower(a.name) LIKE '%.mkv' OR lower(a.name) LIKE '%.mov' OR lower(a.name) LIKE '%.avi')";
pub(crate) fn is_video(name:&str,kind:&str)->bool{kind=="video"||["mp4","webm","mkv","mov","avi"].contains(&name.rsplit('.').next().unwrap_or("").to_ascii_lowercase().as_str())}
pub(crate) fn video_limit()->u64{std::env::var("MEETILY_VIDEO_MAX_BYTES").ok().and_then(|s|s.parse().ok()).unwrap_or(2*1024*1024*1024u64).clamp(64*1024*1024,8*1024*1024*1024)}
pub(crate) fn input_limit(name:&str,kind:&str)->u64{if is_video(name,kind){video_limit()}else{64*1024*1024}}
fn is_sidecar(a: &meetily_server_client::library::Asset) -> bool {
    a.kind == "recording_metadata"
        || (a.key == a.name
            && [
                "metadata.json",
                "transcript.json",
                "transcripts.json",
                "transcript.txt",
            ]
            .contains(&a.name.as_str()))
}
async fn auto_index_enabled(app: &App, owner: &str) -> Result<bool, ApiError> {
    let payload: Option<String> = sqlx::query_scalar(
        "SELECT payload FROM workspace_documents WHERE owner_id=? AND kind='preferences' AND id='attachment-indexing'",
    )
    .bind(owner)
    .fetch_optional(&app.db)
    .await
    .map_err(internal)?;
    let Some(raw) = payload else {
        return Ok(true);
    };
    let Ok(val) = serde_json::from_str::<Value>(&raw) else {
        return Ok(true);
    };
    if val.get("autoIndex").and_then(Value::as_bool) == Some(false)
        || val.get("enabled").and_then(Value::as_bool) == Some(false)
    {
        return Ok(false);
    }
    Ok(true)
}
/// Durable auto-index admission after verified attachment finalization.
/// Never holds `app.storage` across caller recursion; respects user preferences and AI selection.
pub async fn enqueue_auto(
    app: &App,
    owner: &str,
    a: &meetily_server_client::library::Asset,
) -> Result<bool, ApiError> {
    if !a.complete || a.size > input_limit(&a.name,&a.kind) || !["attachment","image","video"].contains(&a.kind.as_str()) || is_sidecar(a) {
        return Ok(false);
    }
    if !crate::index_settings::load(app,owner).await?.allows(&a.name,&a.kind) || !auto_index_enabled(app, owner).await? {
        return Ok(false);
    }
    if is_video(&a.name,&a.kind){
        let meeting_id:Option<String>=sqlx::query_scalar("SELECT meeting_id FROM library_assets WHERE id=?").bind(&a.id).fetch_one(&app.db).await.map_err(internal)?;
        if let Some(id)=meeting_id{let meeting=crate::library::owned(app,owner,&id).await?;if meeting.content.metadata["remote_video_frames"]==false{return Ok(false);}}
    }
    let _lock = app.storage.lock().await;
    let existing_index: Option<(i64, i64)> = sqlx::query_as(
        "SELECT enabled,indexed_at FROM attachment_indexes WHERE asset_id=? AND owner_id=?",
    )
    .bind(&a.id)
    .bind(owner)
    .fetch_optional(&app.db)
    .await
    .map_err(internal)?;
    if let Some((enabled, indexed_at)) = existing_index {
        if enabled==0{return Ok(false);}
        if indexed_at>0{
            if !crate::index_settings::load(app,owner).await?.semantic_search_enabled||!(crate::visual::is_image(&a.name,&a.kind)||is_video(&a.name,&a.kind)){return Ok(false);}
            let version:Option<i64>=sqlx::query_scalar("SELECT CASE WHEN json_valid(embedding) THEN COALESCE(json_extract(embedding,'$.visual_version'),0) ELSE 0 END FROM attachment_passages WHERE asset_id=?").bind(&a.id).fetch_optional(&app.db).await.map_err(internal)?;
            if version.unwrap_or(0)>=1{return Ok(false);}
        }
    }
    let has_job: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM attachment_jobs WHERE asset_id=? AND owner_id=? AND state IN ('queued','running','done'))",
    )
    .bind(&a.id)
    .bind(owner)
    .fetch_one(&app.db)
    .await
    .map_err(internal)?;
    if has_job && existing_index.is_none_or(|(_,indexed)|indexed==0) {
        return Ok(false);
    }
    let active:bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM attachment_jobs WHERE asset_id=? AND state IN ('queued','running','cancel_requested'))").bind(&a.id).fetch_one(&app.db).await.map_err(internal)?;if active{return Ok(false);}
    let mut tx=app.db.begin().await.map_err(internal)?;
    sqlx::query("INSERT INTO attachment_indexes(asset_id,owner_id,text,enabled,indexed_at) VALUES(?,?,'',1,0) ON CONFLICT(asset_id) DO NOTHING").bind(&a.id).bind(owner).execute(&mut *tx).await.map_err(internal)?;
    sqlx::query(
        "INSERT OR IGNORE INTO attachment_jobs(id,owner_id,asset_id,created_at) VALUES(?,?,?,?)",
    )
    .bind(uuid::Uuid::new_v4().to_string())
    .bind(owner)
    .bind(&a.id)
    .bind(now())
    .execute(&mut *tx)
    .await
    .map_err(internal)?;
    tx.commit().await.map_err(internal)?;
    Ok(true)
}
pub async fn enqueue(app: &App, owner: &str, id: &str) -> Result<(), ApiError> {
    let _lock = app.storage.lock().await;
    let a = crate::library::own_asset(app, owner, id).await?;
    if !a.complete
        || a.size > input_limit(&a.name,&a.kind)
        || !["attachment", "image", "video"].contains(&a.kind.as_str())
        || is_sidecar(&a)
    {
        return Err(ApiError(
            StatusCode::UNPROCESSABLE_ENTITY,
            "asset_not_ready_or_exceeds_type_size_limit",
        ));
    }
    let active: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM attachment_jobs WHERE asset_id=? AND owner_id=? AND state IN ('queued','running'))",
    )
    .bind(id)
    .bind(owner)
    .fetch_one(&app.db)
    .await
    .map_err(internal)?;
    if active {
        return Ok(());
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
pub(crate) async fn command(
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
async fn legacy_doc_extract(
    path: &Path,
    name: &str,
) -> Result<Vec<crate::document_parser::Part>, String> {
    let program = std::env::var_os("MEETILY_ANTIWORD")
        .map(PathBuf::from)
        .unwrap_or_else(|| "antiword".into());
    let args = vec![
        "-m".into(),
        "UTF-8.txt".into(),
        path.as_os_str().into(),
    ];
    match command(program, args, 30).await {
        Ok(bytes) => {
            let text = String::from_utf8(bytes).map_err(|_| "legacy_doc_output_not_utf8".to_string())?;
            let trimmed = text.trim();
            if trimmed.is_empty() {
                return Err("legacy_doc_empty_output".into());
            }
            Ok(vec![crate::document_parser::Part {
                location: "Legacy Word (.doc)".into(),
                text: trimmed.to_string(),
                filename_only: false,
            }])
        }
        Err(e) if e == "document_tool_unavailable" => Ok(vec![crate::document_parser::Part {
            location: "Filename only (legacy .doc converter unavailable; configure MEETILY_ANTIWORD or save as .docx)".into(),
            text: crate::document_parser::safe_filename(Path::new(name)),
            filename_only: true,
        }]),
        Err(e) => Err(format!("legacy_doc_{e}")),
    }
}
fn video_frame_limit()->usize{std::env::var("MEETILY_VIDEO_MAX_FRAMES").ok().and_then(|s|s.parse().ok()).unwrap_or(512).clamp(1,2000)}
fn video_interval(requested:u32,duration:Option<f64>,limit:usize)->f64{(requested as f64).max(duration.filter(|d|d.is_finite()&&*d>0.).unwrap_or(0.)/(limit.max(1) as f64))}
async fn video_duration(source:&Path)->Option<f64>{
 let executable=std::env::var_os("MEETILY_FFPROBE").map(PathBuf::from).unwrap_or_else(||"ffprobe".into());
 let bytes=command(executable,vec!["-v".into(),"error".into(),"-show_entries".into(),"format=duration".into(),"-of".into(),"json".into(),source.as_os_str().into()],15).await.ok()?;
 serde_json::from_slice::<Value>(&bytes).ok()?["format"]["duration"].as_str()?.parse::<f64>().ok().filter(|d|d.is_finite()&&*d>0.)
}
async fn extract(
    app: &App,
    id: &str,
    name: &str,
    work: &Path,
    settings: &crate::index_settings::Settings,
    coverage:&mut Option<Value>,
) -> Result<Vec<crate::document_parser::Part>, String> {
    let began = std::time::Instant::now();
    let source = app.media.join(id);
    let ext = name.rsplit('.').next().unwrap_or("").to_lowercase();
    if crate::visual::is_image(name,""){
        let image=crate::visual::normalize(app,id,work).await?;
        if !settings.ocr_enabled{return Ok(vec![]);}
        return Ok(vec![crate::document_parser::Part{location:"Image OCR".into(),text:ocr(&image).await?,filename_only:false}]);
    }
    if ["mp4", "webm", "mkv", "mov", "avi"].contains(&ext.as_str()) {
        let ffmpeg = crate::audio::ffmpeg();
        let duration=video_duration(&source).await;let limit=video_frame_limit();let interval=video_interval(settings.interval_seconds,duration,limit);
        let mut decode:Vec<std::ffi::OsString>=vec![];
        if settings.decode_device!="cpu"{
            decode.extend(["-hwaccel".into(),if settings.decode_device=="gpu"{"cuda".into()}else{"auto".into()}]);
            if !settings.gpu_device.is_empty(){decode.extend(["-hwaccel_device".into(),settings.gpu_device.clone().into()]);}
        }
        let args:Vec<std::ffi::OsString>=vec![
                "-nostdin".into(),
                "-y".into(),
                "-v".into(),
                "error".into(),
                "-i".into(),
                source.as_os_str().into(),
                "-vf".into(),
                format!("fps=1/{interval:.6},scale=1280:-2").into(),
                "-frames:v".into(),
                limit.to_string().into(),
                work.join("frame-%03d.png").into_os_string(),
];
        decode.extend(args.clone());
        if let Err(error)=command(ffmpeg.clone(),decode,120).await{
            if settings.decode_device=="cpu"||!settings.cpu_fallback{return Err(error);}
            command(ffmpeg,args,120).await?;
        }
        let mut parts = vec![];
        let mut previous_hash=None;
        let mut sampled=0;
        for i in 1..=limit {
            if began.elapsed() > Duration::from_secs(600) {
                return Err("attachment_ocr_time_budget".into());
            }
            let file = work.join(format!("frame-{i:03}.png"));
            if !file.exists() {
                break;
            }
            sampled+=1;
            if settings.skip_similar{
                use sha2::{Digest,Sha256};
                let bytes=tokio::fs::read(&file).await.map_err(|_|"video_frame_unavailable")?;
                let hash=Sha256::digest(&bytes).to_vec();
                if previous_hash.as_ref()==Some(&hash){continue;}previous_hash=Some(hash);
            }
            if settings.ocr_enabled{parts.push(crate::document_parser::Part {
                location: format!("Video {:.2}s", (i - 1) as f64 * interval),
                text: ocr(&file).await?,
                filename_only: false,
            });}
        }
        *coverage=Some(json!({"duration_seconds":duration,"interval_seconds":interval,"sampled_frames":sampled,"ocr_frames":parts.len(),"max_frames":limit,"duration_known":duration.is_some()}));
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
    if settings.ocr_enabled && ext == "pdf" && parts.iter().all(|p| p.text.trim().is_empty()) {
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
                filename_only: false,
            });
        }
        return Ok(result);
    }
    if ext == "doc" && parts.iter().all(|p| p.filename_only) {
        return legacy_doc_extract(&app.media.join(id), name).await;
    }
    Ok(parts)
}
async fn is_canceled(app: &App, job: &str) -> Result<bool, String> {
    let state: Option<String> = sqlx::query_scalar("SELECT state FROM attachment_jobs WHERE id=?")
        .bind(job)
        .fetch_optional(&app.db)
        .await
        .map_err(|_| "job_state_unavailable".to_string())?;
    Ok(matches!(state.as_deref(), Some("cancel_requested" | "canceled") | None))
}
async fn update_progress(app: &App, job: &str, stage: &str, progress: Option<i64>) {
    let _ = sqlx::query(
        "UPDATE attachment_jobs SET stage=?,progress=? WHERE id=? AND state='running'",
    )
    .bind(stage)
    .bind(progress)
    .bind(job)
    .execute(&app.db)
    .await;
}
/// Bounded recovery includes completed videos/images, not just document assets.
/// Enqueue rechecks owner policy, AI selection and deduplicates under storage lock.
pub(crate) async fn recover_missing(app:&App,owner:Option<&str>)->Result<usize,ApiError>{
 let sql=format!("SELECT a.id,COALESCE(m.owner_id,g.owner_id) AS owner_id FROM library_assets a LEFT JOIN library_meetings m ON m.id=a.meeting_id LEFT JOIN library_groups g ON g.id=a.group_id WHERE a.complete=1 AND a.kind IN ('attachment','image','video') AND (a.size<=67108864 OR ({} AND a.size<=?)) AND (m.id IS NULL OR m.deleted=0) AND COALESCE(m.owner_id,g.owner_id) IS NOT NULL AND (? IS NULL OR COALESCE(m.owner_id,g.owner_id)=?) AND NOT EXISTS(SELECT 1 FROM attachment_indexes i WHERE i.asset_id=a.id AND i.enabled=0) AND NOT EXISTS(SELECT 1 FROM attachment_jobs j WHERE j.asset_id=a.id AND j.state IN ('queued','running','cancel_requested','failed')) AND (NOT EXISTS(SELECT 1 FROM attachment_indexes i WHERE i.asset_id=a.id AND i.indexed_at>0) OR ({} AND NOT EXISTS(SELECT 1 FROM attachment_passages p WHERE p.asset_id=a.id AND CASE WHEN json_valid(p.embedding) THEN COALESCE(json_extract(p.embedding,'$.visual_version'),0)>=1 ELSE 0 END))) ORDER BY a.rowid DESC LIMIT 500",VIDEO_SQL,crate::visual::ASSET_SQL);
 let rows=sqlx::query(&sql).bind(video_limit() as i64).bind(owner).bind(owner).fetch_all(&app.db).await.map_err(internal)?;
 let mut admitted=0;for row in rows{let id:String=row.get("id");let owner:String=row.get("owner_id");let asset=crate::library::own_asset(app,&owner,&id).await?;if enqueue_auto(app,&owner,&asset).await?{admitted+=1;}}
 Ok(admitted)
}
pub async fn worker(app: App) {
    let _ = sqlx::query(
        "UPDATE attachment_jobs SET state=CASE WHEN state='cancel_requested' THEN 'canceled' ELSE 'queued' END, stage=CASE WHEN state='cancel_requested' THEN 'canceled' ELSE 'queued' END, progress=NULL WHERE state IN ('running','cancel_requested')",
    )
    .execute(&app.db)
    .await;
    if let Err(error)=recover_missing(&app,None).await{eprintln!("Index recovery failed: {:?}",error);}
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
        "UPDATE attachment_jobs SET state='running',stage='extracting',progress=5,error=NULL WHERE id=? AND state='queued'",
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
        if is_canceled(app, &job).await? {
            return Err("canceled".into());
        }
        let a = crate::library::own_asset(app, &owner, &asset)
            .await
            .map_err(|_| "attachment_unavailable")?;
        tokio::fs::create_dir(&work)
            .await
            .map_err(|_| "document_scratch_unavailable")?;
        let max_text_bytes = std::env::var("MEETILY_ATTACHMENT_MAX_TEXT_BYTES")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(4 * 1024 * 1024)
            .clamp(200_000, 16 * 1024 * 1024);
        let max_passages = std::env::var("MEETILY_ATTACHMENT_MAX_PASSAGES")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(10_000)
            .clamp(128, 20_000);
        let embed_batch_size = std::env::var("MEETILY_ATTACHMENT_EMBED_BATCH_SIZE")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(32)
            .clamp(1, 128);
        let max_embed_passages = std::env::var("MEETILY_ATTACHMENT_MAX_EMBED_PASSAGES")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(1_000)
            .clamp(1, max_passages);

        let policy=crate::index_settings::load(app,&owner).await.map_err(|_|"indexing_settings_unavailable")?;
        if !policy.allows(&a.name,&a.kind){return Err("indexing_disabled_for_source_in_settings".into());}
        let mut video_coverage=None;
        let parts = extract(app, &asset, &a.name, &work,&policy,&mut video_coverage).await?;
        if is_canceled(app, &job).await? {
            return Err("canceled".into());
        }
        update_progress(app, &job, "chunking", Some(20)).await;
        let text = parts
            .iter()
            .map(|p| format!("{}: {}", p.location, p.text))
            .collect::<Vec<_>>()
            .join("\n");
        if text.len() > max_text_bytes {
            return Err("attachment_extracted_text_exceeds_limit".into());
        }
        let configured: bool =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM model_providers WHERE kind='embed')")
                .fetch_one(&app.db)
                .await
                .map_err(|_| "provider_lookup_failed")?;
        let configured=configured&&policy.semantic_search_enabled;
        let mut encoded = vec![];
        let mut embeddable_indices = vec![];
        for part in &parts {
            let chars = part.text.chars().collect::<Vec<_>>();
            for chunk in chars.chunks(1800) {
                if encoded.len() >= max_passages {
                    return Err("attachment_passage_limit_exceeded".into());
                }
                let chunk_text = chunk.iter().collect::<String>();
                if !part.filename_only && !chunk_text.trim().is_empty() {
                    embeddable_indices.push(encoded.len());
                }
                if part.filename_only {
                    encoded.push(json!({"location":part.location,"text":chunk_text,"filename_only":true}));
                } else {
                    encoded.push(json!({"location":part.location,"text":chunk_text}));
                }
            }
        }
        // Keep visual provenance separate from OCR text, including frame seek identity.
        for part in &mut encoded{
            let location=part["location"].as_str().unwrap_or("");
            if is_video(&a.name,&a.kind){
                if let Some(time)=location.strip_prefix("Video ").and_then(|s|s.strip_suffix('s')).and_then(|s|s.parse::<f64>().ok()){
                    let interval=video_coverage.as_ref().and_then(|v|v["interval_seconds"].as_f64()).unwrap_or(policy.interval_seconds as f64);
                    part["source_type"]=json!("video_ocr");part["time"]=json!(time);part["frame_index"]=json!((time/interval).round() as usize+1);
                }
            }else if crate::visual::is_image(&a.name,&a.kind){part["source_type"]=json!("image_ocr");}
        }
        let began = std::time::Instant::now();
        let mut aggregate: Vec<f64> = vec![];
        let mut model_identity = None;
        let mut input_format_name: Option<&'static str> = None;
        let mut embedded_count = 0usize;
        let mut total_embeddable = embeddable_indices.len();
        if configured && !embeddable_indices.is_empty() {
            let target = total_embeddable.min(max_embed_passages);
            for batch_indices in embeddable_indices[..target].chunks(embed_batch_size) {
                if is_canceled(app, &job).await? {
                    return Err("canceled".into());
                }
                if began.elapsed() > Duration::from_secs(900) {
                    if embedded_count == 0 {
                        return Err("attachment_embedding_time_budget".into());
                    }
                    break;
                }
                let pct = 20 + ((embedded_count * 75) / target.max(1)) as i64;
                update_progress(
                    app,
                    &job,
                    &format!("embedding {embedded_count}/{target}"),
                    Some(pct.clamp(20, 95)),
                )
                .await;
                let batch_texts = batch_indices
                    .iter()
                    .map(|&idx| encoded[idx]["text"].as_str().unwrap_or("").to_string())
                    .collect::<Vec<_>>();
                let (identity, input_format, vectors) =
                    crate::processing::embed_batch_documents(app, &batch_texts, Some(&a.name))
                        .await
                        .map_err(|_| "attachment_embedding_failed")?;
                for (&idx, vector) in batch_indices.iter().zip(vectors.into_iter()) {
                    if vector.len() > 4096 {
                        return Err("attachment_embedding_dimension_limit_4096".into());
                    }
                    if model_identity.as_ref().is_some_and(|old| old != &identity)
                        || !aggregate.is_empty() && aggregate.len() != vector.len()
                    {
                        return Err("attachment_embedding_model_changed".into());
                    }
                    if aggregate.is_empty() {
                        aggregate = vec![0.; vector.len()];
                    }
                    for (sum, v) in aggregate.iter_mut().zip(&vector) {
                        *sum += v;
                    }
                    embedded_count += 1;
                    model_identity = Some(identity.clone());
                    input_format_name = Some(input_format);
                    encoded[idx]["embedding"] = json!(vector);
                }
                tokio::task::yield_now().await;
            }
        }
        let mut visual_count=0usize;let mut visual_total=0usize;
        if configured&&(crate::visual::is_image(&a.name,&a.kind)||is_video(&a.name,&a.kind)){
            let mut sources=vec![];
            if crate::visual::is_image(&a.name,&a.kind){sources.push((work.join("image-visual.png"),None,0));}
            else{
                let interval=video_coverage.as_ref().and_then(|v|v["interval_seconds"].as_f64()).unwrap_or(policy.interval_seconds as f64);
                let mut previous=None;
                for index in 1..=video_frame_limit(){let path=work.join(format!("frame-{index:03}.png"));if !path.exists(){break;}if policy.skip_similar{use sha2::{Digest,Sha256};let bytes=tokio::fs::read(&path).await.map_err(|_|"visual_frame_unavailable")?;let hash=Sha256::digest(bytes).to_vec();if previous.as_ref()==Some(&hash){continue;}previous=Some(hash);}sources.push((path,Some((index-1) as f64*interval),index));}
            }
            visual_total=sources.len();total_embeddable+=visual_total;
            if visual_total>0{
                update_progress(app,&job,"checking visual embedding capability",Some(25)).await;
                let(p,dimensions)=crate::visual::provider(app).await?;
                let identity=crate::processing::embedding_model_identity(&p);
                if model_identity.as_ref().is_some_and(|old|old!=&identity)||!aggregate.is_empty()&&aggregate.len()!=dimensions{return Err("visual_and_text_embedding_spaces_differ".into());}
                if aggregate.is_empty(){aggregate.resize(dimensions,0.);}
                let capacity=max_embed_passages.saturating_sub(embedded_count);
                if capacity==0{return Err("visual_embedding_budget_exhausted".into());}
                for(path,time,index)in sources.into_iter().take(capacity){
                    if is_canceled(app,&job).await?{return Err("canceled".into());}
                    if began.elapsed()>Duration::from_secs(900){return Err("visual_embedding_time_budget".into());}
                    update_progress(app,&job,&format!("visual embedding {visual_count}/{visual_total}"),Some(25+((visual_count*65)/visual_total.max(1)) as i64)).await;
                    let bytes=tokio::fs::read(&path).await.map_err(|_|"visual_image_unavailable")?;
                    let vector=crate::visual::embed(app,&p,&bytes,dimensions).await?;
                    for(total,value)in aggregate.iter_mut().zip(&vector){*total+=value;}
                    let source=if time.is_some(){"video"}else{"image"};
                    encoded.push(json!({"source_type":source,"time":time,"frame_index":index,"location":time.map(|t|format!("Video {t:.2}s")).unwrap_or_else(||"Attached image".into()),"text":"Visual similarity evidence only; image contents have not been transcribed or described.","embedding":vector}));
                    visual_count+=1;embedded_count+=1;model_identity=Some(identity.clone());
                }
            }
        }
        update_progress(app, &job, "saving", Some(96)).await;
        let serialized_passages = json!(encoded).to_string();
        if serialized_passages.len() > 32 * 1024 * 1024 {
            return Err("attachment_passages_storage_limit_exceeded".into());
        }
        let embedding = model_identity.map(|identity| {
            for v in &mut aggregate {
                *v /= embedded_count.max(1) as f64;
            }
            json!({
                "model_identity": identity,
                "input_format": input_format_name.unwrap_or("plain"),
                "vector": aggregate,
                "embedded_passages": embedded_count,
                "total_passages": total_embeddable,
                "complete": embedded_count == total_embeddable,
                "video_coverage":video_coverage.clone(),
                "visual_version":if visual_total>0{1}else{0},"visual_embedded":visual_count,"visual_total":visual_total
            })
            .to_string()
        });
        // Sampling coverage is useful even when frames contain no OCR text or
        // semantic indexing is disabled. Empty vectors are never scored.
        let embedding=embedding.or_else(||video_coverage.map(|coverage|json!({"video_coverage":coverage,"vector":[],"embedded_passages":0,"total_passages":total_embeddable,"complete":total_embeddable==0}).to_string()));
        Ok((text, serialized_passages, embedding))
    }
    .await;
    // Scratch path is generated here beneath media, never supplied by clients.
    let _ = tokio::fs::remove_dir_all(&work).await;
    let _lock = app.storage.lock().await;
    let current_state: Option<String> =
        sqlx::query_scalar("SELECT state FROM attachment_jobs WHERE id=?")
            .bind(&job)
            .fetch_optional(&app.db)
            .await
            .map_err(internal)?;
    if matches!(current_state.as_deref(), Some("cancel_requested" | "canceled")) {
        sqlx::query(
            "UPDATE attachment_jobs SET state='canceled',stage='canceled',error=NULL WHERE id=?",
        )
        .bind(&job)
        .execute(&app.db)
        .await
        .map_err(internal)?;
        return Ok(true);
    }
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
            sqlx::query("UPDATE attachment_jobs SET state='done',stage='done',progress=100 WHERE id=?")
                .bind(job)
                .execute(&mut *tx)
                .await
                .map_err(internal)?;
            tx.commit().await.map_err(internal)?;
        }
        Err(e) => {
            sqlx::query(
                "UPDATE attachment_jobs SET state='failed',stage='failed',error=? WHERE id=?",
            )
            .bind(e)
            .bind(job)
            .execute(&app.db)
            .await
            .map_err(internal)?;
        }
    }
    Ok(true)
}

#[cfg(test)]mod video_admission_tests{
 use super::*;
 #[test]fn long_video_sampling_covers_duration_instead_of_only_the_opening(){assert_eq!(video_interval(5,Some(1484.43),512),5.);assert!(video_interval(5,Some(7200.),512)>=7200./512.);assert_eq!(video_interval(5,None,512),5.);}
 #[tokio::test]async fn recovery_admits_large_video_but_keeps_document_limit_and_explicit_opt_out(){
  let temp=tempfile::tempdir().unwrap();let app=App::open(&temp.path().join("video.sqlite3")).await.unwrap();app.bootstrap("admin","synthetic-video-password".into()).await.unwrap();let owner:String=sqlx::query_scalar("SELECT id FROM users WHERE username='admin'").fetch_one(&app.db).await.unwrap();
  sqlx::query("INSERT INTO workspace_documents(owner_id,kind,id,payload,revision) VALUES(?,'preferences','indexing',?,1)").bind(&owner).bind(json!({"videoEnabled":true,"ocrEnabled":true}).to_string()).execute(&app.db).await.unwrap();
  let content=json!({"transcripts":[],"notes":{},"summary":null,"metadata":{"remote_video_frames":false}});
  sqlx::query("INSERT INTO library_meetings(id,owner_id,recording_id,title,created_at,duration,status,content,manifest_hash) VALUES('m',?,'r','Video','2026-01-01',100,'ready',?,'hash')").bind(&owner).bind(content.to_string()).execute(&app.db).await.unwrap();
  for(id,name,kind)in[("video","clip.mp4","video"),("document","large.csv","attachment")]{sqlx::query("INSERT INTO library_assets(id,meeting_id,asset_key,name,kind,size,sha256,offset,complete) VALUES(?,'m',?,?,?,?, 'synthetic',77546684,1)").bind(id).bind(id).bind(name).bind(kind).bind(77546684i64).execute(&app.db).await.unwrap();}
  let video=crate::library::own_asset(&app,&owner,"video").await.unwrap();assert!(video.size>64*1024*1024);assert!(!enqueue_auto(&app,&owner,&video).await.unwrap());assert!(enqueue(&app,&owner,"document").await.is_err());
  sqlx::query("UPDATE library_meetings SET content=? WHERE id='m'").bind(json!({"transcripts":[],"notes":{},"summary":null,"metadata":{}}).to_string()).execute(&app.db).await.unwrap();
  assert_eq!(recover_missing(&app,Some(&owner)).await.unwrap(),1);assert_eq!(recover_missing(&app,Some(&owner)).await.unwrap(),0);
  assert_eq!(sqlx::query_scalar::<_,String>("SELECT asset_id FROM attachment_jobs").fetch_one(&app.db).await.unwrap(),"video");app.close().await;
 }
}

#[cfg(test)]mod visual_upgrade_tests{
 use super::*;
 #[tokio::test]async fn legacy_ocr_receipts_upgrade_once_and_keep_ai_opt_out(){
  let temp=tempfile::tempdir().unwrap();let app=App::open(&temp.path().join("upgrade.sqlite3")).await.unwrap();app.bootstrap("admin","synthetic-upgrade-password".into()).await.unwrap();let owner:String=sqlx::query_scalar("SELECT id FROM users WHERE username='admin'").fetch_one(&app.db).await.unwrap();
  sqlx::query("INSERT INTO library_meetings(id,owner_id,recording_id,title,created_at,duration,status,content,manifest_hash) VALUES('m',?,'r','Test','2026-01-01',1,'ready',?,'hash')").bind(&owner).bind(json!({"transcripts":[],"notes":{},"summary":null,"metadata":{}}).to_string()).execute(&app.db).await.unwrap();
  sqlx::query("INSERT INTO library_assets(id,meeting_id,asset_key,name,kind,size,sha256,complete) VALUES('a','m','a','photo.avif','attachment',3,'fixture',1)").execute(&app.db).await.unwrap();
  sqlx::query("INSERT INTO attachment_indexes(asset_id,owner_id,text,enabled,indexed_at) VALUES('a',?,'',1,1)").bind(&owner).execute(&app.db).await.unwrap();
  sqlx::query("INSERT INTO attachment_passages(asset_id,passages,embedding) VALUES('a','[]',NULL)").execute(&app.db).await.unwrap();
  sqlx::query("INSERT INTO attachment_jobs(id,owner_id,asset_id,state,created_at) VALUES('old',?,'a','done',1)").bind(&owner).execute(&app.db).await.unwrap();
  assert_eq!(recover_missing(&app,Some(&owner)).await.unwrap(),1);assert_eq!(recover_missing(&app,Some(&owner)).await.unwrap(),0);
  sqlx::query("UPDATE attachment_jobs SET state='done'").execute(&app.db).await.unwrap();sqlx::query("UPDATE attachment_passages SET embedding=? WHERE asset_id='a'").bind(json!({"visual_version":1}).to_string()).execute(&app.db).await.unwrap();assert_eq!(recover_missing(&app,Some(&owner)).await.unwrap(),0);
  sqlx::query("UPDATE attachment_passages SET embedding=NULL WHERE asset_id='a'").execute(&app.db).await.unwrap();sqlx::query("UPDATE attachment_indexes SET enabled=0 WHERE asset_id='a'").execute(&app.db).await.unwrap();assert_eq!(recover_missing(&app,Some(&owner)).await.unwrap(),0);app.close().await;
 }
}

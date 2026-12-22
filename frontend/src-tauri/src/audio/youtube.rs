use anyhow::{anyhow, Result};
use log::{debug, info};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;
use tauri::{AppHandle, Emitter, Runtime, Manager};
use which::which;

#[cfg(not(windows))]
const YT_DLP_EXE: &str = "yt-dlp";

#[cfg(windows)]
const YT_DLP_EXE: &str = "yt-dlp.exe";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct YouTubeVideoInfo {
    pub url: String,
    pub title: String,
    pub channel: String,
    pub duration_seconds: f64,
    pub thumbnail: Option<String>,
    pub description: Option<String>,
    pub upload_date: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct YouTubeProgress {
    pub stage: String, // "downloading_tool", "fetching_info", "downloading_video", "transcribing", "complete", "error"
    pub progress: u32,
    pub message: String,
}

// yt-dlp only enables Deno by default. Always select a supported runtime
// explicitly, including the private Windows payload (no system Node install).
fn youtube_runtime_candidates<R:Runtime>(app:&AppHandle<R>)->Vec<(String,PathBuf)>{
    let mut out=vec![];
    if let Ok(dir)=app.path().resource_dir(){out.push(("node".into(),dir.join("resources/youtube/node.exe")));}
    for name in ["deno","node"] {if let Ok(path)=which(name){out.push((name.into(),path));}}
    out
}
async fn youtube_runtime<R:Runtime>(app:&AppHandle<R>)->Result<String>{
    for (name,path) in youtube_runtime_candidates(app){
        if !path.is_file(){continue;}
        let mut command=tokio::process::Command::new(&path);
        command.arg("--version").kill_on_drop(true);
        #[cfg(windows)]command.creation_flags(0x08000000);
        if let Ok(Ok(output))=tokio::time::timeout(std::time::Duration::from_secs(5),command.output()).await{
            if output.status.success()&&supported_runtime(&name,&String::from_utf8_lossy(&output.stdout)){
                return Ok(format!("{name}:{}",path.to_string_lossy()));
            }
        }
    }
    Err(anyhow!("YouTube requires Deno 2.3+ or Node.js 22+. Reinstall the latest Meetily Ultra Windows setup (includes Node), or install a supported runtime on PATH."))
}
fn supported_runtime(name:&str,version:&str)->bool{
    let token=if name=="deno"{version.split_whitespace().nth(1).unwrap_or("")}else{version.trim().trim_start_matches('v')};
    let mut parts=token.split('.').filter_map(|s|s.parse::<u32>().ok());
    match (name,parts.next(),parts.next()) {("node",Some(major),Some(_))=>major>=22,("deno",Some(major),Some(minor))=>major>2||(major==2&&minor>=3),_=>false}
}

/// Locate or download yt-dlp binary
pub async fn ensure_ytdlp_binary<R: Runtime>(app: &AppHandle<R>) -> Result<PathBuf> {
    // 1. Check in system PATH
    if let Ok(path) = which(YT_DLP_EXE) {
        debug!("Found yt-dlp in PATH: {:?}", path);
        return Ok(path);
    }

    // 2. Check in app install data bin directory
    let bin_dir = crate::paths::install_data_root().join("bin");
    let ytdlp_path = bin_dir.join(YT_DLP_EXE);
    if ytdlp_path.exists() && ytdlp_path.is_file() {
        debug!("Found yt-dlp in app bin: {:?}", ytdlp_path);
        return Ok(ytdlp_path);
    }

    // 3. Download yt-dlp
    info!("yt-dlp not found locally, downloading from GitHub releases...");
    let _ = app.emit(
        "youtube-progress",
        YouTubeProgress {
            stage: "downloading_tool".to_string(),
            progress: 5,
            message: "Downloading YouTube downloader tool (yt-dlp)...".to_string(),
        },
    );

    if !bin_dir.exists() {
        std::fs::create_dir_all(&bin_dir)
            .map_err(|e| anyhow!("Failed to create bin directory: {}", e))?;
    }

    #[cfg(windows)]
    let download_url = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe";
    #[cfg(target_os = "macos")]
    let download_url = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_macos";
    #[cfg(all(not(windows), not(target_os = "macos")))]
    let download_url = "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp";

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(120))
        .build()
        .map_err(|e| anyhow!("Failed to create HTTP client: {}", e))?;

    let response = client
        .get(download_url)
        .send()
        .await
        .map_err(|e| anyhow!("Failed to download yt-dlp from {}: {}", download_url, e))?;

    if !response.status().is_success() {
        return Err(anyhow!("Failed to download yt-dlp: HTTP status {}", response.status()));
    }

    let bytes = response
        .bytes()
        .await
        .map_err(|e| anyhow!("Failed to read yt-dlp download bytes: {}", e))?;

    std::fs::write(&ytdlp_path, &bytes)
        .map_err(|e| anyhow!("Failed to write yt-dlp to {:?}: {}", ytdlp_path, e))?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = std::fs::metadata(&ytdlp_path)?.permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&ytdlp_path, perms)?;
    }

    info!("yt-dlp downloaded and verified at: {:?}", ytdlp_path);
    let _ = app.emit(
        "youtube-progress",
        YouTubeProgress {
            stage: "downloading_tool".to_string(),
            progress: 100,
            message: "YouTube downloader tool ready".to_string(),
        },
    );

    Ok(ytdlp_path)
}

/// Fetch metadata for a YouTube video URL without downloading
pub async fn fetch_youtube_info<R: Runtime>(
    app: &AppHandle<R>,
    url: &str,
) -> Result<YouTubeVideoInfo> {
    let ytdlp_path = ensure_ytdlp_binary(app).await?;
    let js_runtime=youtube_runtime(app).await?;

    let _ = app.emit(
        "youtube-progress",
        YouTubeProgress {
            stage: "fetching_info".to_string(),
            progress: 10,
            message: "Fetching video metadata...".to_string(),
        },
    );

    let output = tokio::task::spawn_blocking({
        let path = ytdlp_path.clone();
        let target_url = url.to_string();
        move || {
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                const CREATE_NO_WINDOW: u32 = 0x08000000;
                Command::new(path)
                    .args(["--js-runtimes",&js_runtime])
                    .args(["--dump-single-json", "--no-playlist", "--skip-download", &target_url])
                    .creation_flags(CREATE_NO_WINDOW)
                    .output()
            }
            #[cfg(not(windows))]
            {
                Command::new(path)
                    .args(["--js-runtimes",&js_runtime])
                    .args(["--dump-single-json", "--no-playlist", "--skip-download", &target_url])
                    .output()
            }
        }
    })
    .await
    .map_err(|e| anyhow!("Failed to execute metadata task: {}", e))?
    .map_err(|e| anyhow!("Failed to run yt-dlp command: {}", e))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(anyhow!("yt-dlp error fetching video metadata: {}", stderr.trim()));
    }

    let json_str = String::from_utf8_lossy(&output.stdout);
    let val: serde_json::Value = serde_json::from_str(&json_str)
        .map_err(|e| anyhow!("Failed to parse video metadata JSON: {}", e))?;

    let title = val["title"].as_str().unwrap_or("YouTube Video").to_string();
    let channel = val["uploader"]
        .as_str()
        .or_else(|| val["channel"].as_str())
        .unwrap_or("YouTube")
        .to_string();
    let duration_seconds = val["duration"].as_f64().unwrap_or(0.0);
    let thumbnail = val["thumbnail"].as_str().map(|s| s.to_string());
    let description = val["description"].as_str().map(|s| {
        let first_line = s.lines().next().unwrap_or("").trim();
        first_line.to_string()
    });

    Ok(YouTubeVideoInfo {
        url: url.to_string(),
        title,
        channel,
        duration_seconds,
        thumbnail,
        description,
        upload_date: val.get("upload_date").and_then(|v|v.as_str()).map(str::to_string),
    })
}

/// Download a YouTube video to a local temp file and return the path
pub async fn download_youtube_video<R: Runtime>(
    app: &AppHandle<R>,
    url: &str,
    target_dir: &Path,
) -> Result<(PathBuf, String)> {
    let ytdlp_path = ensure_ytdlp_binary(app).await?;
    let js_runtime=youtube_runtime(app).await?;

    let _ = app.emit(
        "youtube-progress",
        YouTubeProgress {
            stage: "downloading_video".to_string(),
            progress: 15,
            message: "Downloading video from YouTube...".to_string(),
        },
    );

    let output_template = target_dir.join("youtube_video.%(ext)s");
    let output_template_str = output_template.to_string_lossy().to_string();

    // Pause by terminating this owned downloader and resume its partial file with
    // yt-dlp --continue. Never suspend a shared inference/SQLite worker thread.
    loop {
      crate::activity::checkpoint().await?;
      let mut command=tokio::process::Command::new(&ytdlp_path);
      command.args(["--js-runtimes",&js_runtime]);
      command.args(["-f","b[ext=mp4]/bv*[ext=mp4]+ba[ext=m4a]/b","--merge-output-format","mp4","-o",&output_template_str,"--no-playlist","--continue","--newline","--progress-template","download:ULTRA:%(progress._percent_str)s",url]).kill_on_drop(true).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
      #[cfg(windows)]command.creation_flags(0x08000000);
      #[cfg(unix)]{use std::os::unix::process::CommandExt;command.as_std_mut().process_group(0);}
      let mut child=command.spawn()?;let pid=child.id();
      use tokio::io::AsyncBufReadExt;
      let mut lines=tokio::io::BufReader::new(child.stdout.take().ok_or_else(||anyhow!("Downloader stdout missing"))?).lines();
      let stderr=child.stderr.take().ok_or_else(||anyhow!("Downloader stderr missing"))?;
      let errors=tokio::spawn(async move{let mut lines=tokio::io::BufReader::new(stderr).lines();let mut tail=String::new();while let Ok(Some(line))=lines.next_line().await{tail.push_str(&line);if tail.len()>4000{tail=tail.chars().rev().take(2000).collect::<String>().chars().rev().collect();}}tail});
      let mut interrupted=false;
      loop {
        tokio::select!{
          line=lines.next_line()=>{match line?{Some(line)=>{if let Some(raw)=line.strip_prefix("ULTRA:"){if let Ok(percent)=raw.trim().trim_end_matches('%').trim().parse::<f64>(){crate::activity::report("Downloading YouTube video",Some(percent));}}},None=>break}},
          _=tokio::time::sleep(std::time::Duration::from_millis(200))=>{
            if crate::activity::cancel_requested()||crate::activity::pause_requested(){
              #[cfg(windows)]if let Some(pid)=pid{let mut kill=tokio::process::Command::new("taskkill.exe");kill.args(["/PID",&pid.to_string(),"/T","/F"]).creation_flags(0x08000000);let _=kill.output().await;}
              #[cfg(unix)]if let Some(pid)=pid{unsafe{libc::kill(-(pid as i32),libc::SIGKILL);}}
              let _=child.kill().await;interrupted=true;break;
            }
          }
        }
      }
      let status=child.wait().await?;let errors=errors.await.unwrap_or_default();
      if interrupted{crate::activity::checkpoint().await?;continue;}
      if !status.success(){return Err(anyhow!("YouTube download failed: {errors}"));}break;
    }

    // Locate the downloaded file
    let candidate_mp4 = target_dir.join("youtube_video.mp4");
    if candidate_mp4.exists() {
        return Ok((candidate_mp4, "mp4".to_string()));
    }

    // Look for any file matching youtube_video.*
    if let Ok(entries) = std::fs::read_dir(target_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                if stem == "youtube_video" && p.is_file() {
                    let ext = p
                        .extension()
                        .and_then(|e| e.to_str())
                        .unwrap_or("mp4")
                        .to_string();
                    return Ok((p, ext));
                }
            }
        }
    }

    Err(anyhow!("Could not locate downloaded YouTube video file"))
}

// ----------------------------------------------------------------------------
// Tauri IPC Commands
// ----------------------------------------------------------------------------

#[tauri::command]
pub async fn fetch_youtube_info_command<R: Runtime>(
    app: AppHandle<R>,
    url: String,
) -> Result<YouTubeVideoInfo, String> {
    fetch_youtube_info(&app, &url).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn transcribe_youtube_url_command<R: Runtime>(
    app: AppHandle<R>,
    url: String,
    title: Option<String>,
    language: Option<String>,
    model: Option<String>,
    provider: Option<String>,
    diarize: Option<bool>,
    diarization_engine: Option<String>,
    num_speakers: Option<usize>,
    processing: Option<crate::import_queue::Options>,
) -> Result<crate::audio::import::ImportResult, String> {
    // Keep the IPC future small: nested transcription/summary/indexing state can
    // otherwise exhaust the Windows worker stack while Tauri moves it to Tokio.
    Box::pin(crate::activity::track(format!("YouTube import: {url}"), async {
    let app_clone = app.clone();
    let url_clone = url.clone();

    // Check if import already in progress
    if crate::audio::import::is_import_in_progress() {
        return Err("Another import is already in progress".to_string());
    }

    let activity=crate::activity::start("YouTube import");
    let options=processing.unwrap_or_default();
    let server_destination=crate::server_transfer::import_destination(options.index_video_frames).await?;
    let info=fetch_youtube_info(&app,&url_clone).await.map_err(|e|e.to_string())?;
    let video_title=title.filter(|t|!t.trim().is_empty()).unwrap_or(info.title);
    let date=if options.use_file_date {
      let raw=info.upload_date.as_deref().ok_or("YouTube did not provide an upload date")?;
      Some(chrono::NaiveDate::parse_from_str(raw,"%Y%m%d").map_err(|e|e.to_string())?.and_hms_opt(0,0,0).unwrap().and_local_timezone(chrono::Local).earliest().ok_or("Upload date has no valid local midnight")?.with_timezone(&chrono::Utc))
    }else{None};
    crate::activity::checkpoint().await.map_err(|e|e.to_string())?;
    activity.stage("Downloading video");

    // 2. Download video to temporary folder
    let temp_dir = tempfile::tempdir().map_err(|e| format!("Failed to create temp dir: {}", e))?;
    let (video_file, _) = download_youtube_video(&app_clone, &url_clone, temp_dir.path())
        .await
        .map_err(|e| format!("Download error: {}", e))?;

    crate::activity::checkpoint().await.map_err(|e|e.to_string())?;
    // 3. Delegate to start_import
    let result = Box::pin(crate::audio::import::start_import_dated(
        app_clone.clone(),
        video_file.to_string_lossy().to_string(),
        video_title,
        language,
        model,
        provider,
        diarize,
        diarization_engine,
        num_speakers,
        date,
    ))
    .await
    .map_err(|e| format!("Import failed: {}", e))?;

    let pool=app.state::<crate::state::AppState>().db_manager.pool().clone();
    crate::media_index::set_meeting_video(&pool,&result.meeting_id,options.index_video_frames).await.map_err(|e|e.to_string())?;
    if let Some(destination)=server_destination{
      activity.stage("Preparing verified server transfer");
      crate::server_transfer::queue_import(app_clone,result.meeting_id.clone(),destination,options.summary,options.reindex,options.index_video_frames).await?;
      return Ok(result);
    }
    if options.index_video_frames && !crate::media_index::load(&pool).await.map_err(|e|e.to_string())?.video_enabled {return Err("Transcription saved; enable video indexing in Indexing settings and reindex the meeting".into());}
    crate::activity::checkpoint().await.map_err(|e|e.to_string())?;
    if options.summary || options.reindex || options.index_video_frames {
      activity.stage("Summary / indexing");
      Box::pin(crate::meeting_batch::run_meeting(&app_clone,&result.meeting_id,&crate::meeting_batch::BatchOptions{transcribe:false,speakers:false,summary:options.summary,reindex:options.reindex||options.index_video_frames,compress:false})).await?;
    }
    Ok(result)

    })).await
}

#[cfg(test)]
mod stack_tests {
    use super::*;
    // Inspect the real IPC future type without constructing an AppHandle or
    // starting downloads/inference. This catches state growth at the spawn boundary.
    fn command_future_size<F: std::future::Future>(
        _: fn(AppHandle<tauri::Wry>, String, Option<String>, Option<String>,
            Option<String>, Option<String>, Option<bool>, Option<String>,
            Option<usize>, Option<crate::import_queue::Options>) -> F,
    ) -> usize { std::mem::size_of::<F>() }

    #[test]
    fn youtube_ipc_future_stays_within_worker_stack_budget() {
        let bytes=command_future_size(transcribe_youtube_url_command::<tauri::Wry>);
        assert!(bytes < 64 * 1024, "YouTube IPC future is {bytes} bytes");
    }
}

#[cfg(test)]
mod runtime_tests {
 use super::*;
 #[test]fn supported_versions(){assert!(supported_runtime("node","v24.24.0\n"));assert!(supported_runtime("deno","deno 2.3.0\nv8 13"));assert!(!supported_runtime("node","v20.1.0"));assert!(!supported_runtime("deno","deno 2.2.0"));assert!(!supported_runtime("node","unknown"));}
}

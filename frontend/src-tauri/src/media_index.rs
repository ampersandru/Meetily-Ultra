//! Visual evidence is sampled on workers, never on the capture callback. Audio stays in ASR.
use crate::embeddings::{config::EmbeddingSettings, images::projector_path};
use crate::state::AppState;
use anyhow::{anyhow, Context, Result};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::{Row, SqlitePool};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};
use tauri::{AppHandle, State};
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub video_enabled: bool,
    pub interval_seconds: f64,
    pub skip_similar: bool,
    pub decode_device: String,
    pub gpu_device: String,
    pub cpu_fallback: bool,
    pub ocr_enabled: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            video_enabled: false,
            interval_seconds: 3.,
            skip_similar: true,
            decode_device: "auto".into(),
            gpu_device: String::new(),
            cpu_fallback: true,
            ocr_enabled: false,
        }
    }
}
pub async fn load(pool: &SqlitePool) -> Result<Settings> {
    let text: Option<String> =
        sqlx::query_scalar("SELECT config FROM visual_index_settings WHERE id='default'")
            .fetch_optional(pool)
            .await?;
    Ok(text
        .map(|s| serde_json::from_str(&s))
        .transpose()?
        .unwrap_or_default())
}
#[tauri::command]
pub async fn get_visual_index_settings(state: State<'_, AppState>) -> Result<Settings, String> {
    load(state.db_manager.pool())
        .await
        .map_err(|e| e.to_string())
}
#[tauri::command]
pub async fn save_visual_index_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: Settings,
) -> Result<(), String> {
    let _settings = SETTINGS_LOCK.lock().await;
    if !settings.interval_seconds.is_finite() || !(1.0..=60.0).contains(&settings.interval_seconds)
    {
        return Err("Frame interval must be 1–60 seconds".into());
    }
    if !["auto", "cpu", "gpu"].contains(&settings.decode_device.as_str())
        || settings.gpu_device.len() > 32
        || !settings
            .gpu_device
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b':')
    {
        return Err("Invalid decoder device".into());
    }
    if settings.video_enabled {
        crate::embeddings::images::prepare_image_backend(app, state.clone(), false).await?;
    }
    if settings.ocr_enabled && !ocr_installed() {download_ocr_models().await?;}
    sqlx::query("INSERT INTO visual_index_settings(id,config) VALUES('default',?) ON CONFLICT(id) DO UPDATE SET config=excluded.config").bind(serde_json::to_string(&settings).map_err(|e|e.to_string())?).execute(state.db_manager.pool()).await.map_err(|e|e.to_string())?;
    Ok(())
}
const OCR_MODELS: [(&str, &str, u64); 2] = [
    (
        "text-detection.rten",
        "f15cfb56bd02c4bf478a20343986504a1f01e1665c2b3a0ad66340f054b1b5ca",
        2510284,
    ),
    (
        "text-recognition.rten",
        "e484866d4cce403175bd8d00b128feb08ab42e208de30e42cd9889d8f1735a6e",
        9716568,
    ),
];
static OCR_ENGINE: std::sync::Mutex<Option<ocrs::OcrEngine>> = std::sync::Mutex::new(None);
pub(crate) static SETTINGS_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
static TOOLS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
fn ocr_dir() -> PathBuf {
    crate::paths::install_data_root().join("models/ocr")
}
fn ocr_installed() -> bool {
    OCR_MODELS
        .iter()
        .all(|(n, _, size)| std::fs::metadata(ocr_dir().join(n)).is_ok_and(|m| m.len() == *size))
}
#[tauri::command]
pub async fn download_ocr_models() -> Result<(), String> {
    crate::activity::track("Downloading OCR models",async {
    let _tool = TOOLS.lock().await;
    let progress = crate::activity::start("Downloading OCR models");
    let result = async {
        tokio::fs::create_dir_all(ocr_dir()).await?;
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(300))
            .build()?;
        for (name, expected, size) in OCR_MODELS {
            progress.stage(name);
            let path = ocr_dir().join(name);
            let part = path.with_extension("part");
            let mut response = client
                .get(format!(
                    "https://raw.githubusercontent.com/baras-app/ocr-models/2854720fdf7218273b85010d49302765476e16fc/{name}"
                ))
                .send()
                .await?
                .error_for_status()?
                .bytes_stream();
            let mut file = tokio::fs::File::create(&part).await?;
            let mut total = 0;
            let mut hash = Sha256::new();
            while let Some(bytes) = response.next().await {
                crate::activity::checkpoint().await?;
            let bytes = bytes?;
                total += bytes.len() as u64;
                anyhow::ensure!(total <= size, "OCR model exceeds expected size");
                tokio::io::AsyncWriteExt::write_all(&mut file, &bytes).await?;
                hash.update(&bytes);
            }
            tokio::io::AsyncWriteExt::flush(&mut file).await?;
            drop(file);
            anyhow::ensure!(
                total == size && format!("{:x}", hash.finalize()) == expected,
                "OCR checksum mismatch"
            );
            tokio::fs::rename(part, path).await?;
        }
        tokio::fs::write(ocr_dir().join("NOTICE.txt"),include_str!("../resources/ocr/NOTICE.txt")).await?;
        tokio::fs::write(ocr_dir().join("LICENSE-CC-BY-SA-4.0.txt"),include_str!("../resources/ocr/LICENSE-CC-BY-SA-4.0.txt")).await?;
        Ok::<_, anyhow::Error>(())
    }
    .await;
    if let Err(e) = &result {
        progress.fail(e.to_string());
    }
    result.map_err(|e| e.to_string())

    }).await
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolStatus {
    pub ffmpeg_path: Option<String>,
    pub ffmpeg_bundled: bool,
    pub ocr_installed: bool,
}
#[tauri::command]
pub async fn visual_tool_status() -> Result<ToolStatus, String> {
    let path = tokio::task::spawn_blocking(crate::audio::ffmpeg::find_ffmpeg_path)
        .await
        .map_err(|e| e.to_string())?;
    Ok(ToolStatus {
        ffmpeg_path: path.map(|p| p.to_string_lossy().into_owned()),
        ffmpeg_bundled: true,
        ocr_installed: ocr_installed(),
    })
}
#[tauri::command]
pub async fn uninstall_visual_tool(state: State<'_, AppState>, tool: String) -> Result<(), String> {
    let _settings = SETTINGS_LOCK.lock().await;
    if tool != "ocr" {
        return Err("FFmpeg is bundled and required for recording/imports; it cannot be removed independently. No extra FFmpeg download is used for frame indexing.".into());
    }
    let _tool = TOOLS.lock().await;
    let _index = crate::embeddings::indexer::INDEX_LOCK
        .try_lock()
        .map_err(|_| "Wait for indexing to finish")?;
    let mut settings = load(state.db_manager.pool())
        .await
        .map_err(|e| e.to_string())?;
    settings.ocr_enabled = false;
    sqlx::query("INSERT INTO visual_index_settings(id,config) VALUES('default',?) ON CONFLICT(id) DO UPDATE SET config=excluded.config").bind(serde_json::to_string(&settings).unwrap()).execute(state.db_manager.pool()).await.map_err(|e|e.to_string())?;
    *OCR_ENGINE.lock().map_err(|_| "OCR engine unavailable")? = None;
    for (name, _, _) in OCR_MODELS {
        let p = ocr_dir().join(name);
        for file in [p.clone(), p.with_extension("part")] {
            if file.exists() {
                tokio::fs::remove_file(file)
                    .await
                    .map_err(|e| e.to_string())?;
            }
        }
    }
    Ok(())
}
fn engine() -> Result<ocrs::OcrEngine> {
    anyhow::ensure!(ocr_installed(), "Download OCR models in Indexing settings");
    let params = ocrs::OcrEngineParams {
        detection_model: Some(rten::Model::load_file(ocr_dir().join(OCR_MODELS[0].0))?),
        recognition_model: Some(rten::Model::load_file(ocr_dir().join(OCR_MODELS[1].0))?),
        ..Default::default()
    };
    Ok(ocrs::OcrEngine::new(params)?)
}
pub async fn ocr(path: PathBuf) -> Result<String> {
    let _tool = TOOLS.lock().await;
    tokio::task::spawn_blocking(move || {
        let mut cache = OCR_ENGINE
            .lock()
            .map_err(|_| anyhow!("OCR engine unavailable"))?;
        if cache.is_none() {
            *cache = Some(engine()?);
        }
        let engine = cache.as_ref().unwrap();
        let image = image::ImageReader::open(path)?
            .with_guessed_format()?
            .decode()?
            .thumbnail(2048, 2048)
            .to_rgb8();
        let input = engine.prepare_input(ocrs::ImageSource::from_bytes(
            image.as_raw(),
            image.dimensions(),
        )?)?;
        let text = engine.get_text(&input)?;
        Ok(text.chars().take(24000).collect())
    })
    .await?
}
#[derive(Default)]
pub struct FrameDedupe {
    last: Option<[u8; 192]>,
}
impl FrameDedupe {
    pub fn keep(&mut self, bytes: &[u8]) -> Result<bool> {
        let image = image::load_from_memory(bytes)?
            .resize_exact(8, 8, image::imageops::FilterType::Triangle)
            .to_rgb8();
        let mut signature = [0; 192];
        signature.copy_from_slice(image.as_raw());
        if let Some(last) = self.last {
            let sum: u32 = signature
                .iter()
                .zip(last)
                .map(|(a, b)| a.abs_diff(b) as u32)
                .sum();
            let changed = signature
                .chunks_exact(3)
                .zip(last.chunks_exact(3))
                .filter(|(a, b)| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > 16))
                .count();
            if sum <= 192 * 3 && changed <= 2 {
                return Ok(false);
            }
        }
        self.last = Some(signature);
        Ok(true)
    }
}
pub struct VisualChunk {
    pub id: String,
    pub kind: &'static str,
    pub content: String,
    pub time: f64,
    pub vector: Vec<f32>,
    pub relative_path: Option<String>,
}
pub async fn embed_image(settings: &EmbeddingSettings, path: &Path) -> Result<Vec<f32>> {
    let out = if settings.provider == "remote" {
        crate::embeddings::provider::embed_remote_images(
            settings,
            &[tokio::fs::read(path).await?],
            (settings.dimensions > 0).then_some(settings.dimensions as usize),
        )
        .await?
        .embeddings
    } else {
        crate::summary::summary_engine::client::embed_images_with_path(
            &settings.resolved_local_model_path(),
            &projector_path(),
            vec![path.to_string_lossy().into_owned()],
        )
        .await?
        .embeddings
    };
    let vector = out.into_iter().next().context("Missing visual embedding")?;
    anyhow::ensure!(
        !vector.is_empty() && vector.iter().all(|x| x.is_finite()),
        "Invalid visual embedding"
    );
    Ok(vector)
}
async fn command_output(command: &mut tokio::process::Command) -> Result<std::process::Output> {
    command.kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x08000000);
    Ok(
        tokio::time::timeout(Duration::from_secs(60), command.output())
            .await
            .context("Video decoder timed out")??,
    )
}
fn timestamp(stderr: &str) -> Option<f64> {
    stderr
        .lines()
        .filter(|s| s.contains("showinfo") && s.contains("pts_time:"))
        .find_map(|s| {
            s.split("pts_time:")
                .nth(1)?
                .split_whitespace()
                .next()?
                .parse::<f64>()
                .ok()
        })
        .filter(|t| t.is_finite() && *t >= 0.)
}
fn duration(stderr: &str) -> Option<f64> {
    let value = stderr.split("Duration: ").nth(1)?.split(',').next()?;
    let mut parts = value.split(':');
    Some(
        parts.next()?.parse::<f64>().ok()? * 3600.
            + parts.next()?.parse::<f64>().ok()? * 60.
            + parts.next()?.parse::<f64>().ok()?,
    )
}
pub(crate) async fn frame(
    ffmpeg: &Path,
    video: &Path,
    path: &Path,
    time: f64,
    settings: &Settings,
    gpu: bool,
) -> Result<Option<f64>> {
    let mut c = tokio::process::Command::new(ffmpeg);
    c.args([
        "-nostdin",
        "-hide_banner",
        "-loglevel",
        "info",
        "-threads",
        "2",
    ]);
    if gpu {
        c.args([
            "-hwaccel",
            if cfg!(windows) {
                "d3d11va"
            } else if cfg!(target_os = "macos") {
                "videotoolbox"
            } else {
                "auto"
            },
        ]);
        if !settings.gpu_device.is_empty() {
            c.args(["-hwaccel_device", &settings.gpu_device]);
        }
    } else {
        c.args(["-hwaccel", "none"]);
    }
    c.args(["-ss", &time.to_string(), "-copyts", "-start_at_zero", "-i"])
        .arg(video)
        .args([
            "-map",
            "0:V:0",
            "-an",
            "-sn",
            "-dn",
            "-frames:v",
            "1",
            "-vf",
            "scale='min(1024,iw)':'min(1024,ih)':force_original_aspect_ratio=decrease,showinfo",
            "-q:v",
            "3",
            "-y",
        ])
        .arg(path);
    let output = command_output(&mut c).await?;
    anyhow::ensure!(
        output.status.success(),
        "Video decoding failed: {}",
        String::from_utf8_lossy(&output.stderr)
            .chars()
            .rev()
            .take(700)
            .collect::<String>()
            .chars()
            .rev()
            .collect::<String>()
    );
    if !path.is_file() {
        return Ok(None);
    }
    Ok(Some(
        timestamp(&String::from_utf8_lossy(&output.stderr))
            .context("Decoder did not report a frame timestamp")?,
    ))
}
pub struct VisualBatch {
    pub chunks: Vec<VisualChunk>,
    pub directory: Option<tempfile::TempDir>,
}
pub async fn visual_chunks(
    pool: &SqlitePool,
    emb: &EmbeddingSettings,
    meeting: &str,
) -> Result<VisualBatch> {
    let mut settings = load(pool).await?;
    let mut result = vec![];
    let override_enabled: Option<bool> =
        sqlx::query_scalar("SELECT video_enabled FROM meeting_visual_overrides WHERE meeting_id=?")
            .bind(meeting)
            .fetch_optional(pool)
            .await?;
    settings.video_enabled &= override_enabled.unwrap_or(true);
    if settings.ocr_enabled {
        let rows:Vec<(String,String,f64,String)>=sqlx::query_as("SELECT i.id,i.file_name,i.audio_time,m.folder_path FROM meeting_images i JOIN meetings m ON i.folder_path=m.folder_path WHERE m.id=? LIMIT 501").bind(meeting).fetch_all(pool).await?;
        anyhow::ensure!(rows.len() <= 500, "At most 500 images per meeting");
        for (id, name, time, folder) in rows {
            anyhow::ensure!(
                uuid::Uuid::parse_str(&id).is_ok()
                    && (name == format!("{id}.png") || name == format!("{id}.jpg")),
                "Invalid image reference"
            );
            let root = PathBuf::from(folder).join("images").canonicalize()?;
            let path = root.join(name).canonicalize()?;
            anyhow::ensure!(path.starts_with(root), "Image escapes meeting");
            add_ocr(&mut result, emb, id, "image_ocr", time, path).await?;
        }
    }
    if !settings.video_enabled {
        return Ok(VisualBatch {
            chunks: result,
            directory: None,
        });
    }
    let folder: Option<String> = sqlx::query_scalar("SELECT folder_path FROM meetings WHERE id=?")
        .bind(meeting)
        .fetch_one(pool)
        .await?;
    let Some(folder) = folder.filter(|p| !p.is_empty()) else {
        return Ok(VisualBatch {
            chunks: result,
            directory: None,
        });
    };
    let root = PathBuf::from(folder).canonicalize()?;
    let video = ["mp4", "webm", "mkv", "mov"]
        .iter()
        .map(|ext| root.join(format!("video.{ext}")))
        .find(|p| p.is_file());
    let Some(video) = video else {
        return Ok(VisualBatch {
            chunks: result,
            directory: None,
        });
    };
    let video = video.canonicalize()?;
    anyhow::ensure!(video.starts_with(&root), "Video escapes meeting");
    let ffmpeg = tokio::task::spawn_blocking(crate::audio::ffmpeg::find_ffmpeg_path)
        .await?
        .context("FFmpeg unavailable")?;
    let mut probe = tokio::process::Command::new(&ffmpeg);
    probe.args(["-nostdin", "-hide_banner", "-i"]).arg(&video);
    let probe = command_output(&mut probe).await?;
    let length =
        duration(&String::from_utf8_lossy(&probe.stderr)).context("Video duration unavailable")?;
    anyhow::ensure!(
        length.is_finite() && length > 0. && length / settings.interval_seconds <= 20000.,
        "Video exceeds 20,000 sampled frames; increase the sampling interval"
    );
    let cache = root.join(".search-frames");
    tokio::fs::create_dir_all(&cache).await?;
    anyhow::ensure!(
        cache.canonicalize()?.parent() == Some(root.as_path()),
        "Frame cache escapes meeting"
    );
    let owned_cache = tempfile::Builder::new()
        .prefix("frames-")
        .tempdir_in(&cache)?;
    let relative = format!(
        ".search-frames/{}",
        owned_cache.path().file_name().unwrap().to_string_lossy()
    );
    let directory = owned_cache.path().to_path_buf();
    let progress = crate::activity::start(format!("Video frame indexing: {meeting}"));
    let mut dedupe = FrameDedupe::default();
    let mut gpu = settings.decode_device != "cpu";
    let mut retained_bytes = 0u64;
    let count = (length / settings.interval_seconds).ceil() as usize;
    for i in 0..count {
        crate::activity::checkpoint().await?;
        progress.progress((i as f64)*100.0/(count as f64));
        progress.stage(format!("Frame {} of {}", i + 1, count));
        let id = uuid::Uuid::new_v4().to_string();
        let path = directory.join(format!("{id}.jpg"));
        let time = i as f64 * settings.interval_seconds;
        let stamp = match frame(&ffmpeg, &video, &path, time, &settings, gpu).await {
            Err(_) if gpu && settings.cpu_fallback => {
                gpu = false;
                progress.stage("GPU decode unavailable; using CPU fallback");
                frame(&ffmpeg, &video, &path, time, &settings, false).await?
            }
            other => other?,
        };
        let Some(stamp) = stamp else { break };
        let bytes = tokio::fs::read(&path).await?;
        anyhow::ensure!(bytes.len() <= 8 * 1024 * 1024, "Video frame exceeds 8MB");
        if settings.skip_similar && !dedupe.keep(&bytes)? {
            tokio::fs::remove_file(&path).await?;
            continue;
        }
        retained_bytes += bytes.len() as u64;
        anyhow::ensure!(
            retained_bytes <= 1024 * 1024 * 1024,
            "Retained video frames exceed 1 GB; increase the sampling interval"
        );
        let vector = embed_image(emb, &path).await?;
        result.push(VisualChunk{id:id.clone(),kind:"video",content:format!("Video frame at {stamp:.3} seconds. Visual similarity evidence; no description or audio inferred."),time:stamp,vector,relative_path:Some(format!("{relative}/{id}.jpg"))});
        if settings.ocr_enabled {
            add_ocr(&mut result, emb, id, "video_ocr", stamp, path).await?;
        }
    }
    Ok(VisualBatch {
        chunks: result,
        directory: Some(owned_cache),
    })
}
async fn add_ocr(
    out: &mut Vec<VisualChunk>,
    emb: &EmbeddingSettings,
    id: String,
    kind: &'static str,
    time: f64,
    path: PathBuf,
) -> Result<()> {
    let text = ocr(path).await?;
    if !crate::embeddings::ranking::indexable_ocr(&text) {
        return Ok(());
    }
    for (i, chars) in text.chars().collect::<Vec<_>>().chunks(900).enumerate() {
        let text: String = chars.iter().collect();
        let vectors =
            crate::embeddings::provider::embed_texts(emb, &[text.clone()], None, false).await?;
        let vector = vectors
            .embeddings
            .into_iter()
            .next()
            .context("No OCR embedding")?;
        out.push(VisualChunk {
            id: id.clone(),
            kind,
            content: format!(
                "OCR (may contain recognition errors), part {}: {text}",
                i + 1
            ),
            time,
            vector,
            relative_path: None,
        });
    }
    Ok(())
}
#[tauri::command]
pub async fn get_video_frame_preview(
    state: State<'_, AppState>,
    meeting_id: String,
    frame_id: String,
) -> Result<String, String> {
    use base64::Engine;
    let row=sqlx::query("SELECT f.relative_path,m.folder_path FROM indexed_video_frames f JOIN meetings m ON m.id=f.meeting_id WHERE f.meeting_id=? AND f.id=?").bind(meeting_id).bind(frame_id).fetch_one(state.db_manager.pool()).await.map_err(|e|e.to_string())?;
    let root = PathBuf::from(row.get::<String, _>("folder_path"))
        .canonicalize()
        .map_err(|e| e.to_string())?;
    let path = root
        .join(row.get::<String, _>("relative_path"))
        .canonicalize()
        .map_err(|e| e.to_string())?;
    if !path.starts_with(root.join(".search-frames")) {
        return Err("Invalid video frame path".into());
    }
    let bytes = tokio::fs::read(path).await.map_err(|e| e.to_string())?;
    if bytes.len() > 8 * 1024 * 1024 {
        return Err("Frame too large".into());
    }
    Ok(format!(
        "data:image/jpeg;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    ))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn timestamps_are_original_pts() {
        assert_eq!(
            timestamp("[Parsed_showinfo_1] n: 0 pts: 77 pts_time:3.08 duration: 1"),
            Some(3.08)
        );
        assert_eq!(duration("Duration: 01:02:03.50, start: 0"), Some(3723.5));
    }
    #[test]
    fn color_changes_survive_dedup() {
        let png = |c| {
            let image = image::RgbImage::from_pixel(8, 8, image::Rgb(c));
            let mut b = std::io::Cursor::new(vec![]);
            image.write_to(&mut b, image::ImageFormat::Png).unwrap();
            b.into_inner()
        };
        let mut d = FrameDedupe::default();
        assert!(d.keep(&png([255u8, 0, 0])).unwrap());
        assert!(!d.keep(&png([254u8, 0, 0])).unwrap());
        assert!(d.keep(&png([0u8, 0, 255])).unwrap());
    }
}

pub async fn set_meeting_video(pool: &SqlitePool, meeting: &str, enabled: bool) -> Result<()> {
    sqlx::query("INSERT INTO meeting_visual_overrides(meeting_id,video_enabled) VALUES(?,?) ON CONFLICT(meeting_id) DO UPDATE SET video_enabled=excluded.video_enabled").bind(meeting).bind(enabled).execute(pool).await?;
    Ok(())
}
/// OCR lexical evidence shares the same IDs/times as its visual source. No model inference.
pub async fn keyword_hits(
    pool: &SqlitePool,
    query: &str,
    limit: usize,
    groups: Option<&[String]>,
    ungrouped: bool,
    kinds: Option<&[String]>,
) -> Result<Vec<crate::embeddings::search::SemanticSearchHit>> {
    let settings = load(pool).await?;
    if !settings.ocr_enabled {
        return Ok(vec![]);
    }
    let emb = crate::embeddings::config::load_settings(pool).await?;
    let Some(model) = emb.active_model_id() else {
        return Ok(vec![]);
    };
    let terms = query
        .split_whitespace()
        .filter(|t| t.len() > 1)
        .take(16)
        .map(str::to_lowercase)
        .collect::<Vec<_>>();
    if terms.is_empty() {
        return Ok(vec![]);
    }
    let rows=sqlx::query("SELECT c.meeting_id,m.title,c.source_type,c.source_id,c.content,c.start_ms FROM embedding_chunks c JOIN meetings m ON m.id=c.meeting_id WHERE c.model_id=? AND c.source_type IN ('image_ocr','video_ocr') AND (c.source_type!='video_ocr' OR ?) AND (? OR m.group_id IN (SELECT value FROM json_each(?)) OR (? AND m.group_id IS NULL))")
 .bind(model).bind(settings.video_enabled).bind(groups.is_none()).bind(serde_json::to_string(&groups.unwrap_or_default())?).bind(ungrouped).fetch_all(pool).await?;
    let mut hits = vec![];
    for row in rows {
        let source: String = row.get("source_type");
        let kind = if source == "video_ocr" {
            "video"
        } else {
            "image"
        };
        if kinds.is_some_and(|k| !k.iter().any(|s| s == kind)) {
            continue;
        }
        let text: String = row.get("content");
        let lower = text.to_lowercase();
        let score = terms
            .iter()
            .filter(|term| lower.contains(term.as_str()))
            .count() as f32
            / terms.len() as f32;
        if score == 0. {
            continue;
        }
        hits.push(crate::embeddings::search::SemanticSearchHit {
            meeting_id: row.get("meeting_id"),
            meeting_title: row.get("title"),
            source_type: source,
            source_id: row.get("source_id"),
            speaker_label: None,
            snippet: text.chars().take(1200).collect(),
            audio_start_time: row
                .get::<Option<i64>, _>("start_ms")
                .map(|t| t as f64 / 1000.),
            score,
        });
    }
    hits.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut seen = std::collections::HashSet::new();
    hits.retain(|h| {
        seen.insert((
            h.meeting_id.clone(),
            h.source_type.clone(),
            h.source_id.clone(),
        ))
    });
    hits.truncate(limit);
    Ok(hits)
}

pub async fn cleanup_frame_cache(pool: &SqlitePool, meeting: &str) -> Result<()> {
    let folder: String = sqlx::query_scalar("SELECT folder_path FROM meetings WHERE id=?")
        .bind(meeting)
        .fetch_one(pool)
        .await?;
    let root = PathBuf::from(folder).canonicalize()?;
    let cache = root.join(".search-frames");
    if !cache.exists() {
        return Ok(());
    }
    let cache = cache.canonicalize()?;
    anyhow::ensure!(
        cache.parent() == Some(root.as_path()),
        "Frame cache escapes meeting"
    );
    let used: Vec<String> =
        sqlx::query_scalar("SELECT relative_path FROM indexed_video_frames WHERE meeting_id=?")
            .bind(meeting)
            .fetch_all(pool)
            .await?;
    let mut entries = tokio::fs::read_dir(&cache).await?;
    while let Some(entry) = entries.next_entry().await? {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.starts_with("frames-")
            || used
                .iter()
                .any(|p| p.starts_with(&format!(".search-frames/{name}/")))
        {
            continue;
        }
        let meta = tokio::fs::symlink_metadata(entry.path()).await?;
        if meta.is_dir() && !meta.file_type().is_symlink() {
            let path = entry.path().canonicalize()?;
            if path.parent() == Some(cache.as_path()) {
                tokio::fs::remove_dir_all(path).await?;
            }
        }
    }
    Ok(())
}
#[cfg(test)]
mod integration_tests {
    use super::*;
    #[tokio::test]
    async fn ffmpeg_seeks_to_actual_frame_without_audio() {
        let ffmpeg = crate::audio::ffmpeg::find_ffmpeg_path().expect("FFmpeg fixture decoder");
        let dir = tempfile::tempdir().unwrap();
        let video = dir.path().join("two-scenes.mp4");
        let mut c = tokio::process::Command::new(&ffmpeg);
        c.args([
            "-nostdin",
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=c=red:s=64x64:r=25:d=2",
            "-f",
            "lavfi",
            "-i",
            "color=c=blue:s=64x64:r=25:d=2",
            "-filter_complex",
            "[0:v][1:v]concat=n=2:v=1:a=0[out]",
            "-map",
            "[out]",
            "-c:v",
            "mpeg4",
            "-y",
        ])
        .arg(&video);
        assert!(command_output(&mut c).await.unwrap().status.success());
        let path = dir.path().join("frame.jpg");
        let time = frame(&ffmpeg, &video, &path, 2.3, &Settings::default(), false)
            .await
            .unwrap()
            .unwrap();
        assert!((2.3..=2.36).contains(&time), "reported timestamp {time}");
        let image = image::open(path).unwrap().to_rgb8();
        let pixel = image.get_pixel(20, 20);
        assert!(
            pixel[2] > 200 && pixel[0] < 30,
            "must select the blue scene"
        );
    }
    #[tokio::test]
    async fn ocr_keyword_filters_keep_source_time_and_group_scope() {
        let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::raw_sql("CREATE TABLE meetings(id TEXT PRIMARY KEY,title TEXT,group_id TEXT); CREATE TABLE embedding_chunks(meeting_id TEXT,model_id TEXT,source_type TEXT,source_id TEXT,content TEXT,start_ms INTEGER); CREATE TABLE embedding_settings(id TEXT PRIMARY KEY,provider TEXT,local_model_path TEXT,remote_base_url TEXT,remote_api_key TEXT,remote_model TEXT,dimensions INTEGER,max_context INTEGER,image_embeddings_enabled INTEGER,semantic_search_enabled INTEGER,default_search_mode TEXT,auto_index_after_processing INTEGER);").execute(&pool).await.unwrap();
        sqlx::raw_sql(include_str!(
            "../migrations/20261212010000_visual_index.sql"
        ))
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query("INSERT INTO visual_index_settings VALUES('default',?)")
            .bind(
                serde_json::to_string(&Settings {
                    ocr_enabled: true,
                    video_enabled: true,
                    ..Default::default()
                })
                .unwrap(),
            )
            .execute(&pool)
            .await
            .unwrap();
        sqlx::raw_sql("INSERT INTO meetings VALUES('m','Slides','g'); INSERT INTO embedding_settings(id,provider,semantic_search_enabled) VALUES('default','local',1); INSERT INTO embedding_chunks VALUES('m','embeddinggemma2-local','video_ocr','frame','Invoice VX-5103',12340);").execute(&pool).await.unwrap();
        let hits = keyword_hits(
            &pool,
            "VX-5103",
            10,
            Some(&["g".into()]),
            false,
            Some(&["video".into()]),
        )
        .await
        .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].audio_start_time, Some(12.34));
        assert_eq!(hits[0].source_id.as_deref(), Some("frame"));
        assert!(
            keyword_hits(&pool, "VX-5103", 10, Some(&["other".into()]), false, None)
                .await
                .unwrap()
                .is_empty()
        );
        assert!(
            keyword_hits(&pool, "VX-5103", 10, None, true, Some(&["image".into()]))
                .await
                .unwrap()
                .is_empty()
        );
    }
    #[test]
    #[ignore = "Requires explicit synthetic image and pinned OCR model fixture paths"]
    fn synthetic_ocr_model() {
        let root = PathBuf::from(std::env::var("ULTRA_TEST_OCR_MODELS").unwrap());
        let params = ocrs::OcrEngineParams {
            detection_model: Some(rten::Model::load_file(root.join(OCR_MODELS[0].0)).unwrap()),
            recognition_model: Some(rten::Model::load_file(root.join(OCR_MODELS[1].0)).unwrap()),
            ..Default::default()
        };
        let engine = ocrs::OcrEngine::new(params).unwrap();
        let image = image::open(std::env::var("ULTRA_TEST_OCR_IMAGE").unwrap())
            .unwrap()
            .to_rgb8();
        let input = engine
            .prepare_input(
                ocrs::ImageSource::from_bytes(image.as_raw(), image.dimensions()).unwrap(),
            )
            .unwrap();
        let text = engine.get_text(&input).unwrap();
        assert!(text.contains("VX-5103"), "recognized: {text}");
    }
}

/// A successful empty/fully deduplicated video still counts as processed. Provider-specific
/// receipts prevent missing-only recovery from repeatedly indexing audio-only meetings.
pub async fn fingerprint(pool: &SqlitePool, meeting: &str) -> Result<String> {
    let settings = load(pool).await?;
    let override_enabled: Option<bool> =
        sqlx::query_scalar("SELECT video_enabled FROM meeting_visual_overrides WHERE meeting_id=?")
            .bind(meeting)
            .fetch_optional(pool)
            .await?;
    let images: Vec<String> = if settings.ocr_enabled {
        sqlx::query_scalar("SELECT i.id FROM meeting_images i JOIN meetings m ON m.folder_path=i.folder_path WHERE m.id=? ORDER BY i.id").bind(meeting).fetch_all(pool).await?
    } else {
        vec![]
    };
    let value = serde_json::to_vec(&(settings, override_enabled, images))?;
    Ok(format!("{:x}", Sha256::digest(value)))
}

//! Durable local Opus jobs. No capture thread runs encoding or file hashing.
use crate::{server_connection::CLIENT, state::AppState};
use meetily_server_client::{
    audio_compression::{opus_channels, transcode, Receipt, Settings},
    transfer::{digest, Queue},
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::{Row, SqlitePool};
use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};
#[derive(Clone, Serialize, Deserialize)]
pub struct Job {
    pub id: String,
    pub meeting_id: String,
    pub title: String,
    pub state: String,
    pub error: Option<String>,
    pub settings: Settings,
    pub bytes_saved: u64,
    pub pending: Option<Receipt>,
    pub ready_at: i64,
}
static RUNNING: AtomicBool = AtomicBool::new(false);
async fn schema(pool: &SqlitePool) -> Result<(), String> {
    sqlx::raw_sql("CREATE TABLE IF NOT EXISTS local_audio_compression_settings(id INTEGER PRIMARY KEY CHECK(id=1),payload TEXT NOT NULL);CREATE TABLE IF NOT EXISTS local_audio_compression_jobs(id TEXT PRIMARY KEY,meeting_id TEXT NOT NULL,payload TEXT NOT NULL);").execute(pool).await.map_err(|e|e.to_string())?;
    Ok(())
}
async fn settings(pool: &SqlitePool) -> Result<Settings, String> {
    schema(pool).await?;
    let value: Option<String> =
        sqlx::query_scalar("SELECT payload FROM local_audio_compression_settings WHERE id=1")
            .fetch_optional(pool)
            .await
            .map_err(|e| e.to_string())?;
    value
        .map(|s| serde_json::from_str(&s).map_err(|e| e.to_string()))
        .unwrap_or(Ok(Settings::default()))
}
async fn jobs(pool: &SqlitePool) -> Result<Vec<Job>, String> {
    schema(pool).await?;
    let rows: Vec<String> = sqlx::query_scalar(
        "SELECT payload FROM local_audio_compression_jobs ORDER BY rowid LIMIT 10000",
    )
    .fetch_all(pool)
    .await
    .map_err(|e| e.to_string())?;
    rows.into_iter()
        .map(|s| serde_json::from_str(&s).map_err(|e| e.to_string()))
        .collect()
}
async fn save(pool: &SqlitePool, j: &Job) -> Result<(), String> {
    sqlx::query("INSERT INTO local_audio_compression_jobs(id,meeting_id,payload) VALUES(?,?,?) ON CONFLICT(id) DO UPDATE SET payload=excluded.payload").bind(&j.id).bind(&j.meeting_id).bind(serde_json::to_string(j).map_err(|e|e.to_string())?).execute(pool).await.map_err(|e|e.to_string())?;
    Ok(())
}
fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}
static ADMIT: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
pub async fn admit(pool: &SqlitePool, id: &str, explicit: bool) -> Result<bool, String> {
    let _guard = ADMIT.lock().await;
    let options = settings(pool).await?;
    if !explicit && !options.enabled {
        return Ok(false);
    }
    if !explicit
        && crate::server_transfer::target(pool, id)
            .await
            .is_some_and(|t| t.auto_upload && t.delete_after_upload)
    {
        return Ok(false);
    }
    let existing = jobs(pool).await?;
    // A journaled install owns its original/output pair until recovery succeeds.
    // Bulk retry resumes that receipt instead of creating another lossy generation.
    if let Some(mut job) = existing
        .iter()
        .find(|j| j.meeting_id == id && j.state == "failed" && j.pending.is_some())
        .cloned()
    {
        job.state = "queued".into();
        job.error = None;
        job.ready_at = now();
        save(pool, &job).await?;
        return Ok(true);
    }
    if existing
        .iter()
        .any(|j| j.meeting_id == id && ["queued", "running"].contains(&j.state.as_str()))
    {
        return Ok(false);
    }
    let title: String = sqlx::query_scalar("SELECT title FROM meetings WHERE id=?")
        .bind(id)
        .fetch_one(pool)
        .await
        .map_err(|e| e.to_string())?;
    save(
        pool,
        &Job {
            id: uuid::Uuid::new_v4().to_string(),
            meeting_id: id.into(),
            title,
            state: "queued".into(),
            error: None,
            settings: options,
            bytes_saved: 0,
            pending: None,
            ready_at: now() + if explicit { 0 } else { 60 },
        },
    )
    .await?;
    Ok(true)
}
async fn blocked(pool: &SqlitePool, id: &str) -> Result<bool, String> {
    if crate::audio::recording_commands::is_capture_busy()
        || crate::audio::import::is_import_in_progress()
        || crate::audio::retranscription::is_retranscription_in_progress()
        || crate::diarization::voice_profiles::get_voice_profile_learning_busy()
    {
        return Ok(true);
    }
    let root = crate::paths::install_data_root();
    for name in ["server-transfers", "migration-transfers"] {
        for transfer in Queue::new(root.join(name)).list().await? {
            if transfer.recording_id == format!("desktop:{id}") && transfer.state != "uploaded" {
                return Ok(true);
            }
        }
    }
    let migrations: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name='meeting_migration_entries')",
    )
    .fetch_one(pool)
    .await
    .map_err(|e| e.to_string())?;
    if migrations {
        let active:bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM meeting_migration_entries WHERE local_id=? AND json_extract(payload,'$.state') NOT IN ('done','skipped','failed'))").bind(id).fetch_one(pool).await.map_err(|e|e.to_string())?;
        if active {
            return Ok(true);
        }
    }
    if let Some(target) = crate::server_transfer::target(pool, id).await {
        if target.auto_upload || target.post == "server" {
            let transfers = Queue::new(root.join("server-transfers")).list().await?;
            if !transfers.iter().any(|t| {
                t.destination == target.destination
                    && t.recording_id == format!("desktop:{id}")
                    && t.state == "uploaded"
            }) {
                return Ok(true);
            }
        }
    }
    let summaries:bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM summary_processes WHERE meeting_id=? AND status IN ('processing','pending','queued'))").bind(id).fetch_one(pool).await.map_err(|e|e.to_string())?;
    Ok(summaries)
}
fn rewrite_paths(v: &mut Value, old: &str, new: &str) {
    match v {
        Value::Object(m) => {
            for (k, v) in m {
                if [
                    "audio_file",
                    "audio_file_name",
                    "mic_audio_file",
                    "system_audio_file",
                    "audio_path",
                    "file_name",
                    "path",
                ]
                .contains(&k.as_str())
                {
                    if let Some(s) = v.as_str() {
                        if s == old
                            || s.ends_with(&format!("/{old}"))
                            || s.ends_with(&format!("\\{old}"))
                        {
                            *v = Value::String(format!("{}{}", &s[..s.len() - old.len()], new));
                            continue;
                        }
                    }
                }
                rewrite_paths(v, old, new)
            }
        }
        Value::Array(a) => {
            for v in a {
                rewrite_paths(v, old, new)
            }
        }
        _ => {}
    }
}
async fn install(receipt: &Receipt, folder: &Path) -> Result<(), String> {
    let source = &receipt.source;
    let target = source.with_extension("ogg");
    if source.parent() != Some(folder)
        || receipt.output.parent() != Some(folder)
        || !receipt
            .output
            .file_name()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.starts_with(".meetily-opus-"))
    {
        return Err("Invalid compression receipt paths".into());
    }
    let r = receipt.clone();
    let target_copy = target.clone();
    tokio::task::spawn_blocking(move || -> Result<(), String> {
        if target_copy.exists()
            && digest(&target_copy)? == (r.size, r.hash.clone())
            && opus_channels(&target_copy)? == r.channels
        {
            return Ok(());
        }
        let meta = std::fs::symlink_metadata(&r.source).map_err(|e| e.to_string())?;
        if meta.file_type().is_symlink()
            || digest(&r.source)? != (r.original_size, r.original_hash.clone())
        {
            return Err("Original audio changed; retained".into());
        }
        if target_copy != r.source && target_copy.exists() {
            return Err("An unrelated Ogg file already exists; original retained".into());
        }
        if digest(&r.output)? != (r.size, r.hash.clone()) || opus_channels(&r.output)? != r.channels
        {
            return Err("Compressed output changed; original retained".into());
        }
        std::fs::rename(&r.output, &target_copy).map_err(|e| e.to_string())?;
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())??;
    let metadata = folder.join("metadata.json");
    if target != *source && metadata.is_file() {
        let bytes = tokio::fs::read(&metadata)
            .await
            .map_err(|e| e.to_string())?;
        let mut value: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        rewrite_paths(
            &mut value,
            source
                .file_name()
                .and_then(|s| s.to_str())
                .ok_or("Invalid source filename")?,
            target
                .file_name()
                .and_then(|s| s.to_str())
                .ok_or("Invalid target filename")?,
        );
        let tmp = folder.join(format!(".meetily-metadata-{}.json", uuid::Uuid::new_v4()));
        tokio::fs::write(
            &tmp,
            serde_json::to_vec_pretty(&value).map_err(|e| e.to_string())?,
        )
        .await
        .map_err(|e| e.to_string())?;
        if tokio::fs::read(&metadata)
            .await
            .map_err(|e| e.to_string())?
            != bytes
        {
            let _ = tokio::fs::remove_file(tmp).await;
            return Err("Recording metadata changed; original retained".into());
        }
        tokio::fs::rename(tmp, metadata)
            .await
            .map_err(|e| e.to_string())?;
    }
    if target != *source && source.exists() {
        let r = receipt.clone();
        tokio::task::spawn_blocking(move || -> Result<(), String> {
            let m = std::fs::symlink_metadata(&r.source).map_err(|e| e.to_string())?;
            if m.file_type().is_symlink()
                || digest(&r.source)? != (r.original_size, r.original_hash)
            {
                return Err("Changed original retained beside the compressed copy".into());
            }
            std::fs::remove_file(&r.source).map_err(|e| e.to_string())
        })
        .await
        .map_err(|e| e.to_string())??;
    }
    Ok(())
}
async fn run(app: &tauri::AppHandle, pool: &SqlitePool, j: &mut Job) -> Result<(), String> {
    let folder: Option<String> = sqlx::query_scalar("SELECT folder_path FROM meetings WHERE id=?")
        .bind(&j.meeting_id)
        .fetch_optional(pool)
        .await
        .map_err(|e| e.to_string())?
        .flatten();
    let folder = PathBuf::from(folder.ok_or("Meeting has no saved audio folder")?);
    let others: Vec<String> = sqlx::query_scalar(
        "SELECT folder_path FROM meetings WHERE id!=? AND folder_path IS NOT NULL",
    )
    .bind(&j.meeting_id)
    .fetch_all(pool)
    .await
    .map_err(|e| e.to_string())?;
    let roots = vec![
        crate::audio::recording_preferences::recordings_folder_for_import(app)
            .map_err(|e| e.to_string())?,
        crate::audio::recording_preferences::get_default_recordings_folder(),
        crate::paths::install_data_root(),
    ];
    let folder = crate::api::meeting_deletion::checked_folder(&folder, &roots, &others)?
        .ok_or("Audio folder missing")?;
    if let Some(receipt) = j.pending.clone() {
        install(&receipt, &folder).await?;
        j.bytes_saved += receipt.original_size - receipt.size;
        j.pending = None;
        save(pool, j).await?;
    }
    let ffmpeg = crate::audio::ffmpeg::find_ffmpeg_path().ok_or("FFmpeg is unavailable")?;
    let mut files = tokio::fs::read_dir(&folder)
        .await
        .map_err(|e| e.to_string())?;
    while let Some(file) = files.next_entry().await.map_err(|e| e.to_string())? {
        let path = file.path();
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_lowercase();
        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_lowercase();
        if !["audio", "mic", "system"].contains(&stem.as_str())
            || !["mp4", "m4a", "wav", "flac", "ogg", "mp3", "webm"].contains(&ext.as_str())
            || !file.file_type().await.map_err(|e| e.to_string())?.is_file()
        {
            continue;
        }
        let check = path.clone();
        if tokio::task::spawn_blocking(move || opus_channels(&check))
            .await
            .map_err(|e| e.to_string())?
            .is_ok()
        {
            continue;
        }
        if blocked(pool, &j.meeting_id).await? {
            return Err("Processing or transfer resumed; remaining original audio retained".into());
        }
        let output = folder.join(format!(".meetily-opus-{}.ogg", uuid::Uuid::new_v4()));
        if let Some(receipt) = transcode(&ffmpeg, &path, &output, &j.settings).await? {
            if blocked(pool, &j.meeting_id).await? {
                let _ = tokio::fs::remove_file(&output).await;
                return Err("Transfer or processing resumed; original retained".into());
            }
            j.pending = Some(receipt.clone());
            save(pool, j).await?;
            install(&receipt, &folder).await?;
            j.bytes_saved += receipt.original_size - receipt.size;
            j.pending = None;
            save(pool, j).await?;
        }
    }
    Ok(())
}
pub fn resume(app: tauri::AppHandle, pool: SqlitePool) {
    if RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    tauri::async_runtime::spawn(async move {
        if let Ok(rows) = jobs(&pool).await {
            for mut j in rows {
                if j.state == "running" {
                    j.state = "queued".into();
                    let _ = save(&pool, &j).await;
                }
            }
        }
        loop {
            if let Ok(rows) = jobs(&pool).await {
                for mut j in rows
                    .into_iter()
                    .filter(|j| j.state == "queued" && j.ready_at <= now())
                {
                    let Ok(_files) = crate::server_transfer::PREPARE.try_lock() else {
                        continue;
                    };
                    if blocked(&pool, &j.meeting_id).await.unwrap_or(true) {
                        continue;
                    }
                    j.state = "running".into();
                    if save(&pool, &j).await.is_err() {
                        continue;
                    }
                    match run(&app, &pool, &mut j).await {
                        Ok(()) => j.state = "done".into(),
                        Err(error) => {
                            j.state = "failed".into();
                            j.error = Some(error);
                        }
                    }
                    let _ = save(&pool, &j).await;
                }
            }
            tokio::time::sleep(std::time::Duration::from_secs(3)).await;
        }
    });
}
#[tauri::command]
pub async fn get_audio_compression_settings(
    state: tauri::State<'_, AppState>,
) -> Result<Settings, String> {
    settings(state.db_manager.pool()).await
}
#[tauri::command]
pub async fn save_audio_compression_settings(
    state: tauri::State<'_, AppState>,
    settings: Settings,
) -> Result<(), String> {
    settings.validate()?;
    let pool = state.db_manager.pool();
    schema(pool).await?;
    sqlx::query("INSERT INTO local_audio_compression_settings(id,payload) VALUES(1,?) ON CONFLICT(id) DO UPDATE SET payload=excluded.payload").bind(serde_json::to_string(&settings).map_err(|e|e.to_string())?).execute(pool).await.map_err(|e|e.to_string())?;
    Ok(())
}
#[tauri::command]
pub async fn queue_audio_compression(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<Value, String> {
    let pool = state.db_manager.pool();
    let ids: Vec<String> = sqlx::query_scalar(
        "SELECT id FROM meetings WHERE folder_path IS NOT NULL ORDER BY created_at,id LIMIT 10001",
    )
    .fetch_all(pool)
    .await
    .map_err(|e| e.to_string())?;
    if ids.len() > 10000 {
        return Err("Bulk compression supports up to 10,000 meetings per queue".into());
    }
    let mut count = 0;
    for id in ids {
        if admit(pool, &id, true).await? {
            count += 1;
        }
    }
    resume(app, pool.clone());
    Ok(json!({"queued":count}))
}
#[tauri::command]
pub async fn get_audio_compression_jobs(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<Vec<Job>, String> {
    resume(app, state.db_manager.pool().clone());
    jobs(state.db_manager.pool()).await
}
#[tauri::command]
pub async fn clear_audio_compression_jobs(state: tauri::State<'_, AppState>) -> Result<(), String> {
    let pool = state.db_manager.pool();
    for j in jobs(pool)
        .await?
        .into_iter()
        .filter(|j| ["done", "failed"].contains(&j.state.as_str()) && j.pending.is_none())
    {
        sqlx::query("DELETE FROM local_audio_compression_jobs WHERE id=?")
            .bind(j.id)
            .execute(pool)
            .await
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn metadata_references_change_without_changing_transcript_text() {
        let mut v = json!({"mic_audio_file":"mic.mp4","title":"mic.mp4","other":{"audio_file":"audio.mp4"}});
        rewrite_paths(&mut v, "mic.mp4", "mic.ogg");
        assert_eq!(v["mic_audio_file"], "mic.ogg");
        assert_eq!(v["title"], "mic.mp4");
    }
}

#[cfg(test)]
mod fixture_tests {
    use super::*;
    #[tokio::test]
    #[ignore = "requires MEETILY_FFMPEG_BIN; generated sine audio only"]
    async fn local_opus_install_is_idempotent_and_preserves_changed_sources() {
        let ffmpeg =
            PathBuf::from(std::env::var_os("MEETILY_FFMPEG_BIN").expect("set fixture FFmpeg"));
        let tmp = tempfile::tempdir().unwrap();
        let folder = tmp.path().canonicalize().unwrap();
        let source = folder.join("mic.wav");
        assert!(tokio::process::Command::new(&ffmpeg)
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=4",
                "-ac",
                "2",
                "-c:a",
                "pcm_s16le"
            ])
            .arg(&source)
            .output()
            .await
            .unwrap()
            .status
            .success());
        tokio::fs::write(
            folder.join("metadata.json"),
            br#"{"mic_audio_file":"mic.wav","duration_seconds":4}"#,
        )
        .await
        .unwrap();
        tokio::fs::write(folder.join("notes.txt"), b"keep")
            .await
            .unwrap();
        let output = folder.join(".meetily-opus-fixture.ogg");
        let r = transcode(
            &ffmpeg,
            &source,
            &output,
            &Settings {
                enabled: true,
                bitrate_kbps: 48,
                channels: 1,
            },
        )
        .await
        .unwrap()
        .unwrap();
        let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::query("CREATE TABLE meetings(id TEXT,title TEXT,folder_path TEXT)")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO meetings VALUES('m','Fixture',NULL)")
            .execute(&pool)
            .await
            .unwrap();
        schema(&pool).await.unwrap();
        let job = Job {
            id: "journal".into(),
            meeting_id: "m".into(),
            title: "Fixture".into(),
            state: "failed".into(),
            error: Some("interrupted install".into()),
            settings: Settings::default(),
            bytes_saved: 0,
            pending: Some(r.clone()),
            ready_at: 0,
        };
        save(&pool, &job).await.unwrap();
        assert!(admit(&pool, "m", true).await.unwrap());
        assert!(!admit(&pool, "m", true).await.unwrap());
        let rows = jobs(&pool).await.unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].state, "queued");
        assert_eq!(rows[0].pending.as_ref().unwrap().hash, r.hash);
        install(&r, &folder).await.unwrap();
        install(&r, &folder).await.unwrap();
        assert_eq!(
            crate::audio::recording_preferences::saved_track(&folder, "mic"),
            folder.join("mic.ogg")
        );
        assert!(!source.exists());
        assert_eq!(opus_channels(&folder.join("mic.ogg")).unwrap(), 1);
        assert_eq!(
            tokio::fs::read(folder.join("notes.txt")).await.unwrap(),
            b"keep"
        );
        assert_eq!(
            serde_json::from_slice::<Value>(
                &tokio::fs::read(folder.join("metadata.json")).await.unwrap()
            )
            .unwrap()["mic_audio_file"],
            "mic.ogg"
        );
        let other = folder.join("system.wav");
        tokio::fs::copy(&folder.join("mic.ogg"), &other)
            .await
            .unwrap();
        let receipt = Receipt {
            source: other.clone(),
            output: folder.join(".meetily-opus-never.ogg"),
            original_size: 99,
            original_hash: "old".into(),
            size: 1,
            hash: "new".into(),
            duration: 4.,
            channels: 1,
            bitrate_kbps: 48,
        };
        assert!(install(&receipt, &folder).await.is_err());
        assert!(other.exists());
    }
}

//! Native session ownership keeps tokens out of React, localStorage and Tauri stores.
use meetily_server_client::{Client, Connection, User};
use once_cell::sync::Lazy;

pub mod oauth;
pub mod worker;
static RESTORE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
pub(crate) static CLIENT: Lazy<Client> = Lazy::new(Client::default);

#[tauri::command]
pub async fn connect_meetily_server(
    address: String,
    username: String,
    password: String,
    remember: Option<bool>,
) -> Result<Connection, String> {
    let _restore = RESTORE.lock().await;
    if crate::audio::recording_commands::is_capture_busy() {
        return Err("Finish recording before changing server accounts.".into());
    }
    let connection = CLIENT
        .connect_remembered(&address, username, password, remember.unwrap_or(false))
        .await?;
    finish_login(connection, remember.unwrap_or(false)).await
}
async fn finish_login(connection: Connection, remember: bool) -> Result<Connection, String> {
    let saved = if remember {
        Some(CLIENT.saved_session().await?)
    } else {
        None
    };
    tokio::task::spawn_blocking(move || match saved {
        Some(saved) => crate::server_credentials::save(&saved),
        None => crate::server_credentials::clear(),
    })
    .await
    .map_err(|_| "Cannot update remembered login")??;
    crate::server_transfer::resume();
    crate::server_voice::resume_publishing();
    Ok(connection)
}
#[tauri::command]
pub async fn get_meetily_server_connection() -> Result<Option<Connection>, String> {
    let _restore = RESTORE.lock().await;
    if CLIENT.identity().await.is_none() {
        let saved = tokio::task::spawn_blocking(crate::server_credentials::load)
            .await
            .map_err(|_| "Cannot restore remembered login")??;
        if let Some(saved) = saved {
            if let Err(error) = CLIENT.restore_session(saved).await {
                if error.contains("session expired") || error.contains("account changed") {
                    let _ = tokio::task::spawn_blocking(crate::server_credentials::clear).await;
                }
                return Err(error);
            }
            crate::server_transfer::resume();
    crate::server_voice::resume_publishing();
        }
    }
    CLIENT.status().await
}
#[tauri::command]
pub async fn upload_meetily_asset_chunk(
    scope: String,
    id: String,
    offset: u64,
    bytes: Vec<u8>,
) -> Result<meetily_server_client::library::Asset, String> {
    CLIENT.upload_chunk(&scope, &id, offset, bytes).await
}
#[tauri::command]
pub async fn disconnect_meetily_server() -> Result<(), String> {
    let _restore = RESTORE.lock().await;
    if crate::audio::recording_commands::is_capture_busy() {
        return Err("Finish recording before signing out.".into());
    }
    let cleared = tokio::task::spawn_blocking(crate::server_credentials::clear)
        .await
        .map_err(|_| "Cannot clear remembered login")?;
    let disconnected = CLIENT.disconnect().await;
    cleared?;
    disconnected
}

#[tauri::command]
pub async fn meetily_server_request(
    app:tauri::AppHandle,
    scope: String,
    method: String,
    path: String,
    body: Option<serde_json::Value>,
) -> Result<serde_json::Value, String> {
    use tauri::Manager;
    if method == "GET" && path == "api/v1/model-settings" {
        let mut settings = CLIENT.request(&scope, &method, &path, body).await?;
        if let Some(state) = app.try_state::<crate::state::AppState>() {
            let pool = state.db_manager.pool();
            if crate::device_ai::choice(pool, &scope, "embed").await?["source"] == "local" {
                settings["deviceEmbed"] = serde_json::json!({"model":"embeddinggemma2-local"});
            }
        }
        return Ok(settings);
    }
    if method == "POST" {
        let state = app.try_state::<crate::state::AppState>().ok_or("Device settings unavailable")?;
        let pool = state.db_manager.pool();
        if let Some(input) = &body {
            if let Some(reply) = worker::intercept(pool, &scope, &path, input).await? {
                return Ok(reply);
            }
        }
        crate::device_ai::guard_server_task(pool, &scope, &method, &path, body.as_ref()).await?;
    }
    CLIENT.request(&scope, &method, &path, body).await
}

#[tauri::command]
pub async fn cache_meetily_server_asset(
    app: tauri::AppHandle,
    scope: String,
    asset: meetily_server_client::library::Asset,
    compatible_playback: Option<bool>,
) -> Result<String, String> {
    use tauri::Manager;
    let root = crate::paths::install_data_root().join("server-cache");
    let path = CLIENT.cache_asset(&scope, &asset, &root).await?;
    let path = if compatible_playback.unwrap_or(false) {
        compatible_audio(&path).await?
    } else {
        path
    };
    app.asset_protocol_scope()
        .allow_file(&path)
        .map_err(|_| "Cannot allow cached asset playback.")?;
    Ok(path.to_string_lossy().into_owned())
}
#[tauri::command]
pub async fn list_meetily_server_users() -> Result<Vec<User>, String> {
    CLIENT.users().await
}
#[tauri::command]
pub async fn create_meetily_server_user(
    username: String,
    password: String,
    role: String,
) -> Result<User, String> {
    CLIENT.create_user(username, password, role).await
}
#[tauri::command]
pub async fn disable_meetily_server_user(id: String) -> Result<(), String> {
    CLIENT.disable_user(id).await
}

// A retry decodes media only; it never starts ASR or replaces the original asset.
static PLAYBACK_CONVERSION: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
async fn compatible_audio(source: &std::path::Path) -> Result<std::path::PathBuf, String> {
    let _owner = PLAYBACK_CONVERSION.lock().await;
    let target = source.with_extension("playback.wav");
    if tokio::fs::metadata(&target)
        .await
        .is_ok_and(|m| m.len() > 44)
    {
        return Ok(target);
    }
    let ffmpeg = crate::audio::ffmpeg::find_ffmpeg_path().ok_or("Playback decoder unavailable")?;
    let temp = source.with_extension("playback.tmp.wav");
    let mut command = tokio::process::Command::new(ffmpeg);
    command
        .args(["-nostdin", "-v", "error", "-y", "-i"])
        .arg(source)
        .args([
            "-map",
            "0:a:0",
            "-vn",
            "-c:a",
            "pcm_s16le",
            "-ar",
            "48000",
            "-ac",
            "2",
            "-fs",
            "1073741824",
        ])
        .arg(&temp)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true);
    #[cfg(target_os = "windows")]
    command.creation_flags(0x08000000);
    let mut child = command
        .spawn()
        .map_err(|_| "Cannot start playback decoder")?;
    let result = tokio::time::timeout(std::time::Duration::from_secs(120), child.wait()).await;
    let success = matches!(result,Ok(Ok(status)) if status.success());
    if !success {
        let _ = child.kill().await;
        let _ = child.wait().await;
        let _ = tokio::fs::remove_file(&temp).await;
        return Err("Playback decoding failed or timed out".into());
    }
    let size = tokio::fs::metadata(&temp)
        .await
        .map_err(|_| "Playback cache missing")?
        .len();
    if size <= 44 || size >= 1073741824 {
        let _ = tokio::fs::remove_file(&temp).await;
        return Err("Playback output exceeds cache limit or is empty".into());
    }
    tokio::fs::rename(&temp, &target)
        .await
        .map_err(|_| "Cannot commit playback cache")?;
    Ok(target)
}

#[cfg(test)]
mod playback_tests {
    use super::*;
    #[tokio::test]
    #[ignore = "Requires real FFmpeg; generated tone only, no private audio"]
    async fn browser_container_decodes_to_cached_pcm_without_changing_source() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("fixture.webm");
        let ffmpeg = crate::audio::ffmpeg::find_ffmpeg_path().unwrap();
        let result = tokio::process::Command::new(ffmpeg)
            .args([
                "-nostdin",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=0.2",
                "-c:a",
                "libopus",
            ])
            .arg(&source)
            .status()
            .await
            .unwrap();
        assert!(result.success());
        let original = tokio::fs::read(&source).await.unwrap();
        let decoded = compatible_audio(&source).await.unwrap();
        let bytes = tokio::fs::read(&decoded).await.unwrap();
        assert_eq!(&bytes[..4], b"RIFF");
        assert_eq!(&bytes[8..12], b"WAVE");
        assert_eq!(tokio::fs::read(&source).await.unwrap(), original);
        assert_eq!(compatible_audio(&source).await.unwrap(), decoded);
    }
}

use serde::{Deserialize, Serialize};
use tauri::Manager;
static SETTINGS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ClientOptions {
    pub configured: bool,
    pub enabled: bool,
    pub auto_upload: bool,
    pub delete_after_upload: bool,
    pub live: String,
    pub post: String,
    pub live_provider: Option<String>,
    pub post_provider: Option<String>,
}
impl Default for ClientOptions {
    fn default() -> Self {
        Self {
            configured: false,
            enabled: false,
            auto_upload: false,
            delete_after_upload: false,
            live: "local".into(),
            post: "local".into(),
            live_provider: None,
            post_provider: None,
        }
    }
}
pub async fn read() -> ClientOptions {
    tokio::fs::read(crate::paths::install_data_root().join("server-client-options.json"))
        .await
        .ok()
        .and_then(|v| serde_json::from_slice(&v).ok())
        .unwrap_or_default()
}
#[tauri::command]
pub async fn get_meetily_client_options() -> ClientOptions {
    read().await
}
#[tauri::command]
pub async fn save_meetily_client_options(
    app: tauri::AppHandle,
    mut options: ClientOptions,
) -> Result<ClientOptions, String> {
    let _settings = SETTINGS.lock().await;
    if options.enabled && app.try_state::<crate::state::AppState>().is_none() {
        let db_manager = crate::database::manager::DatabaseManager::new_from_app_handle(&app)
            .await
            .map_err(|_| "Cannot initialize the helper's local recording database.")?;
        app.manage(crate::state::AppState { db_manager });
    }
    if let Some(state) = app.try_state::<crate::state::AppState>() {
        crate::server_transfer_cleanup::initialize(state.db_manager.pool()).await;
    }
    if crate::audio::recording_commands::is_capture_busy() {
        return Err("Finish recording before changing execution modes.".into());
    }
    if !["local", "server", "off"].contains(&options.live.as_str())
        || !["local", "server"].contains(&options.post.as_str())
    {
        return Err("Invalid processing mode.".into());
    }
    for id in [&options.live_provider,&options.post_provider].into_iter().flatten(){if id.is_empty()||id.len()>64||id.bytes().any(|b|!b.is_ascii_alphanumeric()&&b!=b'-'){return Err("Invalid server transcription model identity".into());}}
    let root = crate::paths::install_data_root();
    options.configured = true;
    let temp = root.join("server-client-options.tmp");
    tokio::fs::write(
        &temp,
        serde_json::to_vec(&options).map_err(|_| "Invalid client options.")?,
    )
    .await
    .map_err(|_| "Cannot save client options.")?;
    tokio::fs::rename(temp, root.join("server-client-options.json"))
        .await
        .map_err(|_| "Cannot commit client options.")?;
    Ok(options)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn existing_settings_never_enable_file_cleanup() {
        let options: ClientOptions =
            serde_json::from_str(r#"{"enabled":true,"auto_upload":true}"#).unwrap();
        assert!(!options.delete_after_upload);
        assert!(!ClientOptions::default().delete_after_upload);
    }
}

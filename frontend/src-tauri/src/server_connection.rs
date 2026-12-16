//! Native session ownership keeps tokens out of React, localStorage and Tauri stores.
use meetily_server_client::{Client, Connection, User};
use once_cell::sync::Lazy;

pub(crate) static CLIENT: Lazy<Client> = Lazy::new(Client::default);

#[tauri::command]
pub async fn connect_meetily_server(
    address: String,
    username: String,
    password: String,
) -> Result<Connection, String> {
    if crate::audio::recording_commands::is_capture_busy() {
        return Err("Finish recording before changing server accounts.".into());
    }
    let connection = CLIENT.connect(&address, username, password).await?;
    crate::server_transfer::resume();
    Ok(connection)
}
#[tauri::command]
pub async fn get_meetily_server_connection() -> Result<Option<Connection>, String> {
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
    if crate::audio::recording_commands::is_capture_busy() {
        return Err("Finish recording before signing out.".into());
    }
    CLIENT.disconnect().await
}

#[tauri::command]
pub async fn meetily_server_request(
    scope: String,
    method: String,
    path: String,
    body: Option<serde_json::Value>,
) -> Result<serde_json::Value, String> {
    CLIENT.request(&scope, &method, &path, body).await
}

#[tauri::command]
pub async fn cache_meetily_server_asset(
    app: tauri::AppHandle,
    scope: String,
    asset: meetily_server_client::library::Asset,
) -> Result<String, String> {
    use tauri::Manager;
    let root = crate::paths::install_data_root().join("server-cache");
    let path = CLIENT.cache_asset(&scope, &asset, &root).await?;
    app.asset_protocol_scope()
        .allow_directory(&root, true)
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

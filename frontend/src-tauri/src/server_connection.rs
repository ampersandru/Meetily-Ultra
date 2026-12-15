//! Native session ownership keeps tokens out of React, localStorage and Tauri stores.
use meetily_server_client::{Client, Connection, User};
use once_cell::sync::Lazy;

static CLIENT: Lazy<Client> = Lazy::new(Client::default);

#[tauri::command]
pub async fn connect_meetily_server(
    address: String,
    username: String,
    password: String,
) -> Result<Connection, String> {
    CLIENT.connect(&address, username, password).await
}
#[tauri::command]
pub async fn get_meetily_server_connection() -> Result<Option<Connection>, String> {
    CLIENT.status().await
}
#[tauri::command]
pub async fn disconnect_meetily_server() -> Result<(), String> {
    CLIENT.disconnect().await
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

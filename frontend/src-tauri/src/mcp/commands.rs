use tauri::State;

use crate::state::AppState;

use super::config::{
    generate_random_token, load_settings, save_settings, McpSettings, McpStatus,
};
use super::server::{apply_settings, get_status};

#[tauri::command]
pub async fn get_mcp_settings(state: State<'_, AppState>) -> Result<McpSettings, String> {
    load_settings(state.db_manager.pool())
        .await
        .map_err(|e| format!("Failed to load MCP settings: {}", e))
}

#[tauri::command]
pub async fn save_mcp_settings(
    state: State<'_, AppState>,
    mut settings: McpSettings,
) -> Result<McpStatus, String> {
    if settings.require_auth && settings.bearer_token.trim().is_empty() {
        settings.bearer_token = generate_random_token();
    }
    save_settings(state.db_manager.pool(), &settings)
        .await
        .map_err(|e| format!("Failed to save MCP settings: {}", e))?;

    apply_settings(state.db_manager.pool().clone(), settings.clone()).await?;
    Ok(get_status(&settings).await)
}

#[tauri::command]
pub async fn get_mcp_status(state: State<'_, AppState>) -> Result<McpStatus, String> {
    let settings = load_settings(state.db_manager.pool())
        .await
        .unwrap_or_default();
    Ok(get_status(&settings).await)
}

#[tauri::command]
pub async fn generate_mcp_token() -> Result<String, String> {
    Ok(generate_random_token())
}

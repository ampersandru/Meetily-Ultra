use super::*;
use meetily_server_client::{normalize_address, BrowserLogin};
use std::time::Duration;

#[tauri::command]
pub async fn connect_browser(address: String, remember: bool) -> Result<Connection, String> {
    let address = normalize_address(&address)?;
    let pending = BrowserLogin::start(&address).await?;
    crate::api::api::open_external_url(pending.url.clone()).await?;
    let (ticket, verifier) = tokio::time::timeout(Duration::from_secs(300), pending.receive())
        .await
        .map_err(|_| "Browser sign-in timed out. Please try again.")??;
    // Do not hold the restore mutex while the user is away in their browser.
    let _restore = RESTORE.lock().await;
    if crate::audio::recording_commands::is_capture_busy() || CLIENT.identity().await.is_some() {
        return Err("Finish recording or sign out before changing server accounts.".into());
    }
    let connection = CLIENT
        .exchange_browser_ticket(&address, ticket, verifier, remember)
        .await?;
    finish_login(connection, remember).await
}

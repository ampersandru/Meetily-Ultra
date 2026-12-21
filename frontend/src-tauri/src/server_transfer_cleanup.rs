//! Consent and immutable original-file receipts survive the invoking WebView.
//! Cleanup never removes a folder, local database rows, or untransferred files.
use crate::server_connection::CLIENT;
use meetily_server_client::{
    library::Meeting,
    transfer::{digest, LocalAsset, Transfer},
};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
#[derive(Clone, Serialize, Deserialize)]
struct FileReceipt {
    key: String,
    path: PathBuf,
    size: u64,
    hash: String,
}
#[derive(Clone, Serialize, Deserialize)]
struct Receipt {
    meeting: String,
    destination: String,
    folder: PathBuf,
    roots: Vec<PathBuf>,
    files: Vec<FileReceipt>,
    status: String,
}
static CONTEXT: tokio::sync::Mutex<Option<sqlx::SqlitePool>> = tokio::sync::Mutex::const_new(None);
pub async fn initialize(pool: &sqlx::SqlitePool) {
    *CONTEXT.lock().await = Some(pool.clone());
}
fn path(id: &str) -> PathBuf {
    crate::paths::install_data_root()
        .join("server-transfers")
        .join(id)
        .join("cleanup.json")
}
async fn save(id: &str, receipt: &Receipt) -> Result<(), String> {
    let target = path(id);
    let temp = target.with_extension("tmp");
    tokio::fs::write(
        &temp,
        serde_json::to_vec(receipt).map_err(|e| e.to_string())?,
    )
    .await
    .map_err(|e| e.to_string())?;
    tokio::fs::rename(temp, target)
        .await
        .map_err(|e| e.to_string())
}
pub async fn prepare<R:tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    pool: &sqlx::SqlitePool,
    meeting: &str,
    transfer: &Transfer,
    files: Vec<LocalAsset>,
) -> Result<(), String> {
    initialize(pool).await;
    // An existing package never acquires consent retroactively.
    if tokio::fs::try_exists(path(&transfer.id))
        .await
        .map_err(|e| e.to_string())?
    {
        return Ok(());
    }
    let folder: Option<String> = sqlx::query_scalar("SELECT folder_path FROM meetings WHERE id=?")
        .bind(meeting)
        .fetch_one(pool)
        .await
        .map_err(|e| e.to_string())?;
    let folder = PathBuf::from(folder.ok_or("Meeting has no recording folder; files kept.")?);
    let preferences = crate::audio::recording_preferences::load_recording_preferences(app)
        .await
        .map_err(|e| e.to_string())?;
    let roots = vec![
        preferences.save_folder,
        crate::audio::recording_preferences::get_default_recordings_folder(),
        crate::paths::install_data_root(),
    ];
    let others: Vec<String> = sqlx::query_scalar(
        "SELECT folder_path FROM meetings WHERE id!=? AND folder_path IS NOT NULL",
    )
    .bind(meeting)
    .fetch_all(pool)
    .await
    .map_err(|e| e.to_string())?;
    let receipt = Receipt {
        meeting: meeting.into(),
        destination: transfer.destination.clone(),
        folder,
        roots,
        files: vec![],
        status: "pending".into(),
    };
    let receipt = tokio::task::spawn_blocking(move || -> Result<Receipt, String> {
        let mut receipt = receipt;
        let folder =
            crate::api::meeting_deletion::checked_folder(&receipt.folder, &receipt.roots, &others)?
                .ok_or("Recording folder missing; files kept.")?;
        receipt.folder = folder.clone();
        for file in files {
            let resolved = std::fs::canonicalize(&file.path).map_err(|e| e.to_string())?;
            // Attachments may share storage outside this meeting; retain those.
            if !resolved.starts_with(&folder) {
                continue;
            }
            let meta = std::fs::symlink_metadata(&file.path).map_err(|e| e.to_string())?;
            if !meta.is_file() || meta.file_type().is_symlink() {
                return Err("Redirected source; files kept.".into());
            }
            let (size, hash) = digest(&resolved)?;
            receipt.files.push(FileReceipt {
                key: file.key,
                path: resolved,
                size,
                hash,
            });
        }
        Ok(receipt)
    })
    .await
    .map_err(|e| e.to_string())??;
    save(&transfer.id, &receipt).await
}
pub async fn status(id: &str) -> Option<String> {
    let bytes = tokio::fs::read(path(id)).await.ok()?;
    serde_json::from_slice::<Receipt>(&bytes)
        .ok()
        .map(|r| r.status)
}
pub async fn complete(transfer: &Transfer) {
    let result = attempt(transfer).await;
    if let Err(error) = result {
        if let Ok(bytes) = tokio::fs::read(path(&transfer.id)).await {
            if let Ok(mut receipt) = serde_json::from_slice::<Receipt>(&bytes) {
                receipt.status = format!("Files retained: {error}");
                let _ = save(&transfer.id, &receipt).await;
            }
        }
    }
}
async fn attempt(transfer: &Transfer) -> Result<(), String> {
    if transfer.state != "uploaded" {
        return Ok(());
    }
    let Ok(bytes) = tokio::fs::read(path(&transfer.id)).await else {
        return Ok(());
    };
    let mut receipt: Receipt = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    if receipt.status != "pending" {
        return Ok(());
    }
    if CLIENT.identity().await.as_deref() != Some(&receipt.destination) {
        return Err("Original account is not connected".into());
    }
    let Some(pool) = CONTEXT.lock().await.clone() else {
        return Ok(());
    };
    let remote = CLIENT
        .request(
            &receipt.destination,
            "GET",
            &format!(
                "api/v1/meetings/{}",
                transfer
                    .meeting_id
                    .as_deref()
                    .ok_or("Missing verified meeting")?
            ),
            None,
        )
        .await?;
    let remote: Meeting = serde_json::from_value(remote).map_err(|e| e.to_string())?;
    if remote.status != "ready" {
        return Err("Server meeting is not finalized".into());
    }
    for file in &receipt.files {
        if !remote.assets.iter().any(|a| {
            a.key == file.key && meetily_server_client::audio_compression::verified_copy(a,file.size,&file.hash,&remote.content.metadata)
        }) {
            return Err("Server file verification changed".into());
        }
    }
    // Hold a database snapshot while checking current ownership and deleting exact
    // files. A later local write cannot make a shared-folder check silently stale.
    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;
    sqlx::query("UPDATE meetings SET folder_path=folder_path WHERE id=?")
        .bind(&receipt.meeting)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
    let folder: Option<String> = sqlx::query_scalar("SELECT folder_path FROM meetings WHERE id=?")
        .bind(&receipt.meeting)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| e.to_string())?
        .flatten();
    let folder = folder.ok_or("Meeting was removed; files kept")?;
    let others: Vec<String> = sqlx::query_scalar(
        "SELECT folder_path FROM meetings WHERE id!=? AND folder_path IS NOT NULL",
    )
    .bind(&receipt.meeting)
    .fetch_all(&mut *tx)
    .await
    .map_err(|e| e.to_string())?;
    let copy = receipt.clone();
    tokio::task::spawn_blocking(move || -> Result<(), String> {
        let current = crate::api::meeting_deletion::checked_folder(
            std::path::Path::new(&folder),
            &copy.roots,
            &others,
        )?
        .ok_or("Folder missing")?;
        if current != copy.folder {
            return Err("Recording folder changed".into());
        }
        for file in &copy.files {
            remove_verified(file, &current)?;
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())??;
    tx.commit().await.map_err(|e| e.to_string())?;
    receipt.status = "Transferred files removed; local meeting retained".into();
    save(&transfer.id, &receipt).await
}
fn remove_verified(file: &FileReceipt, folder: &std::path::Path) -> Result<(), String> {
    if !file.path.try_exists().map_err(|e| e.to_string())? {
        return Ok(());
    }
    let meta = std::fs::symlink_metadata(&file.path).map_err(|e| e.to_string())?;
    let current = std::fs::canonicalize(&file.path).map_err(|e| e.to_string())?;
    if !meta.is_file()
        || meta.file_type().is_symlink()
        || current != file.path
        || !current.starts_with(folder)
    {
        return Err("Source path changed".into());
    }
    if digest(&current)? != (file.size, file.hash.clone()) {
        return Err("Source file changed since upload".into());
    }
    std::fs::remove_file(current).map_err(|e| e.to_string())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cleanup_preserves_changed_and_untransferred_files() {
        let root = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(root.path()).unwrap();
        let file = root.join("audio.wav");
        let extra = root.join("new-notes.txt");
        std::fs::write(&file, b"original").unwrap();
        std::fs::write(&extra, b"keep").unwrap();
        let (size, hash) = digest(&file).unwrap();
        let receipt = FileReceipt {
            key: "audio.wav".into(),
            path: file.clone(),
            size,
            hash,
        };
        std::fs::write(&file, b"modified").unwrap();
        assert!(remove_verified(&receipt, &root).is_err());
        assert!(file.exists());
        std::fs::write(&file, b"original").unwrap();
        remove_verified(&receipt, &root).unwrap();
        assert!(!file.exists());
        assert!(extra.exists());
        remove_verified(&receipt, &root).unwrap();
    }
    #[test]
    fn cleanup_refuses_a_file_outside_owned_folder() {
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("audio.wav");
        std::fs::write(&file, b"keep").unwrap();
        let file = std::fs::canonicalize(file).unwrap();
        let (size, hash) = digest(&file).unwrap();
        let receipt = FileReceipt {
            key: "audio".into(),
            path: file.clone(),
            size,
            hash,
        };
        assert!(remove_verified(&receipt, &root.path().join("another-meeting")).is_err());
        assert!(file.exists());
    }
}

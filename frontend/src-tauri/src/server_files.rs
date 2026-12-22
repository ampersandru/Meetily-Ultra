//! User-selected native files upload through the authenticated API, never the local library.
use crate::server_connection::CLIENT;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tauri_plugin_dialog::DialogExt;
use tokio::io::{AsyncReadExt, AsyncSeekExt};
#[tauri::command]
pub async fn upload_meetily_attachments(
    app: tauri::AppHandle,
    scope: String,
    owner: String,
    id: String,
    paths: Option<Vec<String>>,
    included: Option<bool>,
) -> Result<Vec<Value>, String> {
    upload_attachments(app, scope, owner, id, paths, included, None).await
}
pub(crate) async fn upload_named_attachment(
    app: tauri::AppHandle,
    scope: String,
    owner: String,
    id: String,
    path: String,
    name: String,
    included: bool,
) -> Result<Vec<Value>, String> {
    upload_attachments(
        app,
        scope,
        owner,
        id,
        Some(vec![path]),
        Some(included),
        Some(name),
    )
    .await
}
async fn upload_attachments(
    app: tauri::AppHandle,
    scope: String,
    owner: String,
    id: String,
    paths: Option<Vec<String>>,
    included: Option<bool>,
    display_name: Option<String>,
) -> Result<Vec<Value>, String> {
    if display_name
        .as_deref()
        .is_some_and(|n| n.is_empty() || n.contains(['/', '\\']) || n == "." || n == "..")
    {
        return Err("Invalid attachment display name".into());
    }
    if !["meetings", "groups"].contains(&owner.as_str()) || uuid::Uuid::parse_str(&id).is_err() {
        return Err("Invalid attachment owner".into());
    }
    let paths = if let Some(paths) = paths {
        paths
    } else {
        let (tx, rx) = tokio::sync::oneshot::channel();
        app.dialog().file().pick_files(move |files| {
            let _ = tx.send(files);
        });
        rx.await
            .map_err(|_| "File picker closed")?
            .unwrap_or_default()
            .into_iter()
            .map(|p| {
                p.into_path()
                    .map(|p| p.to_string_lossy().into_owned())
                    .map_err(|_| "Not a local file".to_string())
            })
            .collect::<Result<Vec<_>, _>>()?
    };
    if paths.len() > 100 {
        return Err("Choose at most 100 files".into());
    }
    let mut saved = vec![];
    for path in paths {
        let path = std::path::PathBuf::from(path);
        let mut file = tokio::fs::File::open(&path)
            .await
            .map_err(|_| "Cannot read selected attachment")?;
        let before = file
            .metadata()
            .await
            .map_err(|_| "Cannot inspect attachment")?;
        if !before.is_file() || before.len() > 8 * 1024 * 1024 * 1024 {
            return Err("Attachment exceeds 8 GB or is not a file".into());
        }
        let mut hash = Sha256::new();
        let mut buffer = vec![0; 4 * 1024 * 1024];
        loop {
            let n = file
                .read(&mut buffer)
                .await
                .map_err(|_| "Cannot hash attachment")?;
            if n == 0 {
                break;
            }
            hash.update(&buffer[..n]);
        }
        file.seek(std::io::SeekFrom::Start(0))
            .await
            .map_err(|_| "Cannot rewind attachment")?;
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or("Attachment name is not Unicode")?;
        let name = display_name.as_deref().unwrap_or(name);
        let plan = json!({"key":format!("attachment:{:x}",hash.finalize()),"name":name,"kind":"attachment","size":before.len(),"sha256":format!("{:x}",Sha256::digest([]))});
        let mut plan = plan;
        plan["sha256"] = json!(plan["key"]
            .as_str()
            .unwrap()
            .trim_start_matches("attachment:"));
        let mut asset: meetily_server_client::library::Asset = serde_json::from_value(
            CLIENT
                .request(
                    &scope,
                    "POST",
                    &format!("api/v1/{owner}/{id}/assets"),
                    Some(plan),
                )
                .await?,
        )
        .map_err(|_| "Invalid attachment reservation")?;
        file.seek(std::io::SeekFrom::Start(asset.offset))
            .await
            .map_err(|_| "Cannot resume attachment")?;
        while !asset.complete && asset.offset < asset.size {
            let n = file
                .read(&mut buffer)
                .await
                .map_err(|_| "Attachment read failed")?;
            if n == 0 {
                return Err("Attachment changed during upload".into());
            }
            let offset = asset.offset;
            asset = CLIENT
                .upload_chunk(&scope, &asset.id, offset, buffer[..n].to_vec())
                .await?;
            if asset.offset != offset + n as u64 {
                return Err("Invalid attachment acknowledgment".into());
            }
        }
        let after = file
            .metadata()
            .await
            .map_err(|_| "Cannot inspect uploaded attachment")?;
        if before.len() != after.len() || before.modified().ok() != after.modified().ok() {
            return Err(
                "Attachment changed; server hash verification will retain the incomplete upload"
                    .into(),
            );
        }
        // A verified duplicate still retries durable auto-index admission without
        // resending bytes. The server deduplicates completed/active index work.
        if let Some(included) = included {
            CLIENT
                .request(
                    &scope,
                    "POST",
                    &format!("api/v1/assets/{}/selection", asset.id),
                    Some(json!({"included":included})),
                )
                .await?;
        }
        let result = CLIENT
            .request(
                &scope,
                "POST",
                &format!("api/v1/assets/{}/finalize", asset.id),
                None,
            )
            .await?;
        saved.push(result);
    }
    Ok(saved)
}
#[tauri::command]
pub async fn open_meetily_server_asset(scope: String, id: String) -> Result<(), String> {
    if uuid::Uuid::parse_str(&id).is_err() {
        return Err("Invalid asset".into());
    }
    let asset: meetily_server_client::library::Asset = serde_json::from_value(
        CLIENT
            .request(&scope, "GET", &format!("api/v1/assets/{id}"), None)
            .await?,
    )
    .map_err(|_| "Invalid server asset")?;
    let path = CLIENT
        .cache_asset(
            &scope,
            &asset,
            &crate::paths::install_data_root().join("server-cache"),
        )
        .await?;
    let ext = asset.name.rsplit('.').next().unwrap_or("").to_lowercase();
    let supported = [
        "pdf", "docx", "xlsx", "pptx", "txt", "md", "csv", "png", "jpg", "jpeg", "webp", "mp4",
        "mkv", "mov", "webm",
    ]
    .contains(&ext.as_str());
    let mut command = if cfg!(windows) {
        let mut c = std::process::Command::new("explorer.exe");
        if !supported {
            c.arg("/select,");
        }
        c
    } else if cfg!(target_os = "macos") {
        let mut c = std::process::Command::new("open");
        if !supported {
            c.arg("-R");
        }
        c
    } else {
        std::process::Command::new("xdg-open")
    };
    command.arg(if !supported && cfg!(target_os = "linux") {
        path.parent().ok_or("Missing asset folder")?
    } else {
        &path
    });
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    command
        .spawn()
        .map_err(|_| "Cannot open cached attachment")?;
    Ok(())
}

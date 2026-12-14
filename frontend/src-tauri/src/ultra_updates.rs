//! GitHub release updates use the correct Ultra platform/backend and verified SHA-256.
use crate::state::AppState;
use anyhow::{Context, Result};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{path::PathBuf, time::Duration};
use tauri::{AppHandle, Manager, State};
#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Preferences {
    pub beta: bool,
    pub check_at_startup: bool,
    pub auto_install_idle: bool,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Release {
    pub version: String,
    pub notes: String,
    pub page: String,
    pub name: String,
    pub url: String,
    pub digest: String,
    pub size: u64,
}
static OWNER: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
#[derive(Clone)]
struct Ready {
    path: PathBuf,
    digest: String,
    size: u64,
}
static READY: std::sync::Mutex<Option<Ready>> = std::sync::Mutex::new(None);
const REPO: &str = "https://api.github.com/repos/ampersandru/Meetily-Ultra/releases?per_page=100";
fn suffix() -> &'static str {
    if cfg!(windows) {
        if cfg!(feature = "cuda") {
            "windows-x64-cuda-setup.exe"
        } else {
            "windows-x64-setup.exe"
        }
    } else if cfg!(target_arch = "aarch64") {
        "macos-arm64.dmg"
    } else {
        "macos-x64.dmg"
    }
}
pub fn select(data: &Value, beta: bool, current: &str) -> Option<Release> {
    let current = semver::Version::parse(current).ok()?;
    let mut candidates = vec![];
    for r in data.as_array()? {
        if r["draft"].as_bool().unwrap_or(true)
            || (!beta && r["prerelease"].as_bool().unwrap_or(false))
        {
            continue;
        }
        let Some(tag) = r["tag_name"].as_str() else {
            continue;
        };
        let Some(version) = tag
            .strip_prefix('v')
            .and_then(|s| semver::Version::parse(s).ok())
        else {
            continue;
        };
        if version <= current || (!beta && !version.pre.is_empty()) {
            continue;
        }
        let expected = format!("Meetily-Ultra_{version}_{}", suffix());
        for a in r["assets"].as_array().into_iter().flatten() {
            if a["name"].as_str() != Some(&expected) {
                continue;
            }
            let url = a["browser_download_url"].as_str().unwrap_or("");
            let prefix =
                format!("https://github.com/ampersandru/Meetily-Ultra/releases/download/{tag}/");
            let hash = a["digest"]
                .as_str()
                .unwrap_or("")
                .strip_prefix("sha256:")
                .unwrap_or("");
            let size = a["size"].as_u64().unwrap_or(0);
            if !url.starts_with(&prefix)
                || hash.len() != 64
                || !hash.bytes().all(|b| b.is_ascii_hexdigit())
                || !(1..=3_000_000_000).contains(&size)
            {
                continue;
            }
            candidates.push((
                version.clone(),
                Release {
                    version: version.to_string(),
                    notes: r["body"]
                        .as_str()
                        .unwrap_or("")
                        .chars()
                        .take(40000)
                        .collect(),
                    page: format!(
                        "https://github.com/ampersandru/Meetily-Ultra/releases/tag/{tag}"
                    ),
                    name: expected.clone(),
                    url: url.into(),
                    digest: hash.into(),
                    size,
                },
            ));
        }
    }
    candidates.sort_by(|a, b| a.0.cmp(&b.0));
    candidates.pop().map(|(_, r)| r)
}
async fn preferences(pool: &sqlx::SqlitePool) -> Result<Preferences> {
    let s: Option<String> =
        sqlx::query_scalar("SELECT config FROM visual_index_settings WHERE id='updates'")
            .fetch_optional(pool)
            .await?;
    Ok(s.map(|s| serde_json::from_str(&s))
        .transpose()?
        .unwrap_or_default())
}
async fn releases() -> Result<Value> {
    Ok(reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .user_agent("Meetily-Ultra")
        .build()?
        .get(REPO)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?)
}
async fn check(beta: bool) -> Result<Option<Release>> {
    Ok(select(&releases().await?, beta, env!("CARGO_PKG_VERSION")))
}
#[tauri::command]
pub async fn check_ultra_updates(
    state: State<'_, AppState>,
    preferences: Option<Preferences>,
) -> Result<Value, String> {
    let pool = state.db_manager.pool();
    let prefs = if let Some(p) = preferences {
        sqlx::query("INSERT INTO visual_index_settings(id,config) VALUES('updates',?) ON CONFLICT(id) DO UPDATE SET config=excluded.config").bind(serde_json::to_string(&p).unwrap()).execute(pool).await.map_err(|e|e.to_string())?;
        p
    } else {
        self::preferences(pool).await.map_err(|e| e.to_string())?
    };
    match releases().await {
        Ok(data) => {
            let release = select(&data, prefs.beta, env!("CARGO_PKG_VERSION"));
            let history=data.as_array().into_iter().flatten().filter(|r|!r["draft"].as_bool().unwrap_or(true)&&(prefs.beta||!r["prerelease"].as_bool().unwrap_or(false))).take(20).map(|r|serde_json::json!({"version":r["tag_name"],"notes":r["body"].as_str().unwrap_or("").chars().take(40000).collect::<String>()})).collect::<Vec<_>>();
            Ok(
                serde_json::json!({"preferences":prefs,"release":release,"history":history,"installedVersion":env!("CARGO_PKG_VERSION")}),
            )
        }
        Err(e) => Ok(
            serde_json::json!({"preferences":prefs,"release":null,"history":[],"error":e.to_string(),"installedVersion":env!("CARGO_PKG_VERSION")}),
        ),
    }
}
async fn download(beta: bool) -> Result<PathBuf> {
    crate::activity::track("Downloading Ultra update",async {
    let _owner = OWNER.lock().await;
    let job = crate::activity::start("Downloading Ultra update");
    let release = check(beta)
        .await?
        .context("No matching update is available")?;
    let directory = crate::paths::install_data_root().join("updates");
    tokio::fs::create_dir_all(&directory).await?;
    let part = directory.join(format!("{}.part", uuid::Uuid::new_v4()));
    let dest = directory.join(&release.name);
    let result = async {
        let mut stream = reqwest::Client::builder()
            .timeout(Duration::from_secs(3600))
            .build()?
            .get(&release.url)
            .send()
            .await?
            .error_for_status()?
            .bytes_stream();
        let mut file = tokio::fs::File::create(&part).await?;
        let mut hash = Sha256::new();
        let mut total = 0;
        while let Some(bytes) = stream.next().await {
            let bytes = bytes?;
            total += bytes.len() as u64;
            anyhow::ensure!(total <= release.size, "Update larger than expected");
            hash.update(&bytes);
            tokio::io::AsyncWriteExt::write_all(&mut file, &bytes).await?;
            job.stage(format!("{}%", total * 100 / release.size));
        }
        tokio::io::AsyncWriteExt::flush(&mut file).await?;
        drop(file);
        anyhow::ensure!(
            total == release.size && format!("{:x}", hash.finalize()) == release.digest,
            "Update SHA-256 mismatch"
        );
        if dest.exists() {
            tokio::fs::remove_file(&dest).await?;
        }
        tokio::fs::rename(&part, &dest).await?;
        *READY.lock().unwrap() = Some(Ready {
            path: dest.clone(),
            digest: release.digest.clone(),
            size: release.size,
        });
        Ok::<_, anyhow::Error>(dest)
    }
    .await;
    if let Err(e) = &result {
        job.fail(e.to_string());
        let _ = tokio::fs::remove_file(part).await;
    }
    result

    }).await
}
#[tauri::command]
pub async fn download_ultra_update(state: State<'_, AppState>) -> Result<String, String> {
    let p = preferences(state.db_manager.pool())
        .await
        .map_err(|e| e.to_string())?;
    download(p.beta)
        .await
        .map(|p| p.to_string_lossy().into_owned())
        .map_err(|e| e.to_string())
}
fn idle() -> bool {
    !crate::meeting_batch::get_meeting_batch_status().running
        && !crate::activity::busy()
        && !crate::import_queue::is_running()
        && !crate::audio::import::is_import_in_progress()
        && !crate::audio::recording_commands::is_capture_busy()
}
#[tauri::command]
pub async fn install_ultra_update(app: AppHandle) -> Result<(), String> {
    if !idle() {
        return Err("Wait for recording and background processing to finish".into());
    }
    let ready = READY
        .lock()
        .unwrap()
        .clone()
        .ok_or("Download and verify an update first")?;
    let path = tokio::task::spawn_blocking(move || -> Result<PathBuf> {
        use std::io::Read;
        let mut file = std::fs::File::open(&ready.path)?;
        anyhow::ensure!(file.metadata()?.len() == ready.size, "Update size changed");
        let mut hash = Sha256::new();
        let mut buf = [0; 65536];
        loop {
            let n = file.read(&mut buf)?;
            if n == 0 {
                break;
            }
            hash.update(&buf[..n]);
        }
        anyhow::ensure!(
            format!("{:x}", hash.finalize()) == ready.digest,
            "Update changed after download"
        );
        Ok(ready.path)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())?;
    if !idle() {
        return Err("Processing started; installation postponed".into());
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new(path)
            .arg("/S")
            .creation_flags(0x08000000)
            .spawn()
            .map_err(|e| e.to_string())?;
        app.exit(0);
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new("open")
            .arg(path)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn start(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(20)).await;
        let mut first = true;
        let mut installed_version = String::new();
        loop {
            let pool = app.state::<AppState>().db_manager.pool().clone();
            if let Ok(p) = preferences(&pool).await {
                if (first && p.check_at_startup) || p.auto_install_idle {
                    if let Ok(Some(release)) = check(p.beta).await {
                        use tauri::Emitter;
                        let _ = app.emit("ultra-update-available", &release);
                        if p.auto_install_idle && idle() && installed_version != release.version {
                            match download(p.beta).await {
                                Ok(_) => {
                                    if idle() {
                                        if install_ultra_update(app.clone()).await.is_ok() {
                                            installed_version = release.version.clone();
                                        }
                                    }
                                }
                                Err(e) => log::warn!("Ultra update failed: {e}"),
                            }
                        }
                    }
                }
            }
            first = false;
            tokio::time::sleep(Duration::from_secs(900)).await;
        }
    });
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_verified_matching_assets() {
        let name = format!("Meetily-Ultra_9.0.0_{}", suffix());
        let data = serde_json::json!([{"tag_name":"v9.0.0","draft":false,"assets":[{"name":name,"size":100,"digest":format!("sha256:{}","a".repeat(64)),"browser_download_url":format!("https://github.com/ampersandru/Meetily-Ultra/releases/download/v9.0.0/{name}")}]}]);
        assert!(select(&data, false, "0.4.1").is_some());
        let mut bad = data.clone();
        bad[0]["assets"][0]["digest"] = Value::Null;
        assert!(select(&bad, false, "0.4.1").is_none());
        bad = data;
        bad[0]["prerelease"] = Value::Bool(true);
        assert!(select(&bad, false, "0.4.1").is_none());
        assert!(select(&bad, true, "0.4.1").is_some());
    }
}

//! Attached-image vectors use the selected provider and its text-query space.
//! Remote uploads require explicit opt-in and a verified multimodal endpoint.
use super::config::{
    default_local_embedding_dir, default_local_embedding_model_path, EmbeddingSettings,
};
use crate::state::AppState;
use anyhow::{anyhow, Context, Result};
use futures_util::StreamExt;
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter, State};
pub const FILE: &str = "mmproj-Q8_0.gguf";
const REV: &str = "031f0d4b35536f69ab3509d4893c923264fcf253";
const HASH: &str = "90e7b0238009e2954f856f2081dcf7f35af026b64c765e98f4777053e1754460";
const SIZE: u64 = 554821120;
pub(crate) static DOWNLOAD: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
pub fn projector_path() -> std::path::PathBuf {
    default_local_embedding_dir().join(FILE)
}
#[tauri::command]
pub async fn get_image_embedding_status() -> bool {
    tokio::fs::metadata(projector_path())
        .await
        .is_ok_and(|m| m.len() == SIZE)
}
#[tauri::command]
pub async fn enable_image_embeddings(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    prepare_image_backend(app,state,true).await
}
pub async fn prepare_image_backend(app:AppHandle,state:State<'_,AppState>,activate:bool)->Result<(),String>{
    crate::activity::track("Preparing visual embedding models",async {
    let _guard = DOWNLOAD.lock().await;
    let mut current = super::config::load_settings(state.db_manager.pool())
        .await
        .map_err(|e| e.to_string())?;
    if current.provider == "remote" {
        let probe = super::provider::probe_remote_server(
            &current.remote_base_url,
            &current.remote_api_key,
            &current.remote_model,
        )
        .await
        .map_err(|e| e.to_string())?;
        if !probe.image_embeddings_enabled {
            return Err("This server did not pass the image embedding test. Load its vision projector, then test again.".into());
        }
        // Refuse to apply a stale capability check after the endpoint changed.
        let latest = super::config::load_settings(state.db_manager.pool())
            .await
            .map_err(|e| e.to_string())?;
        if latest.provider != current.provider
            || latest.remote_base_url != current.remote_base_url
            || latest.remote_model != current.remote_model
            || latest.remote_api_key != current.remote_api_key
        {
            return Err("Embedding server changed during testing; try again".into());
        }
        current = latest;
        current.image_embeddings_enabled |= activate;
        current.dimensions = probe.dimensions as i64;
        current.max_context = probe.max_context as i64;
        return super::config::save_settings(state.db_manager.pool(), &current)
            .await
            .map_err(|e| e.to_string());
    }
    // Native activation happens only after both downloads finish; closing Settings
    // cannot enable a half-downloaded projector through a resolved JS promise.
    super::commands::download_local_embedding_model(app.clone(), state.clone()).await?;
    let dest = projector_path();
    tokio::fs::create_dir_all(default_local_embedding_dir())
        .await
        .map_err(|e| e.to_string())?;
    let check = dest.clone();
    let valid = tokio::task::spawn_blocking(move || -> bool {
        use std::io::Read;
        let Ok(mut file) = std::fs::File::open(check) else {
            return false;
        };
        let mut hash = Sha256::new();
        let mut buffer = [0; 65536];
        let mut total = 0;
        loop {
            let Ok(n) = file.read(&mut buffer) else {
                return false;
            };
            if n == 0 {
                break;
            }
            hash.update(&buffer[..n]);
            total += n as u64;
        }
        total == SIZE && format!("{:x}", hash.finalize()) == HASH
    })
    .await
    .map_err(|e| e.to_string())?;
    if !valid {
        let part = dest.with_extension("gguf.part");
        let response = reqwest::Client::new()
            .get(format!(
                "https://huggingface.co/unsloth/embeddinggemma-2-GGUF/resolve/{REV}/{FILE}"
            ))
            .send()
            .await
            .map_err(|e| e.to_string())?
            .error_for_status()
            .map_err(|e| e.to_string())?;
        let mut file = tokio::fs::File::create(&part)
            .await
            .map_err(|e| e.to_string())?;
        let mut stream = response.bytes_stream();
        let mut hash = Sha256::new();
        let mut total = 0u64;
        while let Some(chunk) = stream.next().await {
            let bytes = chunk.map_err(|e| e.to_string())?;
            total += bytes.len() as u64;
            if total > SIZE {
                return Err("Projector download exceeds expected size".into());
            }
            tokio::io::AsyncWriteExt::write_all(&mut file, &bytes)
                .await
                .map_err(|e| e.to_string())?;
            hash.update(&bytes);
            let _ = app.emit(
                "image-embedding-download-progress",
                (total as f64 * 100.0 / SIZE as f64) as u32,
            );
        }
        tokio::io::AsyncWriteExt::flush(&mut file)
            .await
            .map_err(|e| e.to_string())?;
        drop(file);
        if total != SIZE || format!("{:x}", hash.finalize()) != HASH {
            return Err("Projector download checksum mismatch; retry the download".into());
        }
        tokio::fs::rename(part, dest)
            .await
            .map_err(|e| e.to_string())?;
    }
    let mut settings = super::config::load_settings(state.db_manager.pool())
        .await
        .map_err(|e| e.to_string())?;
    if settings.provider != "local" {
        return Err("Embedding provider changed during the download. Projector is saved; enable image indexing again for the current provider.".into());
    }
    settings.image_embeddings_enabled |= activate;
    super::config::save_settings(state.db_manager.pool(), &settings)
        .await
        .map_err(|e| e.to_string())

    }).await
}
pub struct ImageVector {
    pub id: String,
    pub content: String,
    pub time: f64,
    pub vector: Vec<f32>,
}
pub async fn vectors(
    pool: &sqlx::SqlitePool,
    settings: &EmbeddingSettings,
    meeting: &str,
) -> Result<Vec<ImageVector>> {
    let rows:Vec<(String,String,f64,String)>=sqlx::query_as("SELECT i.id,i.file_name,i.audio_time,m.folder_path FROM meeting_images i JOIN meetings m ON i.folder_path=m.folder_path WHERE m.id=? ORDER BY i.audio_time,i.id LIMIT 501").bind(meeting).fetch_all(pool).await?;
    if rows.len() > 500 {
        return Err(anyhow!(
            "At most 500 attached images can be indexed per meeting"
        ));
    }
    if rows.is_empty() {
        return Ok(vec![]);
    }
    if settings.provider == "local" && !get_image_embedding_status().await {
        return Err(anyhow!(
            "Download the image projector in Search settings before indexing screenshots"
        ));
    }
    let mut resolved = Vec::new();
    for (id, name, time, folder) in rows {
        if uuid::Uuid::parse_str(&id).is_err()
            || (name != format!("{id}.png") && name != format!("{id}.jpg"))
        {
            return Err(anyhow!("Invalid attached image filename"));
        }
        let root = std::path::PathBuf::from(folder)
            .join("images")
            .canonicalize()?;
        let path = root.join(&name).canonicalize()?;
        if !path.starts_with(&root) {
            return Err(anyhow!("Attached image escapes the meeting images folder"));
        }
        let metadata = tokio::fs::metadata(&path).await?;
        if metadata.len() > 8 * 1024 * 1024 {
            return Err(anyhow!("Attached image exceeds 8 MB"));
        }
        resolved.push((id, name, time, path));
    }
    let mut vectors = Vec::new();
    for batch in resolved.chunks(if settings.provider == "remote" { 1 } else { 8 }) {
        let paths = batch
            .iter()
            .map(|(_, _, _, p)| p.to_string_lossy().into_owned())
            .collect();
        let embeddings = if settings.provider == "remote" {
            let mut images = Vec::new();
            for (_, _, _, path) in batch {
                images.push(tokio::fs::read(path).await?);
            }
            super::provider::embed_remote_images(
                settings,
                &images,
                (settings.dimensions > 0).then_some(settings.dimensions as usize),
            )
            .await?
            .embeddings
        } else {
            crate::summary::summary_engine::client::embed_images_with_path(
                &settings.resolved_local_model_path(),
                &projector_path(),
                paths,
            )
            .await?
            .embeddings
        };
        if embeddings.len() != batch.len() {
            return Err(anyhow!("Image embedding count mismatch"));
        }
        for ((id, name, time, _), vector) in batch.iter().zip(embeddings) {
            if vector.is_empty() || vector.iter().any(|v| !v.is_finite()) {
                return Err(anyhow!("Invalid image vector"));
            }
            vectors.push(ImageVector{id:id.clone(),content:format!("Attached screenshot at {:.2} seconds ({name}). Visual similarity result; image contents have not been transcribed or described.",time),time:*time,vector});
        }
    }
    Ok(vectors)
}

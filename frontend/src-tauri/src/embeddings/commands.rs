use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};

use crate::state::AppState;

use super::config::{
    default_local_embedding_dir, default_local_embedding_model_path, load_settings, save_settings,
    EmbeddingSettings, LOCAL_EMBEDDING_FILENAME, LOCAL_EMBEDDING_HF_URL,
};
use super::indexer::{
    backfill_all_meetings, get_index_stats, index_meeting, BackfillResult, EmbeddingIndexStats,
};
use super::provider::{probe_remote_server, RemoteEmbeddingProbeResult};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalEmbeddingModelStatus {
    pub installed: bool,
    pub path: String,
    pub size_bytes: u64,
    pub filename: String,
    pub download_url: String,
}

/// Reads only index metadata for the selected provider; never starts a model.
#[tauri::command]
pub async fn get_meeting_index_status(state: State<'_, AppState>, meeting_id: String) -> Result<bool, String> {
    let pool = state.db_manager.pool();
    let settings = load_settings(pool).await.map_err(|e| e.to_string())?;
    let Some(model) = settings.active_model_id() else { return Ok(false) };
    meeting_has_index(pool, &meeting_id, &model).await.map_err(|e|e.to_string())
}
async fn meeting_has_index(pool: &sqlx::SqlitePool, meeting_id: &str, model: &str) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM embedding_chunks WHERE meeting_id=? AND model_id=?)")
        .bind(meeting_id).bind(model).fetch_one(pool).await
}

#[tauri::command]
pub async fn get_embedding_settings(
    state: State<'_, AppState>,
) -> Result<EmbeddingSettings, String> {
    load_settings(state.db_manager.pool())
        .await
        .map_err(|e| format!("Failed to load embedding settings: {}", e))
}

#[tauri::command]
pub async fn save_embedding_settings(
    state: State<'_, AppState>,
    settings: EmbeddingSettings,
) -> Result<(), String> {
    if settings.image_embeddings_enabled || crate::attachments::pdf_page_images_enabled(state.db_manager.pool()).await.map_err(|e|e.to_string())? || crate::media_index::load(state.db_manager.pool()).await.map_err(|e|e.to_string())?.video_enabled {
        if settings.provider=="remote" {
            let probe=probe_remote_server(&settings.remote_base_url,&settings.remote_api_key,&settings.remote_model).await.map_err(|e|e.to_string())?;
            if !probe.image_embeddings_enabled {return Err("Remote server failed the image embedding capability test".into());}
        } else if settings.provider=="local" && (!super::images::get_image_embedding_status().await || !settings.resolved_local_model_path().is_file()) {
            return Err("Enable image indexing in Search settings to download the required models".into());
        }
    }
    save_settings(state.db_manager.pool(), &settings)
        .await
        .map_err(|e| format!("Failed to save embedding settings: {}", e))
}

#[tauri::command]
pub async fn test_remote_embedding_server(
    base_url: String,
    api_key: Option<String>,
    model: Option<String>,
) -> Result<RemoteEmbeddingProbeResult, String> {
    probe_remote_server(
        &base_url,
        api_key.as_deref().unwrap_or(""),
        model.as_deref().unwrap_or(""),
    )
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_local_embedding_model_status(
    state: State<'_, AppState>,
) -> Result<LocalEmbeddingModelStatus, String> {
    let settings = load_settings(state.db_manager.pool())
        .await
        .unwrap_or_default();
    let path = settings.resolved_local_model_path();
    let (installed, size_bytes) = match tokio::fs::metadata(&path).await {
        Ok(meta) if meta.is_file() && meta.len() > 1024 * 1024 => (true, meta.len()),
        _ => (false, 0),
    };
    Ok(LocalEmbeddingModelStatus {
        installed,
        path: path.to_string_lossy().to_string(),
        size_bytes,
        filename: LOCAL_EMBEDDING_FILENAME.to_string(),
        download_url: LOCAL_EMBEDDING_HF_URL.to_string(),
    })
}

pub(crate) static DOWNLOAD_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[tauri::command]
pub async fn download_local_embedding_model(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<LocalEmbeddingModelStatus, String> {
    crate::activity::track("Downloading EmbeddingGemma 2",async {
    let _download_guard = DOWNLOAD_LOCK.lock().await;
    let installed = default_local_embedding_model_path();
    if let Ok(meta) = tokio::fs::metadata(&installed).await {
        if meta.len() > 1024 * 1024 {
            let mut file = tokio::fs::File::open(&installed)
                .await
                .map_err(|e| e.to_string())?;
            let mut magic = [0u8; 4];
            if tokio::io::AsyncReadExt::read_exact(&mut file, &mut magic)
                .await
                .is_ok()
                && &magic == b"GGUF"
            {
                let mut settings = load_settings(state.db_manager.pool())
                    .await
                    .map_err(|e| e.to_string())?;
                settings.local_model_path = installed.to_string_lossy().into();
                save_settings(state.db_manager.pool(), &settings)
                    .await
                    .map_err(|e| e.to_string())?;
                return Ok(LocalEmbeddingModelStatus {
                    installed: true,
                    path: installed.to_string_lossy().into(),
                    size_bytes: meta.len(),
                    filename: LOCAL_EMBEDDING_FILENAME.into(),
                    download_url: LOCAL_EMBEDDING_HF_URL.into(),
                });
            }
        }
    }
    let dir = default_local_embedding_dir();
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(|e| format!("Failed to create embeddings model directory: {}", e))?;

    let dest = default_local_embedding_model_path();
    let part = dir.join(format!("{}.part", LOCAL_EMBEDDING_FILENAME));

    let client = reqwest::Client::new();
    let resp = client
        .get(LOCAL_EMBEDDING_HF_URL)
        .send()
        .await
        .map_err(|e| format!("Failed to start download: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!(
            "HuggingFace returned HTTP {} while downloading {}",
            resp.status(),
            LOCAL_EMBEDDING_FILENAME
        ));
    }

    let total = resp.content_length().unwrap_or(0);
    let mut file = tokio::fs::File::create(&part)
        .await
        .map_err(|e| format!("Failed to create temp file: {}", e))?;

    let mut downloaded: u64 = 0;
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let bytes = chunk.map_err(|e| format!("Download stream error: {}", e))?;
        tokio::io::AsyncWriteExt::write_all(&mut file, &bytes)
            .await
            .map_err(|e| format!("Write error: {}", e))?;
        downloaded += bytes.len() as u64;
        if total > 0 {
            let pct = ((downloaded as f64 / total as f64) * 100.0).min(100.0);
            let _ = app.emit(
                "embedding-model-download-progress",
                serde_json::json!({ "downloaded": downloaded, "total": total, "percent": pct }),
            );
        }
    }
    tokio::io::AsyncWriteExt::flush(&mut file)
        .await
        .map_err(|e| format!("Flush error: {}", e))?;
    drop(file);

    tokio::fs::rename(&part, &dest)
        .await
        .map_err(|e| format!("Failed to finalize model file: {}", e))?;

    let mut settings = load_settings(state.db_manager.pool())
        .await
        .unwrap_or_default();
    settings.local_model_path = dest.to_string_lossy().to_string();
    save_settings(state.db_manager.pool(), &settings)
        .await
        .map_err(|e| format!("Model downloaded, but settings could not be saved: {}", e))?;

    get_local_embedding_model_status(state).await

    }).await
}

#[tauri::command]
pub async fn index_meeting_embeddings(
    state: State<'_, AppState>,
    meeting_id: String,
) -> Result<usize, String> {
    let settings = load_settings(state.db_manager.pool())
        .await
        .map_err(|e| e.to_string())?;
    index_meeting(state.db_manager.pool(), &settings, &meeting_id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn backfill_embeddings(
    state: State<'_, AppState>,
    force: Option<bool>,
) -> Result<BackfillResult, String> {
    let settings = load_settings(state.db_manager.pool())
        .await
        .map_err(|e| e.to_string())?;
    backfill_all_meetings(state.db_manager.pool(), &settings, force.unwrap_or(false))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_embedding_index_stats(
    state: State<'_, AppState>,
) -> Result<EmbeddingIndexStats, String> {
    let settings = load_settings(state.db_manager.pool())
        .await
        .map_err(|e| e.to_string())?;
    get_index_stats(state.db_manager.pool(), &settings)
        .await
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod index_status_tests {
    #[tokio::test]
    async fn status_is_scoped_to_meeting_and_model() {
        let pool = sqlx::sqlite::SqlitePoolOptions::new().connect("sqlite::memory:").await.unwrap();
        sqlx::raw_sql("CREATE TABLE embedding_chunks(meeting_id TEXT,model_id TEXT); INSERT INTO embedding_chunks VALUES('a','remote:test');").execute(&pool).await.unwrap();
        assert!(super::meeting_has_index(&pool,"a","remote:test").await.unwrap());
        assert!(!super::meeting_has_index(&pool,"a","embeddinggemma2-local").await.unwrap());
        assert!(!super::meeting_has_index(&pool,"b","remote:test").await.unwrap());
    }
}

#[derive(Serialize)]
#[serde(rename_all="camelCase")]
pub struct EmbeddingAsset {pub installed:bool,pub path:String,pub size_bytes:u64}
#[derive(Serialize)]
pub struct EmbeddingAssets {pub model:EmbeddingAsset,pub projector:EmbeddingAsset}
async fn asset_status(path:std::path::PathBuf)->EmbeddingAsset {
    let size=tokio::fs::metadata(&path).await.ok().filter(|m|m.is_file()).map_or(0,|m|m.len());
    EmbeddingAsset{installed:size>1024*1024,path:path.to_string_lossy().into_owned(),size_bytes:size}
}
#[tauri::command]
pub async fn get_embedding_assets()->EmbeddingAssets {
    EmbeddingAssets{model:asset_status(default_local_embedding_model_path()).await,projector:asset_status(super::images::projector_path()).await}
}
#[tauri::command]
pub async fn uninstall_embedding_asset(app:AppHandle,state:State<'_,AppState>,asset:String)->Result<EmbeddingAssets,String> {
    // Match activation's projector -> backbone lock order, then the index and
    // inference owners. Never remove a mapped GGUF or an in-flight download.
    let _visual_settings=crate::media_index::SETTINGS_LOCK.lock().await;
    let _projector=super::images::DOWNLOAD.lock().await;
    let _download=DOWNLOAD_LOCK.lock().await;
    let _index=super::indexer::INDEX_LOCK.lock().await;
    let path=match asset.as_str(){"model"=>default_local_embedding_model_path(),"projector"=>super::images::projector_path(),_=>return Err("Unknown embedding asset".into())};
    let mut settings=load_settings(state.db_manager.pool()).await.map_err(|e|e.to_string())?;
    if settings.provider=="local" {
        if asset=="projector" {settings.image_embeddings_enabled=false;}
        else if settings.resolved_local_model_path()==path {settings.image_embeddings_enabled=false;settings.semantic_search_enabled=false;}
    }
    save_settings(state.db_manager.pool(),&settings).await.map_err(|e|e.to_string())?;
    if settings.provider=="local" && (asset=="projector" || settings.resolved_local_model_path()==path) {
      let mut visual=crate::media_index::load(state.db_manager.pool()).await.map_err(|e|e.to_string())?;visual.video_enabled=false;
      sqlx::query("INSERT INTO visual_index_settings(id,config) VALUES('default',?) ON CONFLICT(id) DO UPDATE SET config=excluded.config").bind(serde_json::to_string(&visual).unwrap()).execute(state.db_manager.pool()).await.map_err(|e|e.to_string())?;
      sqlx::query("UPDATE attachment_settings SET pdf_page_images=0 WHERE id=1").execute(state.db_manager.pool()).await.map_err(|e|e.to_string())?;
      let _=app.emit("visual-index-settings-changed",());
    }
    // Fixed app-managed paths only; overrides and meeting content are retained.
    crate::summary::summary_engine::client::remove_embedding_asset_files(vec![path.clone(),path.with_extension("gguf.part")]).await.map_err(|e|e.to_string())?;
    Ok(get_embedding_assets().await)
}

// High-level client API for built-in AI summary generation
// Provides simple interface for generating text using the sidecar

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, Context, Result};
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use std::sync::RwLock;
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

use super::models;
use super::sidecar::SidecarManager;

// ============================================================================
// Request/Response Types
// ============================================================================

#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Request {
    Generate {
        prompt: String,
        max_tokens: Option<i32>,
        context_size: Option<u32>,
        model_path: Option<String>,
        // Sampling parameters
        temperature: Option<f32>,
        top_k: Option<i32>,
        top_p: Option<f32>,
        presence_penalty: Option<f32>,
        frequency_penalty: Option<f32>,
        repeat_penalty: Option<f32>,
        penalty_last_n: Option<i32>,
        stop_tokens: Option<Vec<String>>,
    },
    Embed {
        texts: Vec<String>,
        context_size: Option<u32>,
        model_path: Option<String>,
    },    EmbedImages { images: Vec<String>, projector_path: String, model_path: String },

}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Response {
    Response { text: String, error: Option<String> },
    Embeddings {
        embeddings: Vec<Vec<f32>>,
        dimensions: usize,
        max_context: u32,
        error: Option<String>,
    },
    Error { message: String },
}

#[derive(Debug, Clone)]
pub struct LocalEmbeddingOutput {
    pub embeddings: Vec<Vec<f32>>,
    pub dimensions: usize,
    pub max_context: u32,
}

// ============================================================================
// Global Sidecar Manager
// ============================================================================

lazy_static::lazy_static! {
    static ref SIDECAR_MANAGER: Arc<Mutex<Option<Arc<SidecarManager>>>> = Arc::new(Mutex::new(None));
}

static INFERENCE_LOCK: Mutex<()> = Mutex::const_new(());

// Model path cache to avoid repeated filesystem I/O and model lookups
static MODEL_PATH_CACHE: Lazy<RwLock<HashMap<String, PathBuf>>> = Lazy::new(|| {
    RwLock::new(HashMap::new())
});

/// Initialize the global sidecar manager
pub async fn init_sidecar_manager(app_data_dir: PathBuf) -> Result<()> {
    let manager = SidecarManager::new(app_data_dir)?;
    let mut global_manager = SIDECAR_MANAGER.lock().await;
    *global_manager = Some(Arc::new(manager));
    Ok(())
}

/// Get the global sidecar manager
async fn get_sidecar_manager() -> Result<Arc<SidecarManager>> {
    let mut global_manager = SIDECAR_MANAGER.lock().await;
    if global_manager.is_none() {
        *global_manager = Some(Arc::new(SidecarManager::new(crate::paths::install_data_root())?));
    }
    Ok(global_manager.clone().unwrap())
}

/// Get cached model path with read-through caching to avoid repeated filesystem I/O
fn get_cached_model_path(app_data_dir: &PathBuf, model_name: &str) -> Result<PathBuf> {
    // Try read lock first (fast path for cache hits)
    {
        let cache = MODEL_PATH_CACHE.read().unwrap();
        if let Some(path) = cache.get(model_name) {
            // Verify file still exists before returning cached path
            if path.exists() {
                return Ok(path.clone());
            }
        }
    }

    // Cache miss or file deleted - acquire write lock and update cache
    let mut cache = MODEL_PATH_CACHE.write().unwrap();

    // Double-check after acquiring write lock (another thread may have updated it)
    if let Some(path) = cache.get(model_name) {
        if path.exists() {
            return Ok(path.clone());
        }
    }

    // Resolve model path (involves model lookup + filesystem operations)
    let model_path = models::get_model_path(app_data_dir, model_name)?;

    if !model_path.exists() {
        return Err(anyhow!(
            "Model file not found: {}. Please download the model '{}' first.",
            model_path.display(),
            model_name
        ));
    }

    // Cache the validated path
    cache.insert(model_name.to_string(), model_path.clone());
    Ok(model_path)
}

// ============================================================================
// Public API
// ============================================================================

/// Generate text using built-in AI
///
/// # Arguments
/// * `app_data_dir` - Application data directory (for model resolution)
/// * `model_name` - Model name (e.g., "gemma3:1b")
/// * `system_prompt` - System instructions for the model
/// * `user_prompt` - User message/task
/// * `cancellation_token` - Optional token for cancellation
///
/// # Returns
/// Generated text
pub async fn generate_with_builtin(
    app_data_dir: &PathBuf,
    model_name: &str,
    system_prompt: &str,
    user_prompt: &str,
    cancellation_token: Option<&CancellationToken>,
) -> Result<String> {
    // Check cancellation at start
    if let Some(token) = cancellation_token {
        if token.is_cancelled() {
            return Err(anyhow!("Generation cancelled before starting"));
        }
    }

    log::info!("Built-in AI generation request");
    log::info!("Model: {}", model_name);

    // Get model definition
    let model_def = models::get_model_by_name(model_name)
        .ok_or_else(|| anyhow!("Unknown model: {}", model_name))?;

    let _inference_guard = INFERENCE_LOCK.lock().await;
    // Resolve model path with caching (avoids repeated filesystem I/O)
    let model_path = get_cached_model_path(app_data_dir, model_name)?;

    // Apply model-specific chat template
    let formatted_prompt =
        models::format_prompt(&model_def.template, system_prompt, user_prompt)?;
    // Get or initialize sidecar manager
    let manager = {
        let mut global_manager = SIDECAR_MANAGER.lock().await;
        if global_manager.is_none() {
            log::info!("Initializing sidecar manager");
            let new_manager = SidecarManager::new(app_data_dir.clone())?;
            *global_manager = Some(Arc::new(new_manager));
        }
        global_manager.clone().unwrap()
    };

    // Mutual exclusion: free Whisper/Parakeet VRAM before loading the LLM
    // (skipped automatically if a recording is in progress).
    crate::audio::common::prepare_for_llm().await;

    // Ensure sidecar is running with this model
    manager.ensure_running(model_path.clone()).await?;

    // Check cancellation after sidecar startup
    if let Some(token) = cancellation_token {
        if token.is_cancelled() {
            return Err(anyhow!("Generation cancelled during sidecar startup"));
        }
    }

    // Prepare generation request with model-specific sampling parameters
    let sampling = model_def.sampling.sanitize_for_llama_helper();
    let request = Request::Generate {
        prompt: formatted_prompt,
        max_tokens: Some(models::DEFAULT_MAX_TOKENS),
        context_size: Some(model_def.context_size),
        model_path: Some(model_path.to_string_lossy().to_string()),
        temperature: Some(sampling.temperature),
        top_k: Some(sampling.top_k),
        top_p: Some(sampling.top_p),
        presence_penalty: Some(sampling.presence_penalty),
        frequency_penalty: Some(sampling.frequency_penalty),
        repeat_penalty: Some(sampling.repeat_penalty),
        penalty_last_n: Some(sampling.penalty_last_n),
        stop_tokens: Some(sampling.stop_tokens),
    };

    let request_json = serde_json::to_string(&request)?;

    // Send request with timeout
    let timeout = Duration::from_secs(models::GENERATION_TIMEOUT_SECS);

    log::info!("Sending generation request to sidecar");

    // Race between send_request and cancellation token
    let response_json = if let Some(token) = cancellation_token {
        tokio::select! {
            result = manager.send_request(request_json, timeout) => {
                result?
            }
            _ = token.cancelled() => {
                log::warn!("Generation cancelled by user, shutting down sidecar");
                // Shutdown sidecar to stop generation immediately
                if let Err(e) = manager.shutdown().await {
                    log::error!("Failed to shutdown sidecar during cancellation: {}", e);
                }
                return Err(anyhow!("Generation cancelled by user"));
            }
        }
    } else {
        manager.send_request(request_json, timeout).await?
    };

    // Check cancellation before parsing response
    if let Some(token) = cancellation_token {
        if token.is_cancelled() {
            return Err(anyhow!("Generation cancelled"));
        }
    }

    // Parse response
    let response: Response = serde_json::from_str(&response_json)
        .with_context(|| format!("Failed to parse response: {}", response_json))?;

    generation_text(response)
}

fn generation_text(response: Response) -> Result<String> {
    match response {
        Response::Response { text, error } => {
            if let Some(err_msg) = error {
                Err(anyhow!("Generation failed: {}", err_msg))
            } else {
                log::info!("Generation completed: {} chars", text.len());
                Ok(text)
            }
        }
        Response::Error { message } => Err(anyhow!("Sidecar error: {}", message)),
        Response::Embeddings { .. } => Err(anyhow!("Unexpected embedding response to a generation request")),
    }
}

/// Shutdown the global sidecar (graceful cleanup)
/// Detaches the current manager and spawns a background task to drain active requests
pub async fn shutdown_sidecar_gracefully() -> Result<()> {
    let manager_opt = {
        let mut global_manager = SIDECAR_MANAGER.lock().await;
        global_manager.take()
    };

    if let Some(manager) = manager_opt {
        log::info!("Detaching sidecar manager for graceful shutdown");

        // Spawn background task to wait for active requests and then kill
        tokio::spawn(async move {
            if let Err(e) = manager.shutdown_gracefully().await {
                log::error!("Error during graceful shutdown: {}", e);
            }
        });
    }

    Ok(())
}

/// Force shutdown the global sidecar (for app exit)
/// Directly kills the process without waiting for active requests to complete.
/// This is synchronous and blocks until the sidecar is terminated.
pub async fn force_shutdown_sidecar() -> Result<()> {
    let manager_opt = {
        let mut global_manager = SIDECAR_MANAGER.lock().await;
        global_manager.take()
    };

    if let Some(manager) = manager_opt {
        log::info!("Force shutting down sidecar for app exit");
        // Call shutdown() directly - sends shutdown command and force kills after 3s
        manager.shutdown().await?;
    }

    Ok(())
}

/// Compute embeddings locally using the llama-helper sidecar (CUDA/Metal/Vulkan/ROCm/CPU).
pub async fn embed_texts_with_path(
    model_path: &PathBuf,
    texts: Vec<String>,
    context_size: Option<u32>,
) -> Result<LocalEmbeddingOutput> {
    let _inference_guard = INFERENCE_LOCK.lock().await;
    if crate::audio::recording_commands::is_recording().await { return Err(anyhow!("Local indexing is paused during recording")); }
    if !model_path.exists() {
        return Err(anyhow!(
            "Local embedding model not found at {}",
            model_path.display()
        ));
    }

    let manager = get_sidecar_manager().await?;
    crate::audio::common::prepare_for_llm().await;
    manager.ensure_running(model_path.clone()).await?;

    let request = Request::Embed {
        texts,
        context_size,
        model_path: Some(model_path.to_string_lossy().to_string()),
    };
    let request_json = serde_json::to_string(&request)?;
    let timeout = Duration::from_secs(models::GENERATION_TIMEOUT_SECS);
    let response_json = manager.send_request(request_json, timeout).await?;

    let response: Response = serde_json::from_str(&response_json)
        .context("Failed to parse embedding response from llama-helper")?;

    match response {
        Response::Embeddings {
            embeddings,
            dimensions,
            max_context,
            error,
        } => {
            if let Some(err) = error {
                return Err(anyhow!("Local embedding error: {}", err));
            }
            Ok(LocalEmbeddingOutput {
                embeddings,
                dimensions,
                max_context,
            })
        }
        Response::Error { message } => Err(anyhow!("llama-helper error: {}", message)),
        Response::Response { .. } => Err(anyhow!("Unexpected generation response for embed request")),
    }
}

/// Image inference shares the text/generation owner and recording gate. Paths are
/// resolved by the native meeting-image indexer, never accepted from a WebView.
pub async fn embed_images_with_path(model_path: &PathBuf, projector: &std::path::Path, images:Vec<String>) -> Result<LocalEmbeddingOutput> {
    let _guard=INFERENCE_LOCK.lock().await;
    if crate::audio::recording_commands::is_recording().await {return Err(anyhow!("Image indexing is paused during recording"));}
    let manager=get_sidecar_manager().await?;
    crate::audio::common::prepare_for_llm().await;
    manager.ensure_running(model_path.clone()).await?;
    let request=Request::EmbedImages{images,projector_path:projector.to_string_lossy().into_owned(),model_path:model_path.to_string_lossy().into_owned()};
    let json=manager.send_request(serde_json::to_string(&request)?,Duration::from_secs(models::GENERATION_TIMEOUT_SECS)).await?;
    match serde_json::from_str::<Response>(&json)? {
        Response::Embeddings{embeddings,dimensions,max_context,error:None}=>Ok(LocalEmbeddingOutput{embeddings,dimensions,max_context}),
        Response::Embeddings{error:Some(e),..}=>Err(anyhow!(e)),
        _=>Err(anyhow!("Unexpected image embedding response")),
    }
}

/// Check if sidecar is healthy
pub async fn is_sidecar_healthy() -> bool {
    if let Ok(manager) = get_sidecar_manager().await {
        manager.is_healthy()
    } else {
        false
    }
}

// ============================================================================
// Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_request_serialization() {
        let request = Request::Generate {
            prompt: "test prompt".to_string(),
            max_tokens: Some(512),
            context_size: Some(2048),
            model_path: Some("/path/to/model.gguf".to_string()),
            temperature: Some(1.0),
            top_k: Some(64),
            top_p: Some(0.95),
            presence_penalty: Some(0.3),
            frequency_penalty: Some(0.0),
            repeat_penalty: Some(1.05),
            penalty_last_n: Some(256),
            stop_tokens: Some(vec!["<end_of_turn>".to_string()]),
        };

        let json = serde_json::to_string(&request).unwrap();
        assert!(json.contains("\"type\":\"generate\""));
        assert!(json.contains("\"prompt\":\"test prompt\""));
        assert!(json.contains("\"max_tokens\":512"));
        assert!(json.contains("\"temperature\":1.0"));
        assert!(json.contains("\"presence_penalty\":0.3"));
        assert!(json.contains("\"frequency_penalty\":0.0"));
        assert!(json.contains("\"repeat_penalty\":1.05"));
        assert!(json.contains("\"penalty_last_n\":256"));
    }

    #[test]
    fn test_response_deserialization() {
        let json = r#"{"type":"response","text":"generated text","error":null}"#;
        let response: Response = serde_json::from_str(json).unwrap();

        match response {
            Response::Response { text, error } => {
                assert_eq!(text, "generated text");
                assert!(error.is_none());
            }
            _ => panic!("Wrong response type"),
        }
    }

    #[test]
    fn test_error_response_deserialization() {
        let json = r#"{"type":"error","message":"something went wrong"}"#;
        let response: Response = serde_json::from_str(json).unwrap();

        match response {
            Response::Error { message } => {
                assert_eq!(message, "something went wrong");
            }
            _ => panic!("Wrong response type"),
        }
    }
}

#[cfg(test)]
mod embedding_response_tests {
    use super::*;
    #[test]
    fn generation_requires_a_text_response_not_an_embedding_vector() {
        assert_eq!(generation_text(Response::Response{text:"ok".into(),error:None}).unwrap(),"ok");
        assert!(generation_text(Response::Embeddings{embeddings:vec![vec![1.0]],dimensions:1,max_context:2048,error:None}).is_err());
        assert!(generation_text(Response::Response{text:String::new(),error:Some("failed".into())}).is_err());
    }
}

pub async fn loaded_model_path() -> Option<PathBuf> {
    let manager = SIDECAR_MANAGER.lock().await.clone()?;
    manager.loaded_model_path().await
}

/// Serialize removal with every generation/embedding request. Shut down an
/// affected mapped model synchronously before Windows removes its file.
pub async fn remove_embedding_asset_files(paths:Vec<PathBuf>)->Result<()> {
    let _guard=INFERENCE_LOCK.lock().await;
    let manager=SIDECAR_MANAGER.lock().await.clone();
    if let Some(manager)=manager {
        if loaded_model_path().await.is_some_and(|loaded|paths.contains(&loaded)) {manager.shutdown().await?;}
    }
    for path in paths {match tokio::fs::remove_file(path).await {Ok(())=>{},Err(e) if e.kind()==std::io::ErrorKind::NotFound=>{},Err(e)=>return Err(e.into())}}
    Ok(())
}

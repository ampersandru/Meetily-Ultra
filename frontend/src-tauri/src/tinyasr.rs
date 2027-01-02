//! CPU-only optional TinyASR provider. A live recording/batch holds the model;
//! after the last provider drops, model memory is released.
use crate::audio::transcription::{TranscriptResult, TranscriptionError, TranscriptionProvider};
use std::sync::Arc;
fn root() -> std::path::PathBuf {
    crate::paths::models_dir().join("tinyasr")
}
pub struct Provider(Arc<meetily_tinyasr::Engine>);
pub async fn prepare(model: &str) -> Result<Arc<Provider>, String> {
    if model != meetily_tinyasr::MODEL {
        return Err("Unknown TinyASR model".into());
    }
    let engine = tokio::task::spawn_blocking(|| meetily_tinyasr::Engine::load(&root()))
        .await
        .map_err(|e| e.to_string())??;
    Ok(Arc::new(Provider(Arc::new(engine))))
}
#[async_trait::async_trait]
impl TranscriptionProvider for Provider {
    async fn transcribe(
        &self,
        audio: Vec<f32>,
        language: Option<String>,
        _vocabulary: Option<&str>,
    ) -> Result<TranscriptResult, TranscriptionError> {
        let language = language.unwrap_or_else(|| "en".into());
        let engine = self.0.clone();
        let words = tokio::task::spawn_blocking(move || engine.transcribe(&audio, &language))
            .await
            .map_err(|e| TranscriptionError::EngineFailed(e.to_string()))?
            .map_err(TranscriptionError::EngineFailed)?;
        let text = words
            .iter()
            .map(|w| w.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        Ok(TranscriptResult {
            text,
            confidence: None,
            is_partial: false,
            words: Some(
                words
                    .into_iter()
                    .map(|w| crate::database::models::WordTiming {
                        word_id: uuid::Uuid::new_v4().to_string(),
                        text: w.text,
                        start_time: (w.start * 1000.0).round() as i64,
                        end_time: (w.end * 1000.0).round() as i64,
                    })
                    .collect(),
            ),
        })
    }
    async fn is_model_loaded(&self) -> bool {
        true
    }
    async fn get_current_model(&self) -> Option<String> {
        Some(meetily_tinyasr::MODEL.into())
    }
    fn provider_name(&self) -> &'static str {
        "TinyASR"
    }
}
#[tauri::command]
pub fn tinyasr_ready() -> bool {
    meetily_tinyasr::ready(&root())
}
#[tauri::command]
pub async fn tinyasr_download() -> Result<(), String> {
    static OWNER: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    tokio::spawn(async {
        let _owner = OWNER.lock().await;
        meetily_tinyasr::download(root()).await
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn tinyasr_prepare_model(model:String)->Result<(),String>{
 meetily_tinyasr::language(crate::get_language_preference_internal().as_deref().unwrap_or("en"))?;
 let _validated=prepare(&model).await?;Ok(())
}

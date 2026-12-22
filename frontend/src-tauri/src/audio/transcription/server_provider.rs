use super::provider::{TranscriptResult, TranscriptionError, TranscriptionProvider};
use async_trait::async_trait;
pub struct ServerProvider {
    pub destination: Option<String>,
    pub provider: Option<String>,
}
#[async_trait]
impl TranscriptionProvider for ServerProvider {
    async fn transcribe(
        &self,
        audio: Vec<f32>,
        _language: Option<String>,
        _vocabulary: Option<&str>,
    ) -> Result<TranscriptResult, TranscriptionError> {
        let text = if let Some(destination) = &self.destination {
            crate::server_connection::CLIENT
                .transcribe_live_with_provider(destination, &audio, self.provider.as_deref())
                .await
                .map_err(TranscriptionError::EngineFailed)?
        } else {
            String::new()
        };
        Ok(TranscriptResult {
            text,
            confidence: None,
            is_partial: false,
            words: None,
        })
    }
    async fn is_model_loaded(&self) -> bool {
        true
    }
    async fn get_current_model(&self) -> Option<String> {
        Some(
            if self.destination.is_some() {
                "Server live STT (experimental)"
            } else {
                "Recording only"
            }
            .into(),
        )
    }
    fn provider_name(&self) -> &'static str {
        "Server / recording only"
    }
}
pub async fn selected() -> Result<Option<ServerProvider>, String> {
    let options = crate::server_options::read().await;
    if !options.enabled || options.live == "local" {
        return Ok(None);
    }
    if options.live == "off" {
        return Ok(Some(ServerProvider { destination: None, provider: None }));
    }
    let destination = crate::server_connection::CLIENT
        .identity()
        .await
        .ok_or("Sign in to the server before using remote live transcription.")?;
    Ok(Some(ServerProvider {
        destination: Some(destination),
        provider: options.live_provider,
    }))
}

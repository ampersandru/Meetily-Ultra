//! Durable, opt-in Cohere experiments. Jobs snapshot this configuration once;
//! a WebView is never the owner of an in-flight native operation.
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub word_speaker_turns: bool,
    pub short_context: bool,
    pub post_word_timings: bool,
    pub long_context: bool,
    pub small_batches: bool,
    pub align_whisper: bool,
    pub alignment_model: String,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            word_speaker_turns: false,
            short_context: false,
            post_word_timings: false,
            long_context: false,
            small_batches: false,
            align_whisper: false,
            alignment_model: "cohere-transcribe-2.0-nano-Q8_0".into(),
        }
    }
}
fn path() -> std::path::PathBuf {
    crate::paths::install_data_root().join("cohere-labs.json")
}
static SETTINGS: Lazy<Mutex<Settings>> = Lazy::new(|| {
    Mutex::new(
        std::fs::read(path())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default(),
    )
});
pub fn snapshot() -> Settings {
    SETTINGS.lock().unwrap_or_else(|e| e.into_inner()).clone()
}
#[tauri::command]
pub fn get_cohere_labs() -> Settings {
    snapshot()
}
fn persist(next: &Settings) -> Result<(), String> {
    let temp = path().with_extension("json.tmp");
    std::fs::write(&temp, serde_json::to_vec(next).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    std::fs::rename(temp, path()).map_err(|e| e.to_string())
}
#[tauri::command]
pub fn set_cohere_lab_feature(feature: String, enabled: bool) -> Result<Settings, String> {
    let mut guard = SETTINGS.lock().unwrap_or_else(|e| e.into_inner());
    let mut next = guard.clone();
    match feature.as_str() {
        "wordSpeakerTurns" => next.word_speaker_turns = enabled,
        "shortContext" => next.short_context = enabled,
        "postWordTimings" => next.post_word_timings = enabled,
        "longContext" => next.long_context = enabled,
        "smallBatches" => next.small_batches = enabled,
        "alignWhisper" => next.align_whisper = enabled,
        _ => return Err("Unknown Cohere experiment".into()),
    }
    persist(&next)?;
    *guard = next.clone();
    Ok(next)
}
#[tauri::command]
pub fn set_cohere_alignment_model(name: String) -> Result<Settings, String> {
    super::model(&name)?;
    let mut guard = SETTINGS.lock().unwrap_or_else(|e| e.into_inner());
    let mut next = guard.clone();
    next.alignment_model = name;
    persist(&next)?;
    *guard = next.clone();
    Ok(next)
}
impl Settings {
    pub fn window_ms(&self) -> u32 {
        if self.long_context {
            35_000
        } else {
            25_000
        }
    }
    pub fn capture_words(&self) -> bool {
        self.post_word_timings
            || self.word_speaker_turns
            || crate::audio::word_timestamps::enabled()
    }
}

pub fn validate_alignment(settings: &Settings) -> Result<(), String> {
    super::model(&settings.alignment_model)?;
    if !super::cohere_runtime_ready() {
        return Err("Cohere alignment runtime is missing from this build".into());
    }
    if !super::cohere_get_available_models()
        .iter()
        .any(|m| m.model.name == settings.alignment_model && m.status == "Available")
    {
        return Err(
            "Download the selected Cohere alignment model in Transcription settings first".into(),
        );
    }
    Ok(())
}

/// Merge adjacent short batch turns from ONE source, using the original PCM
/// including its gap. Never concatenate source tracks or compress the timeline.
pub fn merge_short(
    segments: Vec<crate::audio::vad::SpeechSegment>,
    pcm: &[f32],
    max_ms: u32,
) -> Vec<crate::audio::vad::SpeechSegment> {
    let mut out: Vec<crate::audio::vad::SpeechSegment> = Vec::new();
    for segment in segments {
        if let Some(last) = out.last_mut() {
            let gap = segment.start_timestamp_ms - last.end_timestamp_ms;
            let short = last.samples.len() < 64000 || segment.samples.len() < 64000;
            let start = (last.start_timestamp_ms * 16.0).round().max(0.0) as usize;
            let end = (segment.end_timestamp_ms * 16.0).round().max(0.0) as usize;
            if short
                && gap >= 0.0
                && gap <= 1000.0
                && end >= start
                && end <= pcm.len()
                && end - start <= max_ms as usize * 16
            {
                last.samples = pcm[start..end].to_vec();
                last.end_timestamp_ms = segment.end_timestamp_ms;
                last.confidence = last.confidence.min(segment.confidence);
                continue;
            }
        }
        out.push(segment);
    }
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn defaults_preserve_existing_behavior() {
        let s = Settings::default();
        assert!(
            !s.align_whisper
                && !s.small_batches
                && !s.short_context
                && !s.long_context
                && !s.post_word_timings
                && !s.word_speaker_turns
        );
        assert_eq!(s.window_ms(), 25000);
    }
    #[test]
    fn merges_preserve_original_samples_gaps_and_clock() {
        let pcm: Vec<f32> = (0..160000).map(|i| i as f32).collect();
        let seg = |s: usize, e: usize| crate::audio::vad::SpeechSegment {
            samples: pcm[s..e].to_vec(),
            start_timestamp_ms: s as f64 / 16.0,
            end_timestamp_ms: e as f64 / 16.0,
            confidence: 1.0,
        };
        let out = merge_short(
            vec![seg(16000, 32000), seg(40000, 80000), seg(120000, 136000)],
            &pcm,
            35000,
        );
        assert_eq!(out.len(), 2);
        assert_eq!(&out[0].samples[..], &pcm[16000..80000]);
        assert_eq!(out[0].start_timestamp_ms, 1000.0);
        assert_eq!(out[0].end_timestamp_ms, 5000.0);
        assert_eq!(
            merge_short(vec![seg(0, 32000), seg(32000, 80000)], &pcm, 4000).len(),
            2
        );
    }
}

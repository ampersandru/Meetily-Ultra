//! Pinned CPU speech runtime shared by desktop and headless server.
//! No model download activates a provider; callers own selection and inference jobs.
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::Mutex,
};
pub const MODEL: &str = "tinyasr-en-ru-uk";
const REV: &str = "688bb321efd4609a4ff1378647faba0a6ce4e48e";
#[derive(Clone, Debug, Serialize)]
pub struct Word {
    pub text: String,
    pub start: f64,
    pub end: f64,
}
pub fn language(value: &str) -> Result<&str, String> {
    if ["en", "ru", "uk"].contains(&value) {
        Ok(value)
    } else {
        Err("TinyASR pack supports en, ru and uk; choose a language explicitly".into())
    }
}
pub fn ready(root: &Path) -> bool {
    root.join("tinyasr.tzf").is_file() && root.join("vad.bin").is_file()
}
pub async fn download(root: PathBuf) -> Result<(), String> {
    static OWNER: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _owner = OWNER.lock().await;
    tokio::fs::create_dir_all(&root)
        .await
        .map_err(|e| e.to_string())?;
    for (source, target, hash) in [
        (
            "en-ru-uk.tzf.gz",
            "tinyasr.tzf",
            "5215d4e6c90b9c119f1267862d83833ba5b6ea9c28c5df4ebefe4265e26f2f53",
        ),
        (
            "silero_vad.onnx.gz",
            "vad.bin",
            "4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13",
        ),
    ] {
        let mut response = reqwest::Client::new()
            .get(format!(
                "https://huggingface.co/TelegramMessenger/TinyASR/resolve/{REV}/models/{source}"
            ))
            .send()
            .await
            .map_err(|e| e.to_string())?
            .error_for_status()
            .map_err(|e| e.to_string())?;
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|e| e.to_string())? {
            if bytes.len() + chunk.len() > 50 * 1024 * 1024 {
                return Err("TinyASR archive exceeds limit".into());
            }
            bytes.extend_from_slice(&chunk);
        }
        if hex::encode(Sha256::digest(&bytes)) != hash {
            return Err("TinyASR model checksum mismatch".into());
        }
        let destination = root.join(target);
        tokio::task::spawn_blocking(move || -> Result<(), String> {
            let part = destination.with_extension("part");
            let mut decoder = flate2::read::GzDecoder::new(&bytes[..]).take(150 * 1024 * 1024 + 1);
            let mut data = Vec::new();
            decoder.read_to_end(&mut data).map_err(|e| e.to_string())?;
            if data.len() > 150 * 1024 * 1024 {
                return Err("TinyASR expanded model exceeds limit".into());
            }
            let mut file = std::fs::File::create(&part).map_err(|e| e.to_string())?;
            file.write_all(&data).map_err(|e| e.to_string())?;
            file.sync_all().map_err(|e| e.to_string())?;
            drop(file);
            if destination.exists() {
                std::fs::remove_file(&destination).map_err(|e| e.to_string())?
            }
            std::fs::rename(part, destination).map_err(|e| e.to_string())
        })
        .await
        .map_err(|e| e.to_string())??;
    }
    Ok(())
}
pub struct Engine(Mutex<tinyasr::Models>);
impl Engine {
    pub fn load(root: &Path) -> Result<Self, String> {
        if !ready(root) {
            return Err("Download TinyASR first".into());
        }
        let mut model = tinyasr::Models::load_file(root.join("tinyasr.tzf"), root.join("vad.bin"))
            .map_err(str::to_owned)?;
        model.set_threads(2);
        Ok(Self(Mutex::new(model)))
    }
    pub fn transcribe(&self, audio: &[f32], lang: &str) -> Result<Vec<Word>, String> {
        language(lang)?;
        if audio.iter().any(|v| !v.is_finite()) {
            return Err("Nonfinite audio".into());
        }
        let models = self
            .0
            .lock()
            .map_err(|_| "TinyASR inference owner failed")?;
        let mut transcription = tinyasr::Transcription::new(&models, lang, 4)?;
        transcription.push(audio);
        transcription.finish();
        Ok(transcription
            .flatten()
            .map(|w| Word {
                text: w.text,
                start: w.start as f64,
                end: w.end as f64,
            })
            .collect())
    }
}
pub fn pcm_wav(bytes: &[u8]) -> Result<Vec<f32>, String> {
    let mut reader =
        hound::WavReader::new(std::io::Cursor::new(bytes)).map_err(|e| e.to_string())?;
    let s = reader.spec();
    if s.channels != 1
        || s.sample_rate != 16000
        || s.bits_per_sample != 16
        || s.sample_format != hound::SampleFormat::Int
    {
        return Err("TinyASR requires 16kHz mono PCM16 WAV".into());
    }
    reader
        .samples::<i16>()
        .map(|v| v.map(|n| n as f32 / 32768.0).map_err(|e| e.to_string()))
        .collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pack_language_is_explicit() {
        assert!(language("en").is_ok());
        assert!(language("auto").is_err());
        assert!(language("es").is_err());
    }
    #[test]
    fn rejects_invalid_audio_container() {
        assert!(pcm_wav(b"not audio").is_err());
    }
}

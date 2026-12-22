//! Shared verified Opus transcoding. Callers own durable admission and file/DB swaps.
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tokio::process::Command;
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub enabled: bool,
    pub bitrate_kbps: u32,
    pub channels: u8,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: false,
            bitrate_kbps: 64,
            channels: 2,
        }
    }
}
impl Settings {
    pub fn validate(&self) -> Result<(), String> {
        if !(16..=256).contains(&self.bitrate_kbps) || ![1, 2].contains(&self.channels) {
            return Err("Choose 16–256 kbps and mono or stereo".into());
        }
        Ok(())
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Receipt {
    pub source: PathBuf,
    pub output: PathBuf,
    pub original_size: u64,
    pub original_hash: String,
    pub size: u64,
    pub hash: String,
    pub duration: f64,
    pub channels: u8,
    pub bitrate_kbps: u32,
}
fn command(ffmpeg: &Path) -> Command {
    let mut c = Command::new(ffmpeg);
    c.kill_on_drop(true);
    #[cfg(windows)]
    c.creation_flags(0x08000000);
    c
}
fn duration(text: &str) -> Option<f64> {
    let value = text.split("Duration: ").nth(1)?.split(',').next()?;
    let mut p = value.split(':');
    let h = p.next()?.parse::<f64>().ok()?;
    let m = p.next()?.parse::<f64>().ok()?;
    let s = p.next()?.trim().parse::<f64>().ok()?;
    let n = h * 3600. + m * 60. + s;
    (n.is_finite() && n > 0.).then_some(n)
}
fn decoded_duration(progress: &str) -> Option<f64> {
    progress
        .lines()
        .filter_map(|line| line.strip_prefix("out_time_us="))
        .filter_map(|v| v.parse::<f64>().ok())
        .filter(|v| v.is_finite() && *v > 0.)
        .max_by(f64::total_cmp)
        .map(|v| v / 1_000_000.)
}
async fn probe(ffmpeg: &Path, path: &Path) -> Result<f64, String> {
    let out = tokio::time::timeout(
        std::time::Duration::from_secs(60),
        command(ffmpeg)
            .args(["-hide_banner", "-nostdin", "-i"])
            .arg(path)
            .args(["-t", "0", "-f", "null", "-"])
            .output(),
    )
    .await
    .map_err(|_| "Audio probe timed out")?
    .map_err(|e| e.to_string())?;
    if let Some(seconds) = duration(&String::from_utf8_lossy(&out.stderr)) {
        return Ok(seconds);
    }
    // Streamed WebM and some short captures have no container duration. Decode
    // timestamps instead of guessing from file size or transcript length.
    let decoded = tokio::time::timeout(
        std::time::Duration::from_secs(1800),
        command(ffmpeg)
            .args(["-hide_banner", "-nostdin", "-v", "error", "-xerror", "-i"])
            .arg(path)
            .args([
                "-map",
                "0:a:0",
                "-vn",
                "-threads",
                "1",
                "-progress",
                "pipe:1",
                "-nostats",
                "-f",
                "null",
                "-",
            ])
            .output(),
    )
    .await
    .map_err(|_| "Audio duration verification timed out; original retained")?
    .map_err(|e| e.to_string())?;
    if decoded.status.success() {
        if let Some(seconds) = decoded_duration(&String::from_utf8_lossy(&decoded.stdout)) {
            return Ok(seconds);
        }
    }
    Err(format!(
        "No verifiable audio samples; original retained. {}",
        String::from_utf8_lossy(&decoded.stderr)
            .chars()
            .take(240)
            .collect::<String>()
    ))
}
pub fn opus_channels(path: &Path) -> Result<u8, String> {
    use std::io::Read;
    let mut f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut bytes = vec![0; 65536];
    let n = f.read(&mut bytes).map_err(|e| e.to_string())?;
    bytes.truncate(n);
    if !bytes.starts_with(b"OggS") {
        return Err("Compressed audio is not an Ogg stream".into());
    }
    let at = bytes
        .windows(8)
        .position(|v| v == b"OpusHead")
        .ok_or("Compressed audio is not Opus")?;
    bytes
        .get(at + 9)
        .copied()
        .filter(|n| [1, 2].contains(n))
        .ok_or("Invalid Opus channels".into())
}
pub async fn transcode(
    ffmpeg: &Path,
    source: &Path,
    output: &Path,
    settings: &Settings,
) -> Result<Option<Receipt>, String> {
    settings.validate()?;
    let meta = std::fs::symlink_metadata(source).map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.file_type().is_symlink() {
        return Err("Only regular owned audio files can be compressed".into());
    }
    let source = source.to_path_buf();
    let output = output.to_path_buf();
    if source == output || output.exists() {
        return Err("Compression requires a fresh temporary output".into());
    }
    let input = source.clone();
    let (original_size, original_hash) =
        tokio::task::spawn_blocking(move || crate::transfer::digest(&input))
            .await
            .map_err(|e| e.to_string())??;
    let original_duration = probe(ffmpeg, &source).await?;
    let result = tokio::time::timeout(
        std::time::Duration::from_secs(1800),
        command(ffmpeg)
            .args(["-hide_banner", "-nostdin", "-v", "error", "-nostats", "-i"])
            .arg(&source)
            .args([
                "-map",
                "0:a:0",
                "-vn",
                "-c:a",
                "libopus",
                "-application",
                "audio",
                "-b:a",
            ])
            .arg(format!("{}k", settings.bitrate_kbps))
            .arg("-ac")
            .arg(settings.channels.to_string())
            .args(["-threads", "1", "-f", "ogg"])
            .arg(&output)
            .output(),
    )
    .await
    .map_err(|_| "Audio compression timed out")?
    .map_err(|e| e.to_string())?;
    if !result.status.success() {
        let _ = tokio::fs::remove_file(&output).await;
        return Err(format!(
            "Opus encoding failed: {}",
            String::from_utf8_lossy(&result.stderr)
                .chars()
                .take(600)
                .collect::<String>()
        ));
    }
    let verified = async {
        let decoded = tokio::time::timeout(
            std::time::Duration::from_secs(1800),
            command(ffmpeg)
                .args(["-hide_banner", "-nostdin", "-v", "error", "-xerror", "-i"])
                .arg(&output)
                .args(["-map", "0:a:0", "-f", "null", "-"])
                .output(),
        )
        .await
        .map_err(|_| "Compressed audio validation timed out")?
        .map_err(|e| e.to_string())?;
        if !decoded.status.success() {
            return Err("Compressed audio did not decode completely; original retained".into());
        }
        let compressed_duration = probe(ffmpeg, &output).await?;
        if (compressed_duration - original_duration).abs() > 0.15 {
            return Err("Compressed duration differs; original retained".into());
        }
        let path = output.clone();
        let (size, hash, channels) = tokio::task::spawn_blocking(move || {
            let (size, hash) = crate::transfer::digest(&path)?;
            Ok::<_, String>((size, hash, opus_channels(&path)?))
        })
        .await
        .map_err(|e| e.to_string())??;
        if channels != settings.channels {
            return Err("Compressed channel count differs; original retained".into());
        }
        let input = source.clone();
        if tokio::task::spawn_blocking(move || crate::transfer::digest(&input))
            .await
            .map_err(|e| e.to_string())??
            != (original_size, original_hash.clone())
        {
            return Err("Source changed during compression".into());
        }
        if size >= original_size {
            return Ok(None);
        }
        tokio::fs::OpenOptions::new()
            .write(true)
            .open(&output)
            .await
            .map_err(|e| e.to_string())?
            .sync_all()
            .await
            .map_err(|e| e.to_string())?;
        Ok(Some(Receipt {
            source: source.clone(),
            output: output.clone(),
            original_size,
            original_hash,
            size,
            hash,
            duration: original_duration,
            channels,
            bitrate_kbps: settings.bitrate_kbps,
        }))
    }
    .await;
    if !matches!(verified, Ok(Some(_))) {
        let _ = tokio::fs::remove_file(output).await;
    }
    verified
}
/// A server may have completed an explicitly enabled lossy compression after
/// upload. Its receipt binds the original verified upload to the current asset.
pub fn verified_copy(
    asset: &crate::library::Asset,
    size: u64,
    hash: &str,
    metadata: &serde_json::Value,
) -> bool {
    if !asset.complete {
        return false;
    }
    if asset.size == size && asset.sha256 == hash {
        return true;
    }
    let receipt = &metadata["audio_compression"][&asset.id];
    receipt["codec"] == "opus"
        && receipt["originalSize"].as_u64() == Some(size)
        && receipt["originalHash"].as_str() == Some(hash)
        && receipt["size"].as_u64() == Some(asset.size)
        && receipt["hash"].as_str() == Some(asset.sha256.as_str())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settings_and_probe_reject_invalid_output() {
        assert!(Settings::default().validate().is_ok());
        assert!(Settings {
            channels: 0,
            ..Settings::default()
        }
        .validate()
        .is_err());
        assert!(Settings {
            bitrate_kbps: 1,
            ..Settings::default()
        }
        .validate()
        .is_err());
        assert_eq!(duration("Duration: 00:24:44.05, start: 0"), Some(1484.05));
        assert_eq!(duration("Duration: N/A"), None);
        assert_eq!(
            decoded_duration("out_time_us=0\nout_time_us=5000\nprogress=end"),
            Some(0.005)
        );
        assert_eq!(decoded_duration("out_time_us=N/A\nout_time_us=0"), None);
    }
}

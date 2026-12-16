//! Job-owned normalization. Providers receive PCM WAV, while original media is retained.
use std::{
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::io::AsyncReadExt;

pub struct PreparedAudio {
    pub path: PathBuf,
    temporary: bool,
}
impl Drop for PreparedAudio {
    fn drop(&mut self) {
        if self.temporary {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}
pub fn ffmpeg() -> PathBuf {
    if let Some(path) = std::env::var_os("MEETILY_FFMPEG_BIN") {
        return path.into();
    }
    if let Some(path) = std::env::current_exe()
        .ok()
        .and_then(|p| {
            p.parent().map(|p| {
                p.join(if cfg!(windows) {
                    "ffmpeg.exe"
                } else {
                    "ffmpeg"
                })
            })
        })
        .filter(|p| p.is_file())
    {
        return path;
    }
    PathBuf::from("ffmpeg")
}
pub async fn prepare(source: &Path, media: &Path) -> Result<PreparedAudio, String> {
    let mut file = tokio::fs::File::open(source)
        .await
        .map_err(|_| "source_audio_unavailable")?;
    let mut header = [0u8; 12];
    // Native captures already use WAV. Compressed browser uploads need decoding.
    if file.read_exact(&mut header).await.is_ok()
        && &header[..4] == b"RIFF"
        && &header[8..] == b"WAVE"
    {
        return Ok(PreparedAudio {
            path: source.to_owned(),
            temporary: false,
        });
    }
    let path = media.join(format!("normalize-{}.wav", uuid::Uuid::new_v4()));
    let audio = PreparedAudio {
        path,
        temporary: true,
    };
    let mut command = tokio::process::Command::new(ffmpeg());
    command
        .args(["-nostdin", "-hide_banner", "-loglevel", "error", "-y", "-i"])
        .arg(source)
        .args([
            "-vn",
            "-map_metadata",
            "-1",
            "-ac",
            "1",
            "-ar",
            "16000",
            "-c:a",
            "pcm_s16le",
            "-fs",
            "536870912",
        ])
        .arg(&audio.path)
        .kill_on_drop(true)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    command.creation_flags(0x08000000);
    let mut child = command
        .spawn()
        .map_err(|_| "audio_decoder_unavailable_install_ffmpeg")?;
    let status = match tokio::time::timeout(Duration::from_secs(300), child.wait()).await {
        Ok(result) => result.map_err(|_| "audio_decode_failed")?,
        Err(_) => {
            let _ = child.kill().await;
            return Err("audio_decode_timeout".into());
        }
    };
    if !status.success() {
        return Err("audio_decode_failed_original_retained".into());
    }
    let size = tokio::fs::metadata(&audio.path)
        .await
        .map_err(|_| "audio_decode_failed")?
        .len();
    if !(44..536870912).contains(&size) {
        return Err("normalized_audio_exceeds_limit".into());
    }
    Ok(audio)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    #[ignore = "Requires real ffmpeg. Run explicitly with MEETILY_FFMPEG_BIN configured; synthetic tone only."]
    async fn browser_webm_is_normalized_and_temporary_pcm_is_removed() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("microphone.webm");
        let status = tokio::process::Command::new(ffmpeg())
            .args([
                "-nostdin",
                "-v",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=0.1",
                "-c:a",
                "libopus",
            ])
            .arg(&source)
            .status()
            .await
            .unwrap();
        assert!(status.success());
        let normalized = prepare(&source, temp.path()).await.unwrap();
        let path = normalized.path.clone();
        let bytes = tokio::fs::read(&path).await.unwrap();
        assert_eq!(&bytes[..4], b"RIFF");
        assert_eq!(&bytes[8..12], b"WAVE");
        assert!(source.exists());
        drop(normalized);
        assert!(!path.exists());
        assert!(source.exists());
    }
}

//! Probe a decoded visual frame, rather than treating MP4 as evidence of video.
use std::{
    collections::HashMap,
    path::Path,
    process::{Command, Stdio},
    sync::{Mutex, OnceLock},
};
pub fn has_picture(path: &Path) -> bool {
    static CACHE: OnceLock<Mutex<HashMap<(std::path::PathBuf, u64, std::time::SystemTime), bool>>> =
        OnceLock::new();
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    let key = (
        path.to_path_buf(),
        meta.len(),
        meta.modified().unwrap_or(std::time::UNIX_EPOCH),
    );
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(value) = cache.lock().unwrap().get(&key) {
        return *value;
    }
    let Some(ffmpeg) = super::ffmpeg::find_ffmpeg_path() else {
        return false;
    };
    let mut command = Command::new(ffmpeg);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    // Uppercase V excludes attached cover art. Only decode one frame; audio is unchanged.
    let result = command
        .args(["-nostdin", "-v", "error", "-i"])
        .arg(path)
        .args(["-map", "0:V:0", "-frames:v", "1", "-f", "null", "-"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    let found = if let Ok(mut child) = result {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
        loop {
            match child.try_wait() {
                Ok(Some(status)) => break status.success(),
                Err(_) => break false,
                _ => {}
            }
            if std::time::Instant::now() >= deadline {
                let _ = child.kill();
                let _ = child.wait();
                break false;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    } else {
        false
    };
    let mut values = cache.lock().unwrap();
    if values.len() >= 256 {
        values.clear();
    }
    values.insert(key, found);
    found
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn audio_only_mp4_is_not_video() {
        let ffmpeg = super::super::ffmpeg::find_ffmpeg_path().expect("bundled FFmpeg");
        let dir = tempfile::tempdir().unwrap();
        let audio = dir.path().join("audio.mp4");
        let video = dir.path().join("video.mp4");
        for (path, source, codec) in [
            (&audio, "sine=frequency=440:duration=0.1", "aac"),
            (&video, "color=c=red:s=32x32:d=0.1", "mpeg4"),
        ] {
            let mut c = Command::new(&ffmpeg);
            #[cfg(target_os = "windows")]
            {
                use std::os::windows::process::CommandExt;
                c.creation_flags(0x08000000);
            }
            assert!(c
                .args(["-nostdin", "-v", "error", "-f", "lavfi", "-i", source, "-c", codec])
                .arg(path)
                .status()
                .unwrap()
                .success());
        }
        assert!(!has_picture(&audio));
        assert!(has_picture(&video));
    }
}

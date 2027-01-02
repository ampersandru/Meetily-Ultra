//! Built-in CPU STT. The durable processing job owns downloads and inference.
use crate::{processing::Provider, App};
use serde_json::{json, Value};
pub(crate) fn root(app: &App) -> std::path::PathBuf {
    app.media
        .parent()
        .unwrap_or(&app.media)
        .join("models/tinyasr")
}
pub(crate) async fn run(app: &App, p: &Provider, bytes: Vec<u8>) -> Result<Value, String> {
    if p.kind != "stt" || p.model != meetily_tinyasr::MODEL {
        return Err("invalid_tinyasr_provider".into());
    }
    let lang = p.options["language"].as_str().unwrap_or("en").to_owned();
    meetily_tinyasr::language(&lang)?;
    let folder = root(app);
    if !meetily_tinyasr::ready(&folder) {
        let target = folder.clone();
        tokio::spawn(async move { meetily_tinyasr::download(target).await })
            .await
            .map_err(|e| e.to_string())??
    }
    tokio::task::spawn_blocking(move||{
  let pcm=meetily_tinyasr::pcm_wav(&bytes)?;
  let engine=meetily_tinyasr::Engine::load(&folder)?;
  let words=engine.transcribe(&pcm,&lang)?;
  let text=words.iter().map(|w|w.text.as_str()).collect::<Vec<_>>().join(" ");
  let mut segments=vec![];let mut start=0;
  for i in 0..words.len(){
   if i+1==words.len()||i+1-start>=25||words[i+1].start-words[i].end>0.7{
    segments.push(json!({"text":words[start..=i].iter().map(|w|w.text.as_str()).collect::<Vec<_>>().join(" "),"start":words[start].start,"end":words[i].end,"words":&words[start..=i]}));start=i+1;
   }
  }
  Ok(json!({"text":text,"segments":segments,"words":words}))
 }).await.map_err(|e|e.to_string())?
}
pub(crate) async fn file(
    app: &App,
    p: &Provider,
    source: &std::path::Path,
) -> Result<Value, String> {
    // Even WAV inputs may have a different sample rate/channel layout.
    let path = app
        .media
        .join(format!("tinyasr-{}.wav", uuid::Uuid::new_v4()));
    struct Temp(std::path::PathBuf);
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }
    let temp = Temp(path.clone());
    let mut command = tokio::process::Command::new(crate::audio::ffmpeg());
    command
        .args(["-nostdin", "-v", "error", "-y", "-i"])
        .arg(source)
        .args([
            "-vn",
            "-ac",
            "1",
            "-ar",
            "16000",
            "-c:a",
            "pcm_s16le",
            "-fs",
            "536870912",
        ])
        .arg(&path)
        .kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x08000000);
    let result = command
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .await
        .map_err(|e| e.to_string())?;
    if !result.success() {
        return Err("tinyasr_audio_normalization_failed".into());
    }
    if tokio::fs::metadata(&path)
        .await
        .map_err(|e| e.to_string())?
        .len()
        > 535822336
    {
        return Err("tinyasr_audio_exceeds_512mb_limit".into());
    }
    let bytes = tokio::fs::read(&path).await.map_err(|e| e.to_string())?;
    let result = run(app, p, bytes).await;
    drop(temp);
    result
}

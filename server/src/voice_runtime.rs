//! CPU WeSpeaker child. Shares desktop fbank and LDA conventions; no capture thread,
//! WebView, Python inference service, or remote profile storage is required.
use crate::{internal, ApiError, App};
use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    Json,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
#[path = "voice_arrays.rs"]
mod arrays;
#[path = "../../frontend/src-tauri/src/diarization/dsp.rs"]
mod dsp;
const ASSETS: [(&str, u64, &str); 2] = [
    (
        "wespeaker-resnet34-LM.onnx",
        26544003,
        "992a5632618f11644608dbfbd28d401cd8480713207dc2db9af1c4cfc2c8652e",
    ),
    (
        "xvec_transform.npz",
        134376,
        "325f1ce8e48f7e55e9c8aa47e05d2766b7c48c4b25b8de8dd751e7a4cc5fbe8f",
    ),
];
fn directory(app: &App) -> PathBuf {
    app.media
        .parent()
        .unwrap_or(&app.media)
        .join("voice-models")
}
static PREPARE: std::sync::LazyLock<std::sync::Arc<tokio::sync::Mutex<()>>> =
    std::sync::LazyLock::new(|| std::sync::Arc::new(tokio::sync::Mutex::new(())));
fn verified(dir: &Path) -> bool {
    ASSETS.iter().all(|(name, size, hash)| {
        std::fs::read(dir.join(name))
            .is_ok_and(|b| b.len() as u64 == *size && format!("{:x}", Sha256::digest(&b)) == *hash)
    })
}
pub async fn status(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>, ApiError> {
    app.authenticate(&headers).await?;
    let dir = directory(&app);
    let mut state = tokio::fs::read(dir.join("status.json"))
        .await
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .unwrap_or(json!({"state":"not_prepared"}));
    if state["state"] == "preparing" && PREPARE.try_lock().is_ok() {
        state = json!({"state":"interrupted","error":"Server restarted during preparation; retry to finish."});
    }
    Ok(Json(
        json!({"model":crate::voices::MODEL,"executionProvider":"CPUExecutionProvider","gpu":false,"status":state}),
    ))
}
pub async fn prepare(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>, ApiError> {
    app.admin(&headers).await?;
    let permit = PREPARE
        .clone()
        .try_lock_owned()
        .map_err(|_| ApiError(StatusCode::CONFLICT, "voice_preparation_busy"))?;
    let dir = directory(&app);
    tokio::fs::create_dir_all(&dir).await.map_err(internal)?;
    tokio::fs::write(
        dir.join("status.json"),
        br#"{"state":"preparing","executionProvider":"CPUExecutionProvider"}"#,
    )
    .await
    .map_err(internal)?;
    // Own the lock in the spawned task, so leaving the page cannot cancel activation.

    tokio::spawn(async move {
        let _guard = permit;
        let result = prepare_files(&dir).await;
        let result = match result {
            Ok(()) => probe(&dir).await,
            Err(e) => Err(e),
        };
        let state = match result {
            Ok(()) => {
                let p = json!({"id":"builtin-voice","kind":"voice","protocol":"voice_local","base_url":"http://127.0.0.1","model":crate::voices::MODEL,"idle_seconds":0});
                let mut tx = app.db.begin().await.map_err(|_| ()).ok();
                let mut activated = false;
                if let Some(ref mut tx) = tx {
                    let a=sqlx::query("INSERT INTO model_providers(id,kind,config) VALUES('builtin-voice','voice',?) ON CONFLICT(id) DO UPDATE SET config=excluded.config").bind(p.to_string()).execute(&mut **tx).await;
                    let b=sqlx::query("INSERT INTO model_defaults(kind,provider_id) VALUES('voice','builtin-voice') ON CONFLICT(kind) DO UPDATE SET provider_id='builtin-voice'").execute(&mut **tx).await;
                    activated = a.is_ok() && b.is_ok();
                }
                if activated {
                    activated = tx.unwrap().commit().await.is_ok();
                }
                if activated {
                    json!({"state":"ready","executionProvider":"CPUExecutionProvider","gpu":false})
                } else {
                    json!({"state":"failed","error":"voice_provider_activation_failed"})
                }
            }
            Err(e) => json!({"state":"failed","error":e}),
        };
        let _ = tokio::fs::write(dir.join("status.json"), state.to_string()).await;
    });
    Ok(Json(
        json!({"state":"preparing","executionProvider":"CPUExecutionProvider","gpu":false}),
    ))
}
async fn prepare_files(dir: &Path) -> Result<(), String> {
    if verified(dir) {
        return Ok(());
    }
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() > 5 {
                return attempt.stop();
            }
            let host = attempt.url().host_str().unwrap_or("");
            if attempt.url().scheme() == "https"
                && (host == "github.com" || host.ends_with(".githubusercontent.com"))
            {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }))
        .build()
        .map_err(|_| "voice_download_client")?;
    for (name, size, hash) in ASSETS {
        let mut response=client.get(format!("https://github.com/TylerBuza/Meetily-ActuallyFree/releases/download/diarization-models-v1/{name}")).timeout(std::time::Duration::from_secs(300)).send().await.map_err(|_|"voice_download_failed")?;
        // Downloads have a fixed deployment-owned URL; redirects to release storage are
        // allowed only here, never for a credential-bearing provider request.
        if !response.status().is_success() {
            return Err("voice_download_http_failed".into());
        }
        let part = dir.join(format!("{name}.part"));
        let mut file = tokio::fs::File::create(&part)
            .await
            .map_err(|_| "voice_download_storage")?;
        use tokio::io::AsyncWriteExt;
        let mut sha = Sha256::new();
        let mut bytes = 0u64;
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|_| "voice_download_interrupted")?
        {
            bytes += chunk.len() as u64;
            if bytes > size {
                return Err("voice_download_size_mismatch".into());
            }
            sha.update(&chunk);
            file.write_all(&chunk)
                .await
                .map_err(|_| "voice_download_storage")?;
        }
        file.flush().await.map_err(|_| "voice_download_storage")?;
        drop(file);
        if bytes != size || format!("{:x}", sha.finalize()) != hash {
            return Err("voice_download_checksum_mismatch".into());
        }
        tokio::fs::rename(part, dir.join(name))
            .await
            .map_err(|_| "voice_download_commit")?;
    }
    Ok(())
}
async fn probe(dir: &Path) -> Result<(), String> {
    run(dir, vec![]).await.map(|_| ())
}
pub async fn embed(app: &App, wav: Vec<u8>) -> Result<Value, String> {
    run(&directory(app), wav).await
}
async fn run(dir: &Path, bytes: Vec<u8>) -> Result<Value, String> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut cmd = tokio::process::Command::new(
        std::env::current_exe().map_err(|_| "voice_executable_missing")?,
    );
    cmd.arg("--meetily-voice-embed")
        .arg(dir)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    {
        cmd.creation_flags(0x08000000);
    }
    let mut child = cmd.spawn().map_err(|_| "voice_runtime_unavailable")?;
    let mut input = child.stdin.take().unwrap();
    let mut output = child.stdout.take().unwrap();
    let result = tokio::time::timeout(std::time::Duration::from_secs(60), async {
        input
            .write_all(&bytes)
            .await
            .map_err(|_| "voice_runtime_input")?;
        drop(input);
        let mut body = vec![];
        (&mut output)
            .take(65536)
            .read_to_end(&mut body)
            .await
            .map_err(|_| "voice_runtime_output")?;
        let status = child.wait().await.map_err(|_| "voice_runtime_wait")?;
        if !status.success() {
            return Err("voice_runtime_failed_check_onnxruntime_cpu_library");
        }
        serde_json::from_slice(&body).map_err(|_| "voice_runtime_invalid_output")
    })
    .await;
    match result {
        Ok(r) => r.map_err(str::to_owned),
        Err(_) => {
            let _ = child.kill().await;
            let _ = child.wait().await;
            Err("voice_runtime_timeout".into())
        }
    }
}
pub fn child_main() -> Result<bool, String> {
    if std::env::args().nth(1).as_deref() != Some("--meetily-voice-embed") {
        return Ok(false);
    }
    let dir = PathBuf::from(std::env::args().nth(2).ok_or("Missing voice directory")?);
    let result = (|| -> anyhow::Result<Value> {
        if !verified(&dir) {
            anyhow::bail!("voice model checksum failed")
        }
        use ort::{
            execution_providers::CPUExecutionProvider, inputs, session::Session, value::TensorRef,
        };
        let mut session = Session::builder()?
            .with_execution_providers([CPUExecutionProvider::default().build()])?
            .with_intra_threads(2)?
            .commit_from_file(dir.join(ASSETS[0].0))?;
        let mut bytes = vec![];
        use std::io::Read;
        std::io::stdin().take(512001).read_to_end(&mut bytes)?;
        if bytes.len() > 512000 {
            anyhow::bail!("voice input too large")
        }
        if bytes.is_empty() {
            return Ok(json!({"executionProvider":"CPUExecutionProvider","gpu":false}));
        }
        // FFmpeg emits PCM16 mono at 16kHz. Walk RIFF chunks (not a fixed 44-byte header).
        let mut pos = 12;
        let mut samples = vec![];
        while pos + 8 <= bytes.len() {
            let n = u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into()?) as usize;
            let start = pos + 8;
            let end = start + n;
            if end > bytes.len() {
                anyhow::bail!("invalid wav")
            };
            if &bytes[pos..pos + 4] == b"data" {
                samples = bytes[start..end]
                    .chunks_exact(2)
                    .map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.)
                    .collect();
                break;
            }
            pos = end + (n % 2);
        }
        if samples.len() < 32000 {
            anyhow::bail!("insufficient speech")
        }
        let features = dsp::compute_fbank(&samples);
        let flat = features.iter().flatten().copied().collect();
        let input = ndarray::Array3::from_shape_vec((1, features.len(), 80), flat)?;
        let output = session.run(inputs!["fbank"=>TensorRef::from_array_view(input.view())?])?;
        let raw = output["embedding"]
            .try_extract_array::<f32>()?
            .iter()
            .copied()
            .collect::<Vec<_>>();
        let (mean, _) = arrays::read_npz_array(&dir.join(ASSETS[1].0), "mean1")?;
        let (lda, shape) = arrays::read_npz_array(&dir.join(ASSETS[1].0), "lda")?;
        let (mean2, _) = arrays::read_npz_array(&dir.join(ASSETS[1].0), "mean2")?;
        if shape != vec![256, 128] || raw.len() != 256 || mean.len() != 256 || mean2.len() != 128 {
            anyhow::bail!("voice transform mismatch")
        }
        let mut v = vec![0f32; 128];
        for i in 0..256 {
            for j in 0..128 {
                v[j] += (raw[i] - mean[i]) * lda[i * 128 + j];
            }
        }
        for j in 0..128 {
            v[j] -= mean2[j];
        }
        let norm = v.iter().map(|n| n * n).sum::<f32>().sqrt();
        if !norm.is_finite() || norm <= 1e-6 {
            anyhow::bail!("invalid voice")
        };
        for n in &mut v {
            *n /= norm;
        }
        Ok(
            json!({"model":crate::voices::MODEL,"embedding":v,"executionProvider":"CPUExecutionProvider","gpu":false}),
        )
    })();
    match result{Ok(v)=>{println!("{v}");Ok(true)},Err(_)=>Err("Built-in CPU voice runtime failed; check verified model files and ONNX Runtime library".into())}
}

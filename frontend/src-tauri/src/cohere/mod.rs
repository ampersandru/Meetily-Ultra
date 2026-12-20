pub mod labs;
pub mod live;
pub mod speaker_turns;
// Optional Cohere GGUF ASR. One persistent helper owns its model and ggml state;
// bounded callers serialize requests, with a timeout that kills a failed helper.
// Capture never performs inference. All word times here are chunk-relative ms.
use crate::audio::transcription::provider::{
    TranscriptResult, TranscriptionError, TranscriptionProvider,
};
use crate::database::models::WordTiming;
use async_trait::async_trait;
use futures_util::StreamExt;
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{path::PathBuf, process::Stdio, sync::Arc, time::Duration};
use tauri::Emitter;
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin, ChildStdout, Command},
    sync::{Mutex, Semaphore},
};

#[derive(Clone, Serialize, Deserialize)]
pub struct Model {
    pub name: String,
    pub family: String,
    pub quant: String,
    pub size_bytes: u64,
    pub sha256: String,
    pub url: String,
}
#[derive(Serialize)]
pub struct ModelInfo {
    #[serde(flatten)]
    pub model: Model,
    pub size_mb: u64,
    pub status: String,
}
static MODELS: Lazy<Vec<Model>> =
    Lazy::new(|| serde_json::from_str(include_str!("models.json")).expect("pinned Cohere catalog"));
static SESSION: Lazy<Mutex<Option<Session>>> = Lazy::new(|| Mutex::new(None));
static REQUESTS: Lazy<Arc<Semaphore>> = Lazy::new(|| Arc::new(Semaphore::new(4)));
static DOWNLOAD: Lazy<Mutex<()>> = Lazy::new(|| Mutex::new(()));
static PROGRESS: Lazy<std::sync::Mutex<Option<Progress>>> =
    Lazy::new(|| std::sync::Mutex::new(None));
// Independent snapshot: Settings polling must not wait behind a 120-second inference.
#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeStatus {
    pub loaded: bool,
    pub model: Option<String>,
    pub backend: Option<String>,
    pub last_model: Option<String>,
    pub last_backend: Option<String>,
    pub last_inference_secs: Option<u64>,
}
static RUNTIME: Lazy<std::sync::Mutex<RuntimeStatus>> =
    Lazy::new(|| std::sync::Mutex::new(RuntimeStatus::default()));
pub fn runtime_status() -> RuntimeStatus {
    RUNTIME.lock().unwrap_or_else(|e| e.into_inner()).clone()
}
fn record_inference(name: &str, backend: Option<&str>, samples: usize, elapsed: u128, ok: bool, failure: Option<&str>) {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    {
        let mut status = RUNTIME.lock().unwrap_or_else(|e| e.into_inner());
        status.backend = backend.map(str::to_owned);
        status.last_model = Some(name.into());
        status.last_backend = backend.map(str::to_owned);
        status.last_inference_secs = Some(now);
    }
    // This bounded audit contains model/backend/timing only, never speech or audio.
    let row = serde_json::json!({"time":now,"model":name,"backend":backend,"audioMs":samples * 1000 / 16000,"elapsedMs":elapsed,"ok":ok,"error":failure.map(|s|s.chars().take(512).collect::<String>())});
    let path = crate::paths::install_data_root().join("cohere-inference.jsonl");
    let _ = (|| -> std::io::Result<()> {
        use std::io::Write;
        if std::fs::metadata(&path).is_ok_and(|m| m.len() > 2 * 1024 * 1024) {
            std::fs::File::create(&path)?;
        }
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)?;
        writeln!(file, "{row}")
    })();
}
#[tauri::command]
pub async fn cohere_remove_model(
    state: tauri::State<'_, crate::state::AppState>,
    name: String,
) -> Result<(), String> {
    use crate::database::repositories::setting::SettingsRepository;
    let m = model(&name)?;
    let _guard = crate::audio::common::acquire_engine_lifecycle_lock().await;
    if crate::audio::recording_commands::is_recording().await {
        return Err("Stop recording before removing a model".into());
    }
    let _download = DOWNLOAD
        .try_lock()
        .map_err(|_| "Wait for the Cohere download to finish")?;
    let pool = state.db_manager.pool();
    let live = SettingsRepository::get_transcript_config(pool)
        .await
        .map_err(|e| e.to_string())?;
    let post = SettingsRepository::get_post_call_transcript_config(pool)
        .await
        .map_err(|e| e.to_string())?;
    if live.is_some_and(|c| c.provider == "cohere" && c.model == name)
        || post.is_some_and(|(p, m)| p == "cohere" && m == name)
    {
        return Err(
            "Choose another live and post-call model before uninstalling this model".into(),
        );
    }
    let mut slot = SESSION.lock().await;
    if slot.as_ref().is_some_and(|s| s.name == name) {
        slot.take();
    }
    tokio::fs::remove_file(model_path(&m))
        .await
        .map_err(|e| e.to_string())
}
pub fn model(name: &str) -> Result<Model, String> {
    MODELS
        .iter()
        .find(|m| m.name == name)
        .cloned()
        .ok_or_else(|| "Unknown Cohere model/quantization".into())
}
fn model_path(m: &Model) -> PathBuf {
    crate::paths::models_dir()
        .join("cohere")
        .join(format!("{}.gguf", m.name))
}
fn helper_path() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let name = if cfg!(windows) {
        "cohere-helper.exe"
    } else {
        "cohere-helper"
    };
    let dir = exe.parent().ok_or("Cannot find application directory")?;
    let candidates = [
        dir.join("cohere-helper").join(name),
        dir.join("../Resources/cohere-helper").join(name),
    ];
    candidates.into_iter().find(|p| p.is_file()).ok_or_else(|| {
        "Cohere runtime is missing from this build. Build/package the Cohere helper first.".into()
    })
}
#[tauri::command]
pub fn cohere_get_available_models() -> Vec<ModelInfo> {
    MODELS
        .iter()
        .map(|m| ModelInfo {
            model: m.clone(),
            size_mb: m.size_bytes / 1_000_000,
            status: if std::fs::metadata(model_path(m)).is_ok_and(|v| v.len() == m.size_bytes) {
                "Available"
            } else {
                "Missing"
            }
            .into(),
        })
        .collect()
}
#[tauri::command]
pub fn cohere_runtime_ready() -> bool {
    helper_path().is_ok()
}
pub fn validate_language(language: Option<&str>) -> Result<(), String> {
    let language = language.filter(|s| !s.is_empty()).unwrap_or("auto");
    if [
        "auto", "en", "fr", "de", "it", "es", "pt", "el", "nl", "pl", "zh", "ja", "ko", "vi", "ar",
    ]
    .contains(&language)
    {
        Ok(())
    } else {
        Err(format!("Cohere does not support language '{language}' or speech translation. Choose Auto Detect or one of its 14 supported languages."))
    }
}
#[tauri::command]
pub async fn cohere_prepare_model(name: String) -> Result<(), String> {
    let _guard = crate::audio::common::acquire_engine_lifecycle_lock().await;
    validate_language(crate::get_language_preference_internal().as_deref())?;
    crate::audio::common::prepare_for_stt().await;
    prepare(&name).await?;
    crate::audio::common::mark_stt_activity();
    Ok(())
}
#[derive(Clone, Serialize)]
pub struct Progress {
    pub model: String,
    pub percent: u32,
    pub phase: String,
    pub error: Option<String>,
}
fn progress<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    m: &Model,
    percent: u32,
    phase: &str,
    error: Option<String>,
) {
    let p = Progress {
        model: m.name.clone(),
        percent,
        phase: phase.into(),
        error,
    };
    *PROGRESS.lock().unwrap_or_else(|e| e.into_inner()) = Some(p.clone());
    let _ = app.emit("cohere-download-progress", p);
}
#[tauri::command]
pub fn cohere_download_status() -> Option<Progress> {
    PROGRESS.lock().unwrap_or_else(|e| e.into_inner()).clone()
}
async fn verify(m: Model) -> Result<(), String> {
    tokio::task::spawn_blocking(move || {
        use std::io::Read;
        let mut f = std::fs::File::open(model_path(&m)).map_err(|e| e.to_string())?;
        if f.metadata().map_err(|e| e.to_string())?.len() != m.size_bytes {
            return Err("Cohere model size mismatch".into());
        }
        let mut hash = Sha256::new();
        let mut buf = vec![0u8; 1024 * 1024];
        loop {
            let n = f.read(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            hash.update(&buf[..n]);
        }
        if format!("{:x}", hash.finalize()) != m.sha256 {
            return Err("Cohere model checksum mismatch; download it again".into());
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn cohere_download_model<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    name: String,
) -> Result<(), String> {
    crate::activity::track("Downloading Cohere",async {
    let m = model(&name)?;
    let _lock = DOWNLOAD
        .try_lock()
        .map_err(|_| "A Cohere model download is already running")?;
    progress(&app, &m, 0, "downloading", None);
    let result: Result<(), String> = async {
        let path = model_path(&m);
        if verify(m.clone()).await.is_ok() {
            return Ok(());
        }
        tokio::fs::create_dir_all(path.parent().unwrap())
            .await
            .map_err(|e| e.to_string())?;
        let partial = path.with_extension("gguf.partial");
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(30))
            .build()
            .map_err(|e| e.to_string())?;
        let response = client
            .get(&m.url)
            .send()
            .await
            .map_err(|e| e.to_string())?
            .error_for_status()
            .map_err(|e| e.to_string())?;
        let mut stream = response.bytes_stream();
        let mut file = tokio::fs::File::create(&partial)
            .await
            .map_err(|e| e.to_string())?;
        let mut total = 0u64;
        let mut hash = Sha256::new();
        let mut last_percent = 0;
        while let Some(bytes) = tokio::time::timeout(Duration::from_secs(60), stream.next())
            .await
            .map_err(|_| "Cohere download stalled")?
        {
            let bytes = bytes.map_err(|e| e.to_string())?;
            total += bytes.len() as u64;
            if total > m.size_bytes {
                return Err("Cohere download exceeds pinned size".into());
            }
            hash.update(&bytes);
            file.write_all(&bytes).await.map_err(|e| e.to_string())?;
            let pct = (total * 100 / m.size_bytes) as u32;
            if pct != last_percent {
                progress(&app, &m, pct.min(99), "downloading", None);
                last_percent = pct;
            }
        }
        progress(&app, &m, 99, "verifying", None);
        file.sync_all().await.map_err(|e| e.to_string())?;
        drop(file);
        if total != m.size_bytes || format!("{:x}", hash.finalize()) != m.sha256 {
            return Err("Cohere download checksum/size mismatch".into());
        }
        // Only verified files are published. Downloads never change live/post-call defaults.
        tokio::fs::rename(&partial, &path)
            .await
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    .await;
    match &result {
        Ok(()) => progress(&app, &m, 100, "ready", None),
        Err(e) => {
            let _ = tokio::fs::remove_file(model_path(&m).with_extension("gguf.partial")).await;
            progress(&app, &m, 0, "error", Some(e.clone()));
        }
    }
    result

    }).await
}

struct Session {
    name: String,
    experiments: bool,
    _child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}
impl Session {
    async fn response(&mut self) -> Result<serde_json::Value, String> {
        let mut bytes = Vec::new();
        (&mut self.output)
            .take(2 * 1024 * 1024)
            .read_until(b'\n', &mut bytes)
            .await
            .map_err(|e| e.to_string())?;
        if bytes.last() != Some(&b'\n') {
            return Err("Cohere helper closed or exceeded response limit".into());
        }
        let value: serde_json::Value = serde_json::from_slice(&bytes)
            .map_err(|e| format!("Invalid Cohere helper response: {e}"))?;
        if let Some(error) = value.get("error") {
            return Err(format!("Cohere: {error}"));
        }
        Ok(value)
    }
    async fn start(m: &Model) -> Result<Self, String> {
        let helper = helper_path()?;
        let mut command = Command::new(helper);
        command
            .arg(model_path(m))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        // CUDA DLLs are packaged beside the app, outside the helper directory.
        // Restrict the added search path to our own runtime payload.
        #[cfg(windows)]
        {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let runtime = exe
                .parent()
                .ok_or("Missing app directory")?
                .join("runtime-deps");
            let mut paths = vec![runtime];
            if let Some(path) = std::env::var_os("PATH") {
                paths.extend(std::env::split_paths(&path));
            }
            command.env(
                "PATH",
                std::env::join_paths(paths).map_err(|e| e.to_string())?,
            );
        }
        #[cfg(windows)]
        command.creation_flags(0x08000000);
        let mut child = command
            .spawn()
            .map_err(|e| format!("Cannot start Cohere helper: {e}"))?;
        let input = child.stdin.take().ok_or("Missing Cohere input")?;
        let output = BufReader::new(child.stdout.take().ok_or("Missing Cohere output")?);
        let mut session = Self {
            name: m.name.clone(),
            experiments: false,
            _child: child,
            input,
            output,
        };
        let ready = tokio::time::timeout(Duration::from_secs(180), session.response())
            .await
            .map_err(|_| "Cohere model loading timed out")??;
        if ready.get("ready").and_then(|v| v.as_u64()) != Some(1) {
            return Err("Cohere helper protocol mismatch".into());
        }
        session.experiments = ready.get("experiments").and_then(|v| v.as_u64()) == Some(1);
        {
            let mut status = RUNTIME.lock().unwrap_or_else(|e| e.into_inner());
            status.loaded = true;
            status.model = Some(m.name.clone());
            status.backend = None;
        }
        Ok(session)
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        let mut status = RUNTIME.lock().unwrap_or_else(|e| e.into_inner());
        status.loaded = false;
        status.model = None;
        status.backend = None;
    }
}
pub async fn unload() {
    SESSION.lock().await.take();
}
pub struct CohereProvider {
    name: String,
}
/// Watch-folder imports can omit a model override. Resolve the saved Cohere
/// choice in that case; never borrow a model name from another provider.
pub async fn prepare_configured<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    explicit: Option<&str>,
) -> Result<Arc<CohereProvider>, String> {
    use tauri::Manager;
    if let Some(name) = explicit {
        return prepare(name).await;
    }
    let config = crate::api::api::api_get_transcript_config(
        app.clone(),
        app.state::<crate::state::AppState>(),
        None,
    )
    .await?
    .filter(|c| c.provider == "cohere")
    .ok_or("Select a downloaded Cohere model")?;
    prepare(&config.model).await
}
pub async fn prepare(name: &str) -> Result<Arc<CohereProvider>, String> {
    let m = model(name)?;
    let mut slot = SESSION.lock().await;
    if slot.as_ref().map_or(true, |s| s.name != name) {
        // Batch imports and live capture share STT instances. The lifecycle
        // lease prevents a new recording here, but an existing call owns its
        // engine until Stop; never evict it to load a different model.
        if crate::audio::recording_commands::is_recording().await {
            return Err("Stop recording before loading a different Cohere model".into());
        }
        slot.take();
        crate::audio::common::unload_non_cohere_stt_engines().await;
        verify(m.clone()).await?;
        *slot = Some(Session::start(&m).await?);
    }
    Ok(Arc::new(CohereProvider { name: name.into() }))
}
#[derive(Deserialize)]
struct Output {
    text: String,
    words: Vec<OutputWord>,
}
#[derive(Deserialize)]
struct OutputWord {
    text: String,
    start: i64,
    end: i64,
}
fn convert(
    value: serde_json::Value,
    duration_ms: i64,
    words: bool,
) -> Result<TranscriptResult, String> {
    let output: Output = serde_json::from_value(value).map_err(|e| e.to_string())?;
    let mut timings = Vec::new();
    for w in output.words {
        if w.start < 0 || w.end < w.start || w.end > duration_ms + 100 {
            return Err("Cohere returned word times outside the audio chunk".into());
        }
        timings.push(WordTiming {
            word_id: uuid::Uuid::new_v4().to_string(),
            text: w.text,
            start_time: w.start.min(duration_ms),
            end_time: w.end.min(duration_ms),
        });
    }
    Ok(TranscriptResult {
        text: output.text,
        confidence: None,
        is_partial: false,
        words: words.then_some(timings),
    })
}
pub fn offset_words(words: &mut Option<Vec<WordTiming>>, start_seconds: f64) {
    if let Some(words) = words {
        let offset = (start_seconds * 1000.0).round() as i64;
        for w in words {
            w.start_time += offset;
            w.end_time += offset;
        }
    }
}
impl CohereProvider {
    /// Batch jobs explicitly choose timing capture; the display switch remains independent.
    pub async fn batch(
        &self,
        audio: Vec<Vec<f32>>,
        language: Option<String>,
        words: bool,
    ) -> Result<Vec<TranscriptResult>, String> {
        self.request(audio, language, words, None).await
    }
    pub async fn align(
        &self,
        audio: Vec<f32>,
        language: Option<String>,
        text: &str,
    ) -> Result<Vec<WordTiming>, String> {
        if text.is_empty() || text.len() > 65536 || text.contains('\0') {
            return Err("Alignment text must contain 1–65536 UTF-8 bytes without NUL".into());
        }
        let mut rows = self
            .request(vec![audio], language, true, Some(text))
            .await?;
        let row = rows.remove(0);
        if row.text != text {
            return Err("Cohere alignment changed the supplied transcript".into());
        }
        let words = row.words.unwrap_or_default();
        if !covers_text(text, &words) {
            return Err(
                "Cohere could not align every supplied word; existing transcript retained".into(),
            );
        }
        Ok(words)
    }
    async fn request(
        &self,
        audio: Vec<Vec<f32>>,
        language: Option<String>,
        words: bool,
        align: Option<&str>,
    ) -> Result<Vec<TranscriptResult>, String> {
        if audio.is_empty()
            || audio.len() > 2
            || audio
                .iter()
                .any(|a| a.len() < 320 || a.len() > 35 * 16000 || a.iter().any(|x| !x.is_finite()))
        {
            return Err("Cohere expects one or two finite 20ms–35s mono 16kHz windows".into());
        }
        validate_language(language.as_deref())?;
        let language = language
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or("auto");
        let _permit = REQUESTS
            .clone()
            .try_acquire_owned()
            .map_err(|_| "Cohere request queue is full")?;
        let mut slot = SESSION.lock().await;
        if !slot.as_ref().is_some_and(|s| s.name == self.name) {
            return Err("Cohere model is not loaded".into());
        }
        let needs_experiments = audio.len() > 1 || align.is_some() || audio[0].len() > 30 * 16000;
        if needs_experiments && !slot.as_ref().unwrap().experiments {
            return Err("This Cohere experiment requires the updated helper runtime; rebuild the app before using it".into());
        }
        // Own the child across every await: cancellation kills an interrupted
        // binary request. No partial response can enter the next operation.
        let mut session = slot.take().ok_or("Cohere model is not loaded")?;
        let mut request = Vec::new();
        if let Some(text) = align {
            request.extend_from_slice(
                format!("align {language} {} {}\n", audio[0].len(), text.len()).as_bytes(),
            );
            request.extend_from_slice(text.as_bytes());
            request.extend(audio[0].iter().flat_map(|v| v.to_le_bytes()));
        } else if audio.len() > 1 {
            request.extend_from_slice(
                format!("batch {language} {} {}\n", u8::from(words), audio.len()).as_bytes(),
            );
            for row in &audio {
                request.extend_from_slice(format!("{}\n", row.len()).as_bytes());
                request.extend(row.iter().flat_map(|v| v.to_le_bytes()));
            }
        } else {
            request.extend_from_slice(
                format!("{language} {} {}\n", u8::from(words), audio[0].len()).as_bytes(),
            );
            request.extend(audio[0].iter().flat_map(|v| v.to_le_bytes()));
        }
        let start = std::time::Instant::now();
        let work = async {
            session
                .input
                .write_all(&request)
                .await
                .map_err(|e| e.to_string())?;
            session.input.flush().await.map_err(|e| e.to_string())?;
            let value = session.response().await?;
            let values = if audio.len() > 1 {
                value
                    .get("results")
                    .and_then(|v| v.as_array())
                    .cloned()
                    .ok_or("Missing Cohere batch results")?
            } else {
                vec![value]
            };
            if values.len() != audio.len() {
                return Err("Cohere batch result count mismatch".into());
            }
            let backend = values[0]
                .get("backend")
                .and_then(|b| b.as_str())
                .map(str::to_owned);
            let rows = values
                .into_iter()
                .zip(&audio)
                .map(|(value, pcm)| convert(value, pcm.len() as i64 / 16, words))
                .collect::<Result<Vec<_>, _>>()?;
            Ok::<_, String>((rows, backend))
        };
        let result = tokio::time::timeout(Duration::from_secs(120), work)
            .await
            .unwrap_or_else(|_| Err("Cohere inference timed out".into()));
        let name = self.name.clone();
        let count = audio.iter().map(Vec::len).sum();
        let elapsed = start.elapsed().as_millis();
        let observed = result
            .as_ref()
            .ok()
            .and_then(|(_, backend)| backend.clone());
        let ok = result.is_ok();
        let failure=result.as_ref().err().cloned();
        let _ = tokio::task::spawn_blocking(move || {
            record_inference(&name, observed.as_deref(), count, elapsed, ok, failure.as_deref())
        })
        .await;
        match result {
            Ok((rows, _)) => {
                *slot = Some(session);
                Ok(rows)
            }
            Err(e) => {
                // Reap the failed GPU owner before a reload allocates its model.
                let _=tokio::time::timeout(Duration::from_secs(5),async {let _=session._child.kill().await;let _=session._child.wait().await;}).await;
                Err(e)
            },
        }
    }
}
/// Do not accept partial forced alignment as if it timed the complete transcript.
fn covers_text(text: &str, words: &[WordTiming]) -> bool {
    let mut cursor = 0;
    if words.is_empty() {
        return false;
    }
    for word in words {
        let token = word.text.trim();
        if token.is_empty() {
            return false;
        }
        let Some(relative) = text[cursor..].find(token) else {
            return false;
        };
        if text[cursor..cursor + relative]
            .chars()
            .any(char::is_alphanumeric)
        {
            return false;
        }
        cursor += relative + token.len();
    }
    !text[cursor..].chars().any(char::is_alphanumeric)
}
#[async_trait]
impl TranscriptionProvider for CohereProvider {
    async fn transcribe(
        &self,
        audio: Vec<f32>,
        language: Option<String>,
        _vocabulary: Option<&str>,
    ) -> Result<TranscriptResult, TranscriptionError> {
        // A residual VAD tail shorter than 100 ms cannot provide useful words
        // and can fail the encoder. Do not invalidate the live model for it.
        if audio.len()<1600 {return Err(TranscriptionError::AudioTooShort{samples:audio.len(),minimum:1600});}
        self.request(
            vec![audio],
            language,
            crate::audio::word_timestamps::enabled(),
            None,
        )
        .await
        .map(|mut rows| rows.remove(0))
        .map_err(TranscriptionError::EngineFailed)
    }
    fn supports_recovery(&self)->bool {true}
    async fn recover(&self)->Result<(),TranscriptionError>{
        let mut slot=SESSION.lock().await;
        if slot.as_ref().is_some_and(|s|s.name!=self.name){return Err(TranscriptionError::EngineFailed("Another model owns Cohere; refusing to replace it during recording".into()));}
        slot.take();
        let m=model(&self.name).map_err(TranscriptionError::EngineFailed)?;
        verify(m.clone()).await.map_err(TranscriptionError::EngineFailed)?;
        *slot=Some(Session::start(&m).await.map_err(TranscriptionError::EngineFailed)?);Ok(())
    }
    async fn is_model_loaded(&self) -> bool {
        SESSION
            .lock()
            .await
            .as_ref()
            .is_some_and(|s| s.name == self.name)
    }
    async fn get_current_model(&self) -> Option<String> {
        Some(self.name.clone())
    }
    fn provider_name(&self) -> &'static str {
        "Cohere Transcribe 2"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn supplied_transcripts_require_complete_alignment() {
        let w = |text: &str| WordTiming {
            word_id: "id".into(),
            text: text.into(),
            start_time: 0,
            end_time: 100,
        };
        assert!(covers_text(
            "  Hello, world!  ",
            &[w("Hello,"), w("world!")]
        ));
        assert!(covers_text("你好世界。", &[w("你好"), w("世界。")]));
        assert!(!covers_text(
            "Hello missing world",
            &[w("Hello"), w("world")]
        ));
        assert!(!covers_text("Hello world", &[w("Hello")]));
    }
    #[test]
    #[ignore = "Requires MEETILY_COHERE_REPLAY_AUDIO and MEETILY_COHERE_REPLAY_OUTPUT; writes private diagnostic PCM only to the supplied output folder"]
    fn native_decode_replay_fixture() {
        let path = std::env::var("MEETILY_COHERE_REPLAY_AUDIO").expect("audio fixture path");
        let output = std::path::PathBuf::from(
            std::env::var("MEETILY_COHERE_REPLAY_OUTPUT").expect("private output directory"),
        );
        std::fs::create_dir_all(&output).unwrap();
        let decoded =
            crate::audio::decoder::decode_audio_file(std::path::Path::new(&path)).unwrap();
        let pcm = decoded.to_whisper_format();
        let bytes: Vec<u8> = pcm.iter().flat_map(|v| v.to_le_bytes()).collect();
        std::fs::write(output.join("native.f32"), bytes).unwrap();
        let segments = crate::audio::vad::get_speech_chunks_with_limit_and_progress(
            &pcm,
            2000,
            0.50,
            0.35,
            Some(25000),
            |_, _| true,
        )
        .unwrap();
        let mut report = Vec::new();
        for (i, segment) in segments.iter().enumerate() {
            let start = (segment.start_timestamp_ms * 16.0).round() as usize;
            let end = start + segment.samples.len();
            let contiguous = pcm
                .get(start..end)
                .is_some_and(|v| v == segment.samples.as_slice());
            report.push(serde_json::json!({"index":i,"start":segment.start_timestamp_ms/1000.0,"end":segment.end_timestamp_ms/1000.0,"samples":segment.samples.len(),"contiguous":contiguous}));
            std::fs::write(
                output.join(format!("segment-{i}.f32")),
                segment
                    .samples
                    .iter()
                    .flat_map(|v| v.to_le_bytes())
                    .collect::<Vec<_>>(),
            )
            .unwrap();
        }
        std::fs::write(
            output.join("native-segments.json"),
            serde_json::to_vec_pretty(&report).unwrap(),
        )
        .unwrap();
        println!("Native replay: {:.3}s decoded, {:.3}s resampled, {} segments; {} exact timeline matches",decoded.duration_seconds,pcm.len() as f64/16000.0,segments.len(),report.iter().filter(|r|r["contiguous"]==true).count());
    }
    #[test]
    fn unsupported_language_and_translation_are_rejected_before_capture() {
        assert!(validate_language(None).is_ok());
        assert!(validate_language(Some("ja")).is_ok());
        assert!(validate_language(Some("auto-translate")).is_err());
        assert!(validate_language(Some("ru")).is_err());
    }
    #[tokio::test]
    async fn tiny_live_tail_never_touches_or_invalidates_a_helper(){
        let provider=CohereProvider{name:"cohere-transcribe-2.0-nano-Q8_0".into()};
        let result=provider.transcribe(vec![0.1;1360],None,None).await;
        assert!(matches!(result,Err(TranscriptionError::AudioTooShort{samples:1360,minimum:1600})));
    }
    #[tokio::test]
    #[ignore="Requires pinned local Cohere model/helper and an explicit private 16kHz speech WAV; read-only model fault injection"]
    async fn live_helper_exit_recovers_same_model_without_recording_restart(){
      let name=std::env::var("MEETILY_COHERE_RECOVERY_MODEL").unwrap();
      let fixture=std::env::var("MEETILY_COHERE_RECOVERY_AUDIO").unwrap();
      let (audio,rate)=crate::diarization::dsp::read_wav(std::path::Path::new(&fixture)).unwrap();assert_eq!(rate,16000);
      let provider=prepare(&name).await.unwrap();let old;
      {let mut slot=SESSION.lock().await;let session=slot.as_mut().unwrap();old=session._child.id();session._child.kill().await.unwrap();let _=session._child.wait().await;}
      assert!(provider.transcribe(audio.clone(),None,None).await.is_err());assert!(!provider.is_model_loaded().await);
      provider.recover().await.unwrap();assert!(provider.is_model_loaded().await);assert_eq!(provider.get_current_model().await.as_deref(),Some(name.as_str()));
      {let slot=SESSION.lock().await;assert_ne!(slot.as_ref().unwrap()._child.id(),old);}
      assert!(matches!(provider.transcribe(vec![0.1;1360],None,None).await,Err(TranscriptionError::AudioTooShort{..})));assert!(provider.is_model_loaded().await);
      let result=provider.transcribe(audio,None,None).await.unwrap();assert!(!result.text.trim().is_empty());unload().await;
    }
    #[test]
    fn catalog_is_pinned_and_contains_both_sizes() {
        assert_eq!(MODELS.len(), 12);
        for m in MODELS.iter() {
            assert_eq!(m.sha256.len(), 64);
            assert!(!m.url.contains("/main/"));
            assert!(!m.name.contains('/'));
        }
        assert!(model("../../private").is_err());
        for family in ["nano", "full"] {
            for q in ["Q4_K_M", "Q5_K_M", "Q6_K", "Q8_0", "F16", "BF16"] {
                assert!(MODELS.iter().any(|m| m.family == family && m.quant == q));
            }
        }
    }
    #[test]
    fn word_times_offset_once_and_bad_times_fail() {
        let mut r = convert(
            serde_json::json!({"text":"hello","words":[{"text":"hello","start":100,"end":500}]}),
            1000,
            true,
        )
        .unwrap();
        offset_words(&mut r.words, 65.25);
        let w = &r.words.unwrap()[0];
        assert_eq!((w.start_time, w.end_time), (65350, 65750));
        assert!(convert(
            serde_json::json!({"text":"x","words":[{"text":"x","start":-1,"end":500}]}),
            1000,
            true
        )
        .is_err());
    }
}

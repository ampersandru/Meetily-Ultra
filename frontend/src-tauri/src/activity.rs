//! Native-owned activity and cooperative control. Inference/transactions finish their
//! current safe step; checkpoints pause/cancel between steps, never by dropping a writer.
use serde::Serialize;
use std::collections::HashMap;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex, OnceLock,
};
use tauri::State;
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub id: String,
    pub label: String,
    pub stage: String,
    pub status: String,
    pub progress: Option<f64>,
}
#[derive(Default)]
struct Control {
    paused: AtomicBool,
    cancelled: AtomicBool,
}
static JOBS: OnceLock<Mutex<Vec<Entry>>> = OnceLock::new();
static CONTROLS: OnceLock<Mutex<HashMap<String, Arc<Control>>>> = OnceLock::new();
fn jobs() -> &'static Mutex<Vec<Entry>> {
    JOBS.get_or_init(|| Mutex::new(vec![]))
}
fn control(id: &str) -> Arc<Control> {
    CONTROLS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap()
        .entry(id.into())
        .or_default()
        .clone()
}
tokio::task_local! {static CURRENT:String;}
pub struct Guard {
    id: String,
    owned: bool,
}
pub fn start(label: impl Into<String>) -> Guard {
    let label = label.into();
    if let Ok(id) = CURRENT.try_with(Clone::clone) {
        let guard = Guard { id, owned: false };
        guard.stage(label);
        return guard;
    }
    start_id(uuid::Uuid::new_v4().to_string(), label)
}
fn start_id(id: String, label: String) -> Guard {
    let mut rows = jobs().lock().unwrap();
    rows.retain(|e| e.id != id);
    if rows.len() >= 500 {
        if let Some(i) = rows.iter().position(|e| !active(&e.status)) {
            let old = rows.remove(i);
            if let Some(c) = CONTROLS.get() {
                c.lock().unwrap().remove(&old.id);
            }
        }
    }
    rows.push(Entry {
        id: id.clone(),
        label,
        stage: "Queued".into(),
        status: "queued".into(),
        progress: None,
    });
    Guard { id, owned: true }
}
fn active(status: &str) -> bool {
    [
        "running",
        "queued",
        "paused",
        "pause_requested",
        "cancelling",
    ]
    .contains(&status)
}
impl Guard {
    pub fn stage(&self, stage: impl Into<String>) {
        if let Some(e) = jobs().lock().unwrap().iter_mut().find(|e| e.id == self.id) {
            e.stage = stage.into();
        }
    }
    pub fn progress(&self, percent: f64) {
        if let Some(e) = jobs().lock().unwrap().iter_mut().find(|e| e.id == self.id) {
            e.progress = Some(percent.clamp(0., 100.));
        }
    }
    pub fn fail(&self, error: impl Into<String>) {
        if let Some(e) = jobs().lock().unwrap().iter_mut().find(|e| e.id == self.id) {
            e.status = if control(&self.id).cancelled.load(Ordering::SeqCst) {
                "cancelled"
            } else {
                "failed"
            }
            .into();
            e.stage = error.into();
        }
    }
}
impl Drop for Guard {
    fn drop(&mut self) {
        if !self.owned {
            return;
        }
        if let Some(e) = jobs().lock().unwrap().iter_mut().find(|e| e.id == self.id) {
            if active(&e.status) {
                let cancelled = control(&self.id).cancelled.load(Ordering::SeqCst);
                e.status = if cancelled { "cancelled" } else { "completed" }.into();
                e.stage = if cancelled {
                    "Cancelled after current step"
                } else {
                    "Finished"
                }
                .into();
                if !cancelled {
                    e.progress = Some(100.);
                }
            }
        }
    }
}
pub fn busy() -> bool {
    jobs().lock().unwrap().iter().any(|e| active(&e.status))
}
pub fn paused(id: &str) -> bool {
    control(id).paused.load(Ordering::SeqCst)
}
pub fn cancelled(id: &str) -> bool {
    control(id).cancelled.load(Ordering::SeqCst)
}
pub async fn checkpoint() -> anyhow::Result<()> {
    let Ok(id) = CURRENT.try_with(Clone::clone) else {
        return Ok(());
    };
    let c = control(&id);
    loop {
        if c.cancelled.load(Ordering::SeqCst) {
            anyhow::bail!("Cancelled by user");
        }
        if !c.paused.load(Ordering::SeqCst) {
            if let Some(e) = jobs().lock().unwrap().iter_mut().find(|e| e.id == id) {
                e.status = "running".into();
            }
            return Ok(());
        }
        if let Some(e) = jobs().lock().unwrap().iter_mut().find(|e| e.id == id) {
            e.status = "paused".into();
        }
        tokio::time::sleep(std::time::Duration::from_millis(150)).await;
    }
}
pub fn report(stage: impl Into<String>, percent: Option<f64>) {
    if let Ok(id) = CURRENT.try_with(Clone::clone) {
        let g = Guard { id, owned: false };
        g.stage(stage);
        if let Some(p) = percent {
            g.progress(p);
        }
    }
}
pub trait ControlError: std::fmt::Display {
    fn cancelled() -> Self;
}
impl ControlError for String {
    fn cancelled() -> Self {
        "Cancelled by user".into()
    }
}
impl ControlError for anyhow::Error {
    fn cancelled() -> Self {
        anyhow::anyhow!("Cancelled by user")
    }
}
pub async fn track<T, E: ControlError>(
    label: impl Into<String>,
    future: impl std::future::Future<Output = Result<T, E>>,
) -> Result<T, E> {
    track_id(uuid::Uuid::new_v4().to_string(), label, future).await
}
pub async fn track_id<T, E: ControlError>(
    id: String,
    label: impl Into<String>,
    future: impl std::future::Future<Output = Result<T, E>>,
) -> Result<T, E> {
    if CURRENT.try_with(|_| ()).is_ok() {
        checkpoint().await.map_err(|_| E::cancelled())?;
        return future.await;
    }
    let guard = start_id(id.clone(), label.into());
    let result = CURRENT
        .scope(id, async {
            checkpoint().await.map_err(|_| E::cancelled())?;
            let result = future.await;
            if cancel_requested() && result.is_ok() {
                Err(E::cancelled())
            } else {
                result
            }
        })
        .await;
    if let Err(e) = &result {
        guard.fail(e.to_string());
    }
    result
}
#[tauri::command]
pub async fn get_background_activity(
    state: State<'_, crate::state::AppState>,
) -> Result<Vec<Entry>, String> {
    let mut rows = jobs().lock().unwrap().clone();
    let imports:Vec<(i64,String,String)>=sqlx::query_as("SELECT id,title,status FROM file_import_queue WHERE status IN ('queued','paused','running') ORDER BY id LIMIT 500").fetch_all(state.db_manager.pool()).await.map_err(|e|e.to_string())?;
    for (id, title, status) in imports {
        let id = format!("import:{id}");
        if !rows.iter().any(|e| e.id == id) {
            rows.push(Entry {
                id,
                label: format!("Import: {title}"),
                stage: status.clone(),
                status,
                progress: None,
            });
        }
    }
    for item in crate::meeting_batch::get_meeting_batch_status().entries {
        let id = format!("batch:{}", item.meeting_id);
        if item.stage == "queued" && !rows.iter().any(|e| e.id == id) {
            let status = if cancelled(&id) {
                "cancelled"
            } else if paused(&id) {
                "paused"
            } else {
                "queued"
            };
            rows.push(Entry {
                id,
                label: format!("Batch: {}", item.meeting_id),
                stage: status.into(),
                status: status.into(),
                progress: None,
            });
        }
    }
    Ok(rows)
}
#[tauri::command]
pub fn clear_background_activity() {
    jobs().lock().unwrap().retain(|e| active(&e.status));
}
#[tauri::command]
pub async fn control_background_activity(
    app: tauri::AppHandle,
    state: State<'_, crate::state::AppState>,
    id: Option<String>,
    action: String,
) -> Result<(), String> {
    if !["pause", "resume", "cancel"].contains(&action.as_str()) {
        return Err("Unknown activity action".into());
    }
    let rows = get_background_activity(state.clone()).await?;
    let labels: HashMap<String, String> = rows
        .iter()
        .map(|e| (e.id.clone(), e.label.clone()))
        .collect();
    let ids: Vec<String> = if let Some(id) = id {
        if !rows.iter().any(|e| e.id == id && active(&e.status)) {
            return Ok(());
        }
        vec![id]
    } else {
        rows.into_iter()
            .filter(|e| active(&e.status))
            .map(|e| e.id)
            .collect()
    };
    let resume_imports = action == "resume" && ids.iter().any(|id| id.starts_with("import:"));
    for id in ids {
        if action == "cancel" {
            let label = labels.get(&id).map(String::as_str).unwrap_or("");
            if let Some(meeting) = label
                .strip_prefix("AI summary: ")
                .or_else(|| label.strip_prefix("Batch: "))
            {
                crate::summary::service::SummaryService::cancel_summary(meeting);
            }
            if let Some(meeting) = label
                .strip_prefix("Post-call transcription: ")
                .or_else(|| label.strip_prefix("Batch: "))
            {
                let _ = crate::audio::retranscription::cancel_retranscription_command(Some(
                    meeting.into(),
                ))
                .await;
            }
            crate::audio::import::cancel_import_for_activity(&id);
            if let Some(model) = label.strip_prefix("Downloading Whisper: ") {
                let _ =
                    crate::whisper_engine::commands::whisper_cancel_download(model.into()).await;
            }
            if let Some(model) = label.strip_prefix("Downloading Parakeet: ") {
                let _ = crate::parakeet_engine::commands::parakeet_cancel_download(
                    app.clone(),
                    model.into(),
                )
                .await;
            }
        }

        let c = control(&id);
        match action.as_str() {
            "pause" => c.paused.store(true, Ordering::SeqCst),
            "resume" => c.paused.store(false, Ordering::SeqCst),
            _ => c.cancelled.store(true, Ordering::SeqCst),
        }
        if let Some(e) = jobs().lock().unwrap().iter_mut().find(|e| e.id == id) {
            e.status = match action.as_str() {
                "pause" => "pause_requested",
                "resume" => "running",
                _ => "cancelling",
            }
            .into();
        }
        if let Some(number) = id
            .strip_prefix("import:")
            .and_then(|s| s.parse::<i64>().ok())
        {
            let (old, new) = match action.as_str() {
                "pause" => ("queued", "paused"),
                "resume" => ("paused", "queued"),
                _ => ("queued", "cancelled"),
            };
            sqlx::query("UPDATE file_import_queue SET status=? WHERE id=? AND status=?")
                .bind(new)
                .bind(number)
                .bind(old)
                .execute(state.db_manager.pool())
                .await
                .map_err(|e| e.to_string())?;
            if action == "cancel" {
                sqlx::query("UPDATE file_import_queue SET status='cancelled' WHERE id=? AND status='paused'").bind(number).execute(state.db_manager.pool()).await.map_err(|e|e.to_string())?;
            }
        }
    }
    if resume_imports && !crate::import_queue::is_running() {
        crate::import_queue::start_import_queue(app, vec![], Default::default(), false).await?;
    }
    Ok(())
}

pub fn pause_requested() -> bool {
    CURRENT.try_with(|id| paused(id)).unwrap_or(false)
}
pub fn cancel_requested() -> bool {
    CURRENT.try_with(|id| cancelled(id)).unwrap_or(false)
}

pub fn reset(id: &str) {
    jobs()
        .lock()
        .unwrap()
        .retain(|e| e.id != id || active(&e.status));
    if let Some(map) = CONTROLS.get() {
        map.lock().unwrap().remove(id);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn nested_workers_share_one_row_and_progress() {
        let id = uuid::Uuid::new_v4().to_string();
        let testid = id.clone();
        let result: Result<(), String> = track_id(id, "Parent", async {
            let stage = start("Frame sampling");
            stage.progress(40.);
            track("Nested", async {
                let rows = jobs().lock().unwrap();
                let row = rows.iter().find(|e| e.id == testid).unwrap();
                assert_eq!(row.label, "Parent");
                assert_eq!(row.progress, Some(40.));
                assert_eq!(rows.iter().filter(|e| e.label == "Nested").count(), 0);
                Ok(())
            })
            .await
        })
        .await;
        assert!(result.is_ok());
    }
    #[tokio::test]
    async fn queued_pause_and_cancel_prevent_work_from_starting() {
        let id = uuid::Uuid::new_v4().to_string();
        let c = control(&id);
        c.paused.store(true, Ordering::SeqCst);
        let began = Arc::new(AtomicBool::new(false));
        let flag = began.clone();
        let task = tokio::spawn(async move {
            track_id(id, "Paused fixture", async {
                flag.store(true, Ordering::SeqCst);
                Ok::<_, String>(())
            })
            .await
        });
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        assert!(!began.load(Ordering::SeqCst));
        c.cancelled.store(true, Ordering::SeqCst);
        assert!(task.await.unwrap().unwrap_err().contains("Cancelled"));
        assert!(!began.load(Ordering::SeqCst));
    }
    #[tokio::test]
    async fn resume_releases_a_paused_checkpoint() {
        let id = uuid::Uuid::new_v4().to_string();
        let c = control(&id);
        c.paused.store(true, Ordering::SeqCst);
        let task = tokio::spawn(async move {
            track_id(id, "Resume fixture", async { Ok::<_, String>(17) }).await
        });
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        c.paused.store(false, Ordering::SeqCst);
        assert_eq!(task.await.unwrap().unwrap(), 17);
    }
}

pub fn current_id() -> Option<String> {
    CURRENT.try_with(Clone::clone).ok()
}

//! Process-wide status ownership. A bounded history survives route changes, not app restarts.
use serde::Serialize;
use std::sync::{Mutex, OnceLock};
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub id: String,
    pub label: String,
    pub stage: String,
    pub status: String,
}
static JOBS: OnceLock<Mutex<Vec<Entry>>> = OnceLock::new();
fn jobs() -> &'static Mutex<Vec<Entry>> {
    JOBS.get_or_init(|| Mutex::new(vec![]))
}
pub struct Guard(String);
pub fn start(label: impl Into<String>) -> Guard {
    let id = uuid::Uuid::new_v4().to_string();
    let mut entries = jobs().lock().unwrap();
    if entries.len() >= 200 {
        if let Some(i) = entries.iter().position(|x| x.status != "running") {
            entries.remove(i);
        } else {
            return Guard(String::new());
        }
    }
    entries.push(Entry {
        id: id.clone(),
        label: label.into(),
        stage: "Starting".into(),
        status: "running".into(),
    });
    Guard(id)
}
impl Guard {
    pub fn stage(&self, stage: impl Into<String>) {
        if let Some(e) = jobs().lock().unwrap().iter_mut().find(|e| e.id == self.0) {
            e.stage = stage.into();
        }
    }
    pub fn fail(&self, error: impl Into<String>) {
        if let Some(e) = jobs().lock().unwrap().iter_mut().find(|e| e.id == self.0) {
            e.status = "failed".into();
            e.stage = error.into();
        }
    }
}
impl Drop for Guard {
    fn drop(&mut self) {
        if let Some(e) = jobs().lock().unwrap().iter_mut().find(|e| e.id == self.0) {
            if e.status == "running" {
                e.status = "completed".into();
                e.stage = "Finished".into();
            }
        }
    }
}
pub fn busy() -> bool {
    jobs().lock().unwrap().iter().any(|e| e.status == "running")
}
#[tauri::command]
pub fn get_background_activity() -> Vec<Entry> {
    jobs().lock().unwrap().clone()
}
#[tauri::command]
pub fn clear_background_activity() {
    jobs().lock().unwrap().retain(|e| e.status == "running");
}

pub async fn track<T, E: std::fmt::Display>(
    label: impl Into<String>,
    future: impl std::future::Future<Output = Result<T, E>>,
) -> Result<T, E> {
    let guard = start(label);
    let result = future.await;
    if let Err(e) = &result {
        guard.fail(e.to_string());
    }
    result
}

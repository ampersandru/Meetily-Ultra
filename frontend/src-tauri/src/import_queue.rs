//! Durable file queue. One native task awaits each guarded import; closing the UI
//! does not cancel it. Restarted active entries require an explicit retry.
use crate::{audio::import, database::repositories::setting::SettingsRepository, state::AppState};
use serde::{Deserialize, Serialize};
use std::sync::{Mutex, OnceLock};
use tauri::{AppHandle, Manager, Runtime, State};
use tauri_plugin_dialog::DialogExt;
#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Options {
    pub language: Option<String>,
    pub model: Option<String>,
    pub provider: Option<String>,
    pub diarize: bool,
    pub diarization_engine: Option<String>,
    pub num_speakers: Option<usize>,
}
#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub id: i64,
    pub path: String,
    pub title: String,
    pub status: String,
    pub meeting_id: Option<String>,
    pub error: Option<String>,
}
#[derive(Default)]
struct Owner {
    running: bool,
    stop: bool,
}
static OWNER: OnceLock<Mutex<Owner>> = OnceLock::new();
pub(crate) fn is_running() -> bool {
    owner().lock().unwrap().running
}
fn owner() -> &'static Mutex<Owner> {
    OWNER.get_or_init(|| Mutex::new(Owner::default()))
}
struct Guard;
impl Drop for Guard {
    fn drop(&mut self) {
        owner().lock().unwrap().running = false;
    }
}
#[tauri::command]
pub async fn select_import_files<R: Runtime>(app: AppHandle<R>) -> Result<Vec<String>, String> {
    tokio::task::spawn_blocking(move || {
        app.dialog()
            .file()
            .add_filter("Audio / video", crate::audio::constants::AUDIO_EXTENSIONS)
            .blocking_pick_files()
            .unwrap_or_default()
            .into_iter()
            .map(|p| p.to_string())
            .collect()
    })
    .await
    .map_err(|e| e.to_string())
}
#[tauri::command]
pub async fn get_import_queue(state: State<'_, AppState>) -> Result<Vec<Entry>, String> {
    let pool = state.db_manager.pool();
    let mut rows:Vec<Entry>=sqlx::query_as("SELECT id,path,title,status,meeting_id,error FROM file_import_queue ORDER BY id DESC LIMIT 1000").fetch_all(pool).await.map_err(|e|e.to_string())?;
    if !owner().lock().unwrap().running {
        for row in &mut rows {
            if row.status == "running" {
                row.status = "interrupted".into();
                row.error = Some(
                    "Application closed during import. Check meetings before retrying.".into(),
                );
            }
        }
    }
    Ok(rows)
}
#[tauri::command]
pub fn cancel_import_queue() {
    owner().lock().unwrap().stop = true;
}
#[tauri::command]
pub async fn start_import_queue<R: Runtime>(
    app: AppHandle<R>,
    paths: Vec<String>,
    mut options: Options,
    retry: bool,
) -> Result<(), String> {
    if paths.len() > 100 {
        return Err("Choose at most 100 files".into());
    }
    if crate::audio::recording_commands::is_recording().await || import::is_import_in_progress() {
        return Err("Wait for recording or the current import to finish".into());
    }
    {
        let mut o = owner().lock().unwrap();
        if o.running {
            return Err("An import queue is already running".into());
        }
        o.running = true;
        o.stop = false;
    }
    let guard = Guard;
    let state = app.state::<AppState>();
    let pool = state.db_manager.pool();
    if options.provider.is_none() && !paths.is_empty() {
        let c = SettingsRepository::get_transcript_config(pool)
            .await
            .map_err(|e| e.to_string())?
            .ok_or("Choose a transcription model")?;
        options.provider = Some(c.provider);
        options.model = Some(c.model);
    }
    if options.diarization_engine.is_none() {
        options.diarization_engine = Some(crate::diarization::get_active_engine());
    }
    let raw = serde_json::to_string(&options).map_err(|e| e.to_string())?;
    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;
    recover(&mut tx, retry).await.map_err(|e| e.to_string())?;
    let pending: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM file_import_queue WHERE status='queued'")
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
    if pending + paths.len() as i64 > 500 {
        return Err("The queue supports at most 500 pending files".into());
    }
    sqlx::query("DELETE FROM file_import_queue WHERE status!='queued' AND id NOT IN (SELECT id FROM file_import_queue WHERE status!='queued' ORDER BY id DESC LIMIT 500)").execute(&mut *tx).await.map_err(|e|e.to_string())?;
    let mut seen = std::collections::HashSet::new();
    for path in paths {
        let p = std::path::PathBuf::from(&path)
            .canonicalize()
            .map_err(|e| e.to_string())?;
        if !p.is_file()
            || !crate::audio::constants::AUDIO_EXTENSIONS.iter().any(|ext| {
                p.extension()
                    .and_then(|s| s.to_str())
                    .is_some_and(|s| s.eq_ignore_ascii_case(ext))
            })
        {
            return Err("Select supported audio/video files".into());
        }
        let path = p.to_string_lossy().into_owned();
        if !seen.insert(path.clone()) {
            continue;
        }
        let title = p
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        sqlx::query("INSERT INTO file_import_queue(path,title,options) VALUES(?,?,?)")
            .bind(path)
            .bind(title)
            .bind(&raw)
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
    }
    tx.commit().await.map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn(async move {
        let _guard = guard;
        let state = app.state::<AppState>();
        let pool = state.db_manager.pool();
        loop {
            if owner().lock().unwrap().stop
                || crate::audio::recording_commands::is_recording().await
            {
                let _ = sqlx::query(
                    "UPDATE file_import_queue SET status='cancelled' WHERE status='queued'",
                )
                .execute(pool)
                .await;
                break;
            }
            let next=sqlx::query_as::<_,(i64,String,String,String)>("SELECT id,path,title,options FROM file_import_queue WHERE status='queued' ORDER BY id LIMIT 1").fetch_optional(pool).await;
            let Ok(Some((id, path, title, raw))) = next else {
                break;
            };
            let Ok(options) = serde_json::from_str::<Options>(&raw) else {
                let _=sqlx::query("UPDATE file_import_queue SET status='failed',error='Invalid saved options' WHERE id=?").bind(id).execute(pool).await;
                continue;
            };
            if sqlx::query("UPDATE file_import_queue SET status='running' WHERE id=?")
                .bind(id)
                .execute(pool)
                .await
                .is_err()
            {
                break;
            }
            let result = import::start_queued_import(
                app.clone(),
                path,
                title,
                options.language,
                options.model,
                options.provider,
                Some(options.diarize),
                options.diarization_engine,
                options.num_speakers,
            )
            .await;
            let (status, meeting, error) = match result {
                Ok(r) => ("completed", Some(r.meeting_id), None),
                Err(e) => ("failed", None, Some(e.to_string())),
            };
            if sqlx::query("UPDATE file_import_queue SET status=?,meeting_id=?,error=? WHERE id=?")
                .bind(status)
                .bind(meeting)
                .bind(error)
                .bind(id)
                .execute(pool)
                .await
                .is_err()
            {
                break;
            }
        }
    });
    Ok(())
}

async fn recover(c: &mut sqlx::SqliteConnection, retry: bool) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE file_import_queue SET status='interrupted',error='Application closed during import. Check meetings before retrying.' WHERE status='running'").execute(&mut *c).await?;
    if retry {
        sqlx::query("UPDATE file_import_queue SET status='queued',error=NULL WHERE status IN ('failed','interrupted','cancelled')").execute(c).await?;
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn restart_and_retry_preserve_completed_jobs_and_saved_model_options() {
        let p = sqlx::SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::raw_sql("CREATE TABLE meetings(id TEXT PRIMARY KEY);")
            .execute(&p)
            .await
            .unwrap();
        sqlx::raw_sql(include_str!(
            "../migrations/20261211000000_transcript_workspace.sql"
        ))
        .execute(&p)
        .await
        .unwrap();
        for status in ["completed", "failed", "running", "cancelled", "queued"] {
            sqlx::query("INSERT INTO file_import_queue(path,title,options,status) VALUES('fixture.wav','Fixture',?,?)").bind(r#"{"provider":"cohere","model":"nano-Q8_0","diarize":false}"#).bind(status).execute(&p).await.unwrap();
        }
        let mut c = p.acquire().await.unwrap();
        recover(&mut c, false).await.unwrap();
        let statuses: Vec<String> =
            sqlx::query_scalar("SELECT status FROM file_import_queue ORDER BY id")
                .fetch_all(&mut *c)
                .await
                .unwrap();
        assert_eq!(
            statuses,
            ["completed", "failed", "interrupted", "cancelled", "queued"]
        );
        recover(&mut c, true).await.unwrap();
        let statuses: Vec<String> =
            sqlx::query_scalar("SELECT status FROM file_import_queue ORDER BY id")
                .fetch_all(&mut *c)
                .await
                .unwrap();
        assert_eq!(
            statuses,
            ["completed", "queued", "queued", "queued", "queued"]
        );
        let raw: String = sqlx::query_scalar("SELECT options FROM file_import_queue WHERE id=3")
            .fetch_one(&mut *c)
            .await
            .unwrap();
        let o: Options = serde_json::from_str(&raw).unwrap();
        assert_eq!(o.model.as_deref(), Some("nano-Q8_0"));
        assert_eq!(o.provider.as_deref(), Some("cohere"));
    }
}

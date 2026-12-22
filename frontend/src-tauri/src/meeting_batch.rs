//! One native-owned queue survives route/dialog changes. Existing guarded operations
//! own audio/model work; a failed stage stops that meeting, then advances the queue.
use crate::database::repositories::setting::SettingsRepository;
use crate::state::AppState;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use std::sync::{Mutex, OnceLock};
use tauri::{AppHandle, Manager, Runtime};

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct BatchOptions {
    pub transcribe: bool,
    pub speakers: bool,
    pub summary: bool,
    #[serde(default)]
    pub reindex: bool,
    #[serde(default)]
    pub compress: bool,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchEntry {
    pub meeting_id: String,
    pub stage: String,
    pub error: Option<String>,
}
#[derive(Clone, Debug, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct BatchStatus {
    pub running: bool,
    pub entries: Vec<BatchEntry>,
    pub options: BatchOptions,
}
static JOB: OnceLock<Mutex<BatchStatus>> = OnceLock::new();
struct RunningGuard;
impl Drop for RunningGuard {
    fn drop(&mut self) {
        let mut state = job().lock().unwrap();
        state.running = false;
        for row in &mut state.entries {
            if row.stage != "completed" && row.stage != "failed" && row.stage!="cancelled" {
                row.stage = "interrupted".into();
            }
        }
    }
}
fn job() -> &'static Mutex<BatchStatus> {
    JOB.get_or_init(|| Mutex::new(BatchStatus::default()))
}
fn stage(id: &str, value: &str, error: Option<String>) {
    if let Some(row) = job()
        .lock()
        .unwrap()
        .entries
        .iter_mut()
        .find(|r| r.meeting_id == id)
    {
        row.stage = value.into();
        row.error = error;
    }
}
fn validate(ids: &mut Vec<String>, options: &BatchOptions) -> Result<(), String> {
    let mut seen = std::collections::HashSet::new();
    ids.retain(|id| seen.insert(id.clone()));
    if ids.is_empty() || ids.len() > 500 {
        return Err("Select between 1 and 500 meetings".into());
    }
    if !options.transcribe && !options.speakers && !options.summary && !options.reindex && !options.compress {
        return Err("Choose at least one batch action".into());
    }
    Ok(())
}
#[tauri::command]
pub fn get_meeting_batch_status() -> BatchStatus {
    job().lock().unwrap().clone()
}
#[tauri::command]
pub fn clear_completed_batch_entries() {
    job().lock().unwrap().entries.retain(|row|row.stage!="completed");
}
#[tauri::command]
pub async fn start_meeting_batch<R: Runtime>(
    app: AppHandle<R>,
    mut meeting_ids: Vec<String>,
    options: BatchOptions,
) -> Result<(), String> {
    validate(&mut meeting_ids, &options)?;
    if crate::audio::recording_commands::is_recording().await {
        return Err("Stop recording before running batch actions".into());
    }
    {
        let mut current = job().lock().unwrap();
        if current.running {
            return Err("A meeting batch is already running".into());
        }
        *current = BatchStatus {
            running: true,
            options: options.clone(),
            entries: meeting_ids
                .iter()
                .map(|id| BatchEntry {
                    meeting_id: id.clone(),
                    stage: "queued".into(),
                    error: None,
                })
                .collect(),
        };
    }
    for id in &meeting_ids {crate::activity::reset(&format!("batch:{id}"));}
    tauri::async_runtime::spawn(async move {
        let _running_guard = RunningGuard;
        let mut pending=meeting_ids;
        while !pending.is_empty(){
            let next=pending.iter().position(|id|!crate::activity::paused(&format!("batch:{id}"))||crate::activity::cancelled(&format!("batch:{id}")));
            let Some(index)=next else{tokio::time::sleep(std::time::Duration::from_millis(200)).await;continue;};
            let id=pending.remove(index);
            let result=crate::activity::track_id(format!("batch:{id}"),format!("Batch: {id}"),run_meeting(&app,&id,&options)).await;
            match result{Ok(())=>stage(&id,"completed",None),Err(error)=>stage(&id,if error.contains("Cancelled by user"){"cancelled"}else{"failed"},Some(error))}
        }
    });
    Ok(())
}
pub(crate) async fn run_meeting<R: Runtime>(
    app: &AppHandle<R>,
    id: &str,
    options: &BatchOptions,
) -> Result<(), String> {
    if crate::audio::recording_commands::is_recording().await {
        return Err("Recording started; meeting was not processed".into());
    }
    let state = app.state::<AppState>();
    let pool = state.db_manager.pool();
    let folder: Option<Option<String>> =
        sqlx::query_scalar("SELECT folder_path FROM meetings WHERE id=?")
            .bind(id)
            .fetch_optional(pool)
            .await
            .map_err(|e| e.to_string())?;
    let folder = folder
        .ok_or("Meeting no longer exists")?
        .unwrap_or_default();
    crate::activity::checkpoint().await.map_err(|e|e.to_string())?;
    if options.transcribe {
        stage(id, "transcribing", None);
        let post = SettingsRepository::get_post_call_transcript_config(pool)
            .await
            .map_err(|e| e.to_string())?;
        let (provider, model) = match post {
            Some((provider, model)) if provider != "live" => (provider, model),
            _ => {
                let config = SettingsRepository::get_transcript_config(pool)
                    .await
                    .map_err(|e| e.to_string())?
                    .ok_or("Select a transcription model in settings")?;
                (config.provider, config.model)
            }
        };
        if folder.is_empty() {
            return Err("Meeting has no recording folder".into());
        }
        crate::audio::retranscription::retranscribe_for_batch(
            app.clone(),
            id.into(),
            folder.clone(),
            provider,
            model,
        )
        .await?;
    }
    crate::activity::checkpoint().await.map_err(|e|e.to_string())?;
    if options.speakers {
        stage(id, "identifying speakers", None);
        let engine = crate::diarization::get_active_engine();
        if !crate::diarization::models_available_for_engine(&engine) {
            return Err(format!(
                "The selected {} speaker model is not installed",
                engine
            ));
        }
        crate::diarization::diarize_meeting(
            app.clone(),
            app.state::<AppState>(),
            id.into(),
            None,
            None,
            None,
            Some(engine),
        )
        .await?;
    }
    crate::activity::checkpoint().await.map_err(|e|e.to_string())?;
    if options.summary {
        stage(id, "generating summary", None);
        let model = SettingsRepository::get_model_config(pool)
            .await
            .map_err(|e| e.to_string())?
            .ok_or("Select a summary model in settings")?;
        let rows = sqlx::query(
            "SELECT transcript,speaker FROM transcripts WHERE meeting_id=? ORDER BY COALESCE(audio_start_time,1e30),timestamp,id",
        )
        .bind(id)
        .fetch_all(pool)
        .await
        .map_err(|e| e.to_string())?;
        let text = rows
            .iter()
            .map(|r| {
                let t: String = r.get("transcript");
                let s: Option<String> = r.get("speaker");
                match s {
                    Some(s) => format!("{}: {}", s, t),
                    None => t,
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        if text.trim().is_empty() {
            return Err("Meeting has no transcript to summarize".into());
        }
        let language = if !folder.is_empty() {
            crate::summary::metadata::read_summary_language_from_metadata(std::path::Path::new(
                &folder,
            ))
            .map_err(|e| e.to_string())?
        } else {
            None
        };
        crate::summary::commands::api_process_transcript(
            app.clone(),
            app.state::<AppState>(),
            text,
            model.provider,
            model.model,
            Some(id.into()),
            None,
            None,
            None,
            Some("standard_meeting".into()),
            language,
            None,
        )
        .await?;
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(7200);
        loop {
            let row =
                sqlx::query("SELECT status,result,error FROM summary_processes WHERE meeting_id=?")
                    .bind(id)
                    .fetch_one(pool)
                    .await
                    .map_err(|e| e.to_string())?;
            let status: String = row.get("status");
            if status.eq_ignore_ascii_case("completed") {
                stage(id, "recreating action items", None);
                let result: Option<String> = row.get("result");
                crate::summary::batch_actions::sync(pool, id, &result.unwrap_or_default()).await?;
                break;
            }
            if ["failed", "error", "cancelled"].contains(&status.to_lowercase().as_str()) {
                return Err(row.get::<Option<String>, _>("error").unwrap_or(status));
            }
            if tokio::time::Instant::now() > deadline {
                crate::summary::service::SummaryService::cancel_summary(id);
                return Err("Summary exceeded the two-hour batch limit".into());
            }
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        }
    }
    crate::activity::checkpoint().await.map_err(|e|e.to_string())?;
    if options.reindex {
        stage(id, "indexing for search", None);
        let settings = crate::embeddings::config::load_settings(pool).await.map_err(|e| e.to_string())?;
        crate::embeddings::indexer::index_meeting(pool, &settings, id).await.map_err(|e| e.to_string())?;
    }
    if options.compress {stage(id,"queuing audio compression",None);crate::audio_compression::admit(pool,id,true).await?;}
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reindex_can_run_alone_and_old_clients_remain_compatible() {
        let old: BatchOptions = serde_json::from_str(r#"{"transcribe":false,"speakers":true,"summary":false}"#).unwrap();
        assert!(!old.reindex);
        assert!(validate(&mut vec!["a".into()], &BatchOptions { reindex:true, ..Default::default() }).is_ok());
    }
    #[test]
    fn batch_requires_work_and_deduplicates_meetings() {
        let mut ids = vec!["a".into(), "a".into()];
        assert!(validate(
            &mut ids,
            &BatchOptions {
                transcribe: false,
                speakers: false,
                summary: false,
                reindex: false,
                compress: false
            }
        )
        .is_err());
        assert!(validate(
            &mut ids,
            &BatchOptions {
                transcribe: true,
                speakers: false,
                summary: false,
                reindex: false,
                compress: false
            }
        )
        .is_ok());
        assert_eq!(ids, vec!["a"]);
        assert!(validate(
            &mut vec![],
            &BatchOptions {
                transcribe: true,
                speakers: false,
                summary: false,
                reindex: false,
                compress: false
            }
        )
        .is_err());
    }
}

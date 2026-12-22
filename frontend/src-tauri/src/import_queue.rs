//! Native serial importer. Admission/empty-queue shutdown share one mutex so appends
//! cannot be stranded while a worker exits. Inference never holds that mutex.
use crate::{audio::import, database::repositories::setting::SettingsRepository, state::AppState};
use serde::{Deserialize, Serialize};
use std::sync::{Mutex, OnceLock};
use tauri::{AppHandle, Emitter, Manager, Runtime, State};
use tauri_plugin_dialog::DialogExt;
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct Options {
    pub language: Option<String>,
    pub model: Option<String>,
    pub provider: Option<String>,
    pub diarize: bool,
    pub diarization_engine: Option<String>,
    pub num_speakers: Option<usize>,
    pub summary: bool,
    pub reindex: bool,
    pub index_video_frames: bool,
    pub use_file_date: bool,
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
static ADMISSION: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
fn owner() -> &'static Mutex<Owner> {
    OWNER.get_or_init(|| Mutex::new(Owner::default()))
}
pub(crate) fn is_running() -> bool {
    owner().lock().unwrap().running
}
struct Guard;
impl Drop for Guard {
    fn drop(&mut self) {
        owner().lock().unwrap().running = false;
    }
}
fn supported(path: &std::path::Path) -> bool {
    path.extension().and_then(|s| s.to_str()).is_some_and(|s| {
        crate::audio::constants::AUDIO_EXTENSIONS
            .iter()
            .any(|ext| s.eq_ignore_ascii_case(ext))
    })
}
pub(crate) fn expand(paths: Vec<String>) -> Result<Vec<String>, String> {
    if paths.len() > 500 {
        return Err("Choose at most 500 paths".into());
    }
    let mut pending: Vec<std::path::PathBuf> = paths.into_iter().map(Into::into).collect();
    let mut found = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut visited = 0;
    while let Some(path) = pending.pop() {
        visited += 1;
        if visited > 20000 {
            return Err("Folder scan exceeds 20,000 entries; select a smaller folder".into());
        }
        let meta =
            std::fs::symlink_metadata(&path).map_err(|e| format!("{}: {}", path.display(), e))?;
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            for entry in std::fs::read_dir(&path).map_err(|e| e.to_string())? {
                if visited + pending.len() > 20000 {
                    return Err("Folder scan exceeds 20,000 entries".into());
                }
                pending.push(entry.map_err(|e| e.to_string())?.path());
            }
        } else if meta.is_file() && supported(&path) {
            let path = path
                .canonicalize()
                .map_err(|e| e.to_string())?
                .to_string_lossy()
                .into_owned();
            let key = if cfg!(windows) {
                path.to_lowercase()
            } else {
                path.clone()
            };
            if seen.insert(key) {
                found.push(path);
                if found.len() > 500 {
                    return Err("Choose at most 500 audio/video files".into());
                }
            }
        }
    }
    found.sort();
    Ok(found)
}
#[tauri::command]
pub async fn expand_import_paths(paths: Vec<String>) -> Result<Vec<String>, String> {
    tokio::task::spawn_blocking(move || expand(paths))
        .await
        .map_err(|e| e.to_string())?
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
pub async fn select_import_folder<R: Runtime>(app: AppHandle<R>) -> Result<Vec<String>, String> {
    let paths = tokio::task::spawn_blocking(move || {
        app.dialog()
            .file()
            .blocking_pick_folders()
            .unwrap_or_default()
            .into_iter().map(|p| p.to_string()).collect()
    })
    .await
    .map_err(|e| e.to_string())?;
    expand_import_paths(paths).await
}
#[tauri::command]
pub async fn get_import_queue(state: State<'_, AppState>) -> Result<Vec<Entry>, String> {
    let mut rows:Vec<Entry>=sqlx::query_as("SELECT id,path,title,status,meeting_id,error FROM file_import_queue ORDER BY id DESC LIMIT 1000").fetch_all(state.db_manager.pool()).await.map_err(|e|e.to_string())?;
    if !is_running() {
        for row in &mut rows {
            if row.status == "running" {
                row.status = "interrupted".into();
                row.error =
                    Some("Application closed during import. Check meetings before retrying.".into())
            }
        }
    }
    Ok(rows)
}
#[tauri::command]
pub async fn clear_completed_imports(state: State<'_, AppState>,include_failed:Option<bool>) -> Result<(), String> {
    let _admission = ADMISSION.lock().await;
    if include_failed.unwrap_or(false){
        if !is_running(){sqlx::query("UPDATE file_import_queue SET status='interrupted' WHERE status='running'").execute(state.db_manager.pool()).await.map_err(|e|e.to_string())?;}
        clear_terminal_rows(state.db_manager.pool()).await.map_err(|e|e.to_string())
    }else{clear_completed_rows(state.db_manager.pool()).await.map_err(|e|e.to_string())}
}
async fn clear_terminal_rows(pool:&sqlx::SqlitePool)->Result<(),sqlx::Error>{
 sqlx::query("DELETE FROM file_import_queue WHERE status IN ('completed','failed','interrupted','cancelled')").execute(pool).await?;Ok(())
}
async fn clear_completed_rows(pool:&sqlx::SqlitePool)->Result<(),sqlx::Error> {
    sqlx::query("DELETE FROM file_import_queue WHERE status='completed'").execute(pool).await?;
    Ok(())
}
#[tauri::command]
pub async fn cancel_import_queue(state: State<'_, AppState>) -> Result<(), String> {
    let _admission = ADMISSION.lock().await;
    owner().lock().unwrap().stop = true;
    if !is_running() {
        sqlx::query("UPDATE file_import_queue SET status='cancelled' WHERE status IN ('queued','paused')")
            .execute(state.db_manager.pool())
            .await
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}
#[tauri::command]
pub async fn start_import_queue<R: Runtime>(
    app: AppHandle<R>,
    paths: Vec<String>,
    mut options: Options,
    retry: bool,
) -> Result<(), String> {
    let paths = expand_import_paths(paths).await?;
    // Pin new jobs before admission. This is execution ownership, not a model
    // setting: switching accounts or Local mode must not retarget queued files.
    let destination=if paths.is_empty(){None}else{crate::server_transfer::import_destination(options.index_video_frames).await?};
    let _admission = ADMISSION.lock().await;
    if crate::audio::recording_commands::is_recording().await
        || (import::is_import_in_progress() && !is_running())
    {
        return Err("Wait for recording or the single-file import to finish".into());
    }
    let state = app.state::<AppState>();
    let pool = state.db_manager.pool();
    if options.provider.is_none() && !paths.is_empty() {
        if let Some((provider, model)) = SettingsRepository::get_post_call_transcript_config(pool)
            .await.map_err(|e| e.to_string())?.filter(|(provider,_)| provider != "live") {
            options.provider = Some(provider);
            options.model = Some(model);
        } else {
            let c = SettingsRepository::get_transcript_config(pool)
                .await.map_err(|e| e.to_string())?.ok_or("Choose a transcription model")?;
            options.provider = Some(c.provider);
            options.model = Some(c.model);
        }
    }
    if options.diarization_engine.is_none() {
        options.diarization_engine = Some(crate::diarization::get_active_engine())
    }
    let mut payload=serde_json::to_value(&options).map_err(|e|e.to_string())?;
    payload["_serverDestination"]=serde_json::json!(destination);
    let raw=serde_json::to_string(&payload).map_err(|e|e.to_string())?;
    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;
    if !is_running() {
        recover(&mut tx, retry).await.map_err(|e| e.to_string())?;
    }
    let pending: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM file_import_queue WHERE status='queued'")
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
    if pending + paths.len() as i64 > 500 {
        return Err("The queue supports at most 500 pending files".into());
    }
    sqlx::query("DELETE FROM file_import_queue WHERE status NOT IN ('queued','paused','running') AND id NOT IN (SELECT id FROM file_import_queue WHERE status NOT IN ('queued','paused','running') ORDER BY id DESC LIMIT 500)").execute(&mut *tx).await.map_err(|e|e.to_string())?;
    for path in paths {
        let title = std::path::Path::new(&path)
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
    if retry{let ids:Vec<i64>=sqlx::query_scalar("SELECT id FROM file_import_queue WHERE status='queued'").fetch_all(pool).await.map_err(|e|e.to_string())?;for id in ids{crate::activity::reset(&format!("import:{id}"));}}
    if is_running() {
        return Ok(());
    }
    {
        let mut o = owner().lock().unwrap();
        o.running = true;
        o.stop = false;
    }
    tauri::async_runtime::spawn(async move {
        let mut guard = Some(Guard);
        let state = app.state::<AppState>();
        let pool = state.db_manager.pool();
        loop {
            let next = {
                let _admission = ADMISSION.lock().await;
                if owner().lock().unwrap().stop
                    || crate::audio::recording_commands::is_recording().await
                {
                    let _ = sqlx::query(
                        "UPDATE file_import_queue SET status='cancelled' WHERE status='queued'",
                    )
                    .execute(pool)
                    .await;
                    drop(guard.take());
                    break;
                }
                let next=sqlx::query_as::<_,(i64,String,String,String,Option<String>)>("SELECT id,path,title,options,meeting_id FROM file_import_queue WHERE status='queued' ORDER BY id LIMIT 1").fetch_optional(pool).await;
                match next {
                    Ok(Some(row)) => row,
                    _ => {
                        let paused:i64=sqlx::query_scalar("SELECT COUNT(*) FROM file_import_queue WHERE status='paused'").fetch_one(pool).await.unwrap_or(0);
                        if paused>0{tokio::time::sleep(std::time::Duration::from_millis(200)).await;continue;}
                        drop(guard.take());break;
                    }
                }
            };
            let (id, path, title, raw, previous) = next;
            let result: Result<String, String> = crate::activity::track_id(format!("import:{id}"),format!("Import: {title}"),async {
                let payload:serde_json::Value=serde_json::from_str(&raw).map_err(|e|e.to_string())?;
                let options: Options = serde_json::from_value(payload.clone()).map_err(|e| e.to_string())?;
                let destination=queued_destination(&payload,crate::server_options::read().await.enabled)?;
                if let Some(scope)=&destination{crate::server_transfer::validate_import_destination(scope,options.index_video_frames).await?;}
                sqlx::query("UPDATE file_import_queue SET status='running',error=NULL WHERE id=?")
                    .bind(id)
                    .execute(pool)
                    .await
                    .map_err(|e| e.to_string())?;
                let meeting = if let Some(id) = previous {
                    id
                } else {
                    let date = if options.use_file_date {
                        let p = path.clone();
                        Some(
                            tokio::task::spawn_blocking(move || {
                                let m = std::fs::metadata(p)?;
                                m.created().or_else(|_| m.modified())
                            })
                            .await
                            .map_err(|e| e.to_string())?
                            .map_err(|e| e.to_string())?
                            .into(),
                        )
                    } else {
                        None
                    };
                    let imported = import::start_queued_import(
                        app.clone(),
                        path,
                        title,
                        options.language,
                        options.model,
                        options.provider,
                        Some(false),
                        options.diarization_engine.clone(),
                        options.num_speakers,
                        date,
                    )
                    .await
                    .map_err(|e| e.to_string())?;
                    sqlx::query("UPDATE file_import_queue SET meeting_id=? WHERE id=?")
                        .bind(&imported.meeting_id)
                        .bind(id)
                        .execute(pool)
                        .await
                        .map_err(|e| e.to_string())?;
                    imported.meeting_id
                };
                crate::media_index::set_meeting_video(pool,&meeting,options.index_video_frames).await.map_err(|e|e.to_string())?;
                // Checkpoint ASR before speaker inference. A failed selected engine is
                // retryable on this meeting, never a silent success or duplicate import.
                crate::activity::checkpoint().await.map_err(|e|e.to_string())?;
                if options.diarize {
                    let result = crate::diarization::diarize_meeting(
                        app.clone(), app.state::<AppState>(), meeting.clone(), None,
                        options.num_speakers, None, options.diarization_engine.clone(),
                    ).await.map_err(|e| format!("Transcription saved; speaker detection failed: {e}"))?;
                    if result.labeled == 0 {
                        return Err("Transcription saved; speaker detection assigned no transcript rows. Check the audio and selected speaker model, then retry.".into());
                    }
                }
                if let Some(destination)=destination{
                    let _=app.emit("queue-import-progress",serde_json::json!({"message":"Preparing verified server transfer"}));
                    crate::server_transfer::queue_import(app.clone(),meeting.clone(),destination,options.summary,options.reindex,options.index_video_frames).await?;
                    return Ok(meeting);
                }
                if options.index_video_frames {
                    let visual=crate::media_index::load(pool).await.map_err(|e|e.to_string())?;
                    if !visual.video_enabled {return Err("Transcription saved; enable video frame indexing in Indexing settings, then retry indexing".into());}
                }
                crate::activity::checkpoint().await.map_err(|e|e.to_string())?;
                if options.summary || options.reindex || options.index_video_frames {
                    let _ = app.emit(
                        "queue-import-progress",
                        serde_json::json!({"message":"Running summary / indexing post-processing"}),
                    );
                    crate::meeting_batch::run_meeting(
                        &app,
                        &meeting,
                        &crate::meeting_batch::BatchOptions {
                            transcribe: false,
                            speakers: false,
                            summary: options.summary,
                            reindex: options.reindex || options.index_video_frames,
                            compress: false,
                        },
                    )
                    .await?;
                }
                Ok(meeting)
            })
            .await;
            let (status, error) = match result {
                Ok(_) => ("completed", None),
                Err(e) => (if e.contains("Cancelled by user"){"cancelled"}else{"failed"}, Some(e)),
            };
            if sqlx::query("UPDATE file_import_queue SET status=?,error=? WHERE id=?")
                .bind(status)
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
// A missing marker is an old queue entry, not consent to upload to whichever
// account happens to be active now. Explicit null is a pinned standalone job.
fn queued_destination(payload:&serde_json::Value,server_enabled:bool)->Result<Option<String>,String>{
 match payload.get("_serverDestination"){
  Some(serde_json::Value::String(scope)) if !scope.is_empty()=>Ok(Some(scope.clone())),
  Some(serde_json::Value::Null)=>Ok(None),
  None if !server_enabled=>Ok(None),
  _=>Err("This older import has no pinned server destination. Keep the saved meeting and upload it explicitly, or re-add the file for this server account.".into()),
 }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]async fn clear_finished_keeps_running_queued_and_paused(){
        let pool=sqlx::SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::raw_sql("CREATE TABLE file_import_queue(status TEXT);INSERT INTO file_import_queue VALUES('completed'),('failed'),('interrupted'),('cancelled'),('running'),('queued'),('paused');").execute(&pool).await.unwrap();
        clear_terminal_rows(&pool).await.unwrap();let statuses:Vec<String>=sqlx::query_scalar("SELECT status FROM file_import_queue ORDER BY status").fetch_all(&pool).await.unwrap();assert_eq!(statuses,vec!["paused","queued","running"]);
    }
    #[test]fn destination_is_durable_and_never_inferred_from_current_account(){
      let raw=serde_json::json!({"provider":"cohere","_serverDestination":"server|alice"});
      let saved=serde_json::to_string(&raw).unwrap();let loaded:serde_json::Value=serde_json::from_str(&saved).unwrap();
      assert_eq!(queued_destination(&loaded,true).unwrap().as_deref(),Some("server|alice"));
      assert_eq!(queued_destination(&loaded,false).unwrap().as_deref(),Some("server|alice"));
      assert!(queued_destination(&serde_json::json!({}),true).is_err());
      assert!(queued_destination(&serde_json::json!({"_serverDestination":null}),true).unwrap().is_none());
    }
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
    #[test]
    fn folders_expand_recursively_and_ignore_non_media_duplicates() {
        let temp = tempfile::tempdir().unwrap();
        std::fs::create_dir(temp.path().join("nested")).unwrap();
        std::fs::write(temp.path().join("a.wav"), b"fixture").unwrap();
        std::fs::write(temp.path().join("nested/b.MP4"), b"fixture").unwrap();
        std::fs::write(temp.path().join("notes.txt"), b"not audio").unwrap();
        let files = expand(vec![
            temp.path().to_string_lossy().into_owned(),
            temp.path().join("a.wav").to_string_lossy().into_owned(),
        ])
        .unwrap();
        assert_eq!(files.len(), 2);
        assert!(files.iter().all(|p| !p.ends_with("txt")));
    }
    #[tokio::test]
    async fn clearing_completed_preserves_active_pending_and_failed_imports() {
        let pool=sqlx::SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::raw_sql("CREATE TABLE file_import_queue(status TEXT);INSERT INTO file_import_queue VALUES('completed'),('running'),('queued'),('failed');").execute(&pool).await.unwrap();
        clear_completed_rows(&pool).await.unwrap();
        let statuses:Vec<String>=sqlx::query_scalar("SELECT status FROM file_import_queue ORDER BY status").fetch_all(&pool).await.unwrap();
        assert_eq!(statuses,vec!["failed","queued","running"]);
    }

}

//! Durable upload ownership is native. No worker touches capture queues or models.
use crate::{server_connection::CLIENT, state::AppState};
use meetily_server_client::{
    library::{AssetPlan, Content, ImportMeeting},
    transfer::{LocalAsset, Queue, Transfer},
};
use serde_json::{json, Value};
use sqlx::{Column, Row, TypeInfo};
use std::{
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
};

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct RecordingTarget {
    pub destination: String,
    pub post: String,
    pub auto_upload: bool,
    #[serde(default)]
    pub delete_after_upload: bool,
}
pub async fn pin_current_recording() -> Result<(), String> {
    let options = crate::server_options::read().await;
    if !options.enabled {
        return Ok(());
    }
    let folder=crate::audio::recording_commands::active_meeting_folder().ok_or("Server capture has no saved recording folder. Enable audio saving before using automatic upload.")?;
    let destination=CLIENT.identity().await.ok_or("No server account is signed in. This recording is saved locally and will need an explicit upload.")?;
    let target = RecordingTarget {
        destination,
        post: options.post,
        auto_upload: options.auto_upload,
        delete_after_upload: options.delete_after_upload,
    };
    let data =
        serde_json::to_vec(&target).map_err(|_| "Cannot serialize recording destination.")?;
    tokio::fs::write(folder.join(".meetily-server-target.json"), data)
        .await
        .map_err(|_| {
            "Cannot persist the recording's server destination. Audio is still saved locally."
                .into()
        })
}
async fn target(pool: &sqlx::SqlitePool, meeting_id: &str) -> Option<RecordingTarget> {
    let folder: Option<String> = sqlx::query_scalar("SELECT folder_path FROM meetings WHERE id=?")
        .bind(meeting_id)
        .fetch_optional(pool)
        .await
        .ok()
        .flatten()
        .flatten();
    let bytes = tokio::fs::read(PathBuf::from(folder?).join(".meetily-server-target.json"))
        .await
        .ok()?;
    serde_json::from_slice(&bytes).ok()
}
#[tauri::command]
pub async fn get_meetily_post_call_target(
    state: tauri::State<'_, AppState>,
    meeting_id: String,
) -> Result<Option<RecordingTarget>, String> {
    Ok(target(state.db_manager.pool(), &meeting_id).await)
}
#[tauri::command]
pub async fn complete_meetily_post_call(
    request_summary: Option<bool>,
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    meeting_id: String,
) -> Result<bool, String> {
    let pool = state.db_manager.pool().clone();
    let Some(target) = target(&pool, &meeting_id).await else {
        return Ok(false);
    };
    if !target.auto_upload && target.post != "server" {
        return Ok(false);
    }
    tauri::async_runtime::spawn(async move {
        let _prepare = PREPARE.lock().await;
        let (mut manifest, files) = snapshot(&pool, &meeting_id).await?;
        if target.post == "server" {
            manifest.content.metadata["remote_post"] = Value::Bool(true);
        }
        manifest.content.metadata["remote_summary"] = json!(request_summary.unwrap_or(false));
        let originals = files.clone();
        let transfer = queue().enqueue(target.destination, manifest, files).await?;
        if target.delete_after_upload {
            crate::server_transfer_cleanup::prepare(&app, &pool, &meeting_id, &transfer, originals)
                .await?;
        }
        resume();
        Ok::<_, String>(())
    })
    .await
    .map_err(|_| "Automatic upload preparation failed.")??;
    Ok(true)
}

static RUNNING: AtomicBool = AtomicBool::new(false);
fn queue() -> Queue {
    Queue::new(crate::paths::install_data_root().join("server-transfers"))
}

pub fn resume() {
    RETRY_EPOCH.fetch_add(1, Ordering::SeqCst);
    if RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    tauri::async_runtime::spawn(async {
        let mut attempts = std::collections::HashMap::<String, (u32, std::time::Instant)>::new();
        let mut epoch = RETRY_EPOCH.load(Ordering::SeqCst);
        loop {
            let next_epoch = RETRY_EPOCH.load(Ordering::SeqCst);
            if next_epoch != epoch {
                attempts.clear();
                epoch = next_epoch;
            }
            if let Some(identity) = CLIENT.identity().await {
                let spool = queue();
                if let Ok(transfers) = spool.list().await {
                    for transfer in transfers {
                        if transfer.destination != identity {
                            continue;
                        }
                        if transfer.state == "uploaded" {
                            crate::server_transfer_cleanup::complete(&transfer).await;
                            if crate::server_transfer_cleanup::status(&transfer.id)
                                .await
                                .as_deref()
                                == Some("Transferred files removed; local meeting retained")
                            {
                                if let Err(error) =
                                    spool.release_uploaded_payload(&transfer.id).await
                                {
                                    log::warn!(
                                        "Verified transfer staging cleanup failed: {}",
                                        error
                                    );
                                }
                            }
                            continue;
                        }
                        let (count, last) = attempts.entry(transfer.id.clone()).or_insert((
                            0,
                            std::time::Instant::now() - std::time::Duration::from_secs(120),
                        ));
                        if *count >= 5
                            || last.elapsed()
                                < std::time::Duration::from_secs((1u64 << *count).min(60))
                        {
                            continue;
                        }
                        *count += 1;
                        *last = std::time::Instant::now();
                        let _ = spool.run(&CLIENT, &transfer.id).await;
                    }
                }
            }
            tokio::time::sleep(std::time::Duration::from_secs(3)).await;
        }
    });
}
static RETRY_EPOCH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static PREPARE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
#[tauri::command]
pub async fn list_meetily_transfers(
    state: tauri::State<'_, AppState>,
) -> Result<Vec<Value>, String> {
    crate::server_transfer_cleanup::initialize(state.db_manager.pool()).await;
    let Some(scope) = CLIENT.identity().await else {
        return Ok(vec![]);
    };
    let mut rows = vec![];
    for transfer in queue()
        .list()
        .await?
        .into_iter()
        .filter(|t| t.destination == scope)
    {
        let mut row = serde_json::to_value(&transfer).map_err(|e| e.to_string())?;
        row["cleanup_status"] = json!(crate::server_transfer_cleanup::status(&transfer.id).await);
        rows.push(row);
    }
    Ok(rows)
}
#[tauri::command]
pub async fn forget_uploaded_meetily_transfer(id: String) -> Result<(), String> {
    let identity = CLIENT
        .identity()
        .await
        .ok_or("Sign in to the transfer's original account.")?;
    if !queue()
        .list()
        .await?
        .iter()
        .any(|t| t.id == id && t.destination == identity)
    {
        return Err("Transfer not found for this account.".into());
    }
    queue().forget_uploaded(&id).await
}
#[tauri::command]
pub async fn retry_meetily_transfers() -> Result<(), String> {
    resume();
    Ok(())
}

fn row_json(row: sqlx::sqlite::SqliteRow) -> Value {
    let mut object = serde_json::Map::new();
    for column in row.columns() {
        let name = column.name();
        let value = match column.type_info().name() {
            "INTEGER" => row.try_get::<i64, _>(name).ok().map(Value::from),
            "REAL" => row.try_get::<f64, _>(name).ok().map(Value::from),
            _ => row.try_get::<String, _>(name).ok().map(Value::from),
        }
        .unwrap_or(Value::Null);
        object.insert(name.into(), value);
    }
    Value::Object(object)
}
async fn snapshot(
    pool: &sqlx::SqlitePool,
    id: &str,
) -> Result<(ImportMeeting, Vec<LocalAsset>), String> {
    let mut tx = pool
        .begin()
        .await
        .map_err(|_| "Cannot open meeting snapshot.")?;
    let meeting=sqlx::query("SELECT m.*,g.name AS group_name FROM meetings m LEFT JOIN groups g ON g.id=m.group_id WHERE m.id=?").bind(id).fetch_optional(&mut *tx).await.map_err(|_|"Cannot read meeting.")?.ok_or("Meeting not found.")?;
    let folder: Option<String> = meeting.try_get("folder_path").ok().flatten();
    let transcripts = sqlx::query(
        "SELECT * FROM transcripts WHERE meeting_id=? ORDER BY audio_start_time,timestamp,id",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await
    .map_err(|_| "Cannot read transcript.")?
    .into_iter()
    .map(row_json)
    .collect::<Vec<_>>();
    let notes = sqlx::query("SELECT * FROM meeting_notes WHERE meeting_id=?")
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|_| "Cannot read notes.")?
        .map(row_json)
        .unwrap_or(Value::Null);
    let summary = sqlx::query_scalar::<_, Option<String>>(
        "SELECT result FROM summary_processes WHERE meeting_id=?",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|_| "Cannot read summary.")?
    .flatten()
    .map(Value::String)
    .unwrap_or(Value::Null);
    let actions = sqlx::query("SELECT * FROM action_items WHERE meeting_id=? ORDER BY position")
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(|_| "Cannot read action items.")?
        .into_iter()
        .map(row_json)
        .collect::<Vec<_>>();
    // Names/links are public contact metadata, not biometric vectors or private notes.
    let contacts=sqlx::query("SELECT p.id,p.display_name,ps.speaker_label FROM person_speakers ps JOIN people p ON p.id=ps.person_id WHERE ps.meeting_id=?").bind(id).fetch_all(&mut *tx).await.map_err(|_|"Cannot read meeting contact links.")?.into_iter().map(row_json).collect::<Vec<_>>();
    let images = if let Some(folder) = &folder {
        sqlx::query("SELECT id,file_name,audio_time FROM meeting_images WHERE folder_path=? ORDER BY audio_time").bind(folder).fetch_all(&mut *tx).await.map_err(|_|"Cannot read images.")?
    } else {
        vec![]
    };
    let duration = transcripts
        .iter()
        .filter_map(|t| t["audio_end_time"].as_f64())
        .fold(0f64, f64::max);
    let title_manual=meeting.try_get::<i64,_>("title_is_manual").unwrap_or(1)!=0;
    let mut manifest = ImportMeeting {
        recording_id: format!("desktop:{id}"),
        title: meeting.get("title"),
        created_at: meeting.get("created_at"),
        duration_seconds: duration,
        group_name: meeting.try_get("group_name").ok().flatten(),
        content: Content {
            transcripts,
            notes,
            summary,
            metadata: json!({"source":"desktop","local_meeting_id":id,"action_items":actions,"contact_exports":contacts,"title_manual":title_manual}),
        },
        assets: vec![],
    };
    tx.commit()
        .await
        .map_err(|_| "Cannot finish meeting snapshot.")?;
    let mut files = vec![];
    if let Some(folder) = folder {
        let root = PathBuf::from(folder)
            .canonicalize()
            .map_err(|_| "Meeting audio folder is unavailable.")?;
        if let Ok(bytes) = tokio::fs::read(root.join("metadata.json")).await {
            if let Ok(metadata) = serde_json::from_slice::<Value>(&bytes) {
                if let Some(duration) = metadata["duration_seconds"]
                    .as_f64()
                    .filter(|d| d.is_finite() && *d >= 0.0)
                {
                    manifest.duration_seconds = duration;
                }
                manifest.content.metadata["recording"] = metadata;
            }
        }
        for name in [
            "metadata.json",
            "transcript.json",
            "transcripts.json",
            "transcript.txt",
            "audio.flac",
            "audio.ogg",
            "audio.mp4",
            "audio.wav",
            "audio.mp3",
            "audio.webm",
            "audio.m4a",
            "mic.mp4",
            "system.mp4",
            "video.mp4",
            "video.webm",
            "video.mov",
            "video.mkv",
        ] {
            let path = root.join(name);
            if path.is_file() {
                let kind = if name.starts_with("mic.") {
                    "microphone"
                } else if name.starts_with("system.") {
                    "system"
                } else if name.starts_with("video.") {
                    "video"
                } else if name.starts_with("audio.") {
                    "audio"
                } else {
                    "recording_metadata"
                };
                files.push(LocalAsset {
                    key: name.into(),
                    path,
                });
                manifest.assets.push(AssetPlan {
                    key: name.into(),
                    name: name.into(),
                    kind: kind.into(),
                    size: 0,
                    sha256: String::new(),
                    audio_time: None,
                });
            }
        }
        for image in images {
            let name: String = image.get("file_name");
            if name.contains(['/', '\\']) {
                return Err("Invalid saved image filename.".into());
            }
            let key = format!("image:{}", image.get::<String, _>("id"));
            files.push(LocalAsset {
                key: key.clone(),
                path: root.join("images").join(&name),
            });
            manifest.assets.push(AssetPlan {
                key,
                name,
                kind: "image".into(),
                size: 0,
                sha256: String::new(),
                audio_time: image.get("audio_time"),
            });
        }
    }
    for (key, name, path) in crate::attachments::transfer_sources(pool, id).await? {
        files.push(LocalAsset {
            key: key.clone(),
            path,
        });
        manifest.assets.push(AssetPlan {
            key,
            name,
            kind: "attachment".into(),
            size: 0,
            sha256: String::new(),
            audio_time: None,
        });
    }
    Ok((manifest, files))
}
#[tauri::command]
pub async fn queue_meetily_meeting(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    meeting_id: String,
    destination: String,
) -> Result<Transfer, String> {
    if crate::audio::recording_commands::is_capture_busy() {
        return Err("Finish recording and post-call processing before uploading.".into());
    }
    if CLIENT.identity().await.as_deref() != Some(&destination) {
        return Err("Sign in to the intended server account first.".into());
    }
    let pool = state.db_manager.pool().clone();
    // Detaching an invoke/closing its WebView cannot cancel immutable-package creation.
    let transfer = tauri::async_runtime::spawn(async move {
        let _prepare = PREPARE.lock().await;
        let (manifest, files) = snapshot(&pool, &meeting_id).await?;
        let originals = files.clone();
        let existing = queue()
            .list()
            .await?
            .iter()
            .any(|t| t.destination == destination && t.recording_id == manifest.recording_id);
        let options = crate::server_options::read().await;
        let transfer = queue().enqueue(destination, manifest, files).await?;
        if options.delete_after_upload && !existing {
            crate::server_transfer_cleanup::prepare(&app, &pool, &meeting_id, &transfer, originals)
                .await?;
        }
        resume();
        Ok::<_, String>(transfer)
    })
    .await
    .map_err(|_| "Meeting snapshot task failed.")??;
    Ok(transfer)
}

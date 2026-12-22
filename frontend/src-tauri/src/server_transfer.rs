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
    #[serde(default)]
    pub post_provider: Option<String>,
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
        post_provider: options.post_provider,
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
pub(crate) async fn target(pool: &sqlx::SqlitePool, meeting_id: &str) -> Option<RecordingTarget> {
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
    if let Err(error)=crate::audio_compression::admit(&pool,&meeting_id,false).await{log::warn!("Audio compression admission failed: {error}");}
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
            manifest.content.metadata["remote_stt_provider"] = json!(target.post_provider);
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
pub(crate) static PREPARE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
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

pub(crate) fn row_json(row: sqlx::sqlite::SqliteRow) -> Value {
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
pub(crate) async fn snapshot(pool:&sqlx::SqlitePool,id:&str)->Result<(ImportMeeting,Vec<LocalAsset>),String>{snapshot_inner(pool,id,false).await}
pub(crate) async fn migration_snapshot(pool:&sqlx::SqlitePool,id:&str)->Result<(ImportMeeting,Vec<LocalAsset>),String>{snapshot_inner(pool,id,true).await}
async fn snapshot_inner(
    pool: &sqlx::SqlitePool,
    id: &str,
    migration:bool,
) -> Result<(ImportMeeting, Vec<LocalAsset>), String> {
    let mut tx = pool
        .begin()
        .await
        .map_err(|_| "Cannot open meeting snapshot.")?;
    let meeting=sqlx::query("SELECT m.*,g.name AS group_name FROM meetings m LEFT JOIN groups g ON g.id=m.group_id WHERE m.id=?").bind(id).fetch_optional(&mut *tx).await.map_err(|_|"Cannot read meeting.")?.ok_or("Meeting not found.")?;
    let folder: Option<String> = meeting.try_get("folder_path").ok().flatten();
    let transcripts = sqlx::query(
        "SELECT * FROM transcripts WHERE meeting_id=? ORDER BY audio_start_time,timestamp,rowid",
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
        "SELECT result FROM summary_processes WHERE meeting_id=? AND result IS NOT NULL ORDER BY rowid DESC LIMIT 1",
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
    let annotations=sqlx::query("SELECT id,transcript_id AS transcriptId,kind,quote,label,color,start_offset AS startOffset,end_offset AS endOffset FROM transcript_annotations WHERE meeting_id=?").bind(id).fetch_all(&mut *tx).await.map_err(|_|"Cannot read transcript annotations.")?.into_iter().map(row_json).collect::<Vec<_>>();
    let speaker_turns=transcripts.iter().map(|t|json!({"id":t["id"],"speaker":t["speaker"],"audio_start_time":t["audio_start_time"],"audio_end_time":t["audio_end_time"],"text":t["transcript"].as_str().unwrap_or("").chars().take(200).collect::<String>()})).collect::<Vec<_>>();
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
            metadata: json!({"source":"desktop","local_meeting_id":id,"action_items":actions,"contact_exports":contacts,"title_manual":title_manual,"imported_annotation_ids":annotations.iter().filter_map(|a|a["id"].as_str()).collect::<Vec<_>>(),"annotations":annotations,"recorded_speaker_turns":speaker_turns}),
        },
        assets: vec![],
    };
    if migration {manifest.content.metadata["migration_local_signature"]=json!(crate::meeting_migration::signature(&mut tx,id).await?);}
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
            "mic.ogg",
            "mic.mp4",
            "system.ogg",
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
        if let Ok(mut translations)=tokio::fs::read_dir(root.join("translations")).await{
            let mut count=0;
            while let Some(entry)=translations.next_entry().await.map_err(|e|e.to_string())?{
                if !entry.file_type().await.map_err(|e|e.to_string())?.is_file()||entry.path().extension().and_then(|s|s.to_str())!=Some("json"){continue;}
                count+=1;if count>64{return Err("Too many translation files for one migration package".into());}
                let name=entry.file_name().to_string_lossy().into_owned();let key=format!("translation:{name}");
                let size=entry.metadata().await.map_err(|e|e.to_string())?.len();if size>2*1024*1024{return Err("A saved translation exceeds the 2 MiB metadata limit".into());}
                let value:Value=serde_json::from_slice(&tokio::fs::read(entry.path()).await.map_err(|e|e.to_string())?).map_err(|_|"A saved translation cannot be read; repair it before migrating")?;
                if let Some(language)=value["targetLanguage"].as_str().filter(|s|!s.is_empty()&&s.len()<=100){let language=language.to_string();if !manifest.content.metadata["translations"].is_object(){manifest.content.metadata["translations"]=json!({});}manifest.content.metadata["translations"][language]=value;}
                files.push(LocalAsset{key:key.clone(),path:entry.path()});manifest.assets.push(AssetPlan{key,name,kind:"recording_metadata".into(),size:0,sha256:String::new(),audio_time:None});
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

/// Only an uploaded receipt for this exact account/meeting authorizes local recovery.
#[tauri::command]
pub async fn sync_meetily_server_marks(state:tauri::State<'_,AppState>,scope:String,meeting_id:String)->Result<Value,String>{
 if uuid::Uuid::parse_str(&meeting_id).is_err(){return Err("Invalid remote meeting".into())}
 let Some(receipt)=queue().list().await?.into_iter().find(|t|t.destination==scope&&t.meeting_id.as_deref()==Some(&meeting_id)&&t.state=="uploaded")else{return Ok(json!({"done":true,"changed":false}))};
 let Some(local)=receipt.recording_id.strip_prefix("desktop:")else{return Ok(json!({"done":true,"changed":false}))};
 let pool=state.db_manager.pool();let exists:bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM meetings WHERE id=?)").bind(local).fetch_one(pool).await.map_err(|_|"Cannot inspect local receipt")?;if !exists{return Ok(json!({"done":true,"changed":false}))}
 let annotations=sqlx::query("SELECT a.id,a.transcript_id AS transcriptId,a.kind,a.quote,a.label,a.color,a.start_offset AS startOffset,a.end_offset AS endOffset,t.audio_start_time AS audioTime FROM transcript_annotations a LEFT JOIN transcripts t ON t.id=a.transcript_id WHERE a.meeting_id=? LIMIT 2000").bind(local).fetch_all(pool).await.map_err(|_|"Cannot read local marks")?.into_iter().map(row_json).collect::<Vec<_>>();
 let transcripts=sqlx::query("SELECT DISTINCT t.* FROM transcripts t JOIN transcript_annotations a ON a.transcript_id=t.id WHERE a.meeting_id=? LIMIT 2000").bind(local).fetch_all(pool).await.map_err(|_|"Cannot read marked source lines")?.into_iter().map(row_json).collect::<Vec<_>>();
 let body=json!({"recordingId":receipt.recording_id,"annotations":annotations,"transcripts":transcripts});if body.to_string().len()>2_000_000{return Err("Local marks exceed the recovery request budget; local copies were retained".into())}
 CLIENT.request(&scope,"POST",&format!("api/v1/meetings/{meeting_id}/local-metadata"),Some(body)).await
}

pub(crate) async fn receipt_local_id(scope:&str,remote:&str)->Option<String>{queue().list().await.ok()?.into_iter().find(|t|t.destination==scope&&t.meeting_id.as_deref()==Some(remote)&&t.state=="uploaded")?.recording_id.strip_prefix("desktop:").map(str::to_owned)}

#[cfg(test)]mod snapshot_contract_tests{use super::*;#[tokio::test]async fn snapshot_keeps_marks_contact_exports_and_named_ranges(){let pool=sqlx::SqlitePool::connect("sqlite::memory:").await.unwrap();sqlx::raw_sql("CREATE TABLE attachments(id TEXT,meeting_id TEXT);CREATE TABLE meetings(id TEXT,title TEXT,folder_path TEXT,created_at TEXT,group_id TEXT,title_is_manual INTEGER);CREATE TABLE groups(id TEXT,name TEXT);CREATE TABLE transcripts(id TEXT,meeting_id TEXT,transcript TEXT,speaker TEXT,audio_start_time REAL,audio_end_time REAL,timestamp TEXT);CREATE TABLE meeting_notes(meeting_id TEXT);CREATE TABLE summary_processes(meeting_id TEXT,result TEXT);CREATE TABLE action_items(meeting_id TEXT,position INTEGER);CREATE TABLE people(id TEXT,display_name TEXT);CREATE TABLE person_speakers(meeting_id TEXT,person_id TEXT,speaker_label TEXT);CREATE TABLE transcript_annotations(id TEXT,meeting_id TEXT,transcript_id TEXT,kind TEXT,quote TEXT,label TEXT,color TEXT,start_offset INTEGER,end_offset INTEGER);INSERT INTO meetings VALUES('m','Call',NULL,'2026-12-16',NULL,0);INSERT INTO transcripts VALUES('t','m','Hello world','Tracy Smith',0,5,'00:00');INSERT INTO people VALUES('p','Tracy Smith');INSERT INTO person_speakers VALUES('m','p','Tracy Smith');INSERT INTO transcript_annotations VALUES('mark','m','t','highlight','world','','yellow',6,11);").execute(&pool).await.unwrap();let (manifest,_)=snapshot(&pool,"m").await.unwrap();assert_eq!(manifest.content.metadata["annotations"][0]["transcriptId"],"t");assert_eq!(manifest.content.metadata["annotations"][0]["startOffset"],6);assert_eq!(manifest.content.metadata["contact_exports"][0]["display_name"],"Tracy Smith");assert_eq!(manifest.content.metadata["recorded_speaker_turns"][0]["speaker"],"Tracy Smith");}}

/// Pin the destination and read account policy before downloading/transcribing.
/// This never writes standalone model/index settings or follows a later login.
pub(crate) async fn import_destination(video_frames:bool)->Result<Option<String>,String>{
 if !crate::server_options::read().await.enabled{return Ok(None);}
 let scope=CLIENT.identity().await.ok_or("Sign in to the server before importing")?;
 validate_import_destination(&scope,video_frames).await?;
 Ok(Some(scope))
}
pub(crate) async fn validate_import_destination(scope:&str,video_frames:bool)->Result<(),String>{
 let policy=CLIENT.request(scope,"GET","api/v1/workspace/preferences/indexing",None).await?;
 validate_import_policy(&policy,video_frames)
}
pub(crate) async fn queue_import<R:tauri::Runtime>(app:tauri::AppHandle<R>,meeting_id:String,destination:String,summary:bool,index:bool,video:bool)->Result<(),String>{
 use tauri::Manager;
 let pool=app.state::<AppState>().db_manager.pool().clone();
 tauri::async_runtime::spawn(async move{
  let _prepare=PREPARE.lock().await;
  // Queue ownership is pinned before ASR; an account switch cannot retarget it.
  if CLIENT.identity().await.as_deref()!=Some(&destination){return Err("Import saved locally. Sign in to its original server account and upload it.".into());}
  let(mut manifest,files)=snapshot(&pool,&meeting_id).await?;
  manifest.content.metadata["import_processing_request"]=json!(true);
  manifest.content.metadata["remote_summary"]=json!(summary);
  manifest.content.metadata["remote_index"]=json!(index||video);
  // This local import checkbox is not a server-side opt-out. Server policy owns
  // automatic video admission; only an explicit request needs a positive hint.
  apply_import_video_request(&mut manifest.content.metadata,video);
  let originals=files.clone();let options=crate::server_options::read().await;
  let existing=queue().list().await?.iter().any(|t|t.destination==destination&&t.recording_id==manifest.recording_id);
  let transfer=queue().enqueue(destination,manifest,files).await?;
  if options.delete_after_upload&&!existing{crate::server_transfer_cleanup::prepare(&app,&pool,&meeting_id,&transfer,originals).await?;}
  resume();Ok::<(),String>(())
 }).await.map_err(|_|"Import snapshot task failed")?
}

fn apply_import_video_request(metadata:&mut Value,video:bool){if video{metadata["remote_video_frames"]=json!(true);}}
fn validate_import_policy(policy:&Value,video_frames:bool)->Result<(),String>{
 if video_frames&&(policy["data"]["videoEnabled"]!=true){return Err("Enable Index video frames in server Indexing settings, save, then retry import.".into());}
 Ok(())
}
#[cfg(test)]mod import_policy_tests{
 use super::*;
 #[test]fn unchecked_local_video_option_inherits_server_policy(){let mut meta=json!({});apply_import_video_request(&mut meta,false);assert!(meta.get("remote_video_frames").is_none());apply_import_video_request(&mut meta,true);assert_eq!(meta["remote_video_frames"],true);}
 #[test]fn connected_import_uses_server_opt_in_without_changing_local_policy(){
  assert!(validate_import_policy(&json!({"data":null}),true).is_err());
  assert!(validate_import_policy(&json!({"data":{"videoEnabled":true}}),true).is_ok());
  assert!(validate_import_policy(&json!({"data":{"videoEnabled":true,"ocrEnabled":false}}),true).is_ok());
  assert!(validate_import_policy(&json!({"data":null}),false).is_ok());
 }
}

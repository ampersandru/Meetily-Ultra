//! A durable per-account migration queue, independent of the recording transfer spool.
//! Only an explicit migration command can opt into removal of a verified local copy.
use crate::{server_connection::CLIENT, state::AppState};
use meetily_server_client::{
    library::Meeting,
    transfer::{digest, LocalAsset, Queue},
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::{Row, SqliteConnection, SqlitePool};
use std::{
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
};
#[derive(Clone, Serialize, Deserialize)]
pub struct Conflict {
    pub id: String,
    pub title: String,
    pub revision: i64,
    pub status: String,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Source {
    key: String,
    path: PathBuf,
    size: u64,
    hash: String,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct MigrationOptions {
    pub groups: bool,
    pub attachments: bool,
    pub voice_profiles: bool,
}
impl Default for MigrationOptions {
    fn default() -> Self {
        Self {
            groups: true,
            attachments: true,
            voice_profiles: false,
        }
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Entry {
    pub id: String,
    pub destination: String,
    pub local_id: String,
    pub title: String,
    pub state: String,
    pub delete_local: bool,
    pub index_after: bool,
    pub skip_conflicts: bool,
    #[serde(default)]
    pub options: MigrationOptions,
    #[serde(default)]
    excluded_assets: bool,
    pub error: Option<String>,
    pub conflicts: Vec<Conflict>,
    pub replacement: Option<Conflict>,
    #[serde(default)]
    pub merge: bool,
    pub transfer_id: Option<String>,
    pub remote_id: Option<String>,
    signature: Option<String>,
    sources: Vec<Source>,
    folder: Option<PathBuf>,
}
static RUNNING: AtomicBool = AtomicBool::new(false);
static EDIT: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
fn spool() -> Queue {
    Queue::new(crate::paths::install_data_root().join("migration-transfers"))
}
async fn schema(pool: &SqlitePool) -> Result<(), String> {
    sqlx::query("CREATE TABLE IF NOT EXISTS meeting_migration_entries(id TEXT PRIMARY KEY,destination TEXT NOT NULL,local_id TEXT NOT NULL,payload TEXT NOT NULL,UNIQUE(destination,local_id))").execute(pool).await.map_err(|e|e.to_string())?;
    Ok(())
}
async fn save(pool: &SqlitePool, e: &Entry) -> Result<(), String> {
    sqlx::query("INSERT INTO meeting_migration_entries(id,destination,local_id,payload) VALUES(?,?,?,?) ON CONFLICT(destination,local_id) DO UPDATE SET payload=excluded.payload,id=excluded.id").bind(&e.id).bind(&e.destination).bind(&e.local_id).bind(serde_json::to_string(e).map_err(|e|e.to_string())?).execute(pool).await.map_err(|e|e.to_string())?;
    Ok(())
}
async fn entries(pool: &SqlitePool, destination: &str) -> Result<Vec<Entry>, String> {
    schema(pool).await?;
    let rows:Vec<String>=sqlx::query_scalar("SELECT payload FROM meeting_migration_entries WHERE destination=? ORDER BY rowid LIMIT 10000").bind(destination).fetch_all(pool).await.map_err(|e|e.to_string())?;
    rows.into_iter()
        .map(|s| serde_json::from_str(&s).map_err(|e| e.to_string()))
        .collect()
}
async fn probe(e: &Entry, created_at: &str) -> Result<Vec<Conflict>, String> {
    let v=CLIENT.request(&e.destination,"POST","api/v1/migrations/probe",Some(json!({"recordingId":format!("desktop:{}",e.local_id),"title":e.title,"createdAt":created_at}))).await?;
    serde_json::from_value(v["conflicts"].clone())
        .map_err(|_| "Update the server to support meeting migration.".into())
}
/// Include all saved meeting fields, not just updated_at: old versions did not
/// bump the meeting timestamp when notes, marks or speaker links changed.
pub(crate) async fn signature(conn: &mut SqliteConnection, id: &str) -> Result<String, String> {
    let mut values = Vec::new();
    for (table, field) in [
        ("meetings", "id"),
        ("transcripts", "meeting_id"),
        ("meeting_notes", "meeting_id"),
        ("summary_processes", "meeting_id"),
        ("action_items", "meeting_id"),
        ("person_speakers", "meeting_id"),
        ("transcript_annotations", "meeting_id"),
        ("attachments", "meeting_id"),
    ] {
        let present: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name=?)",
        )
        .bind(table)
        .fetch_one(&mut *conn)
        .await
        .map_err(|e| e.to_string())?;
        if present {
            let rows = sqlx::query(&format!(
                "SELECT * FROM {table} WHERE {field}=? ORDER BY rowid"
            ))
            .bind(id)
            .fetch_all(&mut *conn)
            .await
            .map_err(|e| e.to_string())?;
            values.push(json!([
                table,
                rows.into_iter()
                    .map(crate::server_transfer::row_json)
                    .collect::<Vec<_>>()
            ]));
        }
    }
    let folder: Option<String> =
        sqlx::query_scalar::<_, Option<String>>("SELECT folder_path FROM meetings WHERE id=?")
            .bind(id)
            .fetch_optional(&mut *conn)
            .await
            .ok()
            .flatten()
            .flatten();
    if let Some(folder) = folder {
        if let Ok(mut entries) =
            tokio::fs::read_dir(PathBuf::from(folder).join("translations")).await
        {
            let mut names = vec![];
            while let Some(entry) = entries.next_entry().await.map_err(|e| e.to_string())? {
                if entry
                    .file_type()
                    .await
                    .map_err(|e| e.to_string())?
                    .is_file()
                {
                    names.push(entry.file_name().to_string_lossy().into_owned());
                    if names.len() > 128 {
                        return Err("Too many translation files".into());
                    }
                }
            }
            names.sort();
            values.push(json!(["translation_files", names]));
        }
    }
    use sha2::{Digest, Sha256};
    Ok(format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(&values).map_err(|e| e.to_string())?)
    ))
}
async fn sync_extras(
    app: &tauri::AppHandle,
    pool: &SqlitePool,
    scope: &str,
    options: &MigrationOptions,
) -> Result<(), String> {
    let mut failures = Vec::new();
    if options.groups {
        let rows = sqlx::query("SELECT * FROM groups ORDER BY id")
            .fetch_all(pool)
            .await
            .map_err(|e| e.to_string())?;
        let mut remote: Vec<Value> =
            serde_json::from_value(CLIENT.request(scope, "GET", "api/v1/groups", None).await?)
                .map_err(|e| e.to_string())?;
        for row in rows {
            if crate::audio::recording_commands::is_capture_busy() {
                return Err(
                    "Recording started; retry library migration after processing completes".into(),
                );
            }
            let local_id: String = row.get("id");
            let name: String = row.get("name");
            let target = if let Some(g) = remote.iter().find(|g| g["name"].as_str() == Some(&name))
            {
                g.clone()
            } else {
                let mut metadata = crate::server_transfer::row_json(row);
                metadata["migrated_local_id"] = json!(local_id);
                metadata.as_object_mut().map(|m| m.remove("folder_path"));
                let g = CLIENT
                    .request(
                        scope,
                        "POST",
                        "api/v1/groups",
                        Some(json!({"name":name,"metadata":metadata})),
                    )
                    .await?;
                remote.push(g.clone());
                g
            };
            if options.attachments {
                let target = target["id"]
                    .as_str()
                    .ok_or("Missing server group identity")?;
                let sources =
                    match crate::attachments::transfer_group_sources(pool, &local_id).await {
                        Ok(sources) => sources,
                        Err(error) => {
                            failures.push(format!("Group {name}: {error}"));
                            continue;
                        }
                    };
                for (path, display_name, included) in sources {
                    if let Err(error) = crate::server_files::upload_named_attachment(
                        app.clone(),
                        scope.into(),
                        "groups".into(),
                        target.into(),
                        path.to_string_lossy().into_owned(),
                        display_name,
                        included,
                    )
                    .await
                    {
                        failures.push(format!(
                            "Group {name}, attachment {}: {error}",
                            path.file_name().unwrap_or_default().to_string_lossy()
                        ));
                    }
                }
            }
        }
    }
    if options.voice_profiles {
        let rows = sqlx::query("SELECT id,display_name FROM people ORDER BY id")
            .fetch_all(pool)
            .await
            .map_err(|e| e.to_string())?;
        let mut contacts: Vec<Value> = serde_json::from_value(
            CLIENT
                .request(scope, "GET", "api/v1/workspace/contacts", None)
                .await?,
        )
        .map_err(|e| e.to_string())?;
        // Read the aggregate file once on a blocking worker, independent of the
        // number of contacts and whether live voice recognition is enabled.
        let names = rows
            .into_iter()
            .map(|r| (r.get::<String, _>("id"), r.get::<String, _>("display_name")))
            .collect::<std::collections::HashMap<_, _>>();
        let profiles =
            tokio::task::spawn_blocking(crate::diarization::voice_profiles::export_profiles)
                .await
                .map_err(|e| e.to_string())??;
        for profile in profiles {
            let profile_name = profile.name.clone();
            let result:Result<(),String>=async {
            let name = names
                .get(&profile.person_id)
                .cloned()
                .unwrap_or_else(|| profile.name.clone());
            let matches = contacts
                .iter()
                .filter(|c| {
                    c["data"]["displayName"]
                        .as_str()
                        .is_some_and(|n| n.eq_ignore_ascii_case(&name))
                })
                .collect::<Vec<_>>();
            if matches.len() > 1 {
                return Err(format!("Multiple server contacts named {name}; resolve the contact before retrying profile migration"));
            }
            let contact = if let Some(c) = matches.first() {
                (*c).clone()
            } else {
                let id = uuid::Uuid::new_v4().to_string();
                let c=CLIENT.request(scope,"PUT",&format!("api/v1/workspace/contacts/{id}"),Some(json!({"revision":0,"data":{"displayName":name,"notes":"","groups":[]}}))).await?;
                let mut c = c;
                c["id"] = json!(id);
                contacts.push(c.clone());
                c
            };
            let id = contact["id"]
                .as_str()
                .ok_or("Missing server contact identity")?;
            let path = format!("api/v1/workspace/voice_profiles/{id}");
            let current = CLIENT.request(scope, "GET", &path, None).await?;
            if current["data"]["embedding"]
                .as_array()
                .is_some_and(|a| !a.is_empty())
            {
                return Ok(());
            }
            CLIENT.request(scope,"PUT",&path,Some(json!({"revision":current["revision"],"data":{"person_id":id,"name":name,"embedding":profile.embedding,"samples":profile.samples,"model":profile.model}}))).await?;
            Ok(())
            }.await;
            if let Err(error) = result {
                failures.push(format!("Voice profile {profile_name}: {error}"));
            }
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        let remaining = failures.len().saturating_sub(10);
        Err(format!(
            "{}{}",
            failures.into_iter().take(10).collect::<Vec<_>>().join("; "),
            if remaining > 0 {
                format!("; and {remaining} more failures")
            } else {
                String::new()
            }
        ))
    }
}
async fn run(app: &tauri::AppHandle, pool: &SqlitePool, e: &mut Entry) -> Result<(), String> {
    if CLIENT.identity().await.as_deref() != Some(&e.destination) {
        return Err("Reconnect to the migration's original server account.".into());
    }
    if e.local_id == "@library-extras" {
        sync_extras(app, pool, &e.destination, &e.options).await?;
        e.state = "done".into();
        save(pool, e).await?;
        return Ok(());
    }
    if e.transfer_id.is_none() {
        let _files = crate::server_transfer::PREPARE.lock().await;
        let (mut manifest, mut files) =
            crate::server_transfer::migration_snapshot(pool, &e.local_id).await?;
        if !e.options.groups {
            manifest.group_name = None;
        }
        if !e.options.attachments {
            let excluded = manifest
                .assets
                .iter()
                .filter(|a| ["attachment", "image"].contains(&a.kind.as_str()))
                .map(|a| a.key.clone())
                .collect::<Vec<_>>();
            e.excluded_assets = !excluded.is_empty();
            manifest.assets.retain(|a| !excluded.contains(&a.key));
            files.retain(|f| !excluded.contains(&f.key));
        }
        let initial = manifest
            .content
            .metadata
            .as_object_mut()
            .and_then(|m| m.remove("migration_local_signature"))
            .and_then(|s| s.as_str().map(str::to_owned))
            .ok_or("Missing local snapshot signature")?;
        if e.replacement.is_none() {
            let conflicts = probe(e, &manifest.created_at).await?;
            if !conflicts.is_empty() {
                e.conflicts = conflicts;
                e.state = if e.skip_conflicts {
                    "skipped"
                } else {
                    "awaiting_conflict"
                }
                .into();
                return Ok(());
            }
        }
        let mut conn = pool.acquire().await.map_err(|e| e.to_string())?;
        let after = signature(&mut conn, &e.local_id).await?;
        drop(conn);
        if after != initial {
            return Err(
                "The meeting changed while preparing migration. Retry after editing finishes."
                    .into(),
            );
        }
        e.signature = Some(initial);
        e.folder =
            sqlx::query_scalar::<_, Option<String>>("SELECT folder_path FROM meetings WHERE id=?")
                .bind(&e.local_id)
                .fetch_optional(pool)
                .await
                .map_err(|e| e.to_string())?
                .flatten()
                .map(PathBuf::from);
        manifest.content.metadata["migration_import"] = json!(true);
        manifest.content.metadata["migration_source_recording_id"] =
            json!(format!("desktop:{}", e.local_id));
        manifest.content.metadata["remote_summary"] = json!(false);
        if let Some(target) = &e.replacement {
            manifest.recording_id = format!("migration:{}:{}", e.id, uuid::Uuid::new_v4());
            manifest.content.metadata["migration_replace"] =
                json!({"id":target.id,"revision":target.revision,"merge":e.merge});
        }
        let transfer = spool()
            .enqueue(e.destination.clone(), manifest, files.clone())
            .await?;
        let manifest = spool().manifest(&transfer.id).await?;
        e.sources = files
            .into_iter()
            .map(|f| {
                let a = manifest
                    .assets
                    .iter()
                    .find(|a| a.key == f.key)
                    .ok_or("Missing staged migration asset")?;
                Ok(Source {
                    key: f.key,
                    path: f.path,
                    size: a.size,
                    hash: a.sha256.clone(),
                })
            })
            .collect::<Result<_, String>>()?;
        e.transfer_id = Some(transfer.id);
        save(pool, e).await?;
    }
    let id = e
        .transfer_id
        .as_ref()
        .ok_or("Missing migration transfer")?
        .clone();
    let transfer = match spool().run(&CLIENT, &id).await {
        Ok(t) => t,
        Err(error) if error.contains("409") => {
            e.conflicts = probe(
                e,
                &sqlx::query_scalar::<_, String>("SELECT created_at FROM meetings WHERE id=?")
                    .bind(&e.local_id)
                    .fetch_one(pool)
                    .await
                    .map_err(|e| e.to_string())?,
            )
            .await?;
            e.state = "awaiting_conflict".into();
            e.error = Some("The server meeting changed. Review the conflict again.".into());
            return Ok(());
        }
        Err(error) => return Err(error),
    };
    e.remote_id = transfer.meeting_id.clone();
    let remote: Meeting = serde_json::from_value(
        CLIENT
            .request(
                &e.destination,
                "GET",
                &format!(
                    "api/v1/meetings/{}",
                    e.remote_id
                        .as_deref()
                        .ok_or("Missing verified server meeting")?
                ),
                None,
            )
            .await?,
    )
    .map_err(|e| e.to_string())?;
    if remote.status != "ready"
        || e.sources.iter().any(|s| {
            !remote.assets.iter().any(|a| {
                a.key == s.key
                    && meetily_server_client::audio_compression::verified_copy(
                        a,
                        s.size,
                        &s.hash,
                        &remote.content.metadata,
                    )
            })
        })
    {
        return Err(
            "Server verification does not match the migration snapshot; local data retained."
                .into(),
        );
    }
    e.state = "verified".into();
    save(pool, e).await?;
    if e.index_after {
        if let Err(error) = CLIENT
            .request(
                &e.destination,
                "POST",
                &format!("api/v1/meetings/{}/jobs", remote.id),
                Some(json!({"kind":"embed","revision":remote.revision})),
            )
            .await
        {
            e.error = Some(format!(
                "Transferred; server indexing was not queued: {error}"
            ));
        }
    }
    if e.delete_local && e.excluded_assets {
        e.error=Some("Transferred selected content; local meeting retained because attachments were excluded".into());
    }
    if e.delete_local && !e.excluded_assets {
        if let Err(error) = remove_local(app, pool, e).await {
            e.error = Some(format!(
                "Transferred; local copy retained or cleanup incomplete: {error}"
            ));
        }
    }
    e.state = "done".into();
    save(pool, e).await?;
    spool().release_uploaded_payload(&id).await?;
    spool().forget_uploaded(&id).await?;
    Ok(())
}
async fn remove_local(app: &tauri::AppHandle, pool: &SqlitePool, e: &Entry) -> Result<(), String> {
    if crate::audio::recording_commands::is_capture_busy() {
        return Err("Recording or post-call processing is active".into());
    }
    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;
    sqlx::query("UPDATE meetings SET folder_path=folder_path WHERE id=?")
        .bind(&e.local_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
    let present: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM meetings WHERE id=?)")
        .bind(&e.local_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
    if !present {
        return Ok(());
    }
    if Some(signature(&mut tx, &e.local_id).await?) != e.signature {
        return Err("The local meeting changed after it was queued".into());
    }
    let others: Vec<String> = sqlx::query_scalar(
        "SELECT folder_path FROM meetings WHERE id!=? AND folder_path IS NOT NULL",
    )
    .bind(&e.local_id)
    .fetch_all(&mut *tx)
    .await
    .map_err(|e| e.to_string())?;
    let roots = vec![
        crate::audio::recording_preferences::recordings_folder_for_import(app)
            .map_err(|e| e.to_string())?,
        crate::audio::recording_preferences::get_default_recordings_folder(),
        crate::paths::install_data_root(),
    ];
    let folder = e.folder.clone();
    let files = e.sources.clone();
    let verified = tokio::task::spawn_blocking(move || -> Result<Vec<PathBuf>, String> {
        let folder = match folder {
            Some(f) => crate::api::meeting_deletion::checked_folder(&f, &roots, &others)?,
            None => None,
        };
        let attachments = crate::paths::install_data_root().join("attachments");
        let mut paths = vec![];
        for f in &files {
            let metadata = std::fs::symlink_metadata(&f.path).map_err(|e| e.to_string())?;
            if !metadata.is_file() || metadata.file_type().is_symlink() {
                return Err("Source path was redirected".into());
            }
            let resolved = f.path.canonicalize().map_err(|e| e.to_string())?;
            let in_folder = folder
                .as_ref()
                .is_some_and(|root| resolved.starts_with(root));
            let managed = f
                .key
                .strip_prefix("attachment:")
                .filter(|id| uuid::Uuid::parse_str(id).is_ok())
                .map(|id| attachments.join(id));
            if !in_folder
                && !managed.is_some_and(|root| {
                    root.canonicalize()
                        .ok()
                        .is_some_and(|root| resolved.starts_with(root))
                })
            {
                return Err("Shared or external file retained".into());
            }
            if digest(&resolved)? != (f.size, f.hash.clone()) {
                return Err("Source file changed after transfer".into());
            }
            paths.push(resolved);
        }
        Ok(paths)
    })
    .await
    .map_err(|e| e.to_string())??;
    // Commit database deletion before touching files, as with ordinary local deletion.
    sqlx::query("DELETE FROM transcript_annotations WHERE meeting_id=?")
        .bind(&e.local_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
    sqlx::query("DELETE FROM attachments WHERE meeting_id=?")
        .bind(&e.local_id)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
    crate::database::repositories::meeting::delete_meeting_with_transaction(&mut tx, &e.local_id)
        .await
        .map_err(|e| e.to_string())?;
    tx.commit().await.map_err(|e| e.to_string())?;
    let receipts = e.sources.clone();
    tokio::task::spawn_blocking(move || -> Result<(), String> {
        for (path, receipt) in verified.into_iter().zip(receipts) {
            // Recheck after the commit too: never delete a file changed by an external editor.
            if digest(&path)? != (receipt.size, receipt.hash) {
                return Err("File changed during cleanup; remaining files retained".into());
            }
            let meta = std::fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
            if meta.file_type().is_symlink() {
                return Err("Redirected file retained".into());
            }
            std::fs::remove_file(path).map_err(|e| e.to_string())?;
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}
pub fn resume(app: tauri::AppHandle, pool: SqlitePool) {
    if RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    tauri::async_runtime::spawn(async move {
        if let Err(error) = schema(&pool).await {
            log::warn!("Migration queue unavailable: {error}");
            RUNNING.store(false, Ordering::SeqCst);
            return;
        }
        // A process exit cannot discard an entry or turn it into an implicit overwrite.
        if let Ok(rows) =
            sqlx::query_scalar::<_, String>("SELECT payload FROM meeting_migration_entries")
                .fetch_all(&pool)
                .await
        {
            for raw in rows {
                if let Ok(mut e) = serde_json::from_str::<Entry>(&raw) {
                    if e.state == "working" || e.state == "verified" {
                        e.state = "queued".into();
                        let _ = save(&pool, &e).await;
                    }
                }
            }
        }
        loop {
            if !crate::audio::recording_commands::is_capture_busy() {
                if let Some(scope) = CLIENT.identity().await {
                    if let Ok(rows) = entries(&pool, &scope).await {
                        for mut e in rows.into_iter().filter(|e| e.state == "queued") {
                            if CLIENT.identity().await.as_deref() != Some(&scope)
                                || crate::audio::recording_commands::is_capture_busy()
                            {
                                break;
                            }
                            {
                                let _guard = EDIT.lock().await;
                                let fresh = entries(&pool, &scope).await.unwrap_or_default();
                                if !fresh.iter().any(|v| v.id == e.id && v.state == "queued") {
                                    continue;
                                }
                                e.state = "working".into();
                                if save(&pool, &e).await.is_err() {
                                    continue;
                                }
                            }
                            if let Err(error) = run(&app, &pool, &mut e).await {
                                e.state = "failed".into();
                                e.error = Some(error);
                            }
                            let _guard = EDIT.lock().await;
                            let _ = save(&pool, &e).await;
                        }
                    }
                }
            }
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        }
    });
}
#[tauri::command]
pub async fn get_meetily_migration(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<Value, String> {
    resume(app, state.db_manager.pool().clone());
    let scope = CLIENT
        .identity()
        .await
        .ok_or("Connect to the destination server first")?;
    let rows = entries(state.db_manager.pool(), &scope).await?;
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM meetings")
        .fetch_one(state.db_manager.pool())
        .await
        .map_err(|e| e.to_string())?;
    Ok(json!({"destination":scope,"localCount":count,"entries":rows}))
}
#[tauri::command]
pub async fn start_meetily_migration(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    destination: String,
    delete_local: bool,
    index_after: bool,
    skip_conflicts: bool,
    migration_options: Option<MigrationOptions>,
) -> Result<(), String> {
    if CLIENT.identity().await.as_deref() != Some(&destination) {
        return Err("The destination account changed".into());
    }
    CLIENT
        .request(
            &destination,
            "POST",
            "api/v1/migrations/probe",
            Some(json!({"recordingId":"migration-capability-check","title":"","createdAt":""})),
        )
        .await?;
    let pool = state.db_manager.pool();
    schema(pool).await?;
    let _guard = EDIT.lock().await;
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM meetings")
        .fetch_one(pool)
        .await
        .map_err(|e| e.to_string())?;
    if count > 10000 {
        return Err(
            "Migrate at most 10,000 local meetings per queue; use a smaller local library first."
                .into(),
        );
    }
    let options = migration_options.unwrap_or_default();
    let current = entries(pool, &destination).await?;
    if (options.groups || options.voice_profiles)
        && !current.iter().any(|e| {
            e.local_id == "@library-extras" && !["done", "skipped"].contains(&e.state.as_str())
        })
    {
        save(
            pool,
            &Entry {
                id: uuid::Uuid::new_v4().to_string(),
                destination: destination.clone(),
                local_id: "@library-extras".into(),
                title: "Groups, group attachments and speaker profiles".into(),
                state: "queued".into(),
                delete_local: false,
                index_after: false,
                skip_conflicts: true,
                options: options.clone(),
                excluded_assets: false,
                error: None,
                conflicts: vec![],
                replacement: None,
                merge: false,
                transfer_id: None,
                remote_id: None,
                signature: None,
                sources: vec![],
                folder: None,
            },
        )
        .await?;
    }
    let rows = sqlx::query("SELECT id,title FROM meetings ORDER BY created_at,id LIMIT 10000")
        .fetch_all(pool)
        .await
        .map_err(|e| e.to_string())?;
    for row in rows {
        let local_id: String = row.get("id");
        if current
            .iter()
            .any(|e| e.local_id == local_id && !["done", "skipped"].contains(&e.state.as_str()))
        {
            continue;
        }
        let e = Entry {
            id: uuid::Uuid::new_v4().to_string(),
            destination: destination.clone(),
            local_id,
            title: row.get("title"),
            state: "queued".into(),
            delete_local,
            index_after,
            skip_conflicts,
            options: options.clone(),
            excluded_assets: false,
            error: None,
            conflicts: vec![],
            replacement: None,
            merge: false,
            transfer_id: None,
            remote_id: None,
            signature: None,
            sources: vec![],
            folder: None,
        };
        save(pool, &e).await?;
    }
    drop(_guard);
    resume(app, pool.clone());
    Ok(())
}
#[tauri::command]
pub async fn control_meetily_migration(
    state: tauri::State<'_, AppState>,
    id: Option<String>,
    action: String,
    conflict_id: Option<String>,
) -> Result<(), String> {
    let scope = CLIENT
        .identity()
        .await
        .ok_or("Connect to the original server account")?;
    let pool = state.db_manager.pool();
    let _guard = EDIT.lock().await;
    for mut e in entries(pool, &scope)
        .await?
        .into_iter()
        .filter(|e| id.as_deref().is_none_or(|id| id == e.id))
    {
        match action.as_str() {
            "clear" if ["done", "skipped"].contains(&e.state.as_str()) => {
                sqlx::query("DELETE FROM meeting_migration_entries WHERE id=? AND destination=?")
                    .bind(&e.id)
                    .bind(&scope)
                    .execute(pool)
                    .await
                    .map_err(|e| e.to_string())?;
                continue;
            }
            "pause" if e.state == "queued" => e.state = "paused".into(),
            "resume" if e.state == "paused" => e.state = "queued".into(),
            "retry" if e.state == "failed" => {
                e.state = "queued".into();
                e.error = None;
            }
            "skip"
                if ["awaiting_conflict", "paused", "queued", "failed"]
                    .contains(&e.state.as_str()) =>
            {
                e.state = "skipped".into()
            }
            "overwrite" | "merge" if e.state == "awaiting_conflict" => {
                e.merge = action == "merge";
                e.replacement = Some(
                    e.conflicts
                        .iter()
                        .find(|c| {
                            Some(c.id.as_str()) == conflict_id.as_deref() && c.status == "ready"
                        })
                        .cloned()
                        .ok_or("Choose a finalized server meeting to overwrite")?,
                );
                // A stale replacement generation is retained until the fresh upload verifies.
                e.transfer_id = None;
                e.state = "queued".into();
                e.error = None;
            }
            _ => continue,
        }
        save(pool, &e).await?;
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn local_signature_tracks_note_edits_and_queue_is_account_scoped() {
        let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::raw_sql("CREATE TABLE meetings(id TEXT,title TEXT);CREATE TABLE meeting_notes(meeting_id TEXT,notes TEXT);INSERT INTO meetings VALUES('m','Call');INSERT INTO meeting_notes VALUES('m','first');").execute(&pool).await.unwrap();
        let mut conn = pool.acquire().await.unwrap();
        let first = signature(&mut conn, "m").await.unwrap();
        sqlx::query("UPDATE meeting_notes SET notes='edited'")
            .execute(&mut *conn)
            .await
            .unwrap();
        assert_ne!(first, signature(&mut conn, "m").await.unwrap());
        drop(conn);
        let e = Entry {
            id: "e".into(),
            destination: "account-a".into(),
            local_id: "m".into(),
            title: "Call".into(),
            state: "awaiting_conflict".into(),
            delete_local: false,
            index_after: false,
            skip_conflicts: false,
            options: MigrationOptions::default(),
            excluded_assets: false,
            error: None,
            conflicts: vec![],
            replacement: None,
            merge: false,
            transfer_id: None,
            remote_id: None,
            signature: None,
            sources: vec![],
            folder: None,
        };
        let mut legacy = serde_json::to_value(&e).unwrap();
        legacy.as_object_mut().unwrap().remove("options");
        legacy.as_object_mut().unwrap().remove("excluded_assets");
        let restored: Entry = serde_json::from_value(legacy).unwrap();
        assert!(restored.options.groups);
        assert!(restored.options.attachments);
        assert!(!restored.options.voice_profiles);
        schema(&pool).await.unwrap();
        save(&pool, &e).await.unwrap();
        assert_eq!(
            entries(&pool, "account-a").await.unwrap()[0].state,
            "awaiting_conflict"
        );
        assert!(entries(&pool, "account-b").await.unwrap().is_empty());
    }
}

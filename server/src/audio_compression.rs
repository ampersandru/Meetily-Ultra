//! Owner-scoped Opus jobs. One worker compresses outside storage/inference locks.
use crate::{internal, ApiError, App};
use axum::{
    extract::State,
    http::HeaderMap,
    routing::{get, post},
    Json, Router,
};
use meetily_server_client::{
    audio_compression::{opus_channels, transcode, Receipt, Settings},
    transfer::digest,
};
use serde_json::{json, Value};
use sqlx::Row;
use std::path::PathBuf;
pub fn routes() -> Router<App> {
    Router::new()
        .route(
            "/api/v1/audio-compression/settings",
            get(read_settings).put(save_settings),
        )
        .route("/api/v1/audio-compression/jobs", get(jobs).post(bulk))
        .route("/api/v1/audio-compression/clear", post(clear))
}
pub(crate) async fn schema(app: &App) -> Result<(), ApiError> {
    sqlx::query("CREATE TABLE IF NOT EXISTS audio_compression_jobs(id TEXT PRIMARY KEY,owner_id TEXT NOT NULL,meeting_id TEXT NOT NULL,state TEXT NOT NULL,payload TEXT NOT NULL,error TEXT,created_at INTEGER NOT NULL)").execute(&app.db).await.map_err(internal)?;
    sqlx::query("CREATE UNIQUE INDEX IF NOT EXISTS compression_active_meeting ON audio_compression_jobs(owner_id,meeting_id) WHERE state IN ('queued','running')").execute(&app.db).await.map_err(internal)?;
    Ok(())
}
async fn settings(app: &App, owner: &str) -> Result<Settings, ApiError> {
    let raw:Option<String>=sqlx::query_scalar("SELECT payload FROM workspace_documents WHERE owner_id=? AND kind='preferences' AND id='audio-compression'").bind(owner).fetch_optional(&app.db).await.map_err(internal)?;
    let mut options: Settings = raw
        .map(|s| serde_json::from_str(&s).map_err(internal))
        .unwrap_or(Ok(Settings::default()))?;
    if crate::admin_policy::compression_required(app, owner).await? {
        options.enabled = true;
    }
    Ok(options)
}
async fn read_settings(
    State(app): State<App>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    let (user, _) = app.authenticate(&headers).await?;
    let mut value = serde_json::to_value(settings(&app, &user.id).await?).map_err(internal)?;
    value["required"] = json!(crate::admin_policy::compression_required(&app, &user.id).await?);
    Ok(Json(value))
}
async fn save_settings(
    State(app): State<App>,
    headers: HeaderMap,
    Json(input): Json<Settings>,
) -> Result<Json<Settings>, ApiError> {
    let (user, _) = app.authenticate(&headers).await?;
    if !input.enabled && crate::admin_policy::compression_required(&app, &user.id).await? {
        return Err(ApiError(
            axum::http::StatusCode::FORBIDDEN,
            "compression_required_by_administrator",
        ));
    }
    input.validate().map_err(|_| {
        ApiError(
            axum::http::StatusCode::BAD_REQUEST,
            "invalid_audio_compression_settings",
        )
    })?;
    sqlx::query("INSERT INTO workspace_documents(owner_id,kind,id,payload,revision) VALUES(?,'preferences','audio-compression',?,1) ON CONFLICT(owner_id,kind,id) DO UPDATE SET payload=excluded.payload,revision=workspace_documents.revision+1").bind(user.id).bind(serde_json::to_string(&input).map_err(internal)?).execute(&app.db).await.map_err(internal)?;
    Ok(Json(input))
}
pub async fn admit(app: &App, owner: &str, id: &str, explicit: bool) -> Result<bool, ApiError> {
    schema(app).await?;
    let options = settings(app, owner).await?;
    if !explicit && !options.enabled {
        return Ok(false);
    }
    let active:bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM audio_compression_jobs WHERE owner_id=? AND meeting_id=? AND state IN ('queued','running'))").bind(owner).bind(id).fetch_one(&app.db).await.map_err(internal)?;
    if active {
        return Ok(false);
    }
    sqlx::query("INSERT OR IGNORE INTO audio_compression_jobs(id,owner_id,meeting_id,state,payload,created_at) VALUES(?,?,?,'queued',?,?)").bind(uuid::Uuid::new_v4().to_string()).bind(owner).bind(id).bind(json!({"settings":options}).to_string()).bind(crate::now()).execute(&app.db).await.map_err(internal)?;
    Ok(true)
}
async fn bulk(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>, ApiError> {
    let (user, _) = app.authenticate(&headers).await?;
    let _guard = app.storage.lock().await;
    let ids:Vec<String>=sqlx::query_scalar("SELECT id FROM library_meetings WHERE owner_id=? AND deleted=0 AND status='ready' ORDER BY created_at,id LIMIT 10001").bind(&user.id).fetch_all(&app.db).await.map_err(internal)?;
    if ids.len() > 10000 {
        return Err(ApiError(
            axum::http::StatusCode::BAD_REQUEST,
            "compression_queue_limit_10000",
        ));
    }
    let mut count = 0;
    for id in ids {
        if admit(&app, &user.id, &id, true).await? {
            count += 1;
        }
    }
    Ok(Json(json!({"queued":count})))
}
async fn jobs(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>, ApiError> {
    let (user, _) = app.authenticate(&headers).await?;
    schema(&app).await?;
    let rows=sqlx::query("SELECT j.id,j.meeting_id,j.state,j.error,j.payload,m.title FROM audio_compression_jobs j JOIN library_meetings m ON m.id=j.meeting_id WHERE j.owner_id=? ORDER BY j.created_at DESC LIMIT 500").bind(user.id).fetch_all(&app.db).await.map_err(internal)?;
    Ok(Json(json!(rows.into_iter().map(|r|json!({"id":r.get::<String,_>("id"),"meetingId":r.get::<String,_>("meeting_id"),"state":r.get::<String,_>("state"),"title":r.get::<String,_>("title"),"error":r.get::<Option<String>,_>("error"),"bytesSaved":serde_json::from_str::<Value>(r.get("payload")).ok().and_then(|v|v["bytesSaved"].as_u64())})).collect::<Vec<_>>())))
}
async fn clear(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>, ApiError> {
    let (user, _) = app.authenticate(&headers).await?;
    schema(&app).await?;
    sqlx::query("DELETE FROM audio_compression_jobs WHERE owner_id=? AND state IN ('done','failed') AND json_extract(payload,'$.pending') IS NULL").bind(user.id).execute(&app.db).await.map_err(internal)?;
    Ok(Json(json!({"cleared":true})))
}
fn ffmpeg() -> PathBuf {
    std::env::var_os("MEETILY_FFMPEG_BIN")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("ffmpeg"))
}
/// Repair an interrupted swap against the database hash before accepting traffic.
pub async fn recover(app: &App) -> Result<(), ApiError> {
    schema(app).await?;
    let _guard = app.storage.lock().await;
    let rows=sqlx::query("SELECT id,payload FROM audio_compression_jobs WHERE state='running' OR json_extract(payload,'$.pending') IS NOT NULL").fetch_all(&app.db).await.map_err(internal)?;
    for row in rows {
        let id: String = row.get("id");
        let mut payload: Value = serde_json::from_str(row.get("payload")).map_err(internal)?;
        let result = async {
            if !payload["pending"].is_null() {
                let receipt: Receipt =
                    serde_json::from_value(payload["pending"]["receipt"].clone())
                        .map_err(|e| e.to_string())?;
                let asset = payload["pending"]["assetId"]
                    .as_str()
                    .ok_or("Invalid compression journal")?
                    .to_string();
                if uuid::Uuid::parse_str(&asset).is_err()
                    || receipt.source != app.media.join(&asset)
                    || receipt.output.parent() != Some(app.media.as_path())
                    || !receipt
                        .output
                        .file_name()
                        .and_then(|s| s.to_str())
                        .is_some_and(|s| s.starts_with(&format!(".opus-{asset}-")))
                {
                    return Err("Compression journal path was redirected".into());
                }
                let backup = app.media.join(format!(".opus-original-{asset}"));
                let current: Option<String> =
                    sqlx::query_scalar("SELECT sha256 FROM library_assets WHERE id=?")
                        .bind(&asset)
                        .fetch_optional(&app.db)
                        .await
                        .map_err(|e| e.to_string())?;
                if backup.exists() {
                    let b = backup.clone();
                    if tokio::task::spawn_blocking(move || digest(&b))
                        .await
                        .map_err(|e| e.to_string())??
                        .1
                        != receipt.original_hash
                    {
                        return Err("Compression backup changed; files retained".into());
                    }
                    if current.as_deref() == Some(&receipt.hash) {
                        let source = receipt.source.clone();
                        if tokio::task::spawn_blocking(move || digest(&source))
                            .await
                            .map_err(|e| e.to_string())??
                            .1
                            != receipt.hash
                        {
                            return Err("Compressed file changed; backup retained".into());
                        }
                        tokio::fs::remove_file(&backup)
                            .await
                            .map_err(|e| e.to_string())?;
                    } else if current.as_deref() == Some(&receipt.original_hash) {
                        tokio::fs::rename(&backup, &receipt.source)
                            .await
                            .map_err(|e| e.to_string())?;
                    } else {
                        return Err(
                            "Compression journal no longer matches the asset; backup retained"
                                .into(),
                        );
                    }
                }
                if receipt.output.exists() {
                    let output = receipt.output.clone();
                    if tokio::task::spawn_blocking(move || digest(&output))
                        .await
                        .map_err(|e| e.to_string())??
                        .1
                        == receipt.hash
                    {
                        tokio::fs::remove_file(&receipt.output)
                            .await
                            .map_err(|e| e.to_string())?;
                    }
                }
                payload
                    .as_object_mut()
                    .ok_or("Invalid compression payload")?
                    .remove("pending");
            }
            Ok::<_, String>(())
        }
        .await;
        sqlx::query("UPDATE audio_compression_jobs SET state=?,payload=?,error=? WHERE id=?")
            .bind(if result.is_ok() { "queued" } else { "failed" })
            .bind(payload.to_string())
            .bind(result.err())
            .bind(id)
            .execute(&app.db)
            .await
            .map_err(internal)?;
    }
    Ok(())
}

pub async fn run_one(app: &App) -> Result<bool, String> {
    schema(app).await.map_err(|e| format!("{e:?}"))?;
    let row=sqlx::query("SELECT j.* FROM audio_compression_jobs j JOIN library_meetings m ON m.id=j.meeting_id WHERE j.state='queued' AND m.deleted=0 AND m.status='ready' AND NOT EXISTS(SELECT 1 FROM processing_jobs p WHERE p.meeting_id=m.id AND p.state IN ('queued','running','cancel_requested')) AND NOT EXISTS(SELECT 1 FROM attachment_jobs a JOIN library_assets x ON x.id=a.asset_id WHERE x.meeting_id=m.id AND a.state IN ('queued','running')) ORDER BY j.created_at,j.id LIMIT 1").fetch_optional(&app.db).await.map_err(|e|e.to_string())?;
    let Some(row) = row else { return Ok(false) };
    let id: String = row.get("id");
    let owner: String = row.get("owner_id");
    let meeting: String = row.get("meeting_id");
    let mut payload: Value = serde_json::from_str(row.get("payload")).map_err(|e| e.to_string())?;
    let options: Settings =
        serde_json::from_value(payload["settings"].clone()).map_err(|e| e.to_string())?;
    let claimed = sqlx::query(
        "UPDATE audio_compression_jobs SET state='running' WHERE id=? AND state='queued'",
    )
    .bind(&id)
    .execute(&app.db)
    .await
    .map_err(|e| e.to_string())?
    .rows_affected();
    if claimed != 1 {
        return Ok(false);
    }
    let result=async{
  let current=crate::library::owned(app,&owner,&meeting).await.map_err(|e|format!("{e:?}"))?;
  for asset in current.assets.into_iter().filter(|a|a.complete&&["audio","microphone","system"].contains(&a.kind.as_str())){
   let source=app.media.join(&asset.id);if opus_channels(&source).is_ok(){continue;}
   let output=app.media.join(format!(".opus-{}-{}.ogg",asset.id,uuid::Uuid::new_v4()));
   let Some(receipt)=transcode(&ffmpeg(),&source,&output,&options).await? else{continue};
   let _guard=app.storage.lock().await;
   let now=crate::library::owned(app,&owner,&meeting).await.map_err(|e|format!("{e:?}"))?;
   let original=now.assets.iter().find(|a|a.id==asset.id&&a.sha256==receipt.original_hash&&a.size==receipt.original_size).ok_or("Audio changed during compression")?;
   let running:bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM processing_jobs WHERE meeting_id=? AND state IN ('running','queued','cancel_requested'))").bind(&meeting).fetch_one(&app.db).await.map_err(|e|e.to_string())?;if running{return Err("Processing resumed; original audio retained".into());}
   payload["pending"]=json!({"assetId":asset.id,"receipt":receipt});sqlx::query("UPDATE audio_compression_jobs SET payload=? WHERE id=?").bind(payload.to_string()).bind(&id).execute(&app.db).await.map_err(|e|e.to_string())?;
   let backup=app.media.join(format!(".opus-original-{}",asset.id));tokio::fs::copy(&source,&backup).await.map_err(|e|e.to_string())?;
   let verify=source.clone();if tokio::task::spawn_blocking(move||digest(&verify)).await.map_err(|e|e.to_string())??!=(receipt.original_size,receipt.original_hash.clone()){return Err("Source changed before compression swap".into());}
   tokio::fs::rename(&output,&source).await.map_err(|e|e.to_string())?;
   let update=async{
    let mut content=now.content.clone();let stem=std::path::Path::new(&original.name).file_stem().and_then(|s|s.to_str()).unwrap_or("audio");
    content.metadata["audio_compression"][&asset.id]=json!({"originalSize":receipt.original_size,"originalHash":receipt.original_hash,"size":receipt.size,"hash":receipt.hash,"codec":"opus","channels":receipt.channels,"bitrateKbps":receipt.bitrate_kbps});
    let mut tx=app.db.begin().await.map_err(|e|e.to_string())?;
    sqlx::query("UPDATE library_assets SET name=?,size=?,offset=?,sha256=? WHERE id=? AND sha256=?").bind(format!("{stem}.ogg")).bind(receipt.size as i64).bind(receipt.size as i64).bind(&receipt.hash).bind(&asset.id).bind(&asset.sha256).execute(&mut *tx).await.map_err(|e|e.to_string())?;
    let changed=sqlx::query("UPDATE library_meetings SET content=?,revision=revision+1 WHERE id=? AND owner_id=? AND revision=? AND deleted=0").bind(serde_json::to_string(&content).map_err(|e|e.to_string())?).bind(&meeting).bind(&owner).bind(now.revision).execute(&mut *tx).await.map_err(|e|e.to_string())?.rows_affected();if changed!=1{return Err("Meeting changed during compression".to_string());}
    payload["bytesSaved"]=json!(payload["bytesSaved"].as_u64().unwrap_or(0)+receipt.original_size-receipt.size);sqlx::query("UPDATE audio_compression_jobs SET payload=? WHERE id=?").bind(payload.to_string()).bind(&id).execute(&mut *tx).await.map_err(|e|e.to_string())?;
    tx.commit().await.map_err(|e|e.to_string())?;Ok::<_,String>(())
   }.await;
   if let Err(error)=update{tokio::fs::rename(&backup,&source).await.map_err(|e|e.to_string())?;return Err(error);}
   tokio::fs::remove_file(backup).await.map_err(|e|e.to_string())?;
   payload.as_object_mut().unwrap().remove("pending");sqlx::query("UPDATE audio_compression_jobs SET payload=? WHERE id=?").bind(payload.to_string()).bind(&id).execute(&app.db).await.map_err(|e|e.to_string())?;
  }Ok::<_,String>(())
 }.await;
    sqlx::query("UPDATE audio_compression_jobs SET state=?,error=? WHERE id=?")
        .bind(if result.is_ok() { "done" } else { "failed" })
        .bind(result.as_ref().err())
        .bind(&id)
        .execute(&app.db)
        .await
        .map_err(|e| e.to_string())?;
    result.map(|_| true)
}
pub async fn worker(app: App) {
    if let Err(error) = recover(&app).await {
        eprintln!("Audio compression recovery requires attention: {error:?}");
        return;
    }
    loop {
        if let Err(error) = run_one(&app).await {
            eprintln!("Audio compression job failed: {error}");
        }
        tokio::time::sleep(std::time::Duration::from_secs(3)).await;
    }
}

#[cfg(test)]
mod fixture_tests {
    use super::*;
    #[tokio::test]
    #[ignore = "requires MEETILY_FFMPEG_BIN; generated streaming and short audio only"]
    async fn unknown_duration_and_short_audio_use_decoded_timestamps() {
        let ffmpeg = PathBuf::from(std::env::var_os("MEETILY_FFMPEG_BIN").expect("fixture FFmpeg"));
        let temp = tempfile::tempdir().unwrap();
        let streaming = temp.path().join("stream.webm");
        let generated = tokio::process::Command::new(&ffmpeg)
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=3",
                "-c:a",
                "libopus",
                "-b:a",
                "128k",
                "-live",
                "1",
            ])
            .arg(&streaming)
            .output()
            .await
            .unwrap();
        assert!(
            generated.status.success(),
            "{}",
            String::from_utf8_lossy(&generated.stderr)
        );
        let probe = tokio::process::Command::new(&ffmpeg)
            .args(["-hide_banner", "-i"])
            .arg(&streaming)
            .args(["-t", "0", "-f", "null", "-"])
            .output()
            .await
            .unwrap();
        assert!(String::from_utf8_lossy(&probe.stderr).contains("Duration: N/A"));
        let settings = Settings {
            enabled: true,
            bitrate_kbps: 32,
            channels: 1,
        };
        let result = transcode(
            &ffmpeg,
            &streaming,
            &temp.path().join("stream.ogg"),
            &settings,
        )
        .await
        .unwrap()
        .unwrap();
        assert!(result.duration > 2.9);
        assert!(result.duration < 3.2);
        let short = temp.path().join("short.wav");
        assert!(tokio::process::Command::new(&ffmpeg)
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=0.02",
                "-c:a",
                "pcm_s16le"
            ])
            .arg(&short)
            .output()
            .await
            .unwrap()
            .status
            .success());
        let before = digest(&short).unwrap();
        let result = transcode(&ffmpeg, &short, &temp.path().join("short.ogg"), &settings)
            .await
            .unwrap()
            .unwrap();
        assert!(result.duration > 0.);
        assert_eq!(digest(&short).unwrap(), before);
        let invalid = temp.path().join("invalid.wav");
        tokio::fs::write(&invalid, b"invalid audio fixture")
            .await
            .unwrap();
        assert!(transcode(
            &ffmpeg,
            &invalid,
            &temp.path().join("invalid.ogg"),
            &settings
        )
        .await
        .unwrap_err()
        .contains("No verifiable audio samples"));
        assert_eq!(
            tokio::fs::read(invalid).await.unwrap(),
            b"invalid audio fixture"
        );
    }

    #[tokio::test]
    #[ignore = "requires MEETILY_FFMPEG_BIN; generated sine audio only"]
    async fn opus_fixture_roundtrip_preserves_originals_receipts_and_recovers_swaps() {
        let ffmpeg = std::env::var_os("MEETILY_FFMPEG_BIN")
            .map(PathBuf::from)
            .expect("set MEETILY_FFMPEG_BIN");
        let tmp = tempfile::tempdir().unwrap();
        let input = tmp.path().join("source.wav");
        let result = tokio::process::Command::new(&ffmpeg)
            .args([
                "-hide_banner",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=440:duration=4",
                "-ac",
                "2",
                "-c:a",
                "pcm_s16le",
            ])
            .arg(&input)
            .output()
            .await
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let original = digest(&input).unwrap();
        for channels in [1, 2] {
            let options = Settings {
                enabled: true,
                bitrate_kbps: 48,
                channels,
            };
            let output = tmp.path().join(format!("test-{channels}.ogg"));
            let r = transcode(&ffmpeg, &input, &output, &options)
                .await
                .unwrap()
                .unwrap();
            assert!(r.size < original.0);
            assert_eq!(opus_channels(&output).unwrap(), channels);
            assert!((r.duration - 4.).abs() < 0.1);
            assert_eq!(digest(&input).unwrap(), original);
        }
        assert!(transcode(
            &tmp.path().join("missing-ffmpeg"),
            &input,
            &tmp.path().join("bad.ogg"),
            &Settings::default()
        )
        .await
        .is_err());
        assert_eq!(digest(&input).unwrap(), original);
        let app = App::open(&tmp.path().join("server.sqlite3")).await.unwrap();
        app.bootstrap("admin", "synthetic-password".into())
            .await
            .unwrap();
        let owner: String = sqlx::query_scalar("SELECT id FROM users WHERE username='admin'")
            .fetch_one(&app.db)
            .await
            .unwrap();
        let meeting = uuid::Uuid::new_v4().to_string();
        let asset = uuid::Uuid::new_v4().to_string();
        let content = json!({"transcripts":[{"id":"t","transcript":"Synthetic fixture","audio_start_time":0.5,"audio_end_time":3.5,"speaker":"Pat"}],"notes":null,"summary":null,"metadata":{}});
        sqlx::query("INSERT INTO library_meetings(id,owner_id,recording_id,title,created_at,duration,status,content,manifest_hash) VALUES(?,?,'fixture','Fixture','2026-12-21T12:00:00Z',4,'ready',?,'fixture')").bind(&meeting).bind(&owner).bind(content.to_string()).execute(&app.db).await.unwrap();
        sqlx::query("INSERT INTO library_assets(id,meeting_id,asset_key,name,kind,size,sha256,offset,complete) VALUES(?,?,'audio','audio.wav','audio',?,?,?,1)").bind(&asset).bind(&meeting).bind(original.0 as i64).bind(&original.1).bind(original.0 as i64).execute(&app.db).await.unwrap();
        tokio::fs::copy(&input, app.media.join(&asset))
            .await
            .unwrap();
        sqlx::query("INSERT INTO workspace_documents(owner_id,kind,id,payload,revision) VALUES(?,'preferences','audio-compression',?,1)").bind(&owner).bind(json!({"enabled":true,"bitrateKbps":48,"channels":1}).to_string()).execute(&app.db).await.unwrap();
        assert!(admit(&app, &owner, &meeting, true).await.unwrap());
        assert!(run_one(&app).await.unwrap());
        let updated = crate::library::owned(&app, &owner, &meeting).await.unwrap();
        assert_eq!(
            updated.content.transcripts,
            serde_json::from_value::<meetily_server_client::library::Content>(content.clone())
                .unwrap()
                .transcripts
        );
        let current = &updated.assets[0];
        assert!(current.name.ends_with(".ogg"));
        assert_eq!(opus_channels(&app.media.join(&asset)).unwrap(), 1);
        assert!(meetily_server_client::audio_compression::verified_copy(
            current,
            original.0,
            &original.1,
            &updated.content.metadata
        ));
        assert!(!meetily_server_client::audio_compression::verified_copy(
            current,
            original.0,
            "wrong",
            &updated.content.metadata
        ));
        // Crash after the file swap but before the database update: restore exact input.
        let output = app.media.join(format!(".opus-{asset}-recovery.ogg"));
        let r = transcode(
            &ffmpeg,
            &input,
            &output,
            &Settings {
                enabled: true,
                bitrate_kbps: 48,
                channels: 1,
            },
        )
        .await
        .unwrap()
        .unwrap();
        let mut r = r;
        r.source = app.media.join(&asset);
        let backup = app.media.join(format!(".opus-original-{asset}"));
        tokio::fs::copy(&input, &backup).await.unwrap();
        tokio::fs::rename(&output, &r.source).await.unwrap();
        sqlx::query(
            "UPDATE library_assets SET name='audio.wav',size=?,sha256=?,offset=? WHERE id=?",
        )
        .bind(original.0 as i64)
        .bind(&original.1)
        .bind(original.0 as i64)
        .bind(&asset)
        .execute(&app.db)
        .await
        .unwrap();
        sqlx::query("UPDATE library_meetings SET content=? WHERE id=?")
            .bind(content.to_string())
            .bind(&meeting)
            .execute(&app.db)
            .await
            .unwrap();
        sqlx::query("UPDATE audio_compression_jobs SET state='running',payload=? WHERE meeting_id=?").bind(json!({"settings":{"enabled":true,"bitrateKbps":48,"channels":1},"pending":{"assetId":asset,"receipt":r}}).to_string()).bind(&meeting).execute(&app.db).await.unwrap();
        recover(&app).await.unwrap();
        assert_eq!(digest(&app.media.join(&asset)).unwrap(), original);
        assert!(!backup.exists());
        assert!(run_one(&app).await.unwrap());
        // Crash after committing the new database hash: keep Opus, retire only its backup.
        let current = crate::library::owned(&app, &owner, &meeting)
            .await
            .unwrap()
            .assets
            .remove(0);
        let mut r = r;
        r.size = current.size;
        r.hash = current.sha256.clone();
        tokio::fs::copy(&input, &backup).await.unwrap();
        sqlx::query("UPDATE audio_compression_jobs SET state='running',payload=? WHERE meeting_id=?").bind(json!({"settings":{"enabled":true,"bitrateKbps":48,"channels":1},"pending":{"assetId":asset,"receipt":r}}).to_string()).bind(&meeting).execute(&app.db).await.unwrap();
        recover(&app).await.unwrap();
        assert_eq!(digest(&app.media.join(&asset)).unwrap().1, current.sha256);
        assert!(!backup.exists());
        assert_eq!(digest(&input).unwrap(), original);
        // A lost finalization acknowledgement must resume an immutable upload even
        // if automatic compression has already changed its server asset hash.
        use meetily_server_client::{
            library::{AssetPlan, ImportMeeting},
            transfer::{LocalAsset, Queue},
            Client,
        };
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let router = crate::router(app.clone());
        let server = tokio::spawn(async move {
            axum::serve(listener, router).await.unwrap();
        });
        let client = Client::default();
        client
            .connect(&address, "admin".into(), "synthetic-password".into())
            .await
            .unwrap();
        let root = tmp.path().join("transfer-spool");
        let queue = Queue::new(root.clone());
        let manifest = ImportMeeting {
            recording_id: "retry-opus-fixture".into(),
            title: "Retry fixture".into(),
            created_at: "2026-12-21T12:00:00Z".into(),
            duration_seconds: 4.,
            group_name: None,
            content: serde_json::from_value(content).unwrap(),
            assets: vec![AssetPlan {
                key: "audio".into(),
                name: "audio.wav".into(),
                kind: "audio".into(),
                size: 0,
                sha256: String::new(),
                audio_time: None,
            }],
        };
        let transfer = queue
            .enqueue(
                client.identity().await.unwrap(),
                manifest,
                vec![LocalAsset {
                    key: "audio".into(),
                    path: input.clone(),
                }],
            )
            .await
            .unwrap();
        let first = queue.run(&client, &transfer.id).await.unwrap();
        assert_eq!(first.state, "uploaded");
        assert!(run_one(&app).await.unwrap());
        let checkpoint = root.join(&transfer.id).join("state.json");
        let mut state: Value =
            serde_json::from_slice(&tokio::fs::read(&checkpoint).await.unwrap()).unwrap();
        state["transfer"]["state"] = json!("failed");
        tokio::fs::write(&checkpoint, serde_json::to_vec(&state).unwrap())
            .await
            .unwrap();
        let retried = queue.run(&client, &transfer.id).await.unwrap();
        assert_eq!(retried.meeting_id, first.meeting_id);
        assert_eq!(retried.state, "uploaded");
        assert_eq!(retried.sent, original.0);
        queue.release_uploaded_payload(&transfer.id).await.unwrap();
        queue.forget_uploaded(&transfer.id).await.unwrap();
        assert!(queue.list().await.unwrap().is_empty());
        server.abort();
        let _ = server.await;
        app.close().await;
    }
}

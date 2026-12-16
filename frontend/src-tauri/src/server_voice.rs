//! Opt-in server profile snapshot, fetched before capture, never from an audio callback.
use crate::diarization::voice_profiles::VoiceProfile;
use serde_json::{json, Value};
use std::sync::Mutex;
static SNAPSHOT: Mutex<Option<Vec<VoiceProfile>>> = Mutex::new(None);
fn file() -> std::path::PathBuf {
    crate::paths::install_data_root().join("server-voice-labs.json")
}
pub fn take_snapshot() -> Option<Vec<VoiceProfile>> {
    SNAPSHOT.lock().ok()?.take()
}
async fn scope() -> Result<String, String> {
    crate::server_connection::CLIENT
        .identity()
        .await
        .ok_or("Sign in to a server first".into())
}
#[tauri::command]
pub async fn get_meetily_voice_lab() -> Result<bool, String> {
    let scope = scope().await?;
    let settings: Value = tokio::fs::read(file())
        .await
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .filter(Value::is_object)
        .unwrap_or(json!({}));
    Ok(settings[scope] == true)
}
#[tauri::command]
pub async fn set_meetily_voice_lab(enabled: bool) -> Result<(), String> {
    if crate::audio::recording_commands::is_capture_busy() {
        return Err("Finish recording before changing voice profile sources".into());
    }
    let scope = scope().await?;
    let mut settings: Value = tokio::fs::read(file())
        .await
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .filter(Value::is_object)
        .unwrap_or(json!({}));
    settings[scope] = json!(enabled);
    tokio::fs::write(file(), settings.to_string())
        .await
        .map_err(|_| "Cannot save server voice Lab")?;
    if let Ok(mut snapshot) = SNAPSHOT.lock() {
        *snapshot = None
    }
    Ok(())
}
/// Publication requires an explicit local-profile/server-contact selection.
#[tauri::command]
pub async fn publish_meetily_voice_profile(
    person_id: String,
    contact_id: String,
) -> Result<(), String> {
    let scope = scope().await?;
    if contact_id.len() > 64 || contact_id.contains(['/', '?', '#']) {
        return Err("Invalid server contact".into());
    }
    let profile = crate::diarization::voice_profiles::export_profile(&person_id)?;
    let client = &crate::server_connection::CLIENT;
    let contact = client
        .request(
            &scope,
            "GET",
            &format!("api/v1/workspace/contacts/{contact_id}"),
            None,
        )
        .await?;
    let name = contact["data"]["displayName"]
        .as_str()
        .ok_or("Choose an existing server contact")?;
    let path = format!("api/v1/workspace/voice_profiles/{contact_id}");
    let current = client.request(&scope, "GET", &path, None).await?;
    // Publish only the aggregate. Meeting samples, sources and private contact notes stay local.
    client.request(&scope,"PUT",&path,Some(json!({"revision":current["revision"],"data":{"person_id":contact_id,"name":name,"embedding":profile.embedding,"samples":profile.samples,"model":profile.model}}))).await?;
    Ok(())
}
pub async fn prepare() -> Result<(), String> {
    if let Ok(mut snapshot) = SNAPSHOT.lock() {
        *snapshot = None
    }
    // No active account means there is no selected server profile source. Keep
    // the existing offline/local recording path usable rather than requiring login.
    if !crate::server_options::read().await.enabled
        || crate::server_connection::CLIENT.identity().await.is_none()
    {
        return Ok(());
    }
    if !get_meetily_voice_lab().await? {
        return Ok(());
    }
    let scope = scope().await?;
    let result = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        crate::server_connection::CLIENT.request(&scope, "GET", "api/v1/voice-profiles", None),
    )
    .await
    .map_err(|_| "Server voice profile snapshot timed out; recording was not started")??;
    let profiles = decode(&result)?;
    if crate::server_connection::CLIENT.identity().await.as_deref() != Some(&scope) {
        return Err("Server account changed before capture".into());
    }
    *SNAPSHOT.lock().map_err(|_| "Voice snapshot lock failed")? = Some(profiles);
    Ok(())
}

fn decode(value: &Value) -> Result<Vec<VoiceProfile>, String> {
    let rows = value.as_array().ok_or("Invalid server profile list")?;
    if rows.len() > 1000 {
        return Err("Server profile limit exceeded".into());
    }
    let profiles = rows
        .iter()
        .map(|row| {
            serde_json::from_value::<VoiceProfile>(row.clone())
                .map_err(|_| "Invalid server voice profile".to_string())
        })
        .collect::<Result<Vec<_>, _>>()?;
    if profiles.iter().any(|p| {
        p.model != "wespeaker-resnet34-LM/lda-128"
            || p.embedding.len() != 128
            || p.embedding.iter().any(|x| !x.is_finite())
            || p.name.is_empty()
            || p.samples < 2
    }) {
        return Err("Server voice profiles are incompatible; recording was not started".into());
    }
    Ok(profiles)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_compatible_profile_snapshots_are_admitted() {
        let valid = json!([{"person_id":"p","name":"Synthetic","samples":2,"model":"wespeaker-resnet34-LM/lda-128","embedding":vec![0.1;128]}]);
        assert_eq!(decode(&valid).unwrap().len(), 1);
        let mut invalid = valid.clone();
        invalid[0]["model"] = json!("other");
        assert!(decode(&invalid).is_err());
        invalid = valid;
        invalid[0]["embedding"] = json!([1., 2.]);
        assert!(decode(&invalid).is_err());
    }
}

static QUEUE_WRITE:tokio::sync::Mutex<()>=tokio::sync::Mutex::const_new(());
static PUBLISH_AGAIN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static PUBLISH: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
fn outbox() -> std::path::PathBuf {
    crate::paths::install_data_root().join("server-voice-outbox")
}
pub async fn publish_named(destination: &str, person: &str, name: &str) -> Result<(), String> {
    use sha2::{Digest, Sha256};
    let _queue=QUEUE_WRITE.lock().await;
    tokio::fs::create_dir_all(outbox())
        .await
        .map_err(|_| "Cannot persist voice publication")?;
    let key = format!(
        "{:x}.json",
        Sha256::digest(format!("{destination}|{person}").as_bytes())
    );
    let path = outbox().join(key);
    let temp = path.with_extension("tmp");
    tokio::fs::write(
        &temp,
        json!({"scope":destination,"person":person,"name":name,"generation":uuid::Uuid::new_v4().to_string()}).to_string(),
    )
    .await
    .map_err(|_| "Cannot persist voice publication")?;
    tokio::fs::rename(&temp, &path)
        .await
        .map_err(|_| "Cannot commit voice publication")?;
    resume_publishing();
    Ok(())
}
pub fn resume_publishing() {
    PUBLISH_AGAIN.store(true,std::sync::atomic::Ordering::Release);
    tauri::async_runtime::spawn(async {
        let _guard=PUBLISH.lock().await;
        while PUBLISH_AGAIN.swap(false,std::sync::atomic::Ordering::AcqRel) {
        let Ok(mut entries) = tokio::fs::read_dir(outbox()).await else {
            return;
        };
        let Some(scope) = crate::server_connection::CLIENT.identity().await else {
            return;
        };
        let mut count = 0;
        while let Ok(Some(entry)) = entries.next_entry().await {
            if count >= 1000 {
                break;
            }
            count += 1;
            let path = entry.path();
            if path.extension().is_none_or(|e| e != "json") {
                continue;
            }
            let Some(value) = tokio::fs::read(&path)
                .await
                .ok()
                .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            else {
                continue;
            };
            if value["scope"] != scope {
                continue;
            }
            let Some(person) = value["person"].as_str() else {
                continue;
            };
            let profile = match crate::diarization::voice_profiles::export_profile(person) {
                Ok(p) => p,
                Err(_) => continue,
            };
            let result=upload_profile(&scope,None,profile,false).await;
            // A newer learning operation owns a different generation. Never erase
            // its pending publication after completing an older HTTP request.
            let _queue=QUEUE_WRITE.lock().await;
            let current=tokio::fs::read(&path).await.ok().and_then(|b|serde_json::from_slice::<Value>(&b).ok());
            if current.as_ref()==Some(&value){
                match result{Ok(_)=>{let _=tokio::fs::remove_file(&path).await;},Err(error)=>{let mut failed=value;failed["error"]=json!(error);let _=tokio::fs::write(&path,failed.to_string()).await;}}
            }
        }
        }
    });
}
async fn upload_profile(
    scope: &str,
    contact: Option<String>,
    profile: VoiceProfile,
    replace: bool,
) -> Result<Value, String> {
    let client = &crate::server_connection::CLIENT;
    let id = if let Some(id) = contact {
        id
    } else {
        let people = client
            .request(scope, "GET", "api/v1/workspace/contacts", None)
            .await?;
        let found = people
            .as_array()
            .ok_or("Invalid contact directory")?
            .iter()
            .filter(|p| {
                p["data"]["displayName"]
                    .as_str()
                    .is_some_and(|name| name.trim().eq_ignore_ascii_case(profile.name.trim()))
            })
            .collect::<Vec<_>>();
        if found.len() > 1 {
            return Err(
                "Several contacts have this name; choose an explicit voice/contact link".into(),
            );
        }
        if let Some(row) = found.first() {
            row["id"].as_str().ok_or("Invalid contact ID")?.to_owned()
        } else {
            let id = uuid::Uuid::new_v4().to_string();
            client.request(scope,"PUT",&format!("api/v1/workspace/contacts/{id}"),Some(json!({"revision":0,"data":{"displayName":profile.name,"notes":"","groups":[]}}))).await?;
            id
        }
    };
    let contact = client
        .request(
            scope,
            "GET",
            &format!("api/v1/workspace/contacts/{id}"),
            None,
        )
        .await?;
    let current = client
        .request(
            scope,
            "GET",
            &format!("api/v1/workspace/voice_profiles/{id}"),
            None,
        )
        .await?;
    if !replace {
        if let Some(values) = current["data"]["embedding"].as_array() {
            let old = values
                .iter()
                .map(Value::as_f64)
                .collect::<Option<Vec<_>>>()
                .ok_or("Invalid existing voice")?;
            let dot = old
                .iter()
                .zip(&profile.embedding)
                .map(|(a, b)| a * (*b as f64))
                .sum::<f64>();
            let norm = old.iter().map(|v| v * v).sum::<f64>().sqrt()
                * profile
                    .embedding
                    .iter()
                    .map(|v| (*v as f64).powi(2))
                    .sum::<f64>()
                    .sqrt();
            if old.len() != 128 || !norm.is_finite() || norm < 1e-9 || dot / norm < 0.55 {
                return Err("Server voice differs; review before replacing it".into());
            }
        }
    }
    let data = json!({"person_id":id,"name":contact["data"]["displayName"],"embedding":profile.embedding,"samples":profile.samples,"model":profile.model});
    client
        .request(
            scope,
            "PUT",
            &format!("api/v1/workspace/voice_profiles/{id}"),
            Some(json!({"revision":current["revision"],"data":data})),
        )
        .await?;
    Ok(data)
}
#[tauri::command]
pub async fn enroll_meetily_server_voice(
    state: tauri::State<'_, crate::state::AppState>,
    scope: String,
    meeting_id: String,
    person_id: String,
    speaker: String,
) -> Result<Value, String> {
    use meetily_server_client::library::{Asset, Meeting};
    if [meeting_id.as_str(), person_id.as_str()]
        .iter()
        .any(|id| id.len() > 64 || id.contains(['/', '?', '#']))
    {
        return Err("Invalid server resource".into());
    }
    let client = &crate::server_connection::CLIENT;
    let meeting: Meeting = serde_json::from_value(
        client
            .request(
                &scope,
                "GET",
                &format!("api/v1/meetings/{meeting_id}"),
                None,
            )
            .await?,
    )
    .map_err(|_| "Invalid server meeting")?;
    let contact = client
        .request(
            &scope,
            "GET",
            &format!("api/v1/workspace/contacts/{person_id}"),
            None,
        )
        .await?;
    let name = contact["data"]["displayName"]
        .as_str()
        .ok_or("Server contact missing")?
        .to_owned();
    let asset: &Asset = meeting
        .assets
        .iter()
        .find(|a| a.complete && a.kind == "system")
        .ok_or("This meeting needs a separate system track for voice learning")?;
    let track = client
        .cache_asset(
            &scope,
            asset,
            &crate::paths::install_data_root().join("server-cache"),
        )
        .await?;
    let original = meeting.content.metadata["recorded_speaker_turns"].as_array();
    let turns = if meeting
        .content
        .transcripts
        .iter()
        .any(|t| t["speaker"] == speaker)
    {
        &meeting.content.transcripts
    } else {
        original.ok_or(
            "No preserved speaker ranges. Reassign the speaker in this meeting before learning.",
        )?
    };
    let offset = asset.audio_time.unwrap_or(0.);
    let rows = turns
        .iter()
        .map(|t| {
            (
                t["speaker"].as_str().unwrap_or("Guest").to_owned(),
                t["audio_start_time"].as_f64().map(|n| n - offset),
                t["audio_end_time"].as_f64().map(|n| n - offset),
            )
        })
        .collect();
    let profile = crate::diarization::voice_profiles::learn_server_track(
        track,
        rows,
        speaker,
        person_id.clone(),
        name,
    )
    .await?;
    let mut result = upload_profile(&scope, Some(person_id), profile.clone(), false).await?;
    // A verified receipt proves this is the same device's own local recording. Only
    // its existing explicit person link may receive the learned voice locally.
    if let Some(local) = crate::server_transfer::receipt_local_id(&scope, &meeting_id).await {
        let person:Option<String>=sqlx::query_scalar("SELECT ps.person_id FROM person_speakers ps JOIN people p ON p.id=ps.person_id WHERE ps.meeting_id=? AND ps.speaker_label=?").bind(&local).bind(&profile.name).fetch_optional(state.db_manager.pool()).await.ok().flatten();
        if let Some(person) = person {
            result["localMatchingReady"] = json!(
                crate::diarization::voice_profiles::retain_verified_local_enrollment(
                    &person,
                    &profile.name,
                    &local,
                    &profile
                )
                .is_ok()
            );
        }
    }
    Ok(result)
}

#[tauri::command]
pub async fn get_meetily_voice_publications()->Result<Vec<Value>,String>{
 let active=scope().await?;let mut rows=vec![];let Ok(mut files)=tokio::fs::read_dir(outbox()).await else{return Ok(rows)};
 while let Ok(Some(file))=files.next_entry().await{if rows.len()>=1000{break}if file.path().extension().is_none_or(|s|s!="json"){continue}let Ok(bytes)=tokio::fs::read(file.path()).await else{continue};if bytes.len()>16384{continue}let Ok(v)=serde_json::from_slice::<Value>(&bytes)else{continue};if v["scope"]==active{rows.push(json!({"name":v["name"],"state":if v["error"].is_string(){"failed"}else{"pending"},"error":v["error"]}));}}
 Ok(rows)
}
#[tauri::command]
pub async fn retry_meetily_voice_publications()->Result<(),String>{scope().await?;resume_publishing();Ok(())}

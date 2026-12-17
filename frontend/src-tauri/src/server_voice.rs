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

    fn synth_profile(samples: u32, axis: usize, tilt: f32) -> VoiceProfile {
        let mut embedding = vec![0.0_f32; 128];
        embedding[axis] = 1.0;
        embedding[(axis + 1) % 128] = tilt;
        VoiceProfile {
            person_id: "p1".into(),
            name: "Synthetic Speaker".into(),
            samples,
            model: VOICE_MODEL.into(),
            embedding,
            sources: vec![],
        }
    }

    #[test]
    fn additive_merge_retains_legacy_baseline_and_is_idempotent_on_retry() {
        let mut base_vec = vec![0.0_f64; 128];
        base_vec[0] = 1.0;
        let legacy = json!({
            "person_id": "c1",
            "name": "Synthetic Speaker",
            "samples": 30,
            "model": VOICE_MODEL,
            "embedding": base_vec,
        });
        let incoming = synth_profile(12, 0, 0.1);
        let merged = merge_voice_profile(
            Some(&legacy),
            "c1",
            "Synthetic Speaker",
            &incoming,
            Some("meeting-2"),
            false,
        )
        .unwrap();
        assert_eq!(merged["samples"], 42);
        assert_eq!(merged["source_shares"].as_array().unwrap().len(), 2);

        // Retrying the same meeting must not double-count.
        let retried = merge_voice_profile(
            Some(&merged),
            "c1",
            "Synthetic Speaker",
            &incoming,
            Some("meeting-2"),
            false,
        )
        .unwrap();
        assert_eq!(retried["samples"], 42);
        assert_eq!(retried["source_shares"].as_array().unwrap().len(), 2);
        let shorter=synth_profile(4,0,0.1);
        assert_eq!(merge_voice_profile(Some(&merged),"c1","Synthetic Speaker",&shorter,Some("meeting-2"),false).unwrap()["samples"],42);
        assert_eq!(merge_voice_profile(Some(&legacy),"c1","Synthetic Speaker",&incoming,Some("local:synthetic"),false).unwrap()["samples"],30);

    }

    #[test]
    fn additive_merge_rejects_divergent_or_other_model_and_allows_explicit_replace() {
        let mut base_vec = vec![0.0_f64; 128];
        base_vec[0] = 1.0;
        let existing = json!({
            "person_id": "c1",
            "name": "Synthetic Speaker",
            "samples": 30,
            "model": VOICE_MODEL,
            "embedding": base_vec,
        });
        let divergent = synth_profile(12, 1, 0.0);
        assert!(merge_voice_profile(
            Some(&existing),
            "c1",
            "Synthetic Speaker",
            &divergent,
            Some("meeting-3"),
            false,
        )
        .is_err());
        let replaced = merge_voice_profile(
            Some(&existing),
            "c1",
            "Synthetic Speaker",
            &divergent,
            Some("meeting-3"),
            true,
        )
        .unwrap();
        assert_eq!(replaced["samples"], 12);
        assert!(replaced.get("source_shares").is_none());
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
            let source_id = format!("local:{person}");
            let result=upload_profile(&scope,None,profile,Some(&source_id),false).await;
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
const VOICE_MODEL: &str = "wespeaker-resnet34-LM/lda-128";
const MAX_SOURCE_SHARES: usize = 12;
const MAX_VOICE_SAMPLES: u64 = 1_000_000;

fn normalize_vec(values: &[f64]) -> Result<Vec<f64>, String> {
    if values.len() != 128 || values.iter().any(|v| !v.is_finite() || v.abs() > 10000.0) {
        return Err("Invalid voice embedding".into());
    }
    let norm = values.iter().map(|v| v * v).sum::<f64>().sqrt();
    if !norm.is_finite() || norm <= 1e-9 {
        return Err("Invalid voice embedding".into());
    }
    Ok(values.iter().map(|v| v / norm).collect())
}

fn parse_embedding(value: &Value) -> Result<Vec<f64>, String> {
    let arr = value.as_array().ok_or("Invalid existing voice")?;
    let vec = arr
        .iter()
        .map(Value::as_f64)
        .collect::<Option<Vec<_>>>()
        .ok_or("Invalid existing voice")?;
    normalize_vec(&vec)
}

fn cosine_similarity(a: &[f64], b: &[f64]) -> Option<f64> {
    if a.len() != 128 || b.len() != 128 {
        return None;
    }
    let dot: f64 = a.iter().zip(b).map(|(x, y)| x * y).sum();
    let norm = a.iter().map(|v| v * v).sum::<f64>().sqrt()
        * b.iter().map(|v| v * v).sum::<f64>().sqrt();
    if !norm.is_finite() || norm <= 1e-9 {
        return None;
    }
    let score = dot / norm;
    score.is_finite().then_some(score)
}

fn merge_voice_profile(
    existing: Option<&Value>,
    person_id: &str,
    name: &str,
    profile: &VoiceProfile,
    source_id: Option<&str>,
    replace: bool,
) -> Result<Value, String> {
    if profile.model != VOICE_MODEL {
        return Err("Incompatible voice model".into());
    }
    let new_samples = u64::try_from(profile.samples)
        .ok()
        .filter(|&n| (2..=MAX_VOICE_SAMPLES).contains(&n))
        .ok_or("Invalid voice sample count")?;
    let new_vec = normalize_vec(
        &profile.embedding.iter().map(|&v| v as f64).collect::<Vec<_>>(),
    )?;
    if replace {
        return Ok(json!({
            "person_id": person_id,
            "name": name,
            "embedding": new_vec,
            "samples": new_samples,
            "model": profile.model,
        }));
    }
    let share_key = source_id
        .filter(|s| !s.is_empty() && s.len() <= 128)
        .unwrap_or("published");
    if let Some(old) = existing.filter(|v| v.is_object()) {
        if old["model"].as_str() != Some(VOICE_MODEL) {
            return Err("Existing server voice model differs; review before replacing it".into());
        }
        let old_vec = parse_embedding(&old["embedding"])?;
        let old_samples = old["samples"]
            .as_u64()
            .filter(|&n| (2..=MAX_VOICE_SAMPLES).contains(&n))
            .ok_or("Invalid existing voice")?;
        if cosine_similarity(&old_vec, &new_vec).is_none_or(|s| s < 0.55) {
            return Err("Server voice differs; review before replacing it".into());
        }
        let mut shares = match old.get("source_shares").and_then(Value::as_array) {
            Some(existing_shares) => {
                if existing_shares.len() > MAX_SOURCE_SHARES {
                    return Err("Invalid existing voice shares".into());
                }
                let mut validated = Vec::with_capacity(existing_shares.len());
                for s in existing_shares {
                    let mid = s["meeting_id"]
                        .as_str()
                        .filter(|id| !id.is_empty() && id.len() <= 128)
                        .ok_or("Invalid existing voice share")?;
                    let n = s["samples"]
                        .as_u64()
                        .filter(|&n| (1..=MAX_VOICE_SAMPLES).contains(&n))
                        .ok_or("Invalid existing voice share")?;
                    let emb = parse_embedding(&s["embedding"])?;
                    validated.push(json!({"meeting_id": mid, "embedding": emb, "samples": n}));
                }
                validated
            }
            None => vec![],
        };
        if shares.is_empty() {
            shares.push(json!({
                "meeting_id": "published",
                "embedding": old_vec,
                "samples": old_samples,
            }));
        }
        // Learn-more is additive. A shorter retry cannot discard a richer share.
        // Old aggregate-only publications have unknown overlap with a local snapshot;
        // keep the richer baseline instead of pretending all turns are independent.
        let legacy_local=share_key.starts_with("local:") && shares.len()==1 && shares[0]["meeting_id"]=="published";
        if shares.iter().any(|s|s["meeting_id"]==share_key && s["samples"].as_u64().unwrap_or(0)>new_samples) || (legacy_local && old_samples>=new_samples){
            let mut kept=old.clone();kept["person_id"]=json!(person_id);kept["name"]=json!(name);return Ok(kept);
        }
        if legacy_local {shares.clear();}
        shares.retain(|s| s["meeting_id"].as_str() != Some(share_key));
        shares.push(json!({
            "meeting_id": share_key,
            "embedding": new_vec,
            "samples": new_samples,
        }));
        while shares.len() > MAX_SOURCE_SHARES {
            shares.remove(0);
        }
        let mut total = vec![0.0_f64; 128];
        let mut count = 0_u64;
        for share in &shares {
            let n = share["samples"].as_u64().ok_or("Invalid voice share")?;
            let emb = parse_embedding(&share["embedding"])?;
            for (sum, v) in total.iter_mut().zip(emb) {
                *sum += v * n as f64;
            }
            count = count
                .checked_add(n)
                .filter(|&n| n <= MAX_VOICE_SAMPLES)
                .ok_or("Voice sample budget exceeded")?;
        }
        let merged = normalize_vec(&total)?;
        return Ok(json!({
            "person_id": person_id,
            "name": name,
            "embedding": merged,
            "samples": count,
            "model": VOICE_MODEL,
            "source_shares": shares,
        }));
    }
    let shares = vec![json!({
        "meeting_id": share_key,
        "embedding": new_vec,
        "samples": new_samples,
    })];
    Ok(json!({
        "person_id": person_id,
        "name": name,
        "embedding": new_vec,
        "samples": new_samples,
        "model": VOICE_MODEL,
        "source_shares": shares,
    }))
}

async fn upload_profile(
    scope: &str,
    contact: Option<String>,
    profile: VoiceProfile,
    source_id: Option<&str>,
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
    let name = contact["data"]["displayName"]
        .as_str()
        .ok_or("Server contact missing")?;
    let current = client
        .request(
            scope,
            "GET",
            &format!("api/v1/workspace/voice_profiles/{id}"),
            None,
        )
        .await?;
    let data = merge_voice_profile(
        current.get("data").filter(|v| !v.is_null()),
        &id,
        name,
        &profile,
        source_id,
        replace,
    )?;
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
    let mut result = upload_profile(&scope, Some(person_id), profile.clone(), Some(&meeting_id), false).await?;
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

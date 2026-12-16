//! Opt-in server profile snapshot, fetched before capture, never from an audio callback.
use crate::diarization::voice_profiles::VoiceProfile;
use serde_json::{Value,json};
use std::sync::Mutex;
static SNAPSHOT:Mutex<Option<Vec<VoiceProfile>>>=Mutex::new(None);
fn file()->std::path::PathBuf{crate::paths::install_data_root().join("server-voice-labs.json")}
pub fn take_snapshot()->Option<Vec<VoiceProfile>>{SNAPSHOT.lock().ok()?.take()}
async fn scope()->Result<String,String>{crate::server_connection::CLIENT.identity().await.ok_or("Sign in to a server first".into())}
#[tauri::command]
pub async fn get_meetily_voice_lab()->Result<bool,String>{let scope=scope().await?;let settings:Value=tokio::fs::read(file()).await.ok().and_then(|b|serde_json::from_slice(&b).ok()).filter(Value::is_object).unwrap_or(json!({}));Ok(settings[scope]==true)}
#[tauri::command]
pub async fn set_meetily_voice_lab(enabled:bool)->Result<(),String>{
 if crate::audio::recording_commands::is_capture_busy(){return Err("Finish recording before changing voice profile sources".into())}
 let scope=scope().await?;let mut settings:Value=tokio::fs::read(file()).await.ok().and_then(|b|serde_json::from_slice(&b).ok()).filter(Value::is_object).unwrap_or(json!({}));settings[scope]=json!(enabled);
 tokio::fs::write(file(),settings.to_string()).await.map_err(|_|"Cannot save server voice Lab")?;if let Ok(mut snapshot)=SNAPSHOT.lock(){*snapshot=None}Ok(())
}
/// Publication requires an explicit local-profile/server-contact selection.
#[tauri::command]
pub async fn publish_meetily_voice_profile(person_id:String,contact_id:String)->Result<(),String>{
 let scope=scope().await?;if contact_id.len()>64||contact_id.contains(['/', '?','#']){return Err("Invalid server contact".into())}
 let profile=crate::diarization::voice_profiles::export_profile(&person_id)?;
 let client=&crate::server_connection::CLIENT;
 let contact=client.request(&scope,"GET",&format!("api/v1/workspace/contacts/{contact_id}"),None).await?;
 let name=contact["data"]["displayName"].as_str().ok_or("Choose an existing server contact")?;
 let path=format!("api/v1/workspace/voice_profiles/{contact_id}");
 let current=client.request(&scope,"GET",&path,None).await?;
 // Publish only the aggregate. Meeting samples, sources and private contact notes stay local.
 client.request(&scope,"PUT",&path,Some(json!({"revision":current["revision"],"data":{"person_id":contact_id,"name":name,"embedding":profile.embedding,"samples":profile.samples,"model":profile.model}}))).await?;Ok(())
}
pub async fn prepare()->Result<(),String>{
 if let Ok(mut snapshot)=SNAPSHOT.lock(){*snapshot=None}
 // No active account means there is no selected server profile source. Keep
 // the existing offline/local recording path usable rather than requiring login.
 if !crate::server_options::read().await.enabled||crate::server_connection::CLIENT.identity().await.is_none(){return Ok(())}
 if !get_meetily_voice_lab().await?{return Ok(())}
 let scope=scope().await?;
 let result=tokio::time::timeout(std::time::Duration::from_secs(10),crate::server_connection::CLIENT.request(&scope,"GET","api/v1/voice-profiles",None)).await.map_err(|_|"Server voice profile snapshot timed out; recording was not started")??;
 let profiles=decode(&result)?;
 if crate::server_connection::CLIENT.identity().await.as_deref()!=Some(&scope){return Err("Server account changed before capture".into())}
 *SNAPSHOT.lock().map_err(|_|"Voice snapshot lock failed")?=Some(profiles);Ok(())
}

fn decode(value:&Value)->Result<Vec<VoiceProfile>,String>{
 let rows=value.as_array().ok_or("Invalid server profile list")?;
 if rows.len()>1000{return Err("Server profile limit exceeded".into())}
 let profiles=rows.iter().map(|row|serde_json::from_value::<VoiceProfile>(row.clone()).map_err(|_|"Invalid server voice profile".to_string())).collect::<Result<Vec<_>,_>>()?;
 if profiles.iter().any(|p|p.model!="wespeaker-resnet34-LM/lda-128"||p.embedding.len()!=128||p.embedding.iter().any(|x|!x.is_finite())||p.name.is_empty()||p.samples<2){return Err("Server voice profiles are incompatible; recording was not started".into())}
 Ok(profiles)
}
#[cfg(test)]mod tests{use super::*;#[test]fn only_compatible_profile_snapshots_are_admitted(){let valid=json!([{"person_id":"p","name":"Synthetic","samples":2,"model":"wespeaker-resnet34-LM/lda-128","embedding":vec![0.1;128]}]);assert_eq!(decode(&valid).unwrap().len(),1);let mut invalid=valid.clone();invalid[0]["model"]=json!("other");assert!(decode(&invalid).is_err());invalid=valid;invalid[0]["embedding"]=json!([1.,2.]);assert!(decode(&invalid).is_err());}}

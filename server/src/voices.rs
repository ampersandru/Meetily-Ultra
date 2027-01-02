//! Account-owned WeSpeaker profiles and conservative post-call endpoint inference.
use crate::{internal, ApiError, App};
use axum::{extract::State, http::{HeaderMap, StatusCode}, routing::{get, post}, Json, Router};
use serde_json::{json, Value};
use sqlx::Row;
pub const MODEL: &str = "wespeaker-resnet34-LM/lda-128";
pub fn validate(profile: &Value) -> bool {
    if let Some(shares) = profile.get("source_shares") {
        let Some(shares) = shares.as_array().filter(|v| v.len() <= 12) else {
            return false;
        };
        if shares.iter().any(|s| {
            s["meeting_id"].as_str().is_none_or(|id| id.len() > 128)
                || s["samples"].as_u64().is_none_or(|n| n == 0 || n > 1000000)
                || !validate(&json!({"model":MODEL,"samples":2,"embedding":s["embedding"]}))
        }) {
            return false;
        }
    }
    profile["model"] == MODEL
        && profile["samples"]
            .as_u64()
            .is_some_and(|n| n >= 2 && n <= 1000000)
        && profile["embedding"].as_array().is_some_and(|v| {
            v.len() == 128
                && v.iter().all(|n| {
                    n.as_f64()
                        .is_some_and(|v| v.is_finite() && v.abs() <= 10000.)
                })
                && v.iter()
                    .filter_map(Value::as_f64)
                    .map(|v| v * v)
                    .sum::<f64>()
                    > 1e-9
        })
}
pub fn routes() -> Router<App> {
    Router::new()
        .route("/api/v1/voice-profiles", get(list))
        .route("/api/v1/mobile/voice-match",post(mobile_match).layer(axum::extract::DefaultBodyLimit::max(512000)))
        .route("/api/v1/voice-profiles/admit", post(admit_enroll))
        .route("/api/v1/voice-runtime",get(crate::voice_runtime::status).post(crate::voice_runtime::prepare))
}
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct AdmitEnroll {
    meeting_id: String,
    person_id: Option<String>,
    speaker: Option<String>,
}
fn split_speaker_labels(label: &str) -> Vec<&str> {
    label.split(&['&', ',', '/'][..]).map(str::trim).filter(|s| !s.is_empty()).collect()
}
async fn admit_enroll(
    State(app): State<App>,
    headers: HeaderMap,
    Json(input): Json<AdmitEnroll>,
) -> Result<Json<Value>, ApiError> {
    let (user, _) = app.authenticate(&headers).await?;
    if input.meeting_id.is_empty() || input.meeting_id.len() > 128 {
        return Err(ApiError(StatusCode::BAD_REQUEST, "invalid_meeting_id"));
    }
    let _guard = app.storage.lock().await;
    crate::meeting_repair::repair(&app, &user.id, &input.meeting_id).await?;
    let meeting = crate::library::owned(&app, &user.id, &input.meeting_id).await?;
    let rows = sqlx::query(
        "SELECT id, payload FROM workspace_documents WHERE owner_id=? AND kind='contacts' LIMIT 1000",
    )
    .bind(&user.id)
    .fetch_all(&app.db)
    .await
    .map_err(internal)?;
    let mut contacts: Vec<(String, String)> = Vec::new();
    for row in rows {
        let id: String = row.get("id");
        if let Ok(val) = serde_json::from_str::<Value>(row.get("payload")) {
            if let Some(name) = val["displayName"].as_str() {
                contacts.push((id, name.to_string()));
            }
        }
    }
    let links = meeting.content.metadata["person_speakers"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let belongs = |t: &Value, pid: &str, pname: &str| -> bool {
        let row_pid = t["personId"].as_str().or_else(|| t["person_id"].as_str());
        if row_pid == Some(pid) {
            return true;
        }
        let sp = t["speaker"].as_str().unwrap_or("");
        let labels = split_speaker_labels(sp);
        if links.iter().any(|l| {
            l["personId"].as_str().or_else(|| l["person_id"].as_str()) == Some(pid)
                && l["speakerLabel"]
                    .as_str()
                    .or_else(|| l["speaker_label"].as_str())
                    .is_some_and(|lbl| labels.contains(&lbl))
        }) {
            return true;
        }
        if row_pid.is_none() {
            let target = pname.trim().to_ascii_lowercase();
            let unique = contacts
                .iter()
                .filter(|(_, n)| n.trim().to_ascii_lowercase() == target)
                .count()
                == 1;
            if unique && labels.iter().any(|l| l.trim().to_ascii_lowercase() == target) {
                return true;
            }
        }
        false
    };
    let requested_speaker = input.speaker.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let person = if let Some(pid) = input.person_id.as_deref() {
        contacts.iter().find(|(id, _)| id == pid).cloned()
    } else if let Some(sp) = requested_speaker {
        contacts
            .iter()
            .find(|(pid, pname)| {
                meeting.content.transcripts.iter().any(|t| {
                    split_speaker_labels(t["speaker"].as_str().unwrap_or("")).contains(&sp)
                        && belongs(t, pid, pname)
                })
            })
            .cloned()
    } else {
        None
    };
    let Some((person_id, person_name)) = person else {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "link_speaker_to_contact_before_learning",
        ));
    };
    let speaker = requested_speaker
        .map(str::to_string)
        .or_else(|| {
            meeting
                .content
                .transcripts
                .iter()
                .find(|t| belongs(t, &person_id, &person_name))
                .and_then(|t| t["speaker"].as_str())
                .map(str::to_string)
        })
        .or_else(|| {
            links
                .iter()
                .find(|l| {
                    l["personId"].as_str().or_else(|| l["person_id"].as_str())
                        == Some(person_id.as_str())
                })
                .and_then(|l| {
                    l["speakerLabel"]
                        .as_str()
                        .or_else(|| l["speaker_label"].as_str())
                })
                .map(str::to_string)
        });
    let Some(speaker) = speaker else {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "name_speaker_before_learning",
        ));
    };
    Ok(Json(json!({
        "meetingId": meeting.id,
        "revision": meeting.revision,
        "personId": person_id,
        "speaker": speaker
    })))
}
pub async fn profiles(app: &App, owner: &str) -> Result<Vec<Value>, ApiError> {
    let rows=sqlx::query("SELECT v.payload,c.payload AS contact FROM workspace_documents v JOIN workspace_documents c ON c.owner_id=v.owner_id AND c.kind='contacts' AND c.id=v.id WHERE v.owner_id=? AND v.kind='voice_profiles' ORDER BY v.id LIMIT 1000").bind(owner).fetch_all(&app.db).await.map_err(internal)?;
    let mut output = vec![];
    for row in rows {
        let mut profile: Value = serde_json::from_str(row.get("payload")).map_err(internal)?;
        let contact: Value = serde_json::from_str(row.get("contact")).map_err(internal)?;
        if validate(&profile) {
            profile["name"] = contact["displayName"].clone();
            output.push(profile)
        }
    }
    Ok(output)
}
async fn list(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>, ApiError> {
    let (user, _) = app.authenticate(&headers).await?;
    let mut profiles=profiles(&app,&user.id).await?;
    // Capture and UI need aggregate embeddings, never all historical per-meeting
    // vectors. Keep source shares server-side to bound browser/native responses.
    for profile in &mut profiles{if let Some(object)=profile.as_object_mut(){let count=object.remove("source_shares").and_then(|s|s.as_array().map(Vec::len)).unwrap_or(1);object.insert("meetings".into(),json!(count));}}
    Ok(Json(json!(profiles)))
}
fn similarity(a: &[f64], b: &Value) -> Option<f64> {
    let b = b.as_array()?;
    if a.len() != 128 || b.len() != 128 {
        return None;
    }
    let b = b.iter().map(Value::as_f64).collect::<Option<Vec<_>>>()?;
    let norm =
        a.iter().map(|v| v * v).sum::<f64>().sqrt() * b.iter().map(|v| v * v).sum::<f64>().sqrt();
    if !norm.is_finite() || norm <= 1e-9 {
        return None;
    }
    let score = a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>() / norm;
    score.is_finite().then_some(score)
}
/// Every independent window must match the same person with a competitor margin.
fn match_windows(vectors: &[Vec<f64>], profiles: &[Value]) -> Option<Value> {
    if vectors.len() < 2 {
        return None;
    }
    let mut winner: Option<Value> = None;
    for vector in vectors {
        let mut scores = profiles
            .iter()
            .filter_map(|p| similarity(vector, &p["embedding"]).map(|s| (s, p)))
            .collect::<Vec<_>>();
        scores.sort_by(|a, b| b.0.total_cmp(&a.0));
        let (first, p) = *scores.first()?;
        let second = scores.get(1).map(|s| s.0).unwrap_or(-1.0);
        if first < 0.55 || first - second < 0.12 {
            return None;
        }
        if winner
            .as_ref()
            .is_some_and(|w| w["person_id"] != p["person_id"])
        {
            return None;
        }
        winner = Some(p.clone());
    }
    winner
}
fn matching_asset(meeting:&meetily_server_client::library::Meeting)->Option<&meetily_server_client::library::Asset>{
 if let Some(asset)=meeting.assets.iter().find(|a|a.complete&&a.kind=="system"){return Some(asset)}
 if meeting.assets.iter().any(|a|["microphone","system"].contains(&a.kind.as_str())){return None}
 let mut audio=meeting.assets.iter().filter(|a|a.complete&&a.kind=="audio");
 let candidate=audio.next()?;if audio.next().is_some(){return None}Some(candidate)
}
fn eligible_turn(row:&Value,single_track:bool)->bool{
 if row["speaker_assignment"]=="manual"||row["person_id"].as_str().is_some_and(|s|!s.is_empty())||row["personId"].as_str().is_some_and(|s|!s.is_empty()){return false}
 let label=row["speaker"].as_str().unwrap_or("Guest");
 if single_track{
  let Some(number)=label.strip_prefix("Speaker ") else{return false};
  !number.is_empty()&&number.bytes().all(|v|v.is_ascii_digit())
 }else{row["source"]=="system"&&(label=="Guest"||label.starts_with("Speaker ")&&!label.contains(['+','&','/']))}
}
fn anonymous_cluster(label:&str)->bool{
 label.strip_prefix("Speaker ").is_some_and(|n|!n.is_empty()&&n.bytes().all(|b|b.is_ascii_digit()))
}
fn prior_cluster(row:&Value,metadata:&Value)->Option<String>{
 if let Some(label)=row["diarization_speaker"].as_str().filter(|s|anonymous_cluster(s)){return Some(label.to_owned())}
 let (a,b)=row["audio_start_time"].as_f64().zip(row["audio_end_time"].as_f64()).filter(|(a,b)|a.is_finite()&&b.is_finite()&&b>a)?;
 let turns=metadata["recorded_speaker_turns"].as_array().or_else(||metadata["speaker_turns"].as_array())?;
 let mut coverage=std::collections::HashMap::<String,f64>::new();
 for turn in turns.iter().take(20000){
  let Some(label)=turn["speaker"].as_str().filter(|s|anonymous_cluster(s))else{continue};
  if let Some((x,y))=turn["start"].as_f64().zip(turn["end"].as_f64()).filter(|(x,y)|x.is_finite()&&y.is_finite()&&y>x){
   *coverage.entry(label.to_owned()).or_default()+=((b.min(y)-a.max(x)).max(0.)).min(b-a);
  }
 }
 let mut candidates=coverage.iter().filter(|(_,covered)|**covered>=0.8*(b-a));
 let (label,_)=candidates.next()?;if candidates.next().is_some(){return None}
 if coverage.iter().any(|(other,covered)|other!=label&&*covered>0.2*(b-a)){return None}
 Some(label.clone())
}
// Meeting-local diarization labels may cover many short turns. Name the cluster
// only when every accepted recognition agrees; a conflicting identity poisons it.
fn vote_identity(votes:&mut std::collections::HashMap<String,Option<Value>>,label:String,person:&Value){
 use std::collections::hash_map::Entry;
 match votes.entry(label){
  Entry::Vacant(e)=>{e.insert(Some(person.clone()));}
  Entry::Occupied(mut e)=>{if e.get().as_ref().is_some_and(|old|old["person_id"]!=person["person_id"]){e.insert(None);}}
 }
}
fn apply_identities(rows:&mut [Value],votes:&std::collections::HashMap<String,Option<Value>>,single_track:bool)->usize{
 let mut count=0;
 for row in rows{
  if !eligible_turn(row,single_track){continue}
  let label=row["speaker"].as_str().unwrap_or_default().to_owned();
  if label=="Guest"{continue} // Guest is a shared fallback label, not a diarization cluster.
  if let Some(Some(person))=votes.get(&label){
   row["diarization_speaker"]=json!(label);row["speaker"]=person["name"].clone();
   row["person_id"]=person["person_id"].clone();row["speaker_assignment"]=json!("server_voice_match_unconfirmed");count+=1;
  }
 }
 count
}
pub async fn infer(
    app: &App,
    meeting: &meetily_server_client::library::Meeting,
    p: &crate::processing::Provider,
    owner: &str,
) -> Result<meetily_server_client::library::Content, String> {
    let profiles = profiles(app, owner)
        .await
        .map_err(|_| "voice_profiles_unavailable")?;
    if profiles.is_empty() {
        return Err("publish_voice_profiles_before_server_matching".into());
    }
    let Some(asset) = matching_asset(meeting) else {
        return Err("server_matching_requires_diarized_audio".into());
    };
    let single_track=asset.kind!="system";
    let began = std::time::Instant::now();
    let mut content = meeting.content.clone();
    if !content.metadata.is_object() {
        content.metadata = json!({"previous_metadata":content.metadata});
    }
    let client = crate::processing::http()?;
    let mut matched = 0;
    let mut named_guests=0;
    if content.transcripts.len() > 5000 {
        return Err("voice_matching_turn_limit".into());
    }
    let mut identities=std::collections::HashMap::<String,Option<Value>>::new();
    // Repair prior per-turn matches only from retained diarization provenance and
    // a still-valid owner profile. A person's name alone cannot identify a cluster.
    for row in content.transcripts.iter().filter(|r|r["speaker_assignment"]=="server_voice_match_unconfirmed").take(128){
        if !single_track&&row["source"]!="system"{continue}
        if let Some(person)=profiles.iter().find(|p|p["person_id"]==row["person_id"]){
            if let Some(label)=prior_cluster(row,&content.metadata){vote_identity(&mut identities,label,person);}
        }
    }
    let mut cluster_samples=std::collections::HashMap::<String,usize>::new();
    let mut attempted = 0;
    for index in 0..content.transcripts.len() {
        let row = &content.transcripts[index];
        if !eligible_turn(row,single_track) {
            continue;
        }
        let (Some(a), Some(b)) = (
            row["audio_start_time"].as_f64(),
            row["audio_end_time"].as_f64(),
        ) else {
            continue;
        };
        let offset = asset.audio_time.unwrap_or(0.);
        let start = a - offset;
        let duration = (b - a).min(15.);
        if !start.is_finite() || !duration.is_finite() || start < 0. || duration < 4. {
            continue;
        }
        // Reject overlapping source turns instead of learning/matching a mixed interval.
        if content.transcripts.iter().enumerate().any(|(i, t)| {
            i != index
                && (single_track || t["source"] == "system")
                && t["audio_start_time"]
                    .as_f64()
                    .zip(t["audio_end_time"].as_f64())
                    .is_some_and(|(x, y)| x < b && y > a)
        }) {
            continue;
        }
        if attempted >= 128 {
            break;
        }
        let label=row["speaker"].as_str().unwrap_or_default().to_owned();
        let samples=cluster_samples.entry(label).or_default();
        if row["speaker"]!="Guest"&&*samples>=3{continue}
        *samples+=1;
        attempted += 1;
        let vectors = audio_vectors(app, asset, start, duration, p, &client, began).await?;
        if let Some(person) = match_windows(&vectors, &profiles) {
            let label=row["speaker"].as_str().unwrap_or_default().to_owned();
            if label=="Guest"{
                let row=&mut content.transcripts[index];
                row["speaker"]=person["name"].clone();row["person_id"]=person["person_id"].clone();
                row["speaker_assignment"]=json!("server_voice_match_unconfirmed");named_guests+=1;
            }else{vote_identity(&mut identities,label,&person);}
            matched += 1;
        }
    }
    let named_turns=named_guests+apply_identities(&mut content.transcripts,&identities,single_track);
    content.metadata["server_voice_matching"] = json!({"matchedTurns":named_turns,"matchedSamples":matched,"model":MODEL,"automaticLearning":false,"attemptedTurns":attempted,"turnBudget":128});
    Ok(content)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ambiguous_or_inconsistent_vectors_do_not_name_people() {
        let mut a = vec![0.; 128];
        a[0] = 1.;
        let mut b = vec![0.; 128];
        b[1] = 1.;
        let profiles = vec![
            json!({"person_id":"a","embedding":a}),
            json!({"person_id":"b","embedding":b}),
        ];
        assert_eq!(
            match_windows(&[a.clone(), a.clone()], &profiles).unwrap()["person_id"],
            "a"
        );
        assert!(match_windows(&[a, b], &profiles).is_none());
    }
}

async fn audio_vectors(
    app: &App,
    asset: &meetily_server_client::library::Asset,
    start: f64,
    duration: f64,
    p: &crate::processing::Provider,
    client: &reqwest::Client,
    began: std::time::Instant,
) -> Result<Vec<Vec<f64>>, String> {
    let mut vectors = vec![];
    for half in 0..2 {
        if began.elapsed() > std::time::Duration::from_secs(600) {
            return Err("server_voice_time_budget".into());
        }
        let mut cmd = tokio::process::Command::new(crate::audio::ffmpeg());
        cmd.args([
            "-nostdin",
            "-v",
            "error",
            "-ss",
            &(start + half as f64 * duration / 2.).to_string(),
            "-t",
            &(duration / 2.).to_string(),
            "-i",
        ])
        .arg(app.media.join(&asset.id))
        .args(["-vn", "-ac", "1", "-ar", "16000", "-f", "wav", "pipe:1"])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .kill_on_drop(true);
        #[cfg(windows)]
        {
            cmd.creation_flags(0x08000000);
        }
        let mut child = cmd.spawn().map_err(|_| "voice_decoder_unavailable")?;
        let mut stdout = child.stdout.take().ok_or("voice_decoder_stdout")?;
        use tokio::io::AsyncReadExt;
        let result = tokio::time::timeout(std::time::Duration::from_secs(20), async {
            let mut bytes = vec![];
            (&mut stdout)
                .take(512000)
                .read_to_end(&mut bytes)
                .await
                .map_err(|_| "voice_decode_failed")?;
            let status = child.wait().await.map_err(|_| "voice_decoder_wait")?;
            if bytes.len() >= 512000 || !status.success() {
                return Err("voice_clip_limit");
            };
            Ok(bytes)
        })
        .await;
        let bytes = match result {
            Ok(Ok(bytes)) => bytes,
            _ => {
                let _ = child.kill().await;
                let _ = child.wait().await;
                return Err("voice_clip_failed_or_timeout".into());
            }
        };
        let result=if p.protocol=="voice_local"{crate::voice_runtime::embed(app,bytes).await?}else{
        let part = reqwest::multipart::Part::bytes(bytes).file_name("speech.wav");
        let form = reqwest::multipart::Form::new()
            .text("model", MODEL)
            .part("file", part);
        let endpoint_result = crate::processing::json_response(
            crate::processing::request(&client, p, "audio/embeddings")
                .timeout(std::time::Duration::from_secs(60))
                .multipart(form)
                .send()
                .await
                .map_err(|_| "voice_endpoint_unreachable")?,
        )
        .await?;
        endpoint_result
        };
        if result["model"] != MODEL {
            return Err("voice_endpoint_model_mismatch".into());
        }
        let vector = result["embedding"]
            .as_array()
            .filter(|v| v.len() == 128)
            .ok_or("voice_endpoint_dimension_mismatch")?
            .iter()
            .map(|v| {
                v.as_f64()
                    .filter(|v| v.is_finite())
                    .ok_or("voice_endpoint_invalid_vector")
            })
            .collect::<Result<Vec<_>, _>>()?;
        if vector.iter().any(|v| v.abs() > 10000.)
            || vector.iter().map(|v| v * v).sum::<f64>() <= 1e-9
        {
            return Err("voice_endpoint_invalid_vector".into());
        }
        vectors.push(vector);
    }
    Ok(vectors)
}

pub async fn enroll(
    app: &App,
    meeting: &meetily_server_client::library::Meeting,
    p: &crate::processing::Provider,
    owner: &str,
) -> Result<meetily_server_client::library::Content, String> {
    let person = p.request["personId"]
        .as_str()
        .ok_or("choose_server_contact")?;
    let raw: String = sqlx::query_scalar(
        "SELECT payload FROM workspace_documents WHERE owner_id=? AND kind='contacts' AND id=?",
    )
    .bind(owner)
    .bind(person)
    .fetch_optional(&app.db)
    .await
    .map_err(|_| "contact_lookup_failed")?
    .ok_or("contact_not_found")?;
    let contact: Value = serde_json::from_str(&raw).map_err(|_| "contact_invalid")?;
    let name = contact["displayName"]
        .as_str()
        .ok_or("contact_name_missing")?;
    let label = p.request["speaker"].as_str().unwrap_or(name);
    if label == "You" || label == "Guest" || label.starts_with("Speaker ") {
        return Err("explicitly_name_speaker_before_learning".into());
    }
    let asset = meeting
        .assets
        .iter()
        .find(|a| a.complete && a.kind == "system")
        .ok_or("voice_learning_requires_separate_system_track")?;
    let client = crate::processing::http()?;
    let began = std::time::Instant::now();
    let mut vectors = vec![];
    for (index, row) in meeting.content.transcripts.iter().enumerate() {
        if row["speaker"] != label || row["source"] == "microphone" {
            continue;
        }
        let (Some(a), Some(b)) = (
            row["audio_start_time"].as_f64(),
            row["audio_end_time"].as_f64(),
        ) else {
            continue;
        };
        let start = a - asset.audio_time.unwrap_or(0.);
        let duration = (b - a).min(15.);
        if !start.is_finite() || !duration.is_finite() || start < 0. || duration < 4. {
            continue;
        }
        if meeting
            .content
            .transcripts
            .iter()
            .enumerate()
            .any(|(i, t)| {
                i != index
                    && t["source"] != "microphone"
                    && t["speaker"] != "You"
                    && t["audio_start_time"]
                        .as_f64()
                        .zip(t["audio_end_time"].as_f64())
                        .is_some_and(|(x, y)| x < b && y > a)
            })
        {
            continue;
        }
        vectors.extend(audio_vectors(app, asset, start, duration, p, &client, began).await?);
        if vectors.len() >= 12 {
            break;
        }
    }
    if vectors.len() < 2 {
        return Err("need_two_clear_voice_windows_review_labels".into());
    }
    // Stable desktop enrollment averages explicitly named non-overlapping windows;
    // recognition's per-window identity threshold is not an enrollment threshold.
    let previous:Option<(String,i64)>=sqlx::query_as("SELECT payload,revision FROM workspace_documents WHERE owner_id=? AND kind='voice_profiles' AND id=?").bind(owner).bind(person).fetch_optional(&app.db).await.map_err(|_|"profile_lookup_failed")?;
    let expected_revision = previous.as_ref().map(|p| p.1).unwrap_or(0);
    let previous = previous.and_then(|(s, _)| serde_json::from_str::<Value>(&s).ok());
    if previous.as_ref().is_some_and(|p| !validate(p)) {
        return Err("invalid_existing_voice_profile_kept".into());
    }
    let mut vector = vec![0.; 128];
    for v in &vectors {
        for (sum, x) in vector.iter_mut().zip(v) {
            *sum += x
        }
    }
    let norm = vector.iter().map(|v| v * v).sum::<f64>().sqrt();
    if !norm.is_finite() || norm < 1e-9 {
        return Err("invalid_voice_embedding".into());
    }
    for v in &mut vector {
        *v /= norm
    }
    if previous
        .as_ref()
        .is_some_and(|old| similarity(&vector, &old["embedding"]).is_none_or(|score| score < 0.55))
    {
        return Err("voice_update_not_consistent_existing_profile_kept".into());
    }
    let mut shares = previous
        .as_ref()
        .and_then(|v| v["source_shares"].as_array())
        .cloned()
        .unwrap_or_default();
    if shares.is_empty() {
        if let Some(old) = &previous {
            shares.push(json!({"meeting_id":"published","embedding":old["embedding"],"samples":old["samples"]}));
        }
    }
    // Learning more cannot replace a richer enrollment with a shorter retry.
    let incoming=shares.iter().find(|s|s["meeting_id"]==meeting.id && s["samples"].as_u64().unwrap_or(0)>vectors.len() as u64).cloned().unwrap_or_else(||json!({"meeting_id":meeting.id,"embedding":vector,"samples":vectors.len()}));
    shares.retain(|s| s["meeting_id"] != meeting.id);
    shares.push(incoming);
    while shares.len() > 12 {
        shares.remove(0);
    }
    let mut total = vec![0.; 128];
    let mut count = 0u64;
    for share in &shares {
        let n = share["samples"].as_u64().ok_or("invalid_voice_share")?;
        let values = share["embedding"]
            .as_array()
            .filter(|v| v.len() == 128)
            .ok_or("invalid_voice_share")?;
        for (sum, v) in total.iter_mut().zip(values) {
            *sum += v.as_f64().ok_or("invalid_voice_share")? * n as f64
        }
        count = count
            .checked_add(n)
            .filter(|n| *n <= 1000000)
            .ok_or("voice_sample_budget")?;
    }
    let norm = total.iter().map(|v| v * v).sum::<f64>().sqrt();
    if !norm.is_finite() || norm < 1e-9 {
        return Err("invalid_voice_share".into());
    }
    for v in &mut total {
        *v /= norm
    }
    let mut content = meeting.content.clone();
    if !content.metadata.is_object() {
        content.metadata = json!({"previous_metadata":content.metadata});
    }
    content.metadata["pending_voice_profile"] = json!({"person_id":person,"name":name,"embedding":total,"samples":count,"model":MODEL,"source_shares":shares,"expected_revision":expected_revision});
    Ok(content)
}

/// Short, explicitly selected single-speaker samples. Profiles remain account-owned
/// on the server; only a conservative identity result returns to the phone.
async fn mobile_match(State(app):State<App>,headers:HeaderMap,bytes:axum::body::Bytes)->Result<Json<Value>,ApiError>{
 let(user,_)=app.authenticate(&headers).await?;
 let pcm=meetily_tinyasr::pcm_wav(&bytes).map_err(|_|ApiError(StatusCode::BAD_REQUEST,"voice_sample_requires_pcm16_mono_16khz"))?;
 if !(64000..=240000).contains(&pcm.len()){return Err(ApiError(StatusCode::BAD_REQUEST,"voice_sample_must_be_4_to_15_seconds"))}
 let _permit=crate::processing::acquire_inference(&app,true).await?;
 let profiles=profiles(&app,&user.id).await?;
 if profiles.is_empty(){return Ok(Json(json!({"matched":false,"reason":"no_voice_profiles"})))}
 let raw:Option<String>=sqlx::query_scalar("SELECT config FROM model_providers WHERE kind='voice' ORDER BY (id=(SELECT provider_id FROM model_defaults WHERE kind='voice')) DESC,id LIMIT 1").fetch_optional(&app.db).await.map_err(internal)?;
 let p:crate::processing::Provider=serde_json::from_str(&raw.ok_or(ApiError(StatusCode::CONFLICT,"voice_provider_not_configured"))?).map_err(internal)?;
 let id=uuid::Uuid::new_v4().to_string();let path=app.media.join(&id);
 struct Sample(std::path::PathBuf);impl Drop for Sample{fn drop(&mut self){let _=std::fs::remove_file(&self.0);}}
 let _sample=Sample(path.clone());tokio::fs::write(&path,&bytes).await.map_err(internal)?;
 let asset=meetily_server_client::library::Asset{id,key:"mobile-sample".into(),name:"speech.wav".into(),kind:"audio".into(),size:bytes.len()as u64,sha256:String::new(),offset:bytes.len()as u64,complete:true,audio_time:None};
 let vectors=audio_vectors(&app,&asset,0.,pcm.len()as f64/16000.,&p,&crate::processing::http().map_err(internal)?,std::time::Instant::now()).await.map_err(|e|{eprintln!("Mobile voice inference failed: {e}");ApiError(StatusCode::BAD_GATEWAY,"mobile_voice_inference_failed")})?;
 Ok(Json(match match_windows(&vectors,&profiles){
  Some(person)=>json!({"matched":true,"person_id":person["person_id"],"name":person["name"],"model":MODEL}),
  None=>json!({"matched":false,"reason":"ambiguous_or_unknown_voice"})
 }))
}

#[cfg(test)]mod mobile_contract_tests{
 use super::*;
 fn meeting(assets:Value)->meetily_server_client::library::Meeting{
  serde_json::from_value(json!({"id":"m","title":"Synthetic","created_at":"now","duration_seconds":10,"revision":1,"group_id":null,"status":"ready","content":{"transcripts":[],"notes":null,"summary":null,"metadata":{}},"assets":assets})).unwrap()
 }
 fn asset(kind:&str,complete:bool)->Value{json!({"id":kind,"key":kind,"name":"audio.wav","kind":kind,"size":1,"sha256":"hash","offset":1,"complete":complete,"audio_time":null})}
 #[test]fn single_track_requires_unambiguous_speaker_ranges(){
  assert!(eligible_turn(&json!({"speaker":"Speaker 1","source":"Device audio"}),true));
  for speaker in ["Guest","You","Alice","Speaker 1 + Speaker 2"]{assert!(!eligible_turn(&json!({"speaker":speaker}),true));}
  assert!(!eligible_turn(&json!({"speaker":"Speaker 1","person_id":"confirmed"}),true));
 }
 #[test]fn separate_tracks_are_preferred_and_pending_sources_never_fall_back_to_a_mix(){
  assert_eq!(matching_asset(&meeting(json!([asset("audio",true)]))).unwrap().kind,"audio");
  assert_eq!(matching_asset(&meeting(json!([asset("audio",true),asset("system",true)]))).unwrap().kind,"system");
  assert!(matching_asset(&meeting(json!([asset("audio",true),asset("system",false)]))).is_none());
  assert!(!eligible_turn(&json!({"speaker":"Speaker 1","source":"microphone"}),false));
 }
}

#[cfg(test)]mod cluster_identity_tests{
 use super::*;
 #[test]fn matching_a_clear_turn_names_short_cluster_turns_without_crossing_sources(){
  let mut votes=std::collections::HashMap::new();
  vote_identity(&mut votes,"Speaker 1".into(),&json!({"person_id":"chris","name":"Chris"}));
  let mut rows=vec![json!({"speaker":"Speaker 1","source":"system","transcript":"Yes","words":[{"startTime":1,"endTime":2}]}),json!({"speaker":"Speaker 1","source":"microphone"}),json!({"speaker":"Speaker 1","source":"system","speaker_assignment":"manual","person_id":"manual"}),json!({"speaker":"Speaker 1 + Speaker 2","source":"system"})];
  assert_eq!(apply_identities(&mut rows,&votes,false),1);assert_eq!(rows[0]["speaker"],"Chris");assert_eq!(rows[0]["words"][0]["startTime"],1);
  assert_eq!(rows[1]["speaker"],"Speaker 1");assert_eq!(rows[2]["person_id"],"manual");assert_eq!(rows[3]["speaker"],"Speaker 1 + Speaker 2");
 }
 #[test]fn conflicting_identity_evidence_never_names_a_cluster(){
  let mut votes=std::collections::HashMap::new();
  for (id,name)in[("a","Alice"),("b","Bob"),("a","Alice")]{vote_identity(&mut votes,"Speaker 1".into(),&json!({"person_id":id,"name":name}));}
  let mut rows=vec![json!({"speaker":"Speaker 1","transcript":"Uncertain"})];assert_eq!(apply_identities(&mut rows,&votes,true),0);assert_eq!(rows[0]["speaker"],"Speaker 1");
 }
}

#[cfg(test)]mod guest_identity_contract{
 use super::*;
 #[test]fn guest_is_never_a_shared_identity_cluster(){
  let mut votes=std::collections::HashMap::new();vote_identity(&mut votes,"Guest".into(),&json!({"person_id":"a","name":"Alice"}));
  let mut rows=vec![json!({"speaker":"Guest","source":"system"})];assert_eq!(apply_identities(&mut rows,&votes,false),0);assert_eq!(rows[0]["speaker"],"Guest");
 }
}

#[cfg(test)]mod prior_cluster_contract{
 use super::*;
 #[test]fn old_partial_matches_recover_only_from_unambiguous_diarization_ranges(){
  let row=json!({"speaker":"Chris","person_id":"chris","speaker_assignment":"server_voice_match_unconfirmed","audio_start_time":8.,"audio_end_time":15.});
  let metadata=json!({"recorded_speaker_turns":[{"start":0.,"end":20.,"speaker":"Speaker 1"},{"start":21.,"end":30.,"speaker":"Speaker 2"}]});
  assert_eq!(prior_cluster(&row,&metadata).as_deref(),Some("Speaker 1"));
  assert_eq!(prior_cluster(&row,&json!({})),None);
  assert_eq!(prior_cluster(&row,&json!({"recorded_speaker_turns":[{"start":8.,"end":15.,"speaker":"Speaker 1"},{"start":8.,"end":15.,"speaker":"Speaker 2"}]})),None);
 }
}

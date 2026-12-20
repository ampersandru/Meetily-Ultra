//! Reversible post-call word/speaker projection. Canonical transcript rows,
//! source provenance, word IDs and word times are never rewritten here.
use crate::database::models::WordTiming;
use crate::diarization::DiarizationSegment;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::SqlitePool;
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Turn {
    pub text: String,
    pub speaker: String,
    pub timestamp: f64,
    pub end_time: f64,
    pub words: Vec<WordTiming>,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Saved {
    pub id: String,
    pub fingerprint: String,
    pub turns: Vec<Turn>,
}
fn fingerprint(text: &str, speaker: &str, words: &str) -> String {
    let mut h = Sha256::new();
    for value in [text, speaker, words] {
        h.update(value.as_bytes());
        h.update([0]);
    }
    format!("{:x}", h.finalize())
}
fn path(meeting: &str) -> std::path::PathBuf {
    crate::paths::install_data_root()
        .join("word-speaker-turns")
        .join(format!("{:x}.json", Sha256::digest(meeting.as_bytes())))
}
pub async fn remove(meeting: &str) -> Result<(), String> {
    for target in [path(meeting), path(meeting).with_extension("json.tmp")] {
        if let Err(e) = tokio::fs::remove_file(target).await {
            if e.kind() != std::io::ErrorKind::NotFound {
                return Err(e.to_string());
            }
        }
    }
    Ok(())
}
fn generated(label: &str) -> bool {
    label.split(" + ").all(|p| {
        p.strip_prefix("Speaker ")
            .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
            || ["Guest", "Unknown"].contains(&p)
    })
}
fn splittable(label: &str) -> bool {
    // A single confirmed name and every microphone-labelled turn keep their
    // original assignment. Named combinations may split only into those names.
    !label.split(" + ").any(|p| p.eq_ignore_ascii_case("You"))
        && (generated(label) || label.contains(" + "))
}
fn project(
    text: &str,
    words: &[WordTiming],
    regions: &[DiarizationSegment],
    label: &impl Fn(usize) -> String,
) -> Option<Vec<Turn>> {
    if words.windows(2).any(|w| w[1].start_time < w[0].start_time) {
        return None;
    }
    if words.is_empty()
        || words
            .iter()
            .any(|w| w.start_time < 0 || w.end_time <= w.start_time)
    {
        return None;
    }
    let mut offsets = Vec::new();
    let mut cursor = 0;
    let mut names = Vec::new();
    for word in words {
        let token = word.text.trim();
        if token.is_empty() {
            return None;
        }
        let found = text[cursor..].find(token)?;
        if text[cursor..cursor + found]
            .chars()
            .any(char::is_alphanumeric)
        {
            return None;
        }
        offsets.push(cursor);
        cursor += found + token.len();
        let mut overlaps = std::collections::HashMap::<String, f64>::new();
        for region in regions {
            let name = label(region.speaker);
            if name.eq_ignore_ascii_case("You") {
                continue;
            }
            let overlap = (word.end_time as f64 / 1000.0).min(region.end as f64)
                - (word.start_time as f64 / 1000.0).max(region.start as f64);
            if overlap > 0.0 {
                *overlaps.entry(name).or_default() += overlap;
            }
        }
        let best = overlaps.values().copied().fold(0.0, f64::max);
        if best == 0.0 {
            return None;
        }
        let mut labels: Vec<_> = overlaps
            .into_iter()
            .filter(|(_, v)| *v >= (best * 0.2).max(0.02))
            .map(|(s, _)| s)
            .collect();
        labels.sort();
        labels.dedup();
        labels.truncate(3);
        if labels.is_empty() {
            return None;
        }
        names.push(labels.join(" + "));
    }
    if text[cursor..].chars().any(char::is_alphanumeric) {
        return None;
    }
    let mut starts = vec![0];
    for i in 1..names.len() {
        if names[i] != names[i - 1] {
            starts.push(i);
        }
    }
    if starts.len() < 2 {
        return None;
    }
    let mut turns = Vec::new();
    for (j, &start) in starts.iter().enumerate() {
        let end = starts.get(j + 1).copied().unwrap_or(words.len());
        let text_end = if end < words.len() {
            offsets[end]
        } else {
            text.len()
        };
        turns.push(Turn {
            text: text[offsets[start]..text_end].into(),
            speaker: names[start].clone(),
            timestamp: words[start].start_time as f64 / 1000.0,
            end_time: words[end - 1].end_time as f64 / 1000.0,
            words: words[start..end].to_vec(),
        });
    }
    Some(turns)
}
pub async fn save(
    pool: &SqlitePool,
    meeting: &str,
    regions: &[DiarizationSegment],
    label: impl Fn(usize) -> String,
) -> Result<(), String> {
    let target = path(meeting);
    // Off disables computation and invalidates a previous projection on a rerun.
    if !super::labs::snapshot().word_speaker_turns {
        return remove(meeting).await;
    }
    let _ = tokio::fs::remove_file(&target).await;
    let confirmations=crate::diarization::voice_profiles::confirmation_ranges(pool,meeting).await?;
    let legacy=confirmations.is_empty();
    let rows: Vec<(String, String, Option<String>, Option<String>,Option<f64>,Option<f64>)> =
        sqlx::query_as("SELECT id,transcript,speaker,words,audio_start_time,audio_end_time FROM transcripts WHERE meeting_id=?")
            .bind(meeting)
            .fetch_all(pool)
            .await
            .map_err(|e| e.to_string())?;
    let mut saved = Vec::new();
    for (id, text, speaker, raw,start,end) in rows {
        let speaker = speaker.unwrap_or_default();
        let protected=legacy||start.zip(end).is_some_and(|(a,b)|crate::diarization::voice_profiles::range_confirmed(&confirmations,&speaker,a,b));
        if !splittable(&speaker)&&(protected||speaker.split(" + ").any(|s|s.eq_ignore_ascii_case("You"))) {
            continue;
        }
        let Some(raw) = raw else {
            continue;
        };
        let Ok(words) = serde_json::from_str::<Vec<WordTiming>>(&raw) else {
            continue;
        };
        if let Some(turns) = project(&text, &words, regions, &label) {
            if protected&&!generated(&speaker)
                && turns.iter().any(|t| {
                    t.speaker
                        .split(" + ")
                        .any(|name| !speaker.split(" + ").any(|original| original == name))
                })
            {
                continue;
            }
            saved.push(Saved {
                id,
                fingerprint: fingerprint(&text, &speaker, &raw),
                turns,
            });
        }
    }
    let bytes = serde_json::to_vec(&saved).map_err(|e| e.to_string())?;
    if bytes.len() > 32 * 1024 * 1024 {
        return Err("Word speaker projection exceeds 32 MiB".into());
    }
    tokio::fs::create_dir_all(target.parent().unwrap())
        .await
        .map_err(|e| e.to_string())?;
    let temp = target.with_extension("json.tmp");
    tokio::fs::write(&temp, bytes)
        .await
        .map_err(|e| e.to_string())?;
    tokio::fs::rename(temp, target)
        .await
        .map_err(|e| e.to_string())
}
#[tauri::command]
pub async fn get_word_speaker_turns(
    state: tauri::State<'_, crate::state::AppState>,
    transcript_ids: Vec<String>,
) -> Result<Vec<Saved>, String> {
    lookup(
        state.db_manager.pool(),
        transcript_ids,
        super::labs::snapshot().word_speaker_turns,
        path,
    )
    .await
}
async fn lookup(
    pool: &SqlitePool,
    transcript_ids: Vec<String>,
    enabled: bool,
    location: impl Fn(&str) -> std::path::PathBuf,
) -> Result<Vec<Saved>, String> {
    if !enabled || transcript_ids.is_empty() {
        return Ok(vec![]);
    }
    if transcript_ids.len() > 500 {
        return Err("Request at most 500 transcript rows".into());
    }
    let mut query = sqlx::QueryBuilder::<sqlx::Sqlite>::new(
        "SELECT meeting_id,id,transcript,speaker,words FROM transcripts WHERE id IN (",
    );
    let mut values = query.separated(",");
    for id in transcript_ids {
        values.push_bind(id);
    }
    values.push_unseparated(")");
    let rows: Vec<(String, String, String, Option<String>, Option<String>)> = query
        .build_query_as()
        .fetch_all(pool)
        .await
        .map_err(|e| e.to_string())?;
    let mut files = std::collections::HashMap::new();
    let mut out = Vec::new();
    for (meeting, id, text, speaker, words) in rows {
        if !files.contains_key(&meeting) {
            let target = location(&meeting);
            let data = tokio::task::spawn_blocking(move || {
                if !std::fs::metadata(&target).is_ok_and(|m| m.len() <= 32 * 1024 * 1024) {
                    return vec![];
                }
                std::fs::read(target)
                    .ok()
                    .and_then(|b| serde_json::from_slice::<Vec<Saved>>(&b).ok())
                    .unwrap_or_default()
            })
            .await
            .map_err(|e| e.to_string())?;
            files.insert(meeting.clone(), data);
        }
        let hash = fingerprint(
            &text,
            speaker.as_deref().unwrap_or(""),
            words.as_deref().unwrap_or(""),
        );
        if let Some(saved) = files[&meeting]
            .iter()
            .find(|s| s.id == id && s.fingerprint == hash)
        {
            out.push(saved.clone());
        }
    }
    Ok(out)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn projects_actual_word_boundaries_without_changing_any_bytes_or_times() {
        let words: Vec<_> = [
            ("Hello,", 100, 500),
            ("world!", 600, 900),
            ("Yes.", 1100, 1400),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (t, s, e))| WordTiming {
            word_id: i.to_string(),
            text: t.into(),
            start_time: s,
            end_time: e,
        })
        .collect();
        let region = |speaker, start, end| DiarizationSegment {
            speaker,
            start,
            end,
            overlapped: false,
        };
        let regions = vec![region(0, 0.0, 1.0), region(1, 1.0, 2.0)];
        let turns = project("Hello, world! Yes.", &words, &regions, &|i| {
            format!("Speaker {}", i + 1)
        })
        .unwrap();
        assert_eq!(turns.len(), 2);
        assert_eq!(
            turns.iter().map(|t| t.text.as_str()).collect::<String>(),
            "Hello, world! Yes."
        );
        assert_eq!(
            turns
                .iter()
                .flat_map(|t| t.words.clone())
                .collect::<Vec<_>>(),
            words
        );
        assert_eq!(turns[1].timestamp, 1.1);
        assert!(!generated("You"));
        assert!(!generated("Host + Speaker 2"));
        assert!(splittable("Host + Speaker 2"));
        assert!(!splittable("Host"));
        assert!(!splittable("You + Speaker 2"));
    }
    #[test]
    fn stale_text_names_and_timings_invalidate_projection() {
        assert_ne!(
            fingerprint("Hi", "Speaker 1", "[]"),
            fingerprint("Hi", "Host", "[]")
        );
        assert_ne!(
            fingerprint("Hi", "Speaker 1", "[]"),
            fingerprint("Bye", "Speaker 1", "[]")
        );
    }
    #[test]
    fn ambiguous_overlap_is_retained_and_microphone_identity_is_not_inferred() {
        let words = vec![
            WordTiming {
                word_id: "1".into(),
                text: "Yes".into(),
                start_time: 100,
                end_time: 400,
            },
            WordTiming {
                word_id: "2".into(),
                text: "No".into(),
                start_time: 600,
                end_time: 900,
            },
        ];
        let regions = vec![
            DiarizationSegment {
                speaker: 0,
                start: 0.0,
                end: 0.5,
                overlapped: true,
            },
            DiarizationSegment {
                speaker: 1,
                start: 0.0,
                end: 1.0,
                overlapped: true,
            },
        ];
        let turns = project("Yes No", &words, &regions, &|i| {
            format!("Speaker {}", i + 1)
        })
        .unwrap();
        assert_eq!(turns[0].speaker, "Speaker 1 + Speaker 2");
        assert_eq!(turns[1].speaker, "Speaker 2");
        assert!(project("Yes No", &words, &regions, &|_| "You".into()).is_none());
        assert!(project("Yes missing No", &words, &regions, &|i| format!(
            "Speaker {i}"
        ))
        .is_none());
        assert!(!generated("Speaker Alice"));
    }
    #[tokio::test]
    async fn disabled_or_stale_projection_never_replaces_canonical_database_rows() {
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect(":memory:")
            .await
            .unwrap();
        sqlx::query("CREATE TABLE transcripts (meeting_id TEXT,id TEXT,transcript TEXT,speaker TEXT,words TEXT)").execute(&pool).await.unwrap();
        let raw = "[]";
        sqlx::query("INSERT INTO transcripts VALUES ('one','a','Hello','Speaker 1',?),('two','b','Other','Speaker 2',?)").bind(raw).bind(raw).execute(&pool).await.unwrap();
        let dir = tempfile::tempdir().unwrap();
        let saved = Saved {
            id: "a".into(),
            fingerprint: fingerprint("Hello", "Speaker 1", raw),
            turns: vec![],
        };
        std::fs::write(
            dir.path().join("one.json"),
            serde_json::to_vec(&vec![saved]).unwrap(),
        )
        .unwrap();
        let location = |meeting: &str| dir.path().join(format!("{meeting}.json"));
        assert!(lookup(&pool, vec!["a".into()], false, &location)
            .await
            .unwrap()
            .is_empty());
        assert_eq!(
            lookup(&pool, vec!["a".into(), "b".into()], true, &location)
                .await
                .unwrap()
                .len(),
            1
        );
        sqlx::query("UPDATE transcripts SET speaker='Host' WHERE id='a'")
            .execute(&pool)
            .await
            .unwrap();
        assert!(lookup(&pool, vec!["a".into()], true, &location)
            .await
            .unwrap()
            .is_empty());
        let text: String = sqlx::query_scalar("SELECT transcript FROM transcripts WHERE id='a'")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(text, "Hello");
        assert!(lookup(&pool, vec!["a".into(); 501], true, &location)
            .await
            .is_err());
    }
}

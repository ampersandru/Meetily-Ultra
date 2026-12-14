//! Meeting-scoped retrieval reads only this meeting's transcript/index rows.
use crate::state::AppState;
use serde::Serialize;
use sqlx::Row;
use tauri::{AppHandle, Runtime, State};
#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    pub id: String,
    pub text: String,
    pub speaker: Option<String>,
    pub time: Option<f64>,
    pub score: f32,
    pub kind: String,
    pub attachment_id: Option<String>,
    pub preview: bool,
}
#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct SearchResults {
    pub mode: String,
    pub hits: Vec<SearchHit>,
}
#[tauri::command]
pub async fn search_meeting_transcript(
    state: State<'_, AppState>,
    meeting_id: String,
    query: String,
    mode: Option<String>,
) -> Result<SearchResults, String> {
    let pool = state.db_manager.pool();
    let mut settings = crate::embeddings::config::load_settings(pool)
        .await
        .map_err(|e| e.to_string())?;
    if let Some(mode)=mode { if !["hybrid","semantic","keyword"].contains(&mode.as_str()){return Err("Unknown search mode".into());} settings.default_search_mode=mode; }
    search_for_meeting(pool, &settings, &meeting_id, &query).await
}
async fn search_for_meeting(
    pool: &sqlx::SqlitePool,
    settings: &crate::embeddings::config::EmbeddingSettings,
    meeting_id: &str,
    query: &str,
) -> Result<SearchResults, String> {
    search_with_query_vector(pool,settings,meeting_id,query,None).await
}
async fn search_with_query_vector(pool:&sqlx::SqlitePool,settings:&crate::embeddings::config::EmbeddingSettings,meeting_id:&str,query:&str,known_query:Option<&[f32]>)->Result<SearchResults,String>{
    let mut mode = settings.default_search_mode.clone();
    if mode == "hybrid" && !settings.semantic_search_enabled {
        mode = "keyword (semantic disabled)".into()
    }
    let query = query.trim();
    if query.is_empty() {
        return Ok(SearchResults { mode, hits: vec![] });
    }
    if query.len() > 4000 {
        return Err("Search query is too long".into());
    }
    let attachment_hits=Box::pin(crate::attachments::retrieve(pool,&crate::attachments::Scope{meeting_id:Some(meeting_id.into()),..Default::default()},query,&settings.default_search_mode,30)).await.map_err(|e|e.to_string())?;
    let rows=sqlx::query("SELECT id,transcript,speaker,audio_start_time FROM transcripts WHERE meeting_id=? ORDER BY audio_start_time LIMIT 25000").bind(&meeting_id).fetch_all(pool).await.map_err(|e|e.to_string())?;
    let terms: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    let mut chunks = Vec::new();
    let mut visual_hits=Vec::new();
    let mut calibration=crate::embeddings::ranking::Calibration::default();
    if !mode.starts_with("keyword") && settings.semantic_search_enabled {
        let model = settings
            .active_model_id()
            .ok_or("Select an embedding model")?;
        let visual=crate::media_index::load(pool).await.map_err(|e|e.to_string())?;
        let indexed=sqlx::query("SELECT content,vector,source_type,source_id,start_ms FROM embedding_chunks WHERE meeting_id=? AND model_id=? AND (source_type='transcript' OR (source_type IN ('image','image_ocr') AND ?) OR (source_type IN ('video','video_ocr') AND ?)) AND (source_type NOT IN ('image_ocr','video_ocr') OR ?)").bind(meeting_id).bind(model).bind(settings.image_embeddings_enabled).bind(visual.video_enabled).bind(visual.ocr_enabled).fetch_all(pool).await.map_err(|e|e.to_string())?;
        if indexed.is_empty() && attachment_hits.is_empty() {
            if mode == "semantic" {
                return Err("Index this meeting with the selected embedding model first".into());
            }
            mode = "keyword (meeting not indexed)".into();
        } else if !indexed.is_empty() {
            let vector=if let Some(vector)=known_query{vector.to_vec()}else{
                crate::embeddings::provider::embed_texts(settings,&[query.to_string()],None,true).await.map_err(|e|e.to_string())?.embeddings.into_iter().next().ok_or("Embedding provider returned no query vector")?
            };
            for row in indexed {
                let kind:String=row.get("source_type");let content:String=row.get("content");
                if kind.ends_with("_ocr")&&!crate::embeddings::ranking::useful_ocr(&content,query){continue;}
                let v=crate::embeddings::indexer::decode_vector(&row.get::<Vec<u8>,_>("vector"));
                if let Some(score)=crate::embeddings::ranking::cosine(&v,&vector){
                    calibration.observe(&kind,meeting_id,score);
                    if kind=="transcript"{chunks.push((content,score));}
                    else if let Some(id)=row.get::<Option<String>,_>("source_id"){visual_hits.push(SearchHit{id,text:content,speaker:None,time:row.get::<Option<i64>,_>("start_ms").map(|t|t as f64/1000.0),score,kind,attachment_id:None,preview:false});}
                }
            }
        }
    } else if mode == "semantic" {
        return Err("Enable semantic search and index this meeting first".into());
    }
    let mut hits = Vec::new();
    for row in rows {
        let text: String = row.get("transcript");
        let lower = text.to_lowercase();
        let keyword = terms
            .iter()
            .filter(|term| lower.contains(term.as_str()))
            .count() as f32
            / terms.len().max(1) as f32;
        let semantic = chunks
            .iter()
            .filter(|(content,_)|crate::embeddings::ranking::anchors(content,&text))
            .map(|(_,score)|calibration.score("transcript",*score))
            .fold(0.0f32, f32::max);
        let score = match mode.as_str() {
            m if m.starts_with("keyword") => keyword,
            "semantic" => semantic,
            _ => keyword + semantic,
        };
        if score > 0. {
            hits.push(SearchHit {
                id: row.get("id"),
                text,
                speaker: row.get("speaker"),
                time: row.get("audio_start_time"),
                score,
                kind:"transcript".into(),attachment_id:None,preview:false,
            });
        }
    }
    hits.extend(attachment_hits.into_iter().map(|h|SearchHit{id:h.id,text:format!("{}: {}",h.location,h.text),speaker:None,time:h.time,score:h.score,kind:"attachment".into(),attachment_id:Some(h.attachment_id),preview:h.preview}));
    for hit in &mut visual_hits {
        let semantic=calibration.score(&hit.kind,hit.score);
        let keyword=if mode=="hybrid"&&hit.kind.ends_with("_ocr"){let lower=crate::embeddings::ranking::ocr_body(&hit.text).to_lowercase();terms.iter().filter(|t|lower.contains(t.as_str())).count() as f32/terms.len().max(1) as f32}else{0.};
        hit.score=semantic+keyword;
        hit.kind=if hit.kind.starts_with("image"){"image".into()}else{"video".into()};
    }
    visual_hits.retain(|h|h.score>0.);
    let mut seen=std::collections::HashSet::new();
    visual_hits.sort_by(|a,b|b.score.total_cmp(&a.score));
    hits.extend(visual_hits.into_iter().filter(|h|seen.insert((h.kind.clone(),h.id.clone()))));
    hits.sort_by(|a, b| b.score.total_cmp(&a.score));
    hits.truncate(100);
    Ok(SearchResults { mode, hits })
}
#[tauri::command]
pub async fn get_meeting_index_details(
    state: State<'_, AppState>,
    meeting_id: String,
) -> Result<serde_json::Value, String> {
    let pool = state.db_manager.pool();
    let settings = crate::embeddings::config::load_settings(pool)
        .await
        .map_err(|e| e.to_string())?;
    let rows=sqlx::query("SELECT model_id,source_type,dimensions,COUNT(*) AS chunks,SUM(length(content)) AS characters,SUM(length(vector)) AS bytes,MAX(created_at) AS indexed_at FROM embedding_chunks WHERE meeting_id=? GROUP BY model_id,source_type,dimensions ORDER BY model_id,source_type").bind(&meeting_id).fetch_all(pool).await.map_err(|e|e.to_string())?;
    let records:Vec<_>=rows.into_iter().map(|r|serde_json::json!({"model":r.get::<String,_>("model_id"),"source":r.get::<String,_>("source_type"),"dimensions":r.get::<i64,_>("dimensions"),"chunks":r.get::<i64,_>("chunks"),"characters":r.get::<i64,_>("characters"),"bytes":r.get::<i64,_>("bytes"),"indexedAt":r.get::<String,_>("indexed_at")})).collect();
    let (segments, characters): (i64, i64) = sqlx::query_as(
        "SELECT COUNT(*),COALESCE(SUM(length(transcript)),0) FROM transcripts WHERE meeting_id=?",
    )
    .bind(&meeting_id)
    .fetch_one(pool)
    .await
    .map_err(|e| e.to_string())?;
    let samples:Vec<(String,i64,String)>=sqlx::query_as("SELECT source_type,chunk_index,substr(content,1,600) FROM embedding_chunks WHERE meeting_id=? AND model_id=? ORDER BY source_type,chunk_index LIMIT 20").bind(&meeting_id).bind(settings.active_model_id().unwrap_or_default()).fetch_all(pool).await.map_err(|e|e.to_string())?;
    Ok(
        serde_json::json!({"provider":settings.provider,"activeModel":settings.active_model_id(),"semanticEnabled":settings.semantic_search_enabled,"transcriptSegments":segments,"transcriptCharacters":characters,"records":records,"samples":samples.into_iter().map(|(source,index,text)|serde_json::json!({"source":source,"index":index,"text":text})).collect::<Vec<_>>()}),
    )
}
#[tauri::command]
pub async fn align_edited_segment<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    meeting_id: String,
    transcript_id: String,
    model: Option<String>,
) -> Result<(), String> {
    if crate::audio::recording_commands::is_recording().await {
        return Err("Stop recording before aligning words".into());
    }
    let _operation = crate::diarization::try_operation_guard()
        .map_err(|_| "Finish speaker/transcript processing before aligning words")?;
    let doc = crate::transcript_editor::load(state.db_manager.pool(), &meeting_id).await?;
    let line = doc
        .lines
        .iter()
        .find(|l| l.id == transcript_id)
        .ok_or("Segment no longer exists")?;
    let (start, end) = (
        line.audio_start_time.ok_or("Missing audio start")?,
        line.audio_end_time.ok_or("Missing audio end")?,
    );
    if !start.is_finite() || !end.is_finite() || start < 0. || end <= start || end - start > 35. {
        return Err("Align segments up to 35 seconds; split longer segments first".into());
    }
    let audio =
        crate::api::api::api_get_meeting_audio(app.clone(), app.state(), meeting_id.clone())
            .await?;
    let path = audio.path.ok_or("Meeting audio is missing")?;
    let _lease = crate::audio::common::try_acquire_stt_batch_lease().await?;
    let samples = tokio::task::spawn_blocking(move || {
        let decoded = crate::audio::decoder::decode_audio_file(std::path::Path::new(&path))
            .map_err(|e| e.to_string())?;
        let samples = decoded.to_whisper_format();
        let a = (start * 16000.).round() as usize;
        let b = (end * 16000.).round() as usize;
        samples
            .get(a..b)
            .map(|s| s.to_vec())
            .ok_or("Segment is outside the recording".to_string())
    })
    .await
    .map_err(|e| e.to_string())??;

    if crate::audio::recording_commands::is_recording().await {
        return Err("Recording started; alignment was not run".into());
    }
    let model = model.unwrap_or_else(|| crate::cohere::labs::snapshot().alignment_model);
    let provider = crate::cohere::prepare(&model).await?;
    let mut words = Some(provider.align(samples, None, &line.transcript).await?);
    crate::cohere::offset_words(&mut words, start);
    let edit=serde_json::from_value(serde_json::json!({"kind":"align","id":transcript_id,"text":line.transcript,"words":serde_json::to_string(&words.unwrap_or_default()).map_err(|e|e.to_string())?})).map_err(|e|e.to_string())?;
    crate::transcript_editor::mutate(
        state.db_manager.pool(),
        &meeting_id,
        doc.revision,
        &doc.basis,
        edit,
    )
    .await
}
use tauri::Manager;

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn keyword_search_scopes_before_ranking_and_keeps_canonical_times() {
        let pool = sqlx::SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::raw_sql("CREATE TABLE transcripts(id TEXT,meeting_id TEXT,transcript TEXT,speaker TEXT,audio_start_time REAL);INSERT INTO transcripts VALUES('allowed','m','Budget deadline Friday','You',42.5),('other','private','Budget deadline Friday','Guest',1);").execute(&pool).await.unwrap();
        let settings = crate::embeddings::config::EmbeddingSettings {
            default_search_mode: "keyword".into(),
            ..Default::default()
        };
        let result = search_for_meeting(&pool, &settings, "m", "deadline")
            .await
            .unwrap();
        assert_eq!(result.hits.len(), 1);
        assert_eq!(result.hits[0].id, "allowed");
        assert_eq!(result.hits[0].time, Some(42.5));
    }
    #[tokio::test]
    async fn disabled_semantic_mode_is_explicit_and_never_loads_a_model() {
        let pool = sqlx::SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::raw_sql("CREATE TABLE transcripts(id TEXT,meeting_id TEXT,transcript TEXT,speaker TEXT,audio_start_time REAL);").execute(&pool).await.unwrap();
        let settings = crate::embeddings::config::EmbeddingSettings {
            default_search_mode: "semantic".into(),
            ..Default::default()
        };
        assert!(search_for_meeting(&pool, &settings, "m", "deadline")
            .await
            .unwrap_err()
            .contains("Enable semantic"));
    }
}

#[cfg(test)] mod visual_search_tests {
 use super::*;
 use tokio::io::{AsyncReadExt,AsyncWriteExt};
 #[tokio::test] async fn semantic_visual_hits_scope_before_ranking_and_preserve_frame_time() {
  let pool=sqlx::SqlitePool::connect("sqlite::memory:").await.unwrap();
  sqlx::raw_sql("CREATE TABLE transcripts(id TEXT,meeting_id TEXT,transcript TEXT,speaker TEXT,audio_start_time REAL);CREATE TABLE visual_index_settings(id TEXT,config TEXT);CREATE TABLE embedding_chunks(meeting_id TEXT,model_id TEXT,content TEXT,vector BLOB,source_type TEXT,source_id TEXT,start_ms INTEGER);").execute(&pool).await.unwrap();
  let visual=crate::media_index::Settings{video_enabled:true,..Default::default()};
  sqlx::query("INSERT INTO visual_index_settings VALUES('default',?)").bind(serde_json::to_string(&visual).unwrap()).execute(&pool).await.unwrap();
  for (meeting,id,kind) in [("m","frame","video"),("m","pic","image"),("private","other","video")] {
   sqlx::query("INSERT INTO embedding_chunks VALUES(?,'remote:test','Visual match',?,?,?,12500)").bind(meeting).bind(crate::embeddings::indexer::encode_vector(&[1.0,0.0])).bind(kind).bind(id).execute(&pool).await.unwrap();
  }
  let listener=tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();let addr=listener.local_addr().unwrap();
  let server=tokio::spawn(async move {
   let (mut socket,_)=listener.accept().await.unwrap();let mut data=Vec::new();
   loop {let mut buf=[0u8;4096];let n=socket.read(&mut buf).await.unwrap();if n==0{break;}data.extend_from_slice(&buf[..n]);if let Some(pos)=data.windows(4).position(|w|w==b"\r\n\r\n"){let header=String::from_utf8_lossy(&data[..pos]);let size=header.lines().find_map(|l|l.to_lowercase().strip_prefix("content-length:").and_then(|v|v.trim().parse::<usize>().ok())).unwrap_or(0);if data.len()>=pos+4+size{break;}}}
   let body=r#"{"data":[{"index":0,"embedding":[1.0,0.0]}]}"#;
   let response=format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",body.len(),body);socket.write_all(response.as_bytes()).await.unwrap();
  });
  let settings=crate::embeddings::config::EmbeddingSettings{provider:"remote".into(),remote_model:"test".into(),remote_base_url:format!("http://{addr}"),semantic_search_enabled:true,image_embeddings_enabled:true,default_search_mode:"semantic".into(),..Default::default()};
  let result=search_for_meeting(&pool,&settings,"m","doorbell").await.unwrap();server.await.unwrap();
  assert_eq!(result.hits.len(),2);assert!(result.hits.iter().all(|h|h.id!="other" && h.time==Some(12.5)));assert!(result.hits.iter().any(|h|h.kind=="video"));assert!(result.hits.iter().any(|h|h.kind=="image"));
 }
}

#[cfg(test)]mod private_replay {
 use super::*;
 #[tokio::test]#[ignore="Requires explicitly authorized read-only meeting DB and query-only embedding replay"]
 async fn saved_meeting_queries_are_specific_and_do_not_rank_logo_noise(){
  let db=std::env::var("MEETILY_RETRIEVAL_DB").expect("set read-only DB path");let file=std::env::var("MEETILY_RETRIEVAL_QUERY_VECTORS").expect("set private query vector JSON path");let meeting=std::env::var("MEETILY_RETRIEVAL_MEETING").expect("set meeting ID");
  let options=sqlx::sqlite::SqliteConnectOptions::new().filename(db).read_only(true).pragma("query_only","ON");let pool=sqlx::SqlitePool::connect_with(options).await.unwrap();
  let json:serde_json::Value=serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();let mut settings=crate::embeddings::config::load_settings(&pool).await.unwrap();
  let mut semantic_tops=Vec::new();
  for i in 0..2 {let query=json["queries"][i].as_str().unwrap();let vector=json["vectors"][i].as_array().unwrap().iter().map(|v|v.as_f64().unwrap() as f32).collect::<Vec<_>>();
   settings.default_search_mode="hybrid".into();let hybrid=search_with_query_vector(&pool,&settings,&meeting,query,Some(&vector)).await.unwrap();assert!(!hybrid.hits.is_empty());assert!(hybrid.hits[0].text.to_lowercase().contains(query));assert!(hybrid.hits.iter().filter(|h|h.text.starts_with("OCR (")).all(|h|crate::embeddings::ranking::useful_ocr(&h.text,query)));
   settings.default_search_mode="semantic".into();let semantic=search_with_query_vector(&pool,&settings,&meeting,query,Some(&vector)).await.unwrap();assert!(!semantic.hits.is_empty());semantic_tops.push(semantic.hits[0].id.clone());
   println!("{query}: hybrid top kind={}, time={:?}; semantic top kind={}, time={:?}",hybrid.hits[0].kind,hybrid.hits[0].time,semantic.hits[0].kind,semantic.hits[0].time);
  }
  assert_ne!(semantic_tops[0],semantic_tops[1]);
 }
}

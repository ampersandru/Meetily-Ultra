use anyhow::{anyhow, Context, Result};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::Duration;

use super::config::EmbeddingSettings;

#[derive(Debug, Clone)]
pub struct EmbedBatchResult {
    pub embeddings: Vec<Vec<f32>>,
    pub dimensions: usize,
    pub max_context: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteEmbeddingProbeResult {
    pub ok: bool,
    pub models: Vec<String>,
    pub selected_model: String,
    pub dimensions: usize,
    pub max_context: u32,
    pub image_embeddings_enabled: bool,
    pub message: String,
}

/// Apply EmbeddingGemma2 asymmetric retrieval prefixes.
pub fn format_for_embeddinggemma(text: &str, title: Option<&str>, is_query: bool) -> String {
    if is_query {
        format!("task: search result | query: {}", text.trim())
    } else {
        let title_str = title
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .unwrap_or("none");
        format!(
            "title: {} | text: {}",
            title_str.chars().take(200).collect::<String>(),
            text.trim()
        )
    }
}

fn normalize_base_url(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.ends_with("/v1") {
        trimmed.to_string()
    } else {
        format!("{}/v1", trimmed)
    }
}

fn server_root_url(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches('/');
    trimmed.strip_suffix("/v1").unwrap_or(trimmed).to_string()
}

fn build_http_client() -> Result<Client> {
    Client::builder()
        .timeout(Duration::from_secs(60))
        .build()
        .context("Failed to build HTTP client")
}

fn l2_normalize(vec: &[f32]) -> Vec<f32> {
    let norm: f32 = vec.iter().map(|v| v * v).sum::<f32>().sqrt();
    if norm > 1e-12 {
        vec.iter().map(|v| v / norm).collect()
    } else {
        vec.to_vec()
    }
}

pub async fn embed_texts(
    settings: &EmbeddingSettings,
    texts: &[String],
    title: Option<&str>,
    is_query: bool,
) -> Result<EmbedBatchResult> {
    if texts.is_empty() {
        return Ok(EmbedBatchResult {
            embeddings: Vec::new(),
            dimensions: settings.dimensions.max(0) as usize,
            max_context: settings.max_context.max(512) as u32,
        });
    }

    let formatted: Vec<String> = texts
        .iter()
        .map(|t| format_for_embeddinggemma(t, title, is_query))
        .collect();

    match settings.provider.as_str() {
        "local" => {
            let model_path = settings.resolved_local_model_path();
            // GGUF training metadata may advertise 262K tokens; the embedding
            // workload is bounded to the model's supported 8K retrieval context.
            let ctx = Some(settings.max_context.clamp(256, 8192) as u32);
            let out = crate::summary::summary_engine::client::embed_texts_with_path(
                &model_path,
                formatted,
                ctx,
            )
            .await?;
            Ok(EmbedBatchResult {
                embeddings: out.embeddings,
                dimensions: out.dimensions,
                max_context: out.max_context.min(8192),
            })
        }
        "remote" => {
            if settings.remote_base_url.trim().is_empty() {
                return Err(anyhow!("Remote embedding base URL is not configured"));
            }
            let model = settings.remote_model.trim();
            if model.is_empty() {
                return Err(anyhow!("Remote embedding model is not configured"));
            }
            embed_remote(
                &settings.remote_base_url,
                &settings.remote_api_key,
                model,
                &formatted,
                settings.max_context.max(512) as u32,
            )
            .await
        }
        _ => Err(anyhow!("Embeddings are disabled")),
    }
}

async fn embed_remote(
    base_url: &str,
    api_key: &str,
    model: &str,
    inputs: &[String],
    fallback_max_context: u32,
) -> Result<EmbedBatchResult> {
    let client = build_http_client()?;
    let url = format!("{}/embeddings", normalize_base_url(base_url));

    let mut req = client.post(&url).json(&serde_json::json!({
        "model": model,
        "input": inputs,
    }));
    if !api_key.trim().is_empty() {
        req = req.bearer_auth(api_key.trim());
    }

    let resp = req
        .send()
        .await
        .with_context(|| format!("Failed to reach embedding server at {}", url))?;
    let status = resp.status();
    let body_text = resp.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(anyhow!(
            "Embedding server returned {}: {}",
            status,
            body_text.chars().take(300).collect::<String>()
        ));
    }

    let json: Value =
        serde_json::from_str(&body_text).context("Invalid JSON from /embeddings endpoint")?;
    let data = json
        .get("data")
        .and_then(Value::as_array)
        .ok_or_else(|| anyhow!("Missing 'data' array in /embeddings response"))?;

    let mut indexed: Vec<(usize, Vec<f32>)> = Vec::with_capacity(data.len());
    for (fallback_idx, item) in data.iter().enumerate() {
        let idx = item
            .get("index")
            .and_then(Value::as_u64)
            .map(|v| v as usize)
            .unwrap_or(fallback_idx);
        let raw_vec: Vec<f32> = item
            .get("embedding")
            .and_then(Value::as_array)
            .ok_or_else(|| anyhow!("Missing 'embedding' array in response item"))?
            .iter()
            .filter_map(|v| v.as_f64().map(|f| f as f32))
            .collect();
        indexed.push((idx, l2_normalize(&raw_vec)));
    }
    indexed.sort_by_key(|(idx, _)| *idx);

    let embeddings: Vec<Vec<f32>> = indexed.into_iter().map(|(_, v)| v).collect();
    let dimensions = embeddings.first().map(|v| v.len()).unwrap_or(0);

    Ok(EmbedBatchResult {
        embeddings,
        dimensions,
        max_context: fallback_max_context,
    })
}

/// Fetch available models from `{base_url}/v1/models`, inspect max_context and multimodal/image
/// embedding capability (from `/v1/models` metadata and llama.cpp `/props` if available), and
/// run a lightweight test embedding to confirm live dimensions.
/// The OpenAI-compatible multimodal embedding input used by llama.cpp.
/// Only explicit user opt-in sends meeting images to this endpoint.
pub async fn embed_remote_images(settings:&EmbeddingSettings, images:&[Vec<u8>], expected_dimensions:Option<usize>) -> Result<EmbedBatchResult> {
    use base64::Engine;
    let inputs:Vec<Value>=images.iter().map(|bytes| {
        let mime=if bytes.starts_with(b"\x89PNG"){"image/png"} else {"image/jpeg"};
        serde_json::json!({"content":[{"type":"image_url","image_url":{"url":format!("data:{mime};base64,{}",base64::engine::general_purpose::STANDARD.encode(bytes))}}]})
    }).collect();
    let mut request=build_http_client()?.post(format!("{}/embeddings",normalize_base_url(&settings.remote_base_url)))
        .json(&serde_json::json!({"model":settings.remote_model,"input":inputs,"encoding_format":"float"}));
    if !settings.remote_api_key.trim().is_empty(){request=request.bearer_auth(settings.remote_api_key.trim());}
    let response=request.send().await?.error_for_status().context("Server rejected image embeddings; load a compatible vision projector and test again")?;
    let json:Value=response.json().await?;
    let vectors=parse_image_vectors(&json,images.len(),expected_dimensions)?;
    let dimensions=vectors.first().map_or(0,Vec::len);
    Ok(EmbedBatchResult{embeddings:vectors,dimensions,max_context:settings.max_context.max(256) as u32})
}
fn parse_image_vectors(json:&Value,count:usize,expected:Option<usize>)->Result<Vec<Vec<f32>>> {
    let rows=json["data"].as_array().context("Missing image embeddings data")?;
    anyhow::ensure!(rows.len()==count && count>0,"Image embedding count mismatch");
    let mut result=vec![None;count];let mut dimensions=expected;
    for row in rows {
        let index=row["index"].as_u64().context("Image embedding index missing")? as usize;
        anyhow::ensure!(index<count && result[index].is_none(),"Invalid or duplicate image embedding index");
        let raw:Vec<f32>=row["embedding"].as_array().context("Image vector missing")?.iter()
            .map(|v|v.as_f64().map(|n|n as f32).context("Invalid image vector value")).collect::<Result<_>>()?;
        anyhow::ensure!(!raw.is_empty() && raw.iter().all(|v|v.is_finite()),"Invalid image vector");
        let size=*dimensions.get_or_insert(raw.len());anyhow::ensure!(size==raw.len(),"Image and text embedding dimensions differ");
        let norm=raw.iter().map(|v|v*v).sum::<f32>().sqrt();anyhow::ensure!(norm.is_finite() && norm>1e-12,"Empty image vector");
        result[index]=Some(raw.iter().map(|v|v/norm).collect());
    }
    result.into_iter().map(|v|v.context("Missing image vector")).collect()
}

pub async fn probe_remote_server(
    base_url: &str,
    api_key: &str,
    requested_model: &str,
) -> Result<RemoteEmbeddingProbeResult> {
    if base_url.trim().is_empty() {
        return Err(anyhow!("Please enter a Base URL first"));
    }

    let client = build_http_client()?;
    let v1_base = normalize_base_url(base_url);
    let root_base = server_root_url(base_url);

    let mut models: Vec<String> = Vec::new();
    let mut detected_max_context: u32 = 0;
    let mut detected_image_embeddings = false;

    // 1. Query /v1/models
    let models_url = format!("{}/models", v1_base);
    let mut models_req = client.get(&models_url);
    if !api_key.trim().is_empty() {
        models_req = models_req.bearer_auth(api_key.trim());
    }
    if let Ok(resp) = models_req.send().await {
        if resp.status().is_success() {
            if let Ok(json) = resp.json::<Value>().await {
                if let Some(arr) = json.get("data").and_then(Value::as_array) {
                    for item in arr {
                        if let Some(id) = item.get("id").and_then(Value::as_str) {
                            models.push(id.to_string());
                            let is_target =
                                requested_model.trim().is_empty() || id == requested_model.trim();
                            if is_target {
                                if let Some(ctx) = extract_context_from_model_json(item) {
                                    detected_max_context = detected_max_context.max(ctx);
                                }
                                if detect_image_support_in_json(item) {
                                    detected_image_embeddings = true;
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // 2. Query llama.cpp /props (best-effort) for n_ctx and multimodal/vision modalities
    let props_url = format!("{}/props", root_base);
    let mut props_req = client.get(&props_url);
    if !api_key.trim().is_empty() {
        props_req = props_req.bearer_auth(api_key.trim());
    }
    if let Ok(resp) = props_req.send().await {
        if resp.status().is_success() {
            if let Ok(json) = resp.json::<Value>().await {
                if let Some(ctx) = json
                    .pointer("/default_generation_settings/n_ctx")
                    .and_then(Value::as_u64)
                {
                    detected_max_context = ctx as u32;
                }
                if json
                    .pointer("/modalities/vision")
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
                    || detect_image_support_in_json(&json)
                {
                    detected_image_embeddings = true;
                }
            }
        }
    }

    let selected_model = if !requested_model.trim().is_empty() {
        requested_model.trim().to_string()
    } else {
        models
            .iter()
            .find(|m| m.to_lowercase().contains("embed"))
            .or_else(|| models.first())
            .cloned()
            .unwrap_or_else(|| "embeddinggemma2".to_string())
    };

    // 3. Test /v1/embeddings to verify dimensions
    let test_out = embed_remote(
        base_url,
        api_key,
        &selected_model,
        &[format_for_embeddinggemma(
            "Meetily Ultra connectivity test",
            None,
            true,
        )],
        if detected_max_context > 0 {
            detected_max_context
        } else {
            2048
        },
    )
    .await?;

    // A vision flag is insufficient: two different synthetic images must return
    // finite, distinct vectors in the same space as this server's text vectors.
    let probe_settings=EmbeddingSettings{provider:"remote".into(),remote_base_url:base_url.into(),remote_api_key:api_key.into(),remote_model:selected_model.clone(),..Default::default()};
    use base64::Engine;
    let samples=["iVBORw0KGgoAAAANSUhEUgAAAEAAAABACAIAAAAlC+aJAAAAe0lEQVR4nO3PQQkAMAzAwIqof3nTMRF7HINABFzm7H7dcEEDWtCAFjSgBQ1oQQNa0IAWNKAFDWhBA1rQgBY0oAUNaEEDWtCAFjSgBQ1oQQNa0IAWNKAFDWhBA1rQgBY0oAUNaEEDWtCAFjSgBQ1oQQNa0IAWNLAe8TJwAS0P4PEiFzZpAAAAAElFTkSuQmCC", "iVBORw0KGgoAAAANSUhEUgAAAEAAAABACAIAAAAlC+aJAAAAe0lEQVR4nO3PQQkAMAzAwIqof3nTMRF7HINABFxm93zdcEEDWtCAFjSgBQ1oQQNa0IAWNKAFDWhBA1rQgBY0oAUNaEEDWtCAFjSgBQ1oQQNa0IAWNKAFDWhBA1rQgBY0oAUNaEEDWtCAFjSgBQ1oQQNa0IAWNLAe8TJwAet64PFV1n1XAAAAAElFTkSuQmCC"].iter().map(|s|base64::engine::general_purpose::STANDARD.decode(s).unwrap()).collect::<Vec<_>>();
    detected_image_embeddings=match embed_remote_images(&probe_settings,&samples,Some(test_out.dimensions)).await {
        Ok(out)=> {
            let distinct=out.embeddings[0].iter().zip(&out.embeddings[1]).any(|(a,b)|(a-b).abs()>1e-5);
            // Reject text-only servers that stringify image objects: a genuine
            // image decoder must reject malformed bytes instead of embedding them.
            distinct && embed_remote_images(&probe_settings,&[b"invalid image capability probe".to_vec()],Some(test_out.dimensions)).await.is_err()
        },
        Err(error)=>{log::info!("Remote image embedding probe unavailable: {error}");false},
    };
    let final_max_ctx = if detected_max_context > 0 {
        detected_max_context
    } else {
        2048
    };

    Ok(RemoteEmbeddingProbeResult {
        ok: true,
        models,
        selected_model: selected_model.clone(),
        dimensions: test_out.dimensions,
        max_context: final_max_ctx,
        image_embeddings_enabled: detected_image_embeddings,
        message: format!(
            "Connected to {} — {} dims, max context {}, image embeddings: {}",
            selected_model,
            test_out.dimensions,
            final_max_ctx,
            if detected_image_embeddings {
                "enabled"
            } else {
                "disabled"
            }
        ),
    })
}

fn extract_context_from_model_json(item: &Value) -> Option<u32> {
    for ptr in [
        "/meta/n_ctx_train",
        "/n_ctx",
        "/max_context",
        "/context_length",
        "/max_model_len",
    ] {
        if let Some(v) = item.pointer(ptr).and_then(Value::as_u64) {
            if v > 0 {
                return Some(v as u32);
            }
        }
    }
    None
}

fn detect_image_support_in_json(item: &Value) -> bool {
    if item
        .pointer("/capabilities/vision")
        .and_then(Value::as_bool)
        .unwrap_or(false)
        || item
            .pointer("/capabilities/image")
            .and_then(Value::as_bool)
            .unwrap_or(false)
        || item
            .pointer("/modalities/vision")
            .and_then(Value::as_bool)
            .unwrap_or(false)
    {
        return true;
    }
    let text = item.to_string().to_lowercase();
    text.contains("mmproj") || text.contains("\"vision\":true") || text.contains("\"image\":true")
}

#[cfg(test)] mod image_tests {
 use super::*;
 #[test] fn image_vectors_require_valid_count_dimensions_indices_and_nonzero_values() {
  let valid=serde_json::json!({"data":[{"index":1,"embedding":[0.0,2.0]},{"index":0,"embedding":[3.0,0.0]}]});
  let v=parse_image_vectors(&valid,2,Some(2)).unwrap();assert_eq!(v,vec![vec![1.0,0.0],vec![0.0,1.0]]);
  assert!(parse_image_vectors(&valid,1,Some(2)).is_err());
  assert!(parse_image_vectors(&valid,2,Some(3)).is_err());
  for rows in [serde_json::json!({"data":[{"index":0,"embedding":[0.0,0.0]}]}),serde_json::json!({"data":[{"index":0,"embedding":[1e300,2.0]}]}),serde_json::json!({"data":[{"index":0,"embedding":[1.0,2.0]},{"index":0,"embedding":[2.0,1.0]}]})] {
   assert!(parse_image_vectors(&rows,rows["data"].as_array().unwrap().len(),None).is_err());
  }
 }
}

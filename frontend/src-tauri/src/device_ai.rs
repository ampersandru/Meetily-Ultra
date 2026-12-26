//! Device-owned endpoint catalog. Runtime selection is separate from editing.
use crate::{database::repositories::setting::SettingsRepository, state::AppState};
use serde_json::{json, Value};
use sqlx::{Row, SqlitePool};
static EDIT: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
async fn schema(pool: &SqlitePool) -> Result<(), String> {
    sqlx::raw_sql("CREATE TABLE IF NOT EXISTS device_ai_migrations(id TEXT PRIMARY KEY);CREATE TABLE IF NOT EXISTS device_ai_endpoints(id TEXT PRIMARY KEY,kind TEXT NOT NULL,config TEXT NOT NULL);CREATE TABLE IF NOT EXISTS device_ai_choices(scope TEXT NOT NULL,kind TEXT NOT NULL,source TEXT NOT NULL,model TEXT,PRIMARY KEY(scope,kind));").execute(pool).await.map_err(|e|e.to_string())?;
    Ok(())
}
fn valid(p: &Value) -> Result<(), String> {
    let id = p["id"].as_str().ok_or("Provider ID is required")?;
    if id.is_empty()
        || matches!(id, "local" | "legacy")
        || id.len() > 64
        || id.bytes().any(|b| !b.is_ascii_alphanumeric() && b != b'-')
        || !matches!(p["kind"].as_str(), Some("summary" | "embed"))
    {
        return Err("Invalid endpoint identity or function".into());
    }
    let url = reqwest::Url::parse(p["base_url"].as_str().unwrap_or(""))
        .map_err(|_| "Invalid endpoint URL")?;
    if !["http", "https"].contains(&url.scheme())
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(
            "Enter an HTTP(S) endpoint without embedded credentials, a query or fragment".into(),
        );
    }
    if p["model"]
        .as_str()
        .is_none_or(|s| s.is_empty() || s.len() > 256)
        || p["api_key"].as_str().is_some_and(|s| s.len() > 4096)
        || !matches!(
            p["protocol"].as_str(),
            Some("openai" | "ollama" | "voice_embed" | "whisper_cpp" | "audio_cpp")
        )
    {
        return Err("Invalid endpoint model or protocol".into());
    }
    if (p["kind"] == "summary" && !matches!(p["protocol"].as_str(), Some("openai" | "ollama")))
        || (p["kind"] == "embed" && p["protocol"] != "openai")
    {
        return Err("Unsupported protocol for this device task".into());
    }
    Ok(())
}
async fn config(pool: &SqlitePool, id: &str) -> Result<Option<Value>, String> {
    let raw: Option<String> =
        sqlx::query_scalar("SELECT config FROM device_ai_endpoints WHERE id=?")
            .bind(id)
            .fetch_optional(pool)
            .await
            .map_err(|e| e.to_string())?;
    raw.map(|s| serde_json::from_str(&s).map_err(|e| e.to_string()))
        .transpose()
}
async fn seed(pool: &SqlitePool) -> Result<(), String> {
    // Import once: deleting an imported endpoint must not recreate it on the next read.
    if sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM device_ai_migrations WHERE id='catalog-v1'",
    )
    .fetch_one(pool)
    .await
    .map_err(|e| e.to_string())?
        > 0
    {
        return Ok(());
    }
    let summary = SettingsRepository::get_model_config(pool)
        .await
        .map_err(|e| e.to_string())?;
    if let Some(setting) = summary {
        let custom = if setting.provider == "custom-openai" {
            SettingsRepository::get_custom_openai_config(pool).await.map_err(|e|e.to_string())?.map(|c|json!({"id":"imported-summary","kind":"summary","protocol":"openai","base_url":c.endpoint,"model":c.model,"api_key":c.api_key,"idle_seconds":300,"options":{}}))
        } else if setting.provider == "ollama" {
            Some(
                json!({"id":"imported-ollama","kind":"summary","protocol":"ollama","base_url":setting.ollama_endpoint.unwrap_or_else(||"http://localhost:11434".into()),"model":setting.model,"api_key":setting.ollama_api_key,"idle_seconds":300,"options":{}}),
            )
        } else {
            None
        };
        if let Some(p) = custom {
            if valid(&p).is_ok() {
                sqlx::query("INSERT OR IGNORE INTO device_ai_endpoints(id,kind,config) VALUES(?,'summary',?)").bind(p["id"].as_str()).bind(p.to_string()).execute(pool).await.map_err(|e|e.to_string())?;
                sqlx::query("INSERT OR IGNORE INTO device_ai_choices(scope,kind,source) VALUES('local','summary',?)").bind(p["id"].as_str()).execute(pool).await.map_err(|e|e.to_string())?;
            }
        }
    }
    if let Some(setting) = SettingsRepository::get_model_config(pool)
        .await
        .map_err(|e| e.to_string())?
    {
        if setting.provider != "builtin-ai" {
            sqlx::query("INSERT OR IGNORE INTO device_ai_choices(scope,kind,source) VALUES('local','summary','legacy')").execute(pool).await.map_err(|e|e.to_string())?;
        }
    }
    let settings = crate::embeddings::config::load_settings(pool)
        .await
        .map_err(|e| e.to_string())?;
    if settings.provider == "remote" && !settings.remote_base_url.is_empty() {
        let p = json!({"id":"imported-embedding","kind":"embed","protocol":"openai","base_url":settings.remote_base_url,"model":settings.remote_model,"api_key":settings.remote_api_key,"idle_seconds":300,"options":{}});
        if valid(&p).is_ok() {
            sqlx::query("INSERT OR IGNORE INTO device_ai_endpoints(id,kind,config) VALUES('imported-embedding','embed',?)").bind(p.to_string()).execute(pool).await.map_err(|e|e.to_string())?;
            sqlx::query("INSERT OR IGNORE INTO device_ai_choices(scope,kind,source) VALUES('local','embed','imported-embedding')").execute(pool).await.map_err(|e|e.to_string())?;
        }
    }
    sqlx::query("INSERT OR IGNORE INTO device_ai_migrations(id) VALUES('catalog-v1')")
        .execute(pool)
        .await
        .map_err(|e| e.to_string())?;
    Ok(())
}
pub(crate) async fn choice(pool: &SqlitePool, scope: &str, kind: &str) -> Result<Value, String> {
    schema(pool).await?;
    let row = sqlx::query("SELECT source,model FROM device_ai_choices WHERE scope=? AND kind=?")
        .bind(scope)
        .bind(kind)
        .fetch_optional(pool)
        .await
        .map_err(|e| e.to_string())?;
    Ok(match row {
        Some(r) => {
            json!({"source":r.get::<String,_>("source"),"model":r.get::<Option<String>,_>("model")})
        }
        None => json!({"source":if scope=="local"{"local"}else{""},"model":null}),
    })
}
async fn apply(
    pool: &SqlitePool,
    kind: &str,
    source: &str,
    model: Option<&str>,
) -> Result<(), String> {
    if kind == "summary" {
        let previous = SettingsRepository::get_model_config(pool)
            .await
            .map_err(|e| e.to_string())?;
        let whisper = previous
            .as_ref()
            .map(|s| s.whisper_model.as_str())
            .unwrap_or("large-v3");
        if source == "local" {
            SettingsRepository::save_model_config(
                pool,
                "builtin-ai",
                model
                    .filter(|name| {
                        crate::summary::summary_engine::get_model_by_name(name).is_some()
                    })
                    .unwrap_or(&crate::summary::summary_engine::get_default_model().name),
                whisper,
                None,
                previous.as_ref().and_then(|s| s.summary_max_tokens),
            )
            .await
            .map_err(|e| e.to_string())?;
        } else {
            let p = config(pool, source)
                .await?
                .ok_or("Selected endpoint was removed")?;
            if p["kind"] != "summary" {
                return Err("Endpoint does not support summaries and Ask AI".into());
            }
            let name = p["model"].as_str().unwrap();
            let address = p["base_url"].as_str().unwrap();
            if p["protocol"] == "ollama" {
                SettingsRepository::save_model_config(
                    pool,
                    "ollama",
                    name,
                    whisper,
                    Some(address),
                    previous.as_ref().and_then(|s| s.summary_max_tokens),
                )
                .await
                .map_err(|e| e.to_string())?;
                if let Some(key) = Some(p["api_key"].as_str().unwrap_or("")) {
                    SettingsRepository::save_api_key(pool, "ollama", key)
                        .await
                        .map_err(|e| e.to_string())?;
                }
            } else {
                let cfg = crate::summary::CustomOpenAIConfig {
                    endpoint: address.into(),
                    api_key: p["api_key"].as_str().map(str::to_owned),
                    model: name.into(),
                    max_tokens: None,
                    temperature: None,
                    top_p: None,
                };
                SettingsRepository::save_custom_openai_config(pool, &cfg)
                    .await
                    .map_err(|e| e.to_string())?;
                SettingsRepository::save_model_config(
                    pool,
                    "custom-openai",
                    name,
                    whisper,
                    None,
                    previous.as_ref().and_then(|s| s.summary_max_tokens),
                )
                .await
                .map_err(|e| e.to_string())?;
            }
        }
    } else if kind == "embed" {
        let mut s = crate::embeddings::config::load_settings(pool)
            .await
            .map_err(|e| e.to_string())?;
        if source == "local" {
            s.provider = "local".into();
            s.dimensions = 0;
            s.local_model_path = crate::embeddings::config::default_local_embedding_model_path()
                .to_string_lossy()
                .into_owned();
        } else {
            let p = config(pool, source)
                .await?
                .ok_or("Selected endpoint was removed")?;
            if p["kind"] != "embed" || p["protocol"] != "openai" {
                return Err("Choose an OpenAI-compatible embedding endpoint".into());
            }
            s.provider = "remote".into();
            s.remote_base_url = p["base_url"].as_str().unwrap().into();
            s.remote_model = p["model"].as_str().unwrap().into();
            s.remote_api_key = p["api_key"].as_str().unwrap_or("").into();
        }
        crate::embeddings::config::save_settings(pool, &s)
            .await
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}
// Runtime models are device-owned. Commit the standalone and account selectors
// together so switching libraries cannot display a different active device model.
async fn persist_choice(
    pool: &SqlitePool,
    scope: &str,
    kind: &str,
    source: &str,
    model: Option<&str>,
) -> Result<(), String> {
    let mut tx = pool.begin().await.map_err(|e| e.to_string())?;
    if scope != "local" && source == "local" {
        sqlx::query("INSERT INTO device_ai_choices(scope,kind,source,model) VALUES('local',?,'local',?) ON CONFLICT(scope,kind) DO UPDATE SET source='local',model=COALESCE(excluded.model,device_ai_choices.model)").bind(kind).bind(model).execute(&mut *tx).await.map_err(|e|e.to_string())?;
    }
    sqlx::query("INSERT INTO device_ai_choices(scope,kind,source,model) VALUES(?,?,?,?) ON CONFLICT(scope,kind) DO UPDATE SET source=excluded.source,model=COALESCE(excluded.model,device_ai_choices.model)").bind(scope).bind(kind).bind(source).bind(model).execute(&mut *tx).await.map_err(|e|e.to_string())?;
    tx.commit().await.map_err(|e| e.to_string())?;
    Ok(())
}

/// Until the inference bridge exists, a local choice must never silently dispatch
/// an explicit desktop task to a server endpoint. Server automation has its own settings.
pub(crate) async fn guard_server_task(
    pool: &SqlitePool,
    scope: &str,
    method: &str,
    path: &str,
    body: Option<&Value>,
) -> Result<(), String> {
    if method != "POST" {
        return Ok(());
    }
    let body = body.unwrap_or(&Value::Null);
    let kind = if path == "api/v1/ask" || path == "api/v1/ask-live" || path.ends_with("/title") {
        Some("summary")
    } else if path == "api/v1/reindex-all"
        || path.ends_with("/index")
        || (path == "api/v1/search" && body["mode"] != "keyword")
    {
        Some("embed")
    } else if path.ends_with("/jobs") {
        match body["kind"].as_str() {
            Some("summary" | "title" | "translation" | "action_items") => Some("summary"),
            Some("embed") => Some("embed"),
            _ => None,
        }
    } else {
        None
    };
    if let Some(kind) = kind {
        if choice(pool, scope, kind).await?["source"] == "local" {
            return Err("This action still requires a server endpoint. Local processing supports individual meeting summaries, transcript indexing and search.".into());
        }
    }
    Ok(())
}
#[tauri::command]
pub async fn device_ai_request(
    state: tauri::State<'_, AppState>,
    path: String,
    method: Option<String>,
    body: Option<Value>,
) -> Result<Value, String> {
    request(
        state.db_manager.pool(),
        &path,
        method.as_deref().unwrap_or("GET"),
        body.unwrap_or(Value::Null),
    )
    .await
}
// Native owns catalog writes and runtime activation; closing Settings cannot lose a save.
async fn request(
    pool: &SqlitePool,
    path: &str,
    method: &str,
    mut body: Value,
) -> Result<Value, String> {
    let _edit = EDIT.lock().await;
    schema(pool).await?;
    seed(pool).await?;
    if path == "api/v1/runtime" {
        return Ok(json!([]));
    }
    if path == "api/v1/runtime/unload" {
        return Err("Unload models in Local AI".into());
    }
    if path == "api/v1/providers" && method == "GET" {
        let rows: Vec<String> =
            sqlx::query_scalar("SELECT config FROM device_ai_endpoints ORDER BY id")
                .fetch_all(pool)
                .await
                .map_err(|e| e.to_string())?;
        return Ok(Value::Array(
            rows.into_iter()
                .filter_map(|s| serde_json::from_str::<Value>(&s).ok())
                .map(|mut p| {
                    p["api_key"] = Value::Null;
                    p
                })
                .collect(),
        ));
    }
    if path == "api/v1/providers" && method == "PUT" {
        if crate::audio::recording_commands::is_capture_busy() {
            return Err("Finish recording before changing endpoints".into());
        }
        valid(&body)?;
        let id = body["id"].as_str().unwrap().to_owned();
        let old = body["previous_id"].as_str().unwrap_or(&id).to_owned();
        if old != id && config(pool, &old).await?.is_none() {
            return Err("Endpoint no longer exists; refresh AI Endpoints".into());
        }
        if body["previous_id"].is_null() && config(pool, &id).await?.is_some() {
            return Err("Provider ID already exists; edit its existing entry".into());
        }
        if old != id && config(pool, &id).await?.is_some() {
            return Err("Provider ID already exists".into());
        }
        if body["api_key"].as_str().unwrap_or("").is_empty() {
            if let Some(previous) = config(pool, &old).await? {
                if previous["base_url"] == body["base_url"]
                    && previous["protocol"] == body["protocol"]
                {
                    body["api_key"] = previous["api_key"].clone();
                }
            }
        }
        if let Some(previous) = config(pool, &old).await? {
            if previous["kind"] != body["kind"] {
                let used: i64 =
                    sqlx::query_scalar("SELECT COUNT(*) FROM device_ai_choices WHERE source=?")
                        .bind(&old)
                        .fetch_one(pool)
                        .await
                        .map_err(|e| e.to_string())?;
                if used > 0 {
                    return Err(
                        "Select another model before changing this endpoint function".into(),
                    );
                }
            }
        }
        let mut tx = pool.begin().await.map_err(|e| e.to_string())?;
        sqlx::query("INSERT INTO device_ai_endpoints(id,kind,config) VALUES(?,?,?) ON CONFLICT(id) DO UPDATE SET kind=excluded.kind,config=excluded.config").bind(&id).bind(body["kind"].as_str()).bind(body.to_string()).execute(&mut *tx).await.map_err(|e|e.to_string())?;
        if old != id {
            sqlx::query("UPDATE device_ai_choices SET source=? WHERE source=?")
                .bind(&id)
                .bind(&old)
                .execute(&mut *tx)
                .await
                .map_err(|e| e.to_string())?;
            sqlx::query("DELETE FROM device_ai_endpoints WHERE id=?")
                .bind(&old)
                .execute(&mut *tx)
                .await
                .map_err(|e| e.to_string())?;
        }
        tx.commit().await.map_err(|e| e.to_string())?;
        let active: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM device_ai_choices WHERE scope='local' AND source=?",
        )
        .bind(&id)
        .fetch_one(pool)
        .await
        .map_err(|e| e.to_string())?;
        if active > 0 {
            apply(pool, body["kind"].as_str().unwrap(), &id, None).await?;
        }
        body["api_key"] = Value::Null;
        return Ok(body);
    }
    if let Some(id) = path.strip_prefix("api/v1/providers/") {
        if method == "DELETE" {
            let selected: i64 =
                sqlx::query_scalar("SELECT COUNT(*) FROM device_ai_choices WHERE source=?")
                    .bind(id)
                    .fetch_one(pool)
                    .await
                    .map_err(|e| e.to_string())?;
            if selected > 0 {
                return Err("Select another model before deleting this endpoint".into());
            }
            sqlx::query("DELETE FROM device_ai_endpoints WHERE id=?")
                .bind(id)
                .execute(pool)
                .await
                .map_err(|e| e.to_string())?;
            return Ok(json!({"deleted":true}));
        }
    }
    if path == "api/v1/providers/test" && method == "POST" {
        let mut probe = body.clone();
        probe["id"] = json!("discovery");
        probe["model"] = json!("discovery");
        valid(&probe)?;
        let mut key = body["api_key"].as_str().unwrap_or("").to_owned();
        if key.is_empty() {
            if let Some(p) = config(pool, body["id"].as_str().unwrap_or("")).await? {
                if p["base_url"] == body["base_url"] && p["protocol"] == body["protocol"] {
                    key = p["api_key"].as_str().unwrap_or("").into();
                }
            }
        }
        let address = body["base_url"].as_str().unwrap().trim_end_matches('/');
        let route = if body["protocol"] == "ollama" {
            "api/tags"
        } else {
            "models"
        };
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(std::time::Duration::from_secs(20))
            .build()
            .map_err(|e| e.to_string())?;
        let response = client
            .get(format!("{address}/{route}"))
            .bearer_auth(key)
            .send()
            .await
            .map_err(|_| "Endpoint is unreachable")?;
        if !response.status().is_success() {
            return Err(format!(
                "Model discovery returned HTTP {}",
                response.status().as_u16()
            ));
        }
        let v: Value = response.json().await.map_err(|_| "Invalid model list")?;
        let list = v["data"]
            .as_array()
            .or(v["models"].as_array())
            .ok_or("No model list returned")?;
        return Ok(
            json!({"models":list.iter().filter_map(|m|m["id"].as_str().or(m["name"].as_str())).take(10000).collect::<Vec<_>>()}),
        );
    }
    if let Some(kind) = path.strip_prefix("api/v1/task-models/") {
        let scope = body["scope"].as_str().unwrap_or("local");
        if scope != "local"
            && crate::server_connection::CLIENT.identity().await.as_deref() != Some(scope)
        {
            return Err("Server account changed; reopen settings".into());
        }
        if !["summary", "embed"].contains(&kind) {
            return Err("Invalid model task".into());
        }
        if method == "GET" {
            return choice(pool, scope, kind).await;
        }
        if method == "PUT" {
            if crate::audio::recording_commands::is_capture_busy() {
                return Err("Finish recording before changing processing models".into());
            }
            let source = body["source"].as_str().ok_or("Choose a model source")?;
            let saved = choice(pool, scope, kind).await?;
            let model = body["model"].as_str().or(saved["model"].as_str());
            if scope == "local" || source == "local" {
                apply(pool, kind, source, model).await?;
            }
            persist_choice(pool, scope, kind, source, model).await?;
            return choice(pool, scope, kind).await;
        }
    }
    Err("Unsupported device endpoint operation".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catalog_accepts_endpoints_but_not_virtual_runtimes_or_credential_urls() {
        let p = json!({"id":"test-summary","kind":"summary","protocol":"openai","base_url":"https://example.invalid/v1","model":"test","api_key":"synthetic"});
        assert!(valid(&p).is_ok());
        for (field, value) in [
            ("id", "bad/id"),
            ("id", "local"),
            ("id", "legacy"),
            ("protocol", "voice_local"),
            ("base_url", "https://user:secret@example.invalid/v1"),
            ("base_url", "file:///tmp/model"),
        ] {
            let mut bad = p.clone();
            bad[field] = json!(value);
            assert!(valid(&bad).is_err(), "{field}");
        }
    }
    #[tokio::test]
    async fn choices_are_task_scoped_and_do_not_touch_another_library() {
        let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
        schema(&pool).await.unwrap();
        assert_eq!(
            choice(&pool, "local", "summary").await.unwrap()["source"],
            "local"
        );
        sqlx::query(
            "INSERT INTO device_ai_choices(scope,kind,source) VALUES('local','summary','endpoint')",
        )
        .execute(&pool)
        .await
        .unwrap();
        assert_eq!(
            choice(&pool, "local", "summary").await.unwrap()["source"],
            "endpoint"
        );
        assert_eq!(
            choice(&pool, "local", "embed").await.unwrap()["source"],
            "local"
        );
        assert_eq!(
            choice(&pool, "other-account", "summary").await.unwrap()["source"],
            ""
        );
    }
}

#[cfg(test)]
mod runtime_tests {
    use super::*;
    #[tokio::test]
    async fn catalog_imports_once_and_selection_updates_the_existing_runtime() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("synthetic.sqlite3");
        let path = path.to_string_lossy();
        let db = crate::database::manager::DatabaseManager::new(&path, &path)
            .await
            .unwrap();
        let pool = db.pool();
        SettingsRepository::save_model_config(
            pool,
            "ollama",
            "synthetic-model",
            "large-v3",
            Some("http://127.0.0.1:11434"),
            Some(2048),
        )
        .await
        .unwrap();
        schema(pool).await.unwrap();
        seed(pool).await.unwrap();
        assert_eq!(
            choice(pool, "local", "summary").await.unwrap()["source"],
            "imported-ollama"
        );
        request(
            pool,
            "api/v1/task-models/summary",
            "PUT",
            json!({"source":"local"}),
        )
        .await
        .unwrap();
        let c = SettingsRepository::get_model_config(pool)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(c.provider, "builtin-ai");
        assert!(crate::summary::summary_engine::get_model_by_name(&c.model).is_some());
        assert_eq!(c.summary_max_tokens, Some(2048));
        request(
            pool,
            "api/v1/providers/imported-ollama",
            "DELETE",
            Value::Null,
        )
        .await
        .unwrap();
        seed(pool).await.unwrap();
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM device_ai_endpoints")
            .fetch_one(pool)
            .await
            .unwrap();
        assert_eq!(count, 0);
        let p = json!({"id":"embedding-test","kind":"embed","protocol":"openai","base_url":"https://example.invalid/v1","model":"synthetic-embedding","api_key":"synthetic"});
        request(pool, "api/v1/providers", "PUT", p.clone())
            .await
            .unwrap();
        assert!(request(pool, "api/v1/providers", "PUT", p.clone())
            .await
            .is_err());
        request(
            pool,
            "api/v1/task-models/embed",
            "PUT",
            json!({"source":"embedding-test"}),
        )
        .await
        .unwrap();
        let mut updated = p.clone();
        updated["previous_id"] = json!("embedding-test");
        updated["id"] = json!("embedding-renamed");
        updated["api_key"] = Value::Null;
        updated["model"] = json!("updated-embedding");
        let saved = request(pool, "api/v1/providers", "PUT", updated)
            .await
            .unwrap();
        assert!(saved["api_key"].is_null());
        assert_eq!(
            choice(pool, "local", "embed").await.unwrap()["source"],
            "embedding-renamed"
        );
        assert!(request(
            pool,
            "api/v1/providers/embedding-renamed",
            "DELETE",
            Value::Null
        )
        .await
        .is_err());
        let listed = request(pool, "api/v1/providers", "GET", Value::Null)
            .await
            .unwrap();
        assert!(listed
            .as_array()
            .unwrap()
            .iter()
            .all(|p| p["api_key"].is_null()));
        let settings = crate::embeddings::config::load_settings(pool)
            .await
            .unwrap();
        assert_eq!(settings.provider, "remote");
        assert_eq!(settings.remote_model, "updated-embedding");
        assert_eq!(settings.remote_api_key, "synthetic");
        apply(pool, "embed", "local", None).await.unwrap();
        assert_eq!(
            crate::embeddings::config::load_settings(pool)
                .await
                .unwrap()
                .provider,
            "local"
        );
        pool.close().await;
    }
}

#[cfg(test)]
mod connected_choice_tests {
    use super::*;
    #[tokio::test]
    async fn local_choice_cannot_dispatch_remote_inference_or_leak_between_accounts() {
        let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
        schema(&pool).await.unwrap();
        sqlx::query("INSERT INTO device_ai_choices(scope,kind,source) VALUES('alice','summary','local'),('alice','embed','local')").execute(&pool).await.unwrap();
        assert!(
            guard_server_task(&pool, "alice", "POST", "api/v1/ask", None)
                .await
                .is_err()
        );
        assert!(guard_server_task(&pool, "bob", "POST", "api/v1/ask", None)
            .await
            .is_ok());
        assert!(guard_server_task(
            &pool,
            "alice",
            "POST",
            "api/v1/search",
            Some(&json!({"mode":"keyword"}))
        )
        .await
        .is_ok());
        assert!(guard_server_task(
            &pool,
            "alice",
            "POST",
            "api/v1/search",
            Some(&json!({"mode":"semantic"}))
        )
        .await
        .is_err());
        assert!(
            guard_server_task(&pool, "alice", "GET", "api/v1/meetings", None)
                .await
                .is_ok()
        );
    }
}

#[cfg(test)]
mod shared_device_choice_tests {
    use super::*;
    #[tokio::test]
    async fn connected_local_models_update_the_device_selector_without_changing_another_account() {
        let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
        schema(&pool).await.unwrap();
        persist_choice(&pool, "bob", "summary", "server:chat", None)
            .await
            .unwrap();
        persist_choice(&pool, "alice", "summary", "local", Some("qwen3.5:4b"))
            .await
            .unwrap();
        assert_eq!(
            choice(&pool, "local", "summary").await.unwrap()["source"],
            "local"
        );
        assert_eq!(
            choice(&pool, "alice", "summary").await.unwrap()["model"],
            "qwen3.5:4b"
        );
        assert_eq!(
            choice(&pool, "bob", "summary").await.unwrap()["source"],
            "server:chat"
        );
    }
}

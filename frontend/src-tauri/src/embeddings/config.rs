use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};
use std::path::PathBuf;

pub const LOCAL_EMBEDDING_MODEL_ID: &str = "embeddinggemma2-local";
pub const LOCAL_EMBEDDING_FILENAME: &str = "embeddinggemma-2-Q8_0.gguf";
pub const LOCAL_EMBEDDING_HF_URL: &str =
    "https://huggingface.co/unsloth/embeddinggemma-2-GGUF/resolve/main/embeddinggemma-2-Q8_0.gguf";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmbeddingSettings {
    /// "disabled" | "local" | "remote"
    pub provider: String,
    pub local_model_path: String,
    pub remote_base_url: String,
    pub remote_api_key: String,
    pub remote_model: String,
    pub dimensions: i64,
    pub max_context: i64,
    pub image_embeddings_enabled: bool,
    #[serde(default = "default_true")]
    pub semantic_search_enabled: bool,
    /// "hybrid" | "keyword" | "semantic"
    #[serde(default = "default_search_mode")]
    pub default_search_mode: String,
    #[serde(default)]
    pub auto_index_after_processing: bool,
}

fn default_true() -> bool {
    true
}

fn default_search_mode() -> String {
    "hybrid".to_string()
}

impl Default for EmbeddingSettings {
    fn default() -> Self {
        Self {
            provider: "local".to_string(),
            local_model_path: String::new(),
            remote_base_url: String::new(),
            remote_api_key: String::new(),
            remote_model: "embeddinggemma2".to_string(),
            dimensions: 0,
            max_context: 2048,
            image_embeddings_enabled: false,
            semantic_search_enabled: false,
            default_search_mode: "hybrid".to_string(),
            auto_index_after_processing: false,
        }
    }
}

impl EmbeddingSettings {
    pub fn active_model_id(&self) -> Option<String> {
        match self.provider.as_str() {
            "local" => Some(LOCAL_EMBEDDING_MODEL_ID.to_string()),
            "remote" => {
                let model = self.remote_model.trim();
                if model.is_empty() || self.remote_base_url.trim().is_empty() {
                    None
                } else {
                    Some(format!("remote:{}", model))
                }
            }
            _ => None,
        }
    }

    pub fn resolved_local_model_path(&self) -> PathBuf {
        let trimmed = self.local_model_path.trim();
        if !trimmed.is_empty() {
            PathBuf::from(trimmed)
        } else {
            default_local_embedding_model_path()
        }
    }
}

pub fn default_local_embedding_dir() -> PathBuf {
    crate::paths::models_dir().join("embeddings")
}

pub fn default_local_embedding_model_path() -> PathBuf {
    default_local_embedding_dir().join(LOCAL_EMBEDDING_FILENAME)
}

pub async fn load_settings(pool: &SqlitePool) -> Result<EmbeddingSettings, sqlx::Error> {
    let row = sqlx::query(
        "SELECT provider, local_model_path, remote_base_url, remote_api_key, remote_model,
                dimensions, max_context, image_embeddings_enabled,
                semantic_search_enabled, default_search_mode, auto_index_after_processing
         FROM embedding_settings WHERE id = 'default'",
    )
    .fetch_optional(pool)
    .await?;

    let Some(row) = row else {
        return Ok(EmbeddingSettings::default());
    };

    Ok(EmbeddingSettings {
        auto_index_after_processing: row
            .try_get::<i64, _>("auto_index_after_processing")
            .unwrap_or(0)
            != 0,
        provider: row
            .try_get("provider")
            .unwrap_or_else(|_| "disabled".into()),
        local_model_path: row.try_get("local_model_path").unwrap_or_default(),
        remote_base_url: row.try_get("remote_base_url").unwrap_or_default(),
        remote_api_key: row.try_get("remote_api_key").unwrap_or_default(),
        remote_model: row
            .try_get("remote_model")
            .unwrap_or_else(|_| "embeddinggemma2".into()),
        dimensions: row.try_get("dimensions").unwrap_or(0),
        max_context: row.try_get("max_context").unwrap_or(2048),
        image_embeddings_enabled: row
            .try_get::<i64, _>("image_embeddings_enabled")
            .unwrap_or(0)
            != 0,
        semantic_search_enabled: row
            .try_get::<i64, _>("semantic_search_enabled")
            .unwrap_or(1)
            != 0,
        default_search_mode: row
            .try_get("default_search_mode")
            .unwrap_or_else(|_| "hybrid".into()),
    })
}

pub async fn save_settings(
    pool: &SqlitePool,
    settings: &EmbeddingSettings,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO embedding_settings
            (id, provider, local_model_path, remote_base_url, remote_api_key, remote_model,
             dimensions, max_context, image_embeddings_enabled,
             semantic_search_enabled, default_search_mode, auto_index_after_processing, updated_at)
         VALUES ('default', ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, datetime('now'))
         ON CONFLICT(id) DO UPDATE SET
            provider = excluded.provider,
            local_model_path = excluded.local_model_path,
            remote_base_url = excluded.remote_base_url,
            remote_api_key = excluded.remote_api_key,
            remote_model = excluded.remote_model,
            dimensions = excluded.dimensions,
            max_context = excluded.max_context,
            image_embeddings_enabled = excluded.image_embeddings_enabled,
            semantic_search_enabled = excluded.semantic_search_enabled,
            default_search_mode = excluded.default_search_mode,
            auto_index_after_processing = excluded.auto_index_after_processing,
            updated_at = datetime('now')",
    )
    .bind(&settings.provider)
    .bind(&settings.local_model_path)
    .bind(&settings.remote_base_url)
    .bind(&settings.remote_api_key)
    .bind(&settings.remote_model)
    .bind(settings.dimensions)
    .bind(settings.max_context)
    .bind(if settings.image_embeddings_enabled {
        1i64
    } else {
        0i64
    })
    .bind(if settings.semantic_search_enabled {
        1i64
    } else {
        0i64
    })
    .bind(&settings.default_search_mode)
    .bind(if settings.auto_index_after_processing {
        1i64
    } else {
        0i64
    })
    .execute(pool)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn upgrade_preserves_remote_settings_and_round_trips_auto_index() {
        let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
        sqlx::raw_sql("CREATE TABLE meetings(id TEXT PRIMARY KEY);")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::raw_sql(include_str!(
            "../../migrations/20261209000000_add_embeddings_and_mcp.sql"
        ))
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query("UPDATE embedding_settings SET provider='remote',remote_base_url='http://localhost:8080',semantic_search_enabled=1").execute(&pool).await.unwrap();
        sqlx::raw_sql(include_str!(
            "../../migrations/20261210000000_search_auto_index.sql"
        ))
        .execute(&pool)
        .await
        .unwrap();
        let mut settings = load_settings(&pool).await.unwrap();
        assert_eq!(settings.provider, "remote");
        assert!(settings.semantic_search_enabled);
        assert!(!settings.auto_index_after_processing);
        settings.auto_index_after_processing = true;
        save_settings(&pool, &settings).await.unwrap();
        assert!(
            load_settings(&pool)
                .await
                .unwrap()
                .auto_index_after_processing
        );
    }
}

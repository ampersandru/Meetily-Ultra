//! Quotas count reserved bytes, including pending and trashed assets. Lowering a
//! quota never deletes data or prevents an already-reserved upload from resuming.
use crate::{internal, ApiError, App};
use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    routing::get,
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};
const DEFAULT: u64 = 50 * 1024 * 1024 * 1024;
const MAX: u64 = 100 * 1024 * 1024 * 1024 * 1024;
pub fn routes() -> Router<App> {
    Router::new().route("/api/v1/users/{id}/storage-policy", get(read).put(write))
}
pub(crate) async fn quota(app: &App, owner: &str) -> Result<u64, ApiError> {
    let custom: Option<i64> =
        sqlx::query_scalar("SELECT quota_bytes FROM user_storage_policy WHERE owner_id=?")
            .bind(owner)
            .fetch_optional(&app.db)
            .await
            .map_err(internal)?;
    Ok(custom.map(|q| q as u64).unwrap_or_else(|| {
        std::env::var("MEETILY_USER_QUOTA_BYTES")
            .ok()
            .and_then(|s| s.parse::<u64>().ok())
            .filter(|v| *v <= MAX)
            .unwrap_or(DEFAULT)
    }))
}
async fn policy(app: &App, id: &str) -> Result<Value, ApiError> {
    let exists: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM users WHERE id=?)")
        .bind(id)
        .fetch_one(&app.db)
        .await
        .map_err(internal)?;
    if !exists {
        return Err(ApiError(StatusCode::NOT_FOUND, "user_not_found"));
    }
    let custom: Option<i64> =
        sqlx::query_scalar("SELECT quota_bytes FROM user_storage_policy WHERE owner_id=?")
            .bind(id)
            .fetch_optional(&app.db)
            .await
            .map_err(internal)?;
    Ok(json!({"quota_bytes":quota(app,id).await?,"custom_quota_bytes":custom,"require_compression":crate::admin_policy::compression_required(app,id).await?}))
}
async fn read(
    State(app): State<App>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    app.admin(&headers).await?;
    Ok(Json(policy(&app, &id).await?))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Update {
    quota_bytes: Option<u64>,
    #[serde(default)] require_compression: Option<bool>,
}
async fn write(
    State(app): State<App>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(input): Json<Update>,
) -> Result<Json<Value>, ApiError> {
    app.admin(&headers).await?;
    if input.quota_bytes.is_some_and(|v| v > MAX) {
        return Err(ApiError(StatusCode::BAD_REQUEST, "quota_exceeds_100tib"));
    }
    // Same owner as reservation checks: a quota change and an admission cannot race.
    let _guard = app.storage.lock().await;
    policy(&app, &id).await?;
    let mut tx=app.db.begin().await.map_err(internal)?;
    if let Some(bytes) = input.quota_bytes {
        sqlx::query("INSERT INTO user_storage_policy(owner_id,quota_bytes) VALUES(?,?) ON CONFLICT(owner_id) DO UPDATE SET quota_bytes=excluded.quota_bytes").bind(&id).bind(bytes as i64).execute(&mut *tx).await.map_err(internal)?;
    } else {
        sqlx::query("DELETE FROM user_storage_policy WHERE owner_id=?")
            .bind(&id)
            .execute(&mut *tx)
            .await
            .map_err(internal)?;
    }
    if let Some(required)=input.require_compression{sqlx::query("INSERT INTO user_compression_policy(owner_id,required) VALUES(?,?) ON CONFLICT(owner_id) DO UPDATE SET required=excluded.required").bind(&id).bind(required).execute(&mut *tx).await.map_err(internal)?;}
    tx.commit().await.map_err(internal)?;
    Ok(Json(policy(&app, &id).await?))
}

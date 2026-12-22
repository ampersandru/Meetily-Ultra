use crate::{internal, ApiError, App};
use sqlx::SqlitePool;
pub(crate) async fn schema(pool: &SqlitePool) -> Result<(), ApiError> {
    sqlx::query("CREATE TABLE IF NOT EXISTS user_compression_policy(owner_id TEXT PRIMARY KEY REFERENCES users(id),required INTEGER NOT NULL DEFAULT 0)").execute(pool).await.map_err(internal)?;
    Ok(())
}
pub(crate) async fn compression_required(app: &App, owner: &str) -> Result<bool, ApiError> {
    schema(&app.db).await?;
    Ok(sqlx::query_scalar::<_, i64>(
        "SELECT required FROM user_compression_policy WHERE owner_id=?",
    )
    .bind(owner)
    .fetch_optional(&app.db)
    .await
    .map_err(internal)?
    .unwrap_or(0)
        != 0)
}

use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    Json, Router,
};
use serde::Deserialize;
pub fn routes() -> Router<App> {
    Router::new().route("/api/v1/users/{id}/role", axum::routing::put(role))
}
#[derive(Deserialize)]
struct Role {
    role: String,
}
async fn role(
    State(app): State<App>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(input): Json<Role>,
) -> Result<StatusCode, ApiError> {
    let admin = app.admin(&headers).await?;
    if !["admin", "member"].contains(&input.role.as_str()) {
        return Err(ApiError(StatusCode::BAD_REQUEST, "invalid_role"));
    }
    if admin.id == id && input.role != "admin" {
        return Err(ApiError(StatusCode::BAD_REQUEST, "cannot_demote_self"));
    }
    let mut tx = app.db.begin().await.map_err(internal)?;
    if sqlx::query("UPDATE users SET role=? WHERE id=?")
        .bind(input.role)
        .bind(&id)
        .execute(&mut *tx)
        .await
        .map_err(internal)?
        .rows_affected()
        == 0
    {
        return Err(ApiError(StatusCode::NOT_FOUND, "user_not_found"));
    }
    sqlx::query("DELETE FROM sessions WHERE user_id=? AND user_id!=?")
        .bind(id)
        .bind(admin.id)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    tx.commit().await.map_err(internal)?;
    Ok(StatusCode::NO_CONTENT)
}

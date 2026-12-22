use crate::{internal, ApiError, App};
use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    routing::{delete, put},
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};
pub fn routes() -> Router<App> {
    Router::new()
        .route("/api/v1/model-defaults/{kind}", put(select))
        .route("/api/v1/providers/{id}", delete(remove))
}
#[derive(Deserialize)]
struct Selection {
    #[serde(rename = "providerId")]
    provider_id: String,
}
async fn select(
    State(app): State<App>,
    headers: HeaderMap,
    Path(kind): Path<String>,
    Json(input): Json<Selection>,
) -> Result<Json<Value>, ApiError> {
    app.admin(&headers).await?;
    let _guard = app.storage.lock().await;
    let valid: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM model_providers WHERE id=? AND kind=?)")
            .bind(&input.provider_id)
            .bind(&kind)
            .fetch_one(&app.db)
            .await
            .map_err(internal)?;
    if !valid {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "provider_does_not_support_task",
        ));
    }
    sqlx::query("INSERT INTO model_defaults(kind,provider_id) VALUES(?,?) ON CONFLICT(kind) DO UPDATE SET provider_id=excluded.provider_id").bind(kind).bind(input.provider_id).execute(&app.db).await.map_err(internal)?;
    Ok(Json(json!({"saved":true})))
}
async fn remove(
    State(app): State<App>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<Value>, ApiError> {
    app.admin(&headers).await?;
    let _guard = app.storage.lock().await;
    let mut tx = app.db.begin().await.map_err(internal)?;
    sqlx::query("DELETE FROM model_defaults WHERE provider_id=?")
        .bind(&id)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    let affected = sqlx::query("DELETE FROM model_providers WHERE id=?")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(internal)?
        .rows_affected();
    if affected == 0 {
        return Err(ApiError(StatusCode::NOT_FOUND, "provider_not_found"));
    }
    tx.commit().await.map_err(internal)?;
    Ok(Json(json!({"deleted":true})))
}

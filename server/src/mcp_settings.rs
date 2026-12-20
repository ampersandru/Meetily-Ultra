use crate::{internal, ApiError, App};
use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    routing::get,
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};
pub fn routes() -> Router<App> {
    Router::new().route("/api/v1/mcp-settings", get(read).put(save))
}
async fn enabled(app: &App) -> Result<bool, ApiError> {
    let raw: Option<String> =
        sqlx::query_scalar("SELECT payload FROM server_options WHERE id='mcp'")
            .fetch_optional(&app.db)
            .await
            .map_err(internal)?;
    Ok(raw
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .is_none_or(|v| v["enabled"] != false))
}
pub async fn require_enabled(app: &App) -> Result<(), ApiError> {
    if !enabled(app).await? {
        return Err(ApiError(StatusCode::SERVICE_UNAVAILABLE, "mcp_disabled"));
    }
    Ok(())
}
async fn read(State(app): State<App>, headers: HeaderMap) -> Result<Json<Value>, ApiError> {
    let (user, _) = app.authenticate(&headers).await?;
    Ok(Json(
        json!({"enabled":enabled(&app).await?,"readOnly":true,"requireBearer":true,"bind":if user.role=="admin"{std::env::var("MEETILY_BIND").unwrap_or_else(|_|"127.0.0.1:8179".into())}else{"deployment-managed".into()},"path":"/api/v1/mcp","separatePort":false}),
    ))
}
#[derive(Deserialize)]
struct Settings {
    enabled: bool,
}
async fn save(
    State(app): State<App>,
    headers: HeaderMap,
    Json(settings): Json<Settings>,
) -> Result<Json<Value>, ApiError> {
    app.admin(&headers).await?;
    sqlx::query("INSERT INTO server_options(id,payload) VALUES('mcp',?) ON CONFLICT(id) DO UPDATE SET payload=excluded.payload").bind(json!({"enabled":settings.enabled}).to_string()).execute(&app.db).await.map_err(internal)?;
    Ok(Json(json!({"enabled":settings.enabled})))
}

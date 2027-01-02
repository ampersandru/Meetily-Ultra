mod tinyasr;
mod mobile;
mod oauth;
mod model_catalog;
mod admin_policy;
pub mod meeting_status;
mod storage_policy;
mod account_preferences;
mod audio;
use argon2::{password_hash::SaltString, Argon2, PasswordHash, PasswordHasher, PasswordVerifier};
use axum::{
    extract::{DefaultBodyLimit, Path, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use rand::{rngs::OsRng, RngCore};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::{
    sqlite::{SqliteConnectOptions, SqlitePoolOptions},
    Row, SqlitePool,
};
use std::{
    path::Path as FilePath,
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::sync::Semaphore;
use uuid::Uuid;

mod library;
mod migration;
pub mod audio_compression;
mod migrations;
pub mod processing;
pub mod batches;
mod index_settings;
pub mod runtime;
pub mod workspace;
mod post_call;
mod meeting_repair;
mod summary_preview;
mod translations;
mod voices;
pub mod voice_runtime;
mod mcp_settings;
pub mod documents;
mod visual;
mod document_parser;
pub mod sqlite_temp;
#[path = "../../frontend/src-tauri/src/embeddings/ranking.rs"]
pub(crate) mod ranking;
#[path = "../../frontend/src-tauri/src/embeddings/formatting.rs"]
pub(crate) mod embedding_formatting;

const SESSION_SECONDS: i64 = 12 * 60 * 60;

#[derive(Clone)]
pub struct App {
    db: SqlitePool,
    // Blocking hash tasks retain permits even when their HTTP request is canceled.
    hashes: Arc<Semaphore>,
    oauth: Arc<tokio::sync::RwLock<oauth::Broker>>,
    login_budget: Arc<Mutex<(Instant, u32)>>,
    dummy_hash: Arc<String>,
    media: Arc<std::path::PathBuf>,
    storage: Arc<tokio::sync::Mutex<()>>,
    inference: Arc<tokio::sync::Semaphore>,
    inference_waiters: Arc<tokio::sync::Semaphore>,
    pub runtimes: runtime::Runtimes,
    pub shutdown: Arc<tokio::sync::Notify>,
}

#[derive(Debug)]
pub struct ApiError(StatusCode, &'static str);
impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(serde_json::json!({"error":self.1}))).into_response()
    }
}
fn internal(error: impl std::fmt::Display) -> ApiError {
    eprintln!("Server internal operation failed: {error}");
    let category=error.to_string();if category.contains("(code: 6410)")||category.contains("SQLITE_IOERR_GETTEMPPATH"){return ApiError(StatusCode::SERVICE_UNAVAILABLE,"storage_temp_unavailable");}
    // Never expose database paths, credentials or provider configuration in errors.
    ApiError(StatusCode::INTERNAL_SERVER_ERROR, "internal_error")
}
fn unauthorized() -> ApiError {
    ApiError(StatusCode::UNAUTHORIZED, "invalid_credentials_or_session")
}
fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct User {
    pub id: String,
    pub username: String,
    pub role: String,
    pub disabled: bool,
}
fn user(row: &sqlx::sqlite::SqliteRow) -> User {
    User {
        id: row.get("id"),
        username: row.get("username"),
        role: row.get("role"),
        disabled: row.get("disabled"),
    }
}
#[derive(Deserialize)]
struct Credentials {
    #[serde(default)]
    remember: bool,
    username: String,
    password: String,
}
#[derive(Deserialize)]
struct CreateUser {
    username: String,
    password: String,
    role: String,
    #[serde(default)] quota_bytes: Option<u64>,
    #[serde(default)] require_compression: bool,
}

fn username(value: &str) -> Result<String, ApiError> {
    let value = value.trim().to_ascii_lowercase();
    if !(3..=64).contains(&value.len())
        || !value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
    {
        return Err(ApiError(StatusCode::BAD_REQUEST, "invalid_username"));
    }
    Ok(value)
}
fn password(value: &str) -> Result<(), ApiError> {
    if !(12..=1024).contains(&value.len()) {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "password_must_be_12_to_1024_bytes",
        ));
    }
    Ok(())
}

impl App {
    pub async fn open(path: &FilePath) -> Result<Self, ApiError> {
        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .foreign_keys(true)
            .journal_mode(sqlx::sqlite::SqliteJournalMode::Wal)
            .busy_timeout(Duration::from_secs(5));
        let db = SqlitePoolOptions::new()
            .max_connections(4)
            .connect_with(options)
            .await
            .map_err(internal)?;
        sqlx::raw_sql(include_str!("schema.sql"))
            .execute(&db)
            .await
            .map_err(internal)?;
        migrations::run(&db).await.map_err(internal)?;
        let media = path
            .parent()
            .unwrap_or_else(|| FilePath::new("."))
            .join("media");
        tokio::fs::create_dir_all(&media).await.map_err(internal)?;
        let dummy_hash = tokio::task::spawn_blocking(|| {
            Argon2::default()
                .hash_password(
                    b"unusable-dummy-password",
                    &SaltString::generate(&mut OsRng),
                )
                .map(|h| h.to_string())
                .map_err(internal)
        })
        .await
        .map_err(internal)??;
        let oauth = oauth::Broker::load(&db).await?;
        Ok(Self {
            db,
            hashes: Arc::new(Semaphore::new(2)),
            oauth: Arc::new(tokio::sync::RwLock::new(oauth)),
            login_budget: Arc::new(Mutex::new((Instant::now(), 0))),
            dummy_hash: Arc::new(dummy_hash),
            media: Arc::new(media),
            storage: Arc::new(tokio::sync::Mutex::new(())),
            inference: Arc::new(tokio::sync::Semaphore::new(1)),
            inference_waiters: Arc::new(tokio::sync::Semaphore::new(32)),
            runtimes: Default::default(),
            shutdown: Arc::new(tokio::sync::Notify::new()),
        })
    }
    pub async fn close(&self) {
        self.db.close().await;
    }
    pub async fn has_users(&self) -> Result<bool, ApiError> {
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM users)")
            .fetch_one(&self.db)
            .await
            .map_err(internal)
    }
    /// Startup only. No public HTTP bootstrap endpoint or default credentials.
    pub async fn bootstrap(&self, name: &str, secret: String) -> Result<(), ApiError> {
        let name = username(name)?;
        password(&secret)?;
        let hash = self.hash(secret).await?;
        // Single-statement first-user check prevents concurrent bootstrap admins.
        sqlx::query("INSERT INTO users (id, username, password_hash, role) SELECT ?, ?, ?, 'admin' WHERE NOT EXISTS (SELECT 1 FROM users)")
            .bind(Uuid::new_v4().to_string()).bind(name).bind(hash).execute(&self.db).await.map_err(internal)?;
        Ok(())
    }
    async fn hash(&self, secret: String) -> Result<String, ApiError> {
        let permit = self
            .hashes
            .clone()
            .try_acquire_owned()
            .map_err(|_| ApiError(StatusCode::TOO_MANY_REQUESTS, "authentication_busy"))?;
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            Argon2::default()
                .hash_password(secret.as_bytes(), &SaltString::generate(&mut OsRng))
                .map(|h| h.to_string())
                .map_err(internal)
        })
        .await
        .map_err(internal)?
    }
    async fn authenticate(&self, headers: &HeaderMap) -> Result<(User, String), ApiError> {
        let token = headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.strip_prefix("Bearer "))
            .or_else(|| {
                headers
                    .get(header::COOKIE)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|s| {
                        s.split(';')
                            .find_map(|v| v.trim().strip_prefix("meetily_session="))
                    })
            })
            .filter(|s| s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit()))
            .ok_or_else(unauthorized)?;
        let digest = hex::encode(Sha256::digest(token.as_bytes()));
        let row = sqlx::query("SELECT u.id, u.username, u.role, u.disabled FROM sessions s JOIN users u ON u.id = s.user_id WHERE s.token_hash = ? AND s.expires_at > ? AND u.disabled = 0")
            .bind(&digest).bind(now()).fetch_optional(&self.db).await.map_err(internal)?.ok_or_else(unauthorized)?;
        let user = user(&row);
        if headers
            .get("x-meetily-user")
            .and_then(|h| h.to_str().ok())
            .is_some_and(|id| id != user.id)
        {
            return Err(unauthorized());
        }
        Ok((user, digest))
    }
    async fn admin(&self, headers: &HeaderMap) -> Result<User, ApiError> {
        let (user, _) = self.authenticate(headers).await?;
        if user.role != "admin" {
            return Err(ApiError(StatusCode::FORBIDDEN, "admin_required"));
        }
        Ok(user)
    }
    fn allow_login(&self) -> Result<(), ApiError> {
        // Bounded global budget does not trust client-supplied forwarding headers.
        let mut budget = self.login_budget.lock().map_err(internal)?;
        if budget.0.elapsed() >= Duration::from_secs(60) {
            *budget = (Instant::now(), 0);
        }
        if budget.1 >= 30 {
            return Err(ApiError(
                StatusCode::TOO_MANY_REQUESTS,
                "login_rate_limited",
            ));
        }
        budget.1 += 1;
        Ok(())
    }
}

pub fn router(app: App) -> Router {
    Router::new()
        .route(
            "/healthz",
            get(|| async { Json(serde_json::json!({"status":"ok"})) }),
        )
        .route("/api/v1/admin/oauth", get(oauth::settings).put(oauth::save))
        .route("/api/v1/oauth/status", get(oauth::status))
        .route("/api/v1/oauth/start", get(oauth::start))
        .route("/api/v1/oauth/callback", get(oauth::callback))
        .route("/api/v1/oauth/exchange", post(oauth::exchange))
        .route("/api/v1/session", post(login).delete(logout))
        .route("/api/v1/browser/session", post(browser_login))
        .route("/api/v1/me", get(me))
        .route("/api/v1/admin/shutdown", post(shutdown))
        .route("/api/v1/admin/storage-diagnostics", get(storage_diagnostics))
        .route("/api/v1/capabilities", get(capabilities))
        .route("/api/v1/users", get(list_users).post(create_user))
        .route("/api/v1/users/{id}/disable", post(disable_user))
        .route("/api/v1/users/{id}/enable", post(enable_user))
        .route("/api/v1/users/{id}/password", post(reset_password))
        .route("/api/v1/me/password", post(change_password))
        .merge(library::routes()).merge(mobile::routes())
        .merge(processing::routes())
        .merge(audio_compression::routes())
        .merge(meeting_status::routes())
        .merge(model_catalog::routes())
        .merge(admin_policy::routes())
        .merge(visual::routes())
        .merge(account_preferences::routes())
        .merge(storage_policy::routes())
        .merge(batches::routes())
        .merge(workspace::routes()).merge(voices::routes()).merge(mcp_settings::routes())
        .layer(axum::middleware::from_fn_with_state(
            app.clone(),
            workspace::integration_scope,
        ))
        .layer(DefaultBodyLimit::max(16 * 1024))
        .layer(axum::middleware::from_fn(browser_csrf))
        .layer(axum::middleware::map_response(
            |mut response: Response| async {
                response
                    .headers_mut()
                    .insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
                response
                    .headers_mut()
                    .insert("x-content-type-options", "nosniff".parse().unwrap());
                response
            },
        ))
        .with_state(app)
}

fn valid_browser_origin(headers: &HeaderMap) -> bool {
    if headers.get("x-meetily-csrf").and_then(|h| h.to_str().ok()) != Some("1") {
        return false;
    }
    let Some(origin) = headers.get(header::ORIGIN).and_then(|h| h.to_str().ok()) else {
        return false;
    };
    if let Ok(expected) = std::env::var("MEETILY_PUBLIC_ORIGIN") {
        return origin == expected.trim_end_matches('/');
    }
    let Some(host) = headers.get(header::HOST).and_then(|h| h.to_str().ok()) else {
        return false;
    };
    let local = host == "localhost"
        || host.starts_with("localhost:")
        || host == "127.0.0.1"
        || host.starts_with("127.0.0.1:")
        || host.starts_with("[::1]");
    origin == format!("https://{host}") || (local && origin == format!("http://{host}"))
}
async fn browser_csrf(request: axum::extract::Request, next: axum::middleware::Next) -> Response {
    let cookie = request.headers().contains_key(header::COOKIE);
    let login = request.uri().path().ends_with("/browser/session");
    let mutation = ![
        axum::http::Method::GET,
        axum::http::Method::HEAD,
        axum::http::Method::OPTIONS,
    ]
    .contains(request.method());
    if mutation
        && (login || (cookie && !request.headers().contains_key(header::AUTHORIZATION)))
        && !valid_browser_origin(request.headers())
    {
        return ApiError(StatusCode::FORBIDDEN, "invalid_browser_origin").into_response();
    }
    next.run(request).await
}
async fn browser_login(
    State(app): State<App>,
    headers: HeaderMap,
    Json(input): Json<Credentials>,
) -> Result<Response, ApiError> {
    browser_session(headers, login(State(app), Json(input)).await?)
}
fn browser_session(headers: HeaderMap, Json(mut result): Json<serde_json::Value>) -> Result<Response, ApiError> {
    let token = result
        .as_object_mut()
        .and_then(|o| o.remove("token"))
        .and_then(|v| v.as_str().map(str::to_owned))
        .ok_or_else(|| internal("session"))?;
    let host = headers
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .unwrap_or("");
    let local = host == "localhost"
        || host.starts_with("localhost:")
        || host == "127.0.0.1"
        || host.starts_with("127.0.0.1:")
        || host.starts_with("[::1]");
    let secure = if local
        && !std::env::var("MEETILY_PUBLIC_ORIGIN").is_ok_and(|v| v.starts_with("https://"))
    {
        ""
    } else {
        "; Secure"
    };
    let mut response = Json(result).into_response();
    response.headers_mut().insert(header::SET_COOKIE,format!("meetily_session={token}; Path=/; HttpOnly; SameSite=Strict; Max-Age={SESSION_SECONDS}{secure}").parse().map_err(internal)?);
    Ok(response)
}

async fn login(
    State(app): State<App>,
    Json(input): Json<Credentials>,
) -> Result<Json<serde_json::Value>, ApiError> {
    app.allow_login()?;
    let remember = input.remember;
    if input.password.len() > 1024 {
        return Err(unauthorized());
    }
    let name = username(&input.username).unwrap_or_default();
    let row = sqlx::query(
        "SELECT id, username, role, disabled, password_hash FROM users WHERE username = ?",
    )
    .bind(name)
    .fetch_optional(&app.db)
    .await
    .map_err(internal)?;
    let hash: String = row
        .as_ref()
        .map(|r| r.get("password_hash"))
        .unwrap_or_else(|| (*app.dummy_hash).clone());
    let permit = app
        .hashes
        .clone()
        .try_acquire_owned()
        .map_err(|_| ApiError(StatusCode::TOO_MANY_REQUESTS, "authentication_busy"))?;
    let valid = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        PasswordHash::new(&hash)
            .map(|h| {
                Argon2::default()
                    .verify_password(input.password.as_bytes(), &h)
                    .is_ok()
            })
            .unwrap_or(false)
    })
    .await
    .map_err(internal)?;
    let user = row
        .as_ref()
        .map(user)
        .filter(|u| valid && !u.disabled)
        .ok_or_else(unauthorized)?;
    issue_session(&app, user, remember).await
}

async fn issue_session(app: &App, user: User, remember: bool) -> Result<Json<serde_json::Value>, ApiError> {
    let mut bytes = [0; 32];
    OsRng.fill_bytes(&mut bytes);
    let token = hex::encode(bytes);
    let expires_at = now()
        + if remember {
            30 * 86400
        } else {
            SESSION_SECONDS
        };
    let mut tx = app.db.begin().await.map_err(internal)?;
    sqlx::query("DELETE FROM sessions WHERE expires_at <= ?")
        .bind(now())
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    // Keep at most ten sessions per account, including this new session.
    sqlx::query("DELETE FROM sessions WHERE user_id = ? AND token_hash NOT IN (SELECT token_hash FROM sessions WHERE user_id = ? ORDER BY expires_at DESC LIMIT 9)")
        .bind(&user.id).bind(&user.id).execute(&mut *tx).await.map_err(internal)?;
    sqlx::query("INSERT INTO sessions (token_hash, user_id, expires_at) VALUES (?, ?, ?)")
        .bind(hex::encode(Sha256::digest(token.as_bytes())))
        .bind(&user.id)
        .bind(expires_at)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    tx.commit().await.map_err(internal)?;
    Ok(Json(
        serde_json::json!({"user":user,"token":token,"expires_at":expires_at}),
    ))
}
async fn logout(State(app): State<App>, headers: HeaderMap) -> Result<Response, ApiError> {
    let (_, digest) = app.authenticate(&headers).await?;
    sqlx::query("DELETE FROM sessions WHERE token_hash = ?")
        .bind(digest)
        .execute(&app.db)
        .await
        .map_err(internal)?;
    let mut response = StatusCode::NO_CONTENT.into_response();
    response.headers_mut().insert(
        header::SET_COOKIE,
        "meetily_session=; Path=/; HttpOnly; SameSite=Strict; Max-Age=0"
            .parse()
            .unwrap(),
    );
    Ok(response)
}
async fn me(State(app): State<App>, headers: HeaderMap) -> Result<Json<User>, ApiError> {
    Ok(Json(app.authenticate(&headers).await?.0))
}
async fn capabilities(
    State(app): State<App>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, ApiError> {
    let (user, _) = app.authenticate(&headers).await?;
    Ok(Json(
        serde_json::json!({"api_version":1,"library_scope":format!("user:{}",user.id),
        "features":{"multi_user":true,"user_admin":user.role == "admin","remote_library":true,"uploads":true,"remote_transcription":true,"visual_index_version":1}}),
    ))
}
async fn list_users(
    State(app): State<App>,
    headers: HeaderMap,
) -> Result<Json<Vec<User>>, ApiError> {
    app.admin(&headers).await?;
    let rows =
        sqlx::query("SELECT id, username, role, disabled FROM users WHERE id NOT IN (SELECT user_id FROM deleted_users) ORDER BY username LIMIT 1000")
            .fetch_all(&app.db)
            .await
            .map_err(internal)?;
    Ok(Json(rows.iter().map(user).collect()))
}
async fn create_user(
    State(app): State<App>,
    headers: HeaderMap,
    Json(input): Json<CreateUser>,
) -> Result<(StatusCode, Json<User>), ApiError> {
    app.admin(&headers).await?;
    let name = username(&input.username)?;
    password(&input.password)?;
    if !["admin", "member"].contains(&input.role.as_str()) {
        return Err(ApiError(StatusCode::BAD_REQUEST, "invalid_role"));
    }
    if input.quota_bytes.is_some_and(|q|q>100*1024_u64.pow(4)){return Err(ApiError(StatusCode::BAD_REQUEST,"quota_exceeds_100tib"));}
    admin_policy::schema(&app.db).await?;
    let hash = app.hash(input.password).await?;
    let mut tx=app.db.begin().await.map_err(internal)?;
    let user = User {
        id: Uuid::new_v4().to_string(),
        username: name,
        role: input.role,
        disabled: false,
    };
    sqlx::query("INSERT INTO users (id, username, password_hash, role) VALUES (?, ?, ?, ?)")
        .bind(&user.id)
        .bind(&user.username)
        .bind(hash)
        .bind(&user.role)
        .execute(&mut *tx)
        .await
        .map_err(|e| {
            if e.as_database_error()
                .is_some_and(|e| e.is_unique_violation())
            {
                ApiError(StatusCode::CONFLICT, "username_exists")
            } else {
                internal(e)
            }
        })?;
    if let Some(q)=input.quota_bytes{sqlx::query("INSERT INTO user_storage_policy(owner_id,quota_bytes) VALUES(?,?)").bind(&user.id).bind(q as i64).execute(&mut *tx).await.map_err(internal)?;}
    sqlx::query("INSERT INTO user_compression_policy(owner_id,required) VALUES(?,?)").bind(&user.id).bind(input.require_compression).execute(&mut *tx).await.map_err(internal)?;
    tx.commit().await.map_err(internal)?;
    Ok((StatusCode::CREATED, Json(user)))
}
async fn disable_user(
    State(app): State<App>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let admin = app.admin(&headers).await?;
    if id == admin.id {
        return Err(ApiError(StatusCode::BAD_REQUEST, "cannot_disable_self"));
    }
    let mut tx = app.db.begin().await.map_err(internal)?;
    let result = sqlx::query("UPDATE users SET disabled = 1 WHERE id = ?")
        .bind(&id)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    if result.rows_affected() == 0 {
        return Err(ApiError(StatusCode::NOT_FOUND, "user_not_found"));
    }
    sqlx::query("DELETE FROM sessions WHERE user_id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    tx.commit().await.map_err(internal)?;
    Ok(StatusCode::NO_CONTENT)
}
async fn shutdown(State(app): State<App>, headers: HeaderMap) -> Result<StatusCode, ApiError> {
    app.admin(&headers).await?;
    if std::env::var("MEETILY_ALLOW_SHUTDOWN").as_deref() != Ok("1") {
        return Err(ApiError(StatusCode::FORBIDDEN, "remote_shutdown_disabled"));
    }
    app.shutdown.notify_one();
    Ok(StatusCode::ACCEPTED)
}
fn classify_sql_error(err: &sqlx::Error) -> &'static str {
    if crate::sqlite_temp::is_temp_path_error(err){return "storage_temp_unavailable";}
    match err {
        sqlx::Error::Database(db) => {
            let msg = db.message().to_ascii_lowercase();
            if msg.contains("no such column") {
                "missing_column"
            } else if msg.contains("no such table") {
                "missing_table"
            } else if msg.contains("no such function") {
                "missing_function"
            } else if msg.contains("locked") || msg.contains("busy") {
                "database_busy"
            } else {
                "database_error"
            }
        }
        sqlx::Error::ColumnNotFound(_) => "missing_column",
        sqlx::Error::PoolTimedOut => "pool_timeout",
        _ => "query_error",
    }
}
async fn storage_diagnostics(
    State(app): State<App>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, ApiError> {
    app.admin(&headers).await?;
    let sqlite_version: String = sqlx::query_scalar("SELECT sqlite_version()")
        .fetch_one(&app.db)
        .await
        .map_err(internal)?;
    let mut tables = serde_json::Map::new();
    for table in [
        "library_meetings",
        "library_assets",
        "library_groups",
        "attachment_indexes",
        "attachment_passages",
        "attachment_jobs",
        "processing_jobs",
        "workspace_documents",
    ] {
        let query = format!("SELECT name FROM pragma_table_info('{table}') ORDER BY cid");
        match sqlx::query_scalar::<_, String>(&query).fetch_all(&app.db).await {
            Ok(cols) => {
                tables.insert(table.into(), serde_json::json!({"columns": cols}));
            }
            Err(e) => {
                tables.insert(
                    table.into(),
                    serde_json::json!({"error_category": classify_sql_error(&e)}),
                );
            }
        }
    }
    let meeting_check = match sqlx::query(
        "SELECT id,title,group_id,content FROM library_meetings WHERE owner_id='' AND deleted=0 AND status='ready' ORDER BY created_at DESC,id LIMIT 0",
    )
    .fetch_all(&app.db)
    .await
    {
        Ok(_) => "ok",
        Err(ref e) => classify_sql_error(e),
    };
    let attachment_check = match sqlx::query(
        "SELECT asset_id,text,indexed_at FROM attachment_indexes WHERE owner_id='' AND enabled=1 AND indexed_at>0 ORDER BY indexed_at DESC,asset_id LIMIT 0",
    )
    .fetch_all(&app.db)
    .await
    {
        Ok(_) => "ok",
        Err(ref e) => classify_sql_error(e),
    };
    Ok(Json(serde_json::json!({
        "sqlite_version": sqlite_version,
        "tables": tables,
        "query_checks": {
            "meeting_evidence": meeting_check,
            "attachment_evidence": attachment_check
        }
    })))
}
async fn enable_user(
    State(app): State<App>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    app.admin(&headers).await?;
    let result = sqlx::query("UPDATE users SET disabled=0 WHERE id=? AND id NOT IN (SELECT user_id FROM deleted_users)")
        .bind(id)
        .execute(&app.db)
        .await
        .map_err(internal)?;
    if result.rows_affected() == 0 {
        return Err(ApiError(StatusCode::NOT_FOUND, "user_not_found"));
    }
    Ok(StatusCode::NO_CONTENT)
}
#[derive(Deserialize)]
struct NewPassword {
    password: String,
}
async fn reset_password(
    State(app): State<App>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(input): Json<NewPassword>,
) -> Result<StatusCode, ApiError> {
    app.admin(&headers).await?;
    password(&input.password)?;
    let hash = app.hash(input.password).await?;
    let mut tx = app.db.begin().await.map_err(internal)?;
    let result = sqlx::query("UPDATE users SET password_hash=? WHERE id=?")
        .bind(hash)
        .bind(&id)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    if result.rows_affected() == 0 {
        return Err(ApiError(StatusCode::NOT_FOUND, "user_not_found"));
    }
    sqlx::query("DELETE FROM sessions WHERE user_id=?")
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    tx.commit().await.map_err(internal)?;
    Ok(StatusCode::NO_CONTENT)
}
#[derive(Deserialize)]
struct ChangePassword {
    current_password: String,
    password: String,
}
async fn change_password(
    State(app): State<App>,
    headers: HeaderMap,
    Json(input): Json<ChangePassword>,
) -> Result<StatusCode, ApiError> {
    let (user, _) = app.authenticate(&headers).await?;
    password(&input.password)?;
    if input.current_password.len() > 1024 {
        return Err(unauthorized());
    }
    let hash: String = sqlx::query_scalar("SELECT password_hash FROM users WHERE id=?")
        .bind(&user.id)
        .fetch_one(&app.db)
        .await
        .map_err(internal)?;
    let permit = app
        .hashes
        .clone()
        .try_acquire_owned()
        .map_err(|_| ApiError(StatusCode::TOO_MANY_REQUESTS, "authentication_busy"))?;
    let valid = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        PasswordHash::new(&hash).is_ok_and(|h| {
            Argon2::default()
                .verify_password(input.current_password.as_bytes(), &h)
                .is_ok()
        })
    })
    .await
    .map_err(internal)?;
    if !valid {
        return Err(unauthorized());
    }
    let hash = app.hash(input.password).await?;
    let mut tx = app.db.begin().await.map_err(internal)?;
    sqlx::query("UPDATE users SET password_hash=? WHERE id=?")
        .bind(hash)
        .bind(&user.id)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    sqlx::query("DELETE FROM sessions WHERE user_id=?")
        .bind(user.id)
        .execute(&mut *tx)
        .await
        .map_err(internal)?;
    tx.commit().await.map_err(internal)?;
    Ok(StatusCode::NO_CONTENT)
}

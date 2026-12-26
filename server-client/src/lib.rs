mod browser;
pub use browser::BrowserLogin;
pub mod audio_compression;
use reqwest::{redirect::Policy, StatusCode};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::time::Duration;
use tokio::sync::Mutex;
use url::Url;

pub mod library;
pub mod transfer;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct User {
    pub id: String,
    pub username: String,
    pub role: String,
    pub disabled: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Features {
    pub multi_user: bool,
    pub user_admin: bool,
    pub remote_library: bool,
    pub uploads: bool,
    pub remote_transcription: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Capabilities {
    pub api_version: u32,
    pub library_scope: String,
    pub features: Features,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Connection {
    pub address: String,
    pub user: User,
    pub expires_at: i64,
    pub capabilities: Capabilities,
}
#[derive(Deserialize)]
struct Login {
    user: User,
    token: String,
    expires_at: i64,
}
// Native-only material: never expose this structure through an IPC command.
#[derive(Serialize, Deserialize)]
pub struct SavedSession {
    pub connection: Connection,
    pub token: String,
}
#[derive(Clone)]
struct Session {
    connection: Connection,
    token: String,
    http: reqwest::Client,
}

/// The native process owns the session. Passwords/tokens never enter saved WebView state.
/// Serialize connection changes with administration so a request cannot switch identities.
#[derive(Default)]
pub struct Client {
    session: Mutex<Option<Session>>,
}

pub fn normalize_address(input: &str) -> Result<String, String> {
    let mut url = Url::parse(input.trim()).map_err(|_| {
        "Enter a complete server URL, such as https://meetily.example.com".to_string()
    })?;
    let loopback = matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
    if url.scheme() != "https" && !(url.scheme() == "http" && loopback) {
        return Err("Use HTTPS for remote servers. HTTP is allowed only on loopback.".into());
    }
    if url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(
            "Server address must not include login information, a query, or a fragment.".into(),
        );
    }
    if !url.path().ends_with('/') {
        url.set_path(&format!("{}/", url.path()));
    }
    Ok(url.to_string())
}

async fn decode<T: DeserializeOwned>(response: reqwest::Response) -> Result<T, String> {
    decode_limit(response, 256 * 1024).await
}
async fn decode_limit<T: DeserializeOwned>(
    mut response: reqwest::Response,
    limit: usize,
) -> Result<T, String> {
    match response.status() {
        StatusCode::UNAUTHORIZED => {
            return Err("Login failed or session expired. Sign in again.".into())
        }
        StatusCode::FORBIDDEN => return Err("Administrator access is required.".into()),
        StatusCode::CONFLICT => {
            return Err("Resource changed or already exists. Reload before retrying.".into())
        }
        StatusCode::TOO_MANY_REQUESTS => {
            return Err("Server authentication is busy. Try again shortly.".into())
        }
        status if !status.is_success() => {
            return Err(format!("Server request failed (HTTP {}).", status.as_u16()))
        }
        _ => {}
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| "Cannot read server response.")?
    {
        if bytes.len() + chunk.len() > limit {
            return Err("Server response exceeds the size limit.".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&bytes).map_err(|_| "Server returned an incompatible response.".into())
}
fn network(_: reqwest::Error) -> String {
    "Cannot reach the server. Check the address, TLS certificate, and connection.".into()
}

impl Session {
    async fn revoke(&self) -> Result<(), String> {
        let result = self
            .http
            .delete(format!("{}api/v1/session", self.connection.address))
            .bearer_auth(&self.token)
            .send()
            .await
            .map_err(network)?;
        if result.status().is_success() || result.status() == StatusCode::UNAUTHORIZED {
            Ok(())
        } else {
            Err("Signed out locally, but server session revocation failed; it will expire automatically.".into())
        }
    }
}

impl Client {
    pub async fn upload_chunk(
        &self,
        expected: &str,
        id: &str,
        offset: u64,
        bytes: Vec<u8>,
    ) -> Result<library::Asset, String> {
        uuid::Uuid::parse_str(id).map_err(|_| "Invalid asset ID.")?;
        if bytes.len() > 4 * 1024 * 1024 {
            return Err("Upload chunk is too large.".into());
        }
        let session = self.snapshot(expected).await?;
        decode(
            session
                .http
                .put(format!(
                    "{}api/v1/assets/{id}/chunks?offset={offset}",
                    session.connection.address
                ))
                .bearer_auth(&session.token)
                .body(bytes)
                .send()
                .await
                .map_err(network)?,
        )
        .await
    }
    pub async fn transcribe_live(&self, expected: &str, audio: &[f32]) -> Result<String, String> {
        self.transcribe_live_with_provider(expected, audio, None)
            .await
    }
    pub async fn transcribe_live_with_provider(
        &self,
        expected: &str,
        audio: &[f32],
        provider: Option<&str>,
    ) -> Result<String, String> {
        let session = self.snapshot(expected).await?;
        let mut text = Vec::new();
        // One worker owns these bounded 30-second uploads; capture never awaits HTTP.
        for audio in audio.chunks(30 * 16000) {
            let length = (audio.len() * 2) as u32;
            let mut wav = Vec::with_capacity(length as usize + 44);
            wav.extend_from_slice(b"RIFF");
            wav.extend_from_slice(&(length + 36).to_le_bytes());
            wav.extend_from_slice(b"WAVEfmt ");
            wav.extend_from_slice(&16u32.to_le_bytes());
            wav.extend_from_slice(&1u16.to_le_bytes());
            wav.extend_from_slice(&1u16.to_le_bytes());
            wav.extend_from_slice(&16000u32.to_le_bytes());
            wav.extend_from_slice(&32000u32.to_le_bytes());
            wav.extend_from_slice(&2u16.to_le_bytes());
            wav.extend_from_slice(&16u16.to_le_bytes());
            wav.extend_from_slice(b"data");
            wav.extend_from_slice(&length.to_le_bytes());
            for value in audio {
                let sample = ((*value).clamp(-1.0, 1.0) * 32767.0).round() as i16;
                wav.extend_from_slice(&sample.to_le_bytes());
            }
            let value: serde_json::Value = decode_limit(
                session
                    .http
                    .post(format!(
                        "{}api/v1/live/transcribe",
                        session.connection.address
                    ))
                    .bearer_auth(&session.token)
                    .header("x-meetily-stt-provider", provider.unwrap_or(""))
                    .timeout(Duration::from_secs(25))
                    .body(wav)
                    .send()
                    .await
                    .map_err(network)?,
                256 * 1024,
            )
            .await?;
            text.push(
                value["text"]
                    .as_str()
                    .ok_or("Live provider returned no text.")?
                    .to_string(),
            );
        }
        Ok(text.join(" "))
    }
    pub async fn identity(&self) -> Option<String> {
        self.session
            .lock()
            .await
            .as_ref()
            .map(|s| scope(&s.connection))
    }
    async fn snapshot(&self, expected: &str) -> Result<Session, String> {
        self.session
            .lock()
            .await
            .as_ref()
            .filter(|s| scope(&s.connection) == expected)
            .cloned()
            .ok_or_else(|| "Sign in to the original server account for this operation.".into())
    }
    pub async fn request(
        &self,
        expected: &str,
        method: &str,
        path: &str,
        body: Option<serde_json::Value>,
    ) -> Result<serde_json::Value, String> {
        if !path.starts_with("api/v1/")
            || path.contains(['#', '\\', '\r', '\n'])
            || path.contains("..")
            || path.len() > 2048
        {
            return Err("Invalid server resource path.".into());
        }
        let session = self.snapshot(expected).await?;
        let method =
            reqwest::Method::from_bytes(method.as_bytes()).map_err(|_| "Invalid method.")?;
        if ![
            reqwest::Method::GET,
            reqwest::Method::POST,
            reqwest::Method::PUT,
            reqwest::Method::PATCH,
            reqwest::Method::DELETE,
        ]
        .contains(&method)
        {
            return Err("Unsupported server operation.".into());
        }
        let mut request = session
            .http
            .request(method, format!("{}{path}", session.connection.address))
            .bearer_auth(&session.token);
        // Interactive evidence + inference may wait behind a bounded server queue.
        // Ordinary metadata requests retain the short connection-wide timeout.
        if path == "api/v1/ask" || path == "api/v1/ask-live" || path == "api/v1/search" {
            request = request.timeout(Duration::from_secs(240));
        }
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request.send().await.map_err(network)?;
        if response.status() == StatusCode::NO_CONTENT {
            return Ok(serde_json::Value::Null);
        }
        decode_limit(response, 8 * 1024 * 1024).await
    }
    pub async fn connect_remembered(
        &self,
        address: &str,
        username: String,
        password: String,
        remember: bool,
    ) -> Result<Connection, String> {
        self.connect_inner(address, username, password, remember)
            .await
    }
    pub async fn saved_session(&self) -> Result<SavedSession, String> {
        let guard = self.session.lock().await;
        let session = guard.as_ref().ok_or("Sign in first")?;
        Ok(SavedSession {
            connection: session.connection.clone(),
            token: session.token.clone(),
        })
    }
    pub async fn restore_session(&self, saved: SavedSession) -> Result<Connection, String> {
        let address = normalize_address(&saved.connection.address)?;
        let http = reqwest::Client::builder()
            .redirect(Policy::none())
            .timeout(Duration::from_secs(15))
            .connect_timeout(Duration::from_secs(5))
            .build()
            .map_err(network)?;
        let user: User = decode(
            http.get(format!("{address}api/v1/me"))
                .bearer_auth(&saved.token)
                .send()
                .await
                .map_err(network)?,
        )
        .await?;
        if user.id != saved.connection.user.id || user.disabled {
            return Err("Saved server account changed. Sign in again.".into());
        }
        let capabilities: Capabilities = decode(
            http.get(format!("{address}api/v1/capabilities"))
                .bearer_auth(&saved.token)
                .send()
                .await
                .map_err(network)?,
        )
        .await?;
        if capabilities.api_version != 1 || !capabilities.features.multi_user {
            return Err("Saved server is incompatible".into());
        }
        let connection = Connection {
            address,
            user,
            capabilities,
            expires_at: saved.connection.expires_at,
        };
        *self.session.lock().await = Some(Session {
            connection: connection.clone(),
            token: saved.token,
            http,
        });
        Ok(connection)
    }
    pub async fn connect(
        &self,
        address: &str,
        username: String,
        password: String,
    ) -> Result<Connection, String> {
        self.connect_inner(address, username, password, false).await
    }
    async fn connect_inner(
        &self,
        address: &str,
        username: String,
        password: String,
        remember: bool,
    ) -> Result<Connection, String> {
        self.authenticate(
            address,
            "session",
            serde_json::json!({"username":username,"password":password,"remember":remember}),
        )
        .await
    }
    pub async fn exchange_browser_ticket(
        &self,
        address: &str,
        ticket: String,
        verifier: String,
        remember: bool,
    ) -> Result<Connection, String> {
        self.authenticate(
            address,
            "oauth/exchange",
            serde_json::json!({"ticket":ticket,"verifier":verifier,"remember":remember}),
        )
        .await
    }
    async fn authenticate(
        &self,
        address: &str,
        path: &str,
        credentials: serde_json::Value,
    ) -> Result<Connection, String> {
        let address = normalize_address(address)?;
        let mut current = self.session.lock().await;
        let http = reqwest::Client::builder()
            .redirect(Policy::none())
            .timeout(Duration::from_secs(15))
            .connect_timeout(Duration::from_secs(5))
            .build()
            .map_err(network)?;
        // No redirects: credentials must never follow a server-selected destination.
        let login: Login = decode(
            http.post(format!("{address}api/v1/{path}"))
                .json(&credentials)
                .send()
                .await
                .map_err(network)?,
        )
        .await?;
        let mut session = Session {
            connection: Connection {
                address: address.clone(),
                user: login.user,
                expires_at: login.expires_at,
                capabilities: Capabilities {
                    api_version: 0,
                    library_scope: String::new(),
                    features: Features {
                        multi_user: false,
                        user_admin: false,
                        remote_library: false,
                        uploads: false,
                        remote_transcription: false,
                    },
                },
            },
            token: login.token,
            http,
        };
        let result: Result<Capabilities, String> = match session
            .http
            .get(format!("{address}api/v1/capabilities"))
            .bearer_auth(&session.token)
            .send()
            .await
        {
            Ok(response) => decode(response).await,
            Err(error) => Err(network(error)),
        };
        let capabilities = match result {
            Ok(c) if c.api_version == 1 && c.features.multi_user && !c.library_scope.is_empty() => {
                c
            }
            result => {
                let _ = session.revoke().await;
                return Err(result
                    .err()
                    .unwrap_or_else(|| "Server API is incompatible with this client.".into()));
            }
        };
        session.connection.capabilities = capabilities;
        if let Some(previous) = current.take() {
            let _ = previous.revoke().await;
        }
        let connection = session.connection.clone();
        *current = Some(session);
        Ok(connection)
    }
    pub async fn status(&self) -> Result<Option<Connection>, String> {
        let mut current = self.session.lock().await;
        let Some(session) = current.as_ref() else {
            return Ok(None);
        };
        let response = session
            .http
            .get(format!("{}api/v1/me", session.connection.address))
            .bearer_auth(&session.token)
            .send()
            .await
            .map_err(network)?;
        if response.status() == StatusCode::UNAUTHORIZED {
            *current = None;
            return Ok(None);
        }
        let user: User = decode(response).await?;
        let session = current.as_mut().unwrap();
        session.connection.user = user;
        Ok(Some(session.connection.clone()))
    }
    pub async fn disconnect(&self) -> Result<(), String> {
        let mut current = self.session.lock().await;
        if let Some(session) = current.take() {
            session.revoke().await?;
        }
        Ok(())
    }
    pub async fn users(&self) -> Result<Vec<User>, String> {
        let current = self.session.lock().await;
        let session = current.as_ref().ok_or("Sign in to a server first.")?;
        decode(
            session
                .http
                .get(format!("{}api/v1/users", session.connection.address))
                .bearer_auth(&session.token)
                .send()
                .await
                .map_err(network)?,
        )
        .await
    }
    pub async fn create_user(
        &self,
        username: String,
        password: String,
        role: String,
    ) -> Result<User, String> {
        let current = self.session.lock().await;
        let session = current.as_ref().ok_or("Sign in to a server first.")?;
        decode(
            session
                .http
                .post(format!("{}api/v1/users", session.connection.address))
                .bearer_auth(&session.token)
                .json(&serde_json::json!({"username":username,"password":password,"role":role}))
                .send()
                .await
                .map_err(network)?,
        )
        .await
    }
    pub async fn disable_user(&self, id: String) -> Result<(), String> {
        if id.is_empty() || !id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-') {
            return Err("Invalid user ID.".into());
        }
        let current = self.session.lock().await;
        let session = current.as_ref().ok_or("Sign in to a server first.")?;
        let response = session
            .http
            .post(format!(
                "{}api/v1/users/{id}/disable",
                session.connection.address
            ))
            .bearer_auth(&session.token)
            .send()
            .await
            .map_err(network)?;
        if response.status() == StatusCode::NO_CONTENT {
            Ok(())
        } else {
            decode::<serde_json::Value>(response).await.map(|_| ())
        }
    }
}

pub fn scope(connection: &Connection) -> String {
    format!("{}|{}", connection.address, connection.user.id)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn addresses_require_tls_without_embedded_credentials() {
        assert_eq!(
            normalize_address(" https://meetily.example.com/service ").unwrap(),
            "https://meetily.example.com/service/"
        );
        for url in [
            "http://nas:8179",
            "ftp://localhost/",
            "https://user:pass@nas/",
            "https://nas/?token=secret",
            "https://nas/#fragment",
            "nas:8179",
        ] {
            assert!(normalize_address(url).is_err(), "{url}");
        }
        for url in [
            "http://localhost:8179",
            "http://127.0.0.1:8179",
            "http://[::1]:8179",
        ] {
            assert!(normalize_address(url).is_ok(), "{url}");
        }
    }
}

use reqwest::{redirect::Policy, StatusCode};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::time::Duration;
use tokio::sync::Mutex;
use url::Url;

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

async fn decode<T: DeserializeOwned>(mut response: reqwest::Response) -> Result<T, String> {
    match response.status() {
        StatusCode::UNAUTHORIZED => {
            return Err("Login failed or session expired. Sign in again.".into())
        }
        StatusCode::FORBIDDEN => return Err("Administrator access is required.".into()),
        StatusCode::CONFLICT => return Err("That username already exists.".into()),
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
        if bytes.len() + chunk.len() > 256 * 1024 {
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
    pub async fn connect(
        &self,
        address: &str,
        username: String,
        password: String,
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
            http.post(format!("{address}api/v1/session"))
                .json(&serde_json::json!({"username":username,"password":password}))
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

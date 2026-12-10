use rand::RngCore;
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};
use std::net::UdpSocket;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpSettings {
    pub enabled: bool,
    pub read_only: bool,
    pub allow_lan: bool,
    pub require_auth: bool,
    pub bearer_token: String,
    pub port: u16,
}

impl Default for McpSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            read_only: true,
            allow_lan: false,
            require_auth: true,
            bearer_token: String::new(),
            port: 8790,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpStatus {
    pub running: bool,
    pub bind_addr: String,
    pub host_ip: String,
    pub url: String,
    pub connection_json: String,
    pub last_error: Option<String>,
}

pub fn generate_random_token() -> String {
    let mut bytes = [0u8; 24];
    rand::thread_rng().fill_bytes(&mut bytes);
    bytes.iter().map(|b| format!("{:02x}", b)).collect()
}

pub fn detect_lan_ip() -> String {
    if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
        if sock.connect("8.8.8.8:80").is_ok() {
            if let Ok(addr) = sock.local_addr() {
                let ip = addr.ip().to_string();
                if !ip.starts_with("127.") && ip != "0.0.0.0" {
                    return ip;
                }
            }
        }
    }
    "127.0.0.1".to_string()
}

pub fn build_connection_json(settings: &McpSettings) -> (String, String, String) {
    let host = if settings.allow_lan {
        detect_lan_ip()
    } else {
        "127.0.0.1".to_string()
    };
    let url = format!("http://{}:{}/mcp", host, settings.port);
    let json_val = if settings.require_auth && !settings.bearer_token.trim().is_empty() {
        serde_json::json!({
            "headers": {
                "Authorization": format!("Bearer {}", settings.bearer_token.trim())
            },
            "transport": "streamable-http",
            "url": url,
        })
    } else {
        serde_json::json!({
            "transport": "streamable-http",
            "url": url,
        })
    };
    let connection_json = serde_json::to_string(&json_val).unwrap_or_default();
    (host, url, connection_json)
}

pub async fn load_settings(pool: &SqlitePool) -> Result<McpSettings, sqlx::Error> {
    let row = sqlx::query(
        "SELECT enabled, read_only, allow_lan, require_auth, bearer_token, port
         FROM mcp_settings WHERE id = 'default'",
    )
    .fetch_optional(pool)
    .await?;

    let Some(row) = row else {
        return Ok(McpSettings::default());
    };

    let port_i64: i64 = row.try_get("port").unwrap_or(8790);
    let port = u16::try_from(port_i64.clamp(1024, 65535)).unwrap_or(8790);

    Ok(McpSettings {
        enabled: row.try_get::<i64, _>("enabled").unwrap_or(0) != 0,
        read_only: row.try_get::<i64, _>("read_only").unwrap_or(1) != 0,
        allow_lan: row.try_get::<i64, _>("allow_lan").unwrap_or(0) != 0,
        require_auth: row.try_get::<i64, _>("require_auth").unwrap_or(1) != 0,
        bearer_token: row.try_get("bearer_token").unwrap_or_default(),
        port,
    })
}

pub async fn save_settings(pool: &SqlitePool, settings: &McpSettings) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO mcp_settings
            (id, enabled, read_only, allow_lan, require_auth, bearer_token, port, updated_at)
         VALUES ('default', ?, ?, ?, ?, ?, ?, datetime('now'))
         ON CONFLICT(id) DO UPDATE SET
            enabled = excluded.enabled,
            read_only = excluded.read_only,
            allow_lan = excluded.allow_lan,
            require_auth = excluded.require_auth,
            bearer_token = excluded.bearer_token,
            port = excluded.port,
            updated_at = datetime('now')",
    )
    .bind(if settings.enabled { 1i64 } else { 0i64 })
    .bind(if settings.read_only { 1i64 } else { 0i64 })
    .bind(if settings.allow_lan { 1i64 } else { 0i64 })
    .bind(if settings.require_auth { 1i64 } else { 0i64 })
    .bind(&settings.bearer_token)
    .bind(settings.port as i64)
    .execute(pool)
    .await?;
    Ok(())
}

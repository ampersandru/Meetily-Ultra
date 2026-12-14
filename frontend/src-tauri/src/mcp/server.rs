use once_cell::sync::Lazy;
use serde_json::{json, Value};
use sqlx::SqlitePool;
use std::collections::HashMap;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

use super::config::{build_connection_json, McpSettings, McpStatus};
use super::tools::{call_tool, list_tools_schema};

struct RunningServer {
    cancel: CancellationToken,
    bind_addr: String,
    settings: McpSettings,
}

static MCP_SERVER_STATE: Lazy<Mutex<Option<RunningServer>>> = Lazy::new(|| Mutex::new(None));
static MCP_LAST_ERROR: Lazy<Mutex<Option<String>>> = Lazy::new(|| Mutex::new(None));

pub async fn get_status(current_settings: &McpSettings) -> McpStatus {
    let guard = MCP_SERVER_STATE.lock().await;
    let last_error = MCP_LAST_ERROR.lock().await.clone();
    let (host_ip, url, connection_json) = build_connection_json(current_settings);

    if let Some(ref srv) = *guard {
        McpStatus {
            running: !srv.cancel.is_cancelled(),
            bind_addr: srv.bind_addr.clone(),
            host_ip,
            url,
            connection_json,
            last_error,
        }
    } else {
        let bind_host = if current_settings.allow_lan {
            "0.0.0.0"
        } else {
            "127.0.0.1"
        };
        McpStatus {
            running: false,
            bind_addr: format!("{}:{}", bind_host, current_settings.port),
            host_ip,
            url,
            connection_json,
            last_error,
        }
    }
}

pub async fn stop_server() {
    let mut guard = MCP_SERVER_STATE.lock().await;
    if let Some(srv) = guard.take() {
        srv.cancel.cancel();
    }
}

pub async fn apply_settings(pool: SqlitePool, settings: McpSettings) -> Result<(), String> {
    stop_server().await;
    *MCP_LAST_ERROR.lock().await = None;

    if !settings.enabled {
        return Ok(());
    }

    if !settings.read_only {
        log::info!("MCP server starting with read_only=false (currently exposes read-only tools)");
    }

    let bind_host = if settings.allow_lan {
        "0.0.0.0"
    } else {
        "127.0.0.1"
    };
    let bind_addr = format!("{}:{}", bind_host, settings.port);

    let listener = match TcpListener::bind(&bind_addr).await {
        Ok(l) => l,
        Err(e) => {
            let msg = format!("Failed to bind MCP server on {}: {}", bind_addr, e);
            *MCP_LAST_ERROR.lock().await = Some(msg.clone());
            return Err(msg);
        }
    };

    let cancel = CancellationToken::new();
    let cancel_clone = cancel.clone();
    let settings_clone = settings.clone();

    tokio::spawn(async move {
        log::info!("Meetily Ultra MCP server listening on http://{}/mcp", bind_addr);
        loop {
            tokio::select! {
                _ = cancel_clone.cancelled() => {
                    log::info!("Meetily Ultra MCP server stopped");
                    break;
                }
                accepted = listener.accept() => {
                    match accepted {
                        Ok((stream, _peer)) => {
                            let pool = pool.clone();
                            let cfg = settings_clone.clone();
                            tokio::spawn(async move {
                                let _ = handle_connection(stream, pool, cfg).await;
                            });
                        }
                        Err(e) => {
                            log::warn!("MCP accept error: {}", e);
                        }
                    }
                }
            }
        }
    });

    *MCP_SERVER_STATE.lock().await = Some(RunningServer {
        cancel,
        bind_addr: format!("{}:{}", bind_host, settings.port),
        settings,
    });
    Ok(())
}

fn constant_time_eq(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    if ab.len() != bb.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in ab.iter().zip(bb.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

async fn handle_connection(
    mut stream: TcpStream,
    pool: SqlitePool,
    settings: McpSettings,
) -> std::io::Result<()> {
    let mut buf = Vec::with_capacity(4096);
    let mut tmp = [0u8; 4096];
    let header_end;

    loop {
        let n = stream.read(&mut tmp).await?;
        if n == 0 {
            return Ok(());
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            header_end = pos + 4;
            break;
        }
        if buf.len() > 64 * 1024 {
            write_http(&mut stream, 431, "application/json", r#"{"error":"headers too large"}"#)
                .await?;
            return Ok(());
        }
    }

    // Body reads can grow/reallocate buf after headers have been parsed.
    // Own the header text so method/path never borrow the mutable input buffer.
    let header_str = String::from_utf8_lossy(&buf[..header_end]).into_owned();
    let mut lines = header_str.lines();
    let request_line = lines.next().unwrap_or("");
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("");

    let mut headers: HashMap<String, String> = HashMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }

    let content_len: usize = headers
        .get("content-length")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);

    if content_len > 2 * 1024 * 1024 {
        write_http(&mut stream, 413, "application/json", r#"{"error":"payload too large"}"#)
            .await?;
        return Ok(());
    }

    while buf.len() < header_end + content_len {
        let n = stream.read(&mut tmp).await?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&tmp[..n]);
    }
    let body = &buf[header_end..buf.len().min(header_end + content_len)];

    // CORS preflight
    if method == "OPTIONS" {
        write_http(&mut stream, 204, "text/plain", "").await?;
        return Ok(());
    }

    if path != "/mcp" && path != "/mcp/" {
        write_http(&mut stream, 404, "application/json", r#"{"error":"not found"}"#).await?;
        return Ok(());
    }

    // Auth check
    if settings.require_auth {
        let expected = format!("Bearer {}", settings.bearer_token.trim());
        let provided = headers.get("authorization").map(String::as_str).unwrap_or("");
        if settings.bearer_token.trim().is_empty() || !constant_time_eq(provided, &expected) {
            write_http(&mut stream, 401, "application/json", r#"{"error":"unauthorized"}"#).await?;
            return Ok(());
        }
    }

    if !settings.read_only {
        // Currently all exposed tools are read-only; if read_only is disabled in future,
        // write tools can be gated here.
    }

    if method == "GET" {
        let info = json!({
            "name": "meetily-ultra",
            "transport": "streamable-http",
            "status": "ok"
        });
        write_http(&mut stream, 200, "application/json", &info.to_string()).await?;
        return Ok(());
    }

    if method != "POST" {
        write_http(&mut stream, 405, "application/json", r#"{"error":"method not allowed"}"#)
            .await?;
        return Ok(());
    }

    let req_json: Value = match serde_json::from_slice(body) {
        Ok(v) => v,
        Err(e) => {
            let err = json!({
                "jsonrpc": "2.0",
                "id": Value::Null,
                "error": { "code": -32700, "message": format!("Parse error: {}", e) }
            });
            write_http(&mut stream, 400, "application/json", &err.to_string()).await?;
            return Ok(());
        }
    };

    let id = req_json.get("id").cloned();
    let rpc_method = req_json
        .get("method")
        .and_then(Value::as_str)
        .unwrap_or("");
    let params = req_json.get("params").cloned().unwrap_or_else(|| json!({}));

    // Notifications (no id) -> 202 Accepted
    if id.is_none() || rpc_method == "notifications/initialized" {
        write_http(&mut stream, 202, "application/json", "").await?;
        return Ok(());
    }
    let id = id.unwrap_or(Value::Null);

    let response = match rpc_method {
        "initialize" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "protocolVersion": "2025-03-26",
                "capabilities": {
                    "tools": {}
                },
                "serverInfo": {
                    "name": "meetily-ultra",
                    "version": env!("CARGO_PKG_VERSION")
                }
            }
        }),
        "ping" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {}
        }),
        "tools/list" => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": list_tools_schema()
        }),
        "tools/call" => {
            let tool_name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let tool_args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            match call_tool(&pool, tool_name, &tool_args).await {
                Ok(result) => json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": result
                }),
                Err(msg) => json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "content": [{ "type": "text", "text": msg }],
                        "isError": true
                    }
                }),
            }
        }
        other => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": {
                "code": -32601,
                "message": format!("Method not found: {}", other)
            }
        }),
    };

    write_http(&mut stream, 200, "application/json", &response.to_string()).await?;
    Ok(())
}

async fn write_http(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    body: &str,
) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        202 => "Accepted",
        204 => "No Content",
        400 => "Bad Request",
        401 => "Unauthorized",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Payload Too Large",
        431 => "Request Header Fields Too Large",
        _ => "Internal Server Error",
    };
    let resp = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Headers: Authorization, Content-Type, Mcp-Session-Id\r\nAccess-Control-Allow-Methods: GET, POST, OPTIONS\r\nConnection: close\r\n\r\n{}",
        status,
        reason,
        content_type,
        body.len(),
        body
    );
    stream.write_all(resp.as_bytes()).await?;
    stream.flush().await
}

#[cfg(test)]
mod tests {
    use super::*;
    async fn read_response<R:tokio::io::AsyncRead+Unpin>(reader:&mut R)->std::io::Result<Vec<u8>> {
        // HTTP Content-Length defines completion. Waiting for TCP EOF instead can
        // report a Windows close/reset after a complete, valid response was read.
        let mut response=Vec::new();
        while !response.ends_with(b"\r\n\r\n") {
            if response.len()>=64*1024 {return Err(std::io::Error::other("Test response headers too large"));}
            let mut byte=[0];reader.read_exact(&mut byte).await?;response.push(byte[0]);
        }
        let headers=String::from_utf8_lossy(&response);
        let size=headers.lines().filter_map(|line|line.split_once(':')).find(|(key,_)|key.eq_ignore_ascii_case("content-length")).and_then(|(_,value)|value.trim().parse::<usize>().ok()).filter(|size|*size<=2*1024*1024).ok_or_else(||std::io::Error::other("Missing or invalid Content-Length"))?;
        let start=response.len();response.resize(start+size,0);
        reader.read_exact(&mut response[start..]).await?;
        Ok(response)
    }
    async fn request(token:&str)->String {
        let listener=TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address=listener.local_addr().unwrap();
        let pool=sqlx::sqlite::SqlitePoolOptions::new().max_connections(1).connect(":memory:").await.unwrap();
        let settings=McpSettings{bearer_token:"unit-test-token".into(),..Default::default()};
        let task=tokio::spawn(async move {
            let (stream,_)=listener.accept().await.unwrap();
            handle_connection(stream,pool,settings).await.unwrap();
        });
        let mut client=TcpStream::connect(address).await.unwrap();
        let body=r#"{"jsonrpc":"2.0","id":7,"method":"ping"}"#;
        let headers=format!("POST /mcp HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",body.len());
        client.write_all(headers.as_bytes()).await.unwrap();
        // Exercise body reads after the parser has received the headers.
        tokio::task::yield_now().await;
        for chunk in body.as_bytes().chunks(5) {
            client.write_all(chunk).await.unwrap();tokio::task::yield_now().await;
        }
        let response=tokio::time::timeout(std::time::Duration::from_secs(5),read_response(&mut client)).await.unwrap().unwrap();
        task.await.unwrap();String::from_utf8(response).unwrap()
    }
    #[tokio::test]
    async fn fragmented_authenticated_ping_preserves_header_method_and_body(){
        for _ in 0..16 {
            let response=request("unit-test-token").await;
            assert!(response.starts_with("HTTP/1.1 200"));
            let value:Value=serde_json::from_str(response.split("\r\n\r\n").nth(1).unwrap()).unwrap();
            assert_eq!(value["id"],7);assert_eq!(value["result"],json!({}));
        }
    }
    #[tokio::test]
    async fn authentication_is_still_required_after_fragmented_body_reads(){
        let response=request("wrong-token").await;
        assert!(response.starts_with("HTTP/1.1 401"));assert!(response.contains("unauthorized"));
    }
    #[tokio::test]
    async fn response_reader_completes_without_waiting_for_connection_close(){
        let (mut writer,mut reader)=tokio::io::duplex(1024);
        writer.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}").await.unwrap();
        let response=tokio::time::timeout(std::time::Duration::from_secs(1),read_response(&mut reader)).await.unwrap().unwrap();
        assert!(response.ends_with(b"{}"));
        // writer remains open throughout the assertion: EOF is not completion.
        drop(writer);
    }
    #[tokio::test]
    async fn response_reader_rejects_truncated_body(){
        let (mut writer,mut reader)=tokio::io::duplex(1024);
        writer.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\n{}").await.unwrap();
        writer.shutdown().await.unwrap();
        assert_eq!(read_response(&mut reader).await.unwrap_err().kind(),std::io::ErrorKind::UnexpectedEof);
    }

}

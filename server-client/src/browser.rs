use crate::{decode, network, normalize_address};
use sha2::{Digest, Sha256};
use std::time::Duration;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};
use uuid::Uuid;

pub struct BrowserLogin {
    pub url: String,
    listener: TcpListener,
    verifier: String,
    prefix: String,
}
impl BrowserLogin {
    pub async fn start(address: &str) -> Result<Self, String> {
        let address = normalize_address(address)?;
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(10))
            .build()
            .map_err(network)?;
        let enabled: bool = decode(
            client
                .get(format!("{address}api/v1/oauth/status"))
                .send()
                .await
                .map_err(network)?,
        )
        .await?;
        if !enabled {
            return Err("Single sign-on is not configured on this server.".into());
        }
        Self::listen(&address).await
    }
    async fn listen(address: &str) -> Result<Self, String> {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .map_err(|_| "Cannot open browser sign-in listener")?;
        let port = listener.local_addr().map_err(|_| "No sign-in port")?.port();
        let verifier = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
        let challenge = format!("{:x}", Sha256::digest(verifier.as_bytes()));
        Ok(Self {
            listener,
            verifier,
            prefix: format!("GET /meetily/{challenge}/"),
            url: format!("{address}api/v1/oauth/start?port={port}&challenge={challenge}"),
        })
    }
    pub async fn receive(self) -> Result<(String, String), String> {
        loop {
            let (mut socket, _) = self
                .listener
                .accept()
                .await
                .map_err(|_| "Browser sign-in interrupted")?;
            let request=tokio::time::timeout(Duration::from_secs(2),async{
 let mut buf=[0u8;4096];
 let mut used=0;
 while used<buf.len(){
 let n=socket.read(&mut buf[used..]).await.ok()?;
 if n==0{break}
 used+=n;
 if buf[..used].windows(4).any(|w|w==b"\r\n\r\n"){break}
 }
 let line=std::str::from_utf8(&buf[..used]).ok()?.lines().next()?;
 let code=line.strip_prefix(&self.prefix)?.strip_suffix(" HTTP/1.1")?;
 if code.len()!=43 || !code.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'-'||b==b'_'){return None}
 let _=socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\nReturn to Meetily Ultra to check sign-in. You can close this tab.").await;
 Some(code.to_owned())
 }).await;
            if let Ok(Some(ticket)) = request {
                return Ok((ticket, self.verifier));
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn listener_ignores_unrelated_requests() {
        let login = BrowserLogin::listen("https://example.org/").await.unwrap();
        let address = login.listener.local_addr().unwrap();
        let code = "a".repeat(43);
        let request = format!(
            "{}{} HTTP/1.1\r\nHost: localhost\r\n\r\n",
            login.prefix, code
        );
        for line in ["GET / HTTP/1.1\r\n\r\n", &request] {
            let mut socket = tokio::net::TcpStream::connect(address).await.unwrap();
            socket.write_all(line.as_bytes()).await.unwrap();
        }
        assert_eq!(
            tokio::time::timeout(Duration::from_secs(3), login.receive())
                .await
                .unwrap()
                .unwrap()
                .0,
            code
        );
    }
}

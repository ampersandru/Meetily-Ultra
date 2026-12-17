//! Server hosting uses a separate child and data root, never the standalone DB.
use once_cell::sync::Lazy;
use serde::Serialize;
use tauri::Manager;
use tokio::{process::Child, sync::Mutex};
struct Host {
    child: Child,
    address: String,
    owner: meetily_server_client::Client,
}
static HOST: Lazy<Mutex<Option<Host>>> = Lazy::new(|| Mutex::new(None));
#[derive(Serialize)]
pub struct HostStatus {
    pub running: bool,
    pub address: Option<String>,
}
#[tauri::command]
pub async fn get_meetily_host_status() -> HostStatus {
    let mut host = HOST.lock().await;
    if host
        .as_mut()
        .is_some_and(|h| h.child.try_wait().ok().flatten().is_some())
    {
        *host = None;
    }
    HostStatus {
        running: host.is_some(),
        address: host.as_ref().map(|h| h.address.clone()),
    }
}
#[tauri::command]
pub async fn start_meetily_host(
    app: tauri::AppHandle,
    username: String,
    password: String,
    port: u16,
) -> Result<HostStatus, String> {
    if port < 1024 || username.len() < 3 || password.len() < 12 {
        return Err("Use an unprivileged port, username of at least 3 characters, and password of at least 12 characters.".into());
    }
    tauri::async_runtime::spawn(async move{
        let mut host=HOST.lock().await;if host.is_some(){return Err("A hosted server is already running.".into());}
        let resource=app.path().resource_dir().map_err(|_|"Cannot find server resources.")?;
        let reservation=tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST,port)).await.map_err(|_|"The requested server port is already in use.")?;drop(reservation);
        let suffix=if cfg!(windows){".exe"}else{""};
        let binary=std::env::current_exe().ok().and_then(|p|p.parent().map(|p|p.join(format!("meetily-server{suffix}")))).filter(|p|p.is_file()).or_else(||Some(resource.join(format!("meetily-server{suffix}"))).filter(|p|p.is_file())).ok_or("This build does not include the server sidecar. Use Docker or a packaged server-enabled build.")?;
        let root=crate::paths::install_data_root().join("hosted-server");tokio::fs::create_dir_all(&root).await.map_err(|_|"Cannot create hosted server storage.")?;
        let secret=root.join(format!("bootstrap-{}.tmp",uuid::Uuid::new_v4()));
        let mut options=std::fs::OpenOptions::new();options.create_new(true).write(true);
        #[cfg(unix)]{use std::os::unix::fs::OpenOptionsExt;options.mode(0o600);}
        {use std::io::Write;let mut file=options.open(&secret).map_err(|_|"Cannot create private bootstrap file.")?;file.write_all(password.as_bytes()).map_err(|_|"Cannot write bootstrap file.")?;file.sync_all().map_err(|_|"Cannot flush bootstrap file.")?;}
        let address=format!("http://127.0.0.1:{port}/");let mut command=tokio::process::Command::new(binary);
        command.env("MEETILY_DATA_DIR",&root).env("MEETILY_BIND",format!("127.0.0.1:{port}")).env("MEETILY_ADMIN_USERNAME",&username).env("MEETILY_ADMIN_PASSWORD_FILE",&secret).env("MEETILY_ALLOW_SHUTDOWN","1").env("MEETILY_WEB_DIR",resource.join("server-web")).kill_on_drop(true).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        #[cfg(windows)]command.creation_flags(0x08000000);
        let mut child=match command.spawn(){Ok(c)=>c,Err(_)=>{let _=tokio::fs::remove_file(secret).await;return Err("Cannot start the bundled server.".into());}};
        let probe=reqwest::Client::builder().timeout(std::time::Duration::from_secs(1)).build().map_err(|_|"Cannot create server probe.")?;
        let mut ready=false;for _ in 0..60{if child.try_wait().map_err(|_|"Cannot inspect server process.")?.is_some(){break;}if probe.get(format!("{address}healthz")).send().await.is_ok_and(|r|r.status().is_success()){ready=true;break;}tokio::time::sleep(std::time::Duration::from_millis(250)).await;}
        let _=tokio::fs::remove_file(secret).await;if !ready{let _=child.kill().await;return Err("Server did not become ready. Check its port and data directory.".into());}
        let owner=meetily_server_client::Client::default();let _=owner.connect(&address,username,password).await;
        *host=Some(Host{child,address:address.clone(),owner});Ok(HostStatus{running:true,address:Some(address)})
    }).await.map_err(|_|"Server startup task failed.")?
}
pub async fn stop() {
    let mut slot = HOST.lock().await;
    if let Some(mut host) = slot.take() {
        if let Some(scope) = host.owner.identity().await {
            let _ = tokio::time::timeout(
                std::time::Duration::from_secs(2),
                host.owner
                    .request(&scope, "POST", "api/v1/admin/shutdown", None),
            )
            .await;
        }
        if tokio::time::timeout(std::time::Duration::from_secs(3), host.child.wait())
            .await
            .is_err()
        {
            let _ = host.child.kill().await;
        }
    }
}
#[tauri::command]
pub async fn stop_meetily_host() -> Result<(), String> {
    if crate::audio::recording_commands::is_capture_busy() {
        return Err("Finish recording before stopping its server.".into());
    }
    stop().await;
    Ok(())
}

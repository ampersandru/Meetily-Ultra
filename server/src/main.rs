use meetily_server::{router, App};
use std::{env, net::SocketAddr, path::PathBuf};

#[tokio::main]
async fn main() -> Result<(), String> {
    let data =
        PathBuf::from(env::var("MEETILY_DATA_DIR").unwrap_or_else(|_| "./server-data".into()));
    std::fs::create_dir_all(&data).map_err(|_| "Cannot create data directory")?;
    let app = App::open(&data.join("server.sqlite3"))
        .await
        .map_err(|_| "Cannot open server database")?;
    if !app
        .has_users()
        .await
        .map_err(|_| "Cannot inspect server users")?
    {
        let name = env::var("MEETILY_ADMIN_USERNAME")
            .map_err(|_| "First startup requires MEETILY_ADMIN_USERNAME")?;
        let file = env::var("MEETILY_ADMIN_PASSWORD_FILE")
            .map_err(|_| "First startup requires MEETILY_ADMIN_PASSWORD_FILE")?;
        let secret =
            std::fs::read_to_string(file).map_err(|_| "Cannot read bootstrap password file")?;
        app.bootstrap(&name, secret.trim_end_matches(['\r', '\n']).into())
            .await
            .map_err(|_| {
                "Cannot bootstrap admin: check username and password length (12–1024 bytes)"
            })?;
    }
    // LAN exposure is explicit; Docker opts in behind an HTTPS reverse proxy.
    let bind: SocketAddr = env::var("MEETILY_BIND")
        .unwrap_or_else(|_| "127.0.0.1:8179".into())
        .parse()
        .map_err(|_| "Invalid MEETILY_BIND")?;
    let listener = tokio::net::TcpListener::bind(bind)
        .await
        .map_err(|_| "Cannot bind listener")?;
    eprintln!("Meetily server authentication preview listening on {bind}");
    axum::serve(listener, router(app.clone()))
        .with_graceful_shutdown(async {
            #[cfg(unix)]
            {
                let mut terminate =
                    tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
                        .expect("SIGTERM handler");
                tokio::select! { _ = tokio::signal::ctrl_c() => {}, _ = terminate.recv() => {} }
            }
            #[cfg(not(unix))]
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
        .map_err(|_| "Listener failed")?;
    app.close().await;
    Ok(())
}

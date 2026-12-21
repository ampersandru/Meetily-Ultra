use meetily_server::{router, App};
use std::{env, net::SocketAddr, path::PathBuf};

fn main() -> Result<(), String> {
    if meetily_server::voice_runtime::child_main()? {
        return Ok(());
    }
    if meetily_server::documents::child_main() {
        return Ok(());
    }
    if env::args().nth(1).as_deref() == Some("--version") {
        println!("meetily-server {} · API 1", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    let data =
        PathBuf::from(env::var("MEETILY_DATA_DIR").unwrap_or_else(|_| "./server-data".into()));
    std::fs::create_dir_all(&data).map_err(|_| "Cannot create data directory")?;
    // Configure and probe SQLite temp directory before starting Tokio worker threads
    // or initializing SQLite so process environment mutation happens single-threaded.
    meetily_server::sqlite_temp::configure_process_temp_dir(&data)?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|_| "Cannot start async runtime")?;
    runtime.block_on(async_main(data))
}

async fn async_main(data: PathBuf) -> Result<(), String> {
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
    meetily_server::audio_compression::recover(&app).await.map_err(|e|format!("Compression recovery failed: {e:?}"))?;
    let compression=tokio::spawn(meetily_server::audio_compression::worker(app.clone()));
    let batches=tokio::spawn(meetily_server::batches::worker(app.clone()));
    let worker = processing_worker(app.clone());
    let documents=tokio::spawn(meetily_server::documents::worker(app.clone()));
    let runtimes = app.runtimes.clone();
    let reaper = tokio::spawn(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
            runtimes.tick();
        }
    });
    eprintln!("Meetily Ultra Server preview listening on {bind}");
    let mut routes = router(app.clone());
    if let Ok(web) = env::var("MEETILY_WEB_DIR") {
        let directory = PathBuf::from(web);
        // Next's static export emits route.html files. Direct navigation and
        // browser refresh must resolve the same pages as client-side routing.
        routes = routes.route_service(
            "/",
            tower_http::services::ServeFile::new(directory.join("index.html")),
        );
        for page in [
            "server",
            "server/transfers",
            "server/trash",
            "meetings",
            "meeting-details",
            "groups",
            "settings",
            "attachments",
            "contacts",
            "actions",
            "person",
        ] {
            routes = routes.route_service(
                &format!("/{page}"),
                tower_http::services::ServeFile::new(directory.join(format!("{page}.html"))),
            );
        }
        routes = routes.fallback_service(tower_http::services::ServeDir::new(directory));
    }
    let shutdown = app.shutdown.clone();
    axum::serve(listener, routes)
        .with_graceful_shutdown(async move {
            #[cfg(unix)]
            {
                let mut terminate =
                    tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
                        .expect("SIGTERM handler");
                tokio::select! { _ = tokio::signal::ctrl_c() => {}, _ = terminate.recv() => {}, _=shutdown.notified()=>{} }
            }
            #[cfg(not(unix))]
            tokio::select!{_=tokio::signal::ctrl_c()=>{},_=shutdown.notified()=>{}}
        })
        .await
        .map_err(|_| "Listener failed")?;
    documents.abort();let _=documents.await;
    batches.abort();
    compression.abort();
    worker.abort();
    let _ = worker.await;
    reaper.abort();
    app.runtimes.shutdown().await;
    app.close().await;
    Ok(())
}

fn processing_worker(app: App) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        meetily_server::processing::worker(app).await;
    })
}

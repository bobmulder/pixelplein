use tokio::net::TcpListener;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // `pixelplein-server health` asks a running server whether it is
    // healthy, for the container's health check.
    if std::env::args().nth(1).as_deref() == Some("health") {
        let addr = pixelplein_server::listen_addr()?;
        return match pixelplein_server::check_health(addr).await {
            Ok(()) => {
                println!("ok");
                Ok(())
            }
            Err(err) => {
                eprintln!("{err}");
                std::process::exit(1);
            }
        };
    }

    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let addr = pixelplein_server::listen_addr()?;
    let listener = TcpListener::bind(addr).await?;
    tracing::info!(
        "Pixelplein-server v{} luistert op http://{}",
        env!("CARGO_PKG_VERSION"),
        listener.local_addr()?
    );

    let web_dir = pixelplein_server::web_dir();
    if web_dir.join("index.html").is_file() {
        tracing::info!("browserclient uit {}", web_dir.display());
    } else {
        tracing::warn!(
            "geen browserclient in {}; bouw hem met `trunk build --release`",
            web_dir.display()
        );
    }
    let db_url = pixelplein_server::db_url();
    let db = pixelplein_server::Db::open(&db_url).await?;
    tracing::info!("database {db_url}");
    match db.forget_expired().await {
        Ok(0) => {}
        Ok(n) => tracing::info!("{n} verlopen sessies opgeruimd"),
        Err(err) => tracing::warn!(%err, "verlopen sessies opruimen mislukt"),
    }
    let state =
        pixelplein_server::AppState::new(pixelplein_server::ServerConfig::default(), db.clone());
    pixelplein_server::serve(listener, state, &web_dir).await?;
    db.close().await;
    tracing::info!("Pixelplein-server gestopt");
    Ok(())
}

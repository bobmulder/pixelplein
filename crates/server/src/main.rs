use tokio::net::TcpListener;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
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

    pixelplein_server::serve(listener).await?;
    tracing::info!("Pixelplein-server gestopt");
    Ok(())
}

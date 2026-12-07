//! Pixelplein game server.
//!
//! - `GET /health` answers `ok`, for monitoring.
//! - `GET /ws` upgrades to a WebSocket that speaks `pixelplein-protocol`.
//! - Every other path serves the browser client from the web folder
//!   (`dist/` from `trunk build`, or `PIXELPLEIN_WEB_DIR`).
//!
//! Each connection runs a session task (see [`session`]) and each active
//! Plek runs an actor (see [`room`]) that owns the Plek's state. In the MVP
//! there is one Plek, the Plein ([`plein::PLEIN_ID`]); players enter as
//! guests.

pub mod limits;
pub mod plein;
pub mod registry;
pub mod room;
pub mod session;

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicU64;

use axum::extract::{State, WebSocketUpgrade};
use axum::response::Response;
use axum::{Router, routing::get};
use dashmap::DashMap;
use pixelplein_protocol::MAX_FRAME_BYTES;
use tokio::net::TcpListener;
use tower_http::services::ServeDir;

pub use registry::RoomRegistry;
pub use room::RoomTiming;

/// Address the server listens on when `PIXELPLEIN_ADDR` is not set.
pub const DEFAULT_ADDR: &str = "127.0.0.1:8080";

/// Environment variable that overrides the listen address.
pub const ADDR_ENV: &str = "PIXELPLEIN_ADDR";

/// Folder with the browser client when `PIXELPLEIN_WEB_DIR` is not set:
/// where `trunk build` puts it.
pub const DEFAULT_WEB_DIR: &str = "dist";

/// Environment variable that overrides the web folder.
pub const WEB_DIR_ENV: &str = "PIXELPLEIN_WEB_DIR";

/// Shown at `/` when the browser client has not been built.
const NO_CLIENT: &str = "Pixelplein-server draait, maar de browserclient is nog niet gebouwd.\n\
Bouw hem met `trunk build --release` in de map van het project en ververs deze pagina.\n";

/// Settings of a server instance.
#[derive(Debug, Clone, Copy, Default)]
pub struct ServerConfig {
    pub timing: RoomTiming,
}

/// State shared by all connections.
#[derive(Debug, Clone)]
pub struct AppState {
    pub registry: RoomRegistry,
    /// Guest names in use, lowercased.
    names: Arc<DashMap<String, ()>>,
    next_user: Arc<AtomicU64>,
}

impl AppState {
    pub fn new(config: ServerConfig) -> Self {
        Self {
            registry: RoomRegistry::new(config.timing),
            names: Arc::new(DashMap::new()),
            next_user: Arc::new(AtomicU64::new(1)),
        }
    }

    /// Number of players logged in right now.
    pub fn online(&self) -> usize {
        self.names.len()
    }
}

/// Builds the HTTP router with the default configuration.
pub fn router() -> Router {
    app(ServerConfig::default())
}

/// Builds the HTTP router for `config`.
pub fn app(config: ServerConfig) -> Router {
    app_with_state(AppState::new(config))
}

/// Builds the HTTP router around existing state, so tests can look inside.
pub fn app_with_state(state: AppState) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/ws", get(ws))
        .with_state(state)
}

async fn health() -> &'static str {
    "ok"
}

async fn ws(upgrade: WebSocketUpgrade, State(state): State<AppState>) -> Response {
    upgrade
        .max_message_size(MAX_FRAME_BYTES)
        .max_frame_size(MAX_FRAME_BYTES)
        .on_upgrade(move |socket| session::run(socket, state))
}

/// Adds the browser client in `dir` to `router`: `/` serves
/// `dir/index.html` and other paths the files next to it. Without a built
/// client, `/` explains how to build one.
pub fn with_web_client(router: Router, dir: &Path) -> Router {
    let missing = Router::new().fallback(|| async {
        (
            axum::http::StatusCode::NOT_FOUND,
            [(
                axum::http::header::CONTENT_TYPE,
                "text/plain; charset=utf-8",
            )],
            NO_CLIENT,
        )
    });
    router.fallback_service(ServeDir::new(dir).fallback(missing))
}

/// Reads the web folder from the environment, falling back to
/// [`DEFAULT_WEB_DIR`].
pub fn web_dir() -> PathBuf {
    std::env::var_os(WEB_DIR_ENV).map_or_else(|| PathBuf::from(DEFAULT_WEB_DIR), PathBuf::from)
}

/// Reads the listen address from the environment, falling back to
/// [`DEFAULT_ADDR`].
pub fn listen_addr() -> Result<SocketAddr, std::net::AddrParseError> {
    std::env::var(ADDR_ENV)
        .unwrap_or_else(|_| DEFAULT_ADDR.to_owned())
        .parse()
}

/// Serves the router on `listener` until ctrl-c is pressed.
pub async fn serve(listener: TcpListener, web_dir: &Path) -> std::io::Result<()> {
    serve_router(listener, with_web_client(router(), web_dir)).await
}

/// Serves `router` on `listener` until ctrl-c is pressed. For tests that
/// build their own router.
pub async fn serve_router(listener: TcpListener, router: Router) -> std::io::Result<()> {
    axum::serve(listener, router)
        .with_graceful_shutdown(async {
            // If the signal handler cannot be installed, run until killed.
            if tokio::signal::ctrl_c().await.is_err() {
                std::future::pending::<()>().await;
            }
        })
        .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn health_answers_ok() {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("local addr");
        tokio::spawn(axum::serve(listener, router()).into_future());

        let mut stream = tokio::net::TcpStream::connect(addr).await.expect("connect");
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        stream
            .write_all(b"GET /health HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
            .await
            .expect("write");
        let mut response = String::new();
        stream.read_to_string(&mut response).await.expect("read");

        assert!(response.starts_with("HTTP/1.1 200"), "{response}");
        assert!(response.ends_with("ok"), "{response}");
    }

    async fn get(router: Router, path: &str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("local addr");
        tokio::spawn(axum::serve(listener, router).into_future());
        let mut stream = tokio::net::TcpStream::connect(addr).await.expect("connect");
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let request =
            format!("GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
        stream.write_all(request.as_bytes()).await.expect("write");
        let mut response = String::new();
        stream.read_to_string(&mut response).await.expect("read");
        response
    }

    #[tokio::test]
    async fn serves_the_web_client() {
        let dir = std::env::temp_dir().join(format!("pixelplein-web-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        std::fs::write(dir.join("index.html"), "<p>Pixelplein</p>").expect("index");
        std::fs::write(dir.join("spel.js"), "// js").expect("js");

        let page = get(with_web_client(router(), &dir), "/").await;
        assert!(page.starts_with("HTTP/1.1 200"), "{page}");
        assert!(page.ends_with("<p>Pixelplein</p>"), "{page}");
        let js = get(with_web_client(router(), &dir), "/spel.js").await;
        assert!(js.contains("text/javascript"), "{js}");
        // The game routes still win.
        let health = get(with_web_client(router(), &dir), "/health").await;
        assert!(health.ends_with("ok"), "{health}");

        std::fs::remove_dir_all(&dir).expect("clean up");
    }

    #[tokio::test]
    async fn explains_a_missing_web_client() {
        let page = get(with_web_client(router(), Path::new("/bestaat/niet")), "/").await;
        assert!(page.starts_with("HTTP/1.1 404"), "{page}");
        assert!(page.contains("trunk build"), "{page}");
    }

    #[test]
    fn default_addr_parses() {
        assert!(DEFAULT_ADDR.parse::<SocketAddr>().is_ok());
    }
}

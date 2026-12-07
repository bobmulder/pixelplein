//! Pixelplein game server.
//!
//! - `GET /health` answers `ok`, for monitoring.
//! - `GET /ws` upgrades to a WebSocket that speaks `pixelplein-protocol`.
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
use std::sync::Arc;
use std::sync::atomic::AtomicU64;

use axum::extract::{State, WebSocketUpgrade};
use axum::response::Response;
use axum::{Router, routing::get};
use dashmap::DashMap;
use pixelplein_protocol::MAX_FRAME_BYTES;
use tokio::net::TcpListener;

pub use registry::RoomRegistry;
pub use room::RoomTiming;

/// Address the server listens on when `PIXELPLEIN_ADDR` is not set.
pub const DEFAULT_ADDR: &str = "127.0.0.1:8080";

/// Environment variable that overrides the listen address.
pub const ADDR_ENV: &str = "PIXELPLEIN_ADDR";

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

/// Reads the listen address from the environment, falling back to
/// [`DEFAULT_ADDR`].
pub fn listen_addr() -> Result<SocketAddr, std::net::AddrParseError> {
    std::env::var(ADDR_ENV)
        .unwrap_or_else(|_| DEFAULT_ADDR.to_owned())
        .parse()
}

/// Serves the router on `listener` until ctrl-c is pressed.
pub async fn serve(listener: TcpListener) -> std::io::Result<()> {
    axum::serve(listener, router())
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

    #[test]
    fn default_addr_parses() {
        assert!(DEFAULT_ADDR.parse::<SocketAddr>().is_ok());
    }
}

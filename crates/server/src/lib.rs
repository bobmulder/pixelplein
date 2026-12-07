//! Pixelplein game server.
//!
//! In milestone M0 the server only listens and answers `GET /health`.
//! WebSockets, room actors and the database follow in later milestones.

use std::net::SocketAddr;

use axum::{Router, routing::get};
use tokio::net::TcpListener;

/// Address the server listens on when `PIXELPLEIN_ADDR` is not set.
pub const DEFAULT_ADDR: &str = "127.0.0.1:8080";

/// Environment variable that overrides the listen address.
pub const ADDR_ENV: &str = "PIXELPLEIN_ADDR";

/// Builds the HTTP router.
pub fn router() -> Router {
    Router::new().route("/health", get(health))
}

async fn health() -> &'static str {
    "ok"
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

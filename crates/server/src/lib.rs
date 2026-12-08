//! Pixelplein game server.
//!
//! - `GET /health` answers `ok`, for monitoring.
//! - `GET /ws` upgrades to a WebSocket that speaks `pixelplein-protocol`.
//! - `POST /api/register`, `/api/login`, `/api/logout`, `/api/password`
//!   and `/api/account/delete` handle accounts (see
//!   [`pixelplein_protocol::auth`] and [`api`]).
//! - Every other path serves the browser client from the web folder
//!   (`dist/` from `trunk build`, or `PIXELPLEIN_WEB_DIR`).
//!
//! Each connection runs a session task (see [`session`]) and each active
//! Plek runs an actor (see [`room`]) that owns the Plek's state. Players
//! enter as guests or with an account ([`db`]).

pub mod api;
pub mod buren;
pub mod db;
pub mod filter;
pub mod kleurvlak;
pub mod knopen;
pub mod limits;
pub mod moderatie;
pub mod opruimen;
pub mod plein;
pub mod registry;
pub mod room;
pub mod ruil;
pub mod session;
pub mod store;

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::{State, WebSocketUpgrade};
use axum::response::Response;
use axum::{
    Router,
    routing::{get, post},
};
use dashmap::DashMap;
use pixelplein_protocol::MAX_FRAME_BYTES;
use tokio::net::TcpListener;
use tower_http::services::ServeDir;

pub use db::Db;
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

/// Environment variable that turns guests away when set to `uit`.
pub const GUESTS_ENV: &str = "PIXELPLEIN_GASTEN";

/// How long a new connection may take to say hello.
pub const HELLO_TIMEOUT: Duration = Duration::from_secs(10);

/// Settings of a server instance.
#[derive(Debug, Clone, Copy)]
pub struct ServerConfig {
    pub timing: RoomTiming,
    /// Whether players may come in without an account.
    pub guests: bool,
    /// A connection that has not said hello after this long is closed.
    pub hello_timeout: Duration,
    /// New accounts allowed on the whole server per
    /// [`limits::REGISTER_WINDOW`].
    pub new_accounts: usize,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            timing: RoomTiming::default(),
            guests: true,
            hello_timeout: HELLO_TIMEOUT,
            new_accounts: limits::REGISTER_LIMIT,
        }
    }
}

impl ServerConfig {
    /// The defaults, with guests turned away if [`GUESTS_ENV`] says `uit`.
    pub fn from_env() -> Self {
        let guests = std::env::var(GUESTS_ENV).map_or(true, |v| {
            !matches!(
                v.trim().to_lowercase().as_str(),
                "uit" | "nee" | "0" | "false"
            )
        });
        Self {
            guests,
            ..Self::default()
        }
    }
}

/// Guests get user ids from here up, far above any account's id.
pub const GUEST_ID_BASE: u64 = 1 << 40;

/// State shared by all connections.
#[derive(Debug, Clone)]
pub struct AppState {
    pub registry: RoomRegistry,
    pub db: Db,
    /// Players with an account who are online, for their Buren.
    pub presence: buren::Presence,
    /// Ruilen underway and requests to ruil.
    pub ruilen: ruil::Ruilen,
    /// Names of everyone logged in, guests and accounts, lowercased.
    names: Arc<DashMap<String, ()>>,
    next_user: Arc<AtomicU64>,
    /// Register and login tries per lowercased name.
    auth_limits: Arc<DashMap<String, limits::RateLimit>>,
    /// New accounts on the whole server.
    register_limit: Arc<Mutex<limits::RateLimit>>,
    /// Words players may not use.
    pub filter: Arc<filter::WordFilter>,
    /// Guest names a beheerder sent away, until when (unix seconds).
    guest_bans: Arc<DashMap<String, i64>>,
    pub config: ServerConfig,
}

impl AppState {
    pub fn new(config: ServerConfig, db: Db) -> Self {
        Self {
            registry: RoomRegistry::new(config.timing),
            db,
            presence: buren::Presence::default(),
            ruilen: ruil::Ruilen::default(),
            names: Arc::new(DashMap::new()),
            next_user: Arc::new(AtomicU64::new(GUEST_ID_BASE)),
            auth_limits: Arc::new(DashMap::new()),
            register_limit: Arc::new(Mutex::new(limits::RateLimit::new(
                config.new_accounts,
                limits::REGISTER_WINDOW,
            ))),
            filter: Arc::new(filter::WordFilter::builtin()),
            guest_bans: Arc::new(DashMap::new()),
            config,
        }
    }

    /// The same state with another word filter.
    pub fn with_filter(mut self, filter: filter::WordFilter) -> Self {
        self.filter = Arc::new(filter);
        self
    }

    /// Keeps a guest name out until `until` (unix seconds).
    pub(crate) fn ban_guest_name(&self, name: &str, until: i64) {
        self.guest_bans.insert(name.to_lowercase(), until);
    }

    /// Whether a beheerder sent a guest with this name away lately.
    pub(crate) fn guest_name_banned(&self, name: &str) -> bool {
        let now = db::unix_now();
        self.guest_bans.retain(|_, until| *until > now);
        self.guest_bans.contains_key(&name.to_lowercase())
    }

    /// Starts a server state with a fresh database in memory; for tests.
    pub async fn in_memory(config: ServerConfig) -> Result<Self, db::DbError> {
        Ok(Self::new(config, Db::memory().await?))
    }

    /// Number of players logged in right now.
    pub fn online(&self) -> usize {
        self.names.len()
    }
}

/// Builds the HTTP router around the server state.
pub fn app_with_state(state: AppState) -> Router {
    use pixelplein_protocol::auth::{
        DELETE_ACCOUNT_PATH, LOGIN_PATH, LOGOUT_PATH, PASSWORD_PATH, REGISTER_PATH,
    };
    Router::new()
        .route("/health", get(health))
        .route("/ws", get(ws))
        .route(REGISTER_PATH, post(api::register))
        .route(LOGIN_PATH, post(api::login))
        .route(LOGOUT_PATH, post(api::logout))
        .route(PASSWORD_PATH, post(api::change_password))
        .route(DELETE_ACCOUNT_PATH, post(api::delete_account))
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
///
/// A file with a `.br` or `.gz` copy next to it (made by
/// `scripts/comprimeer.sh`) goes out compressed to browsers that accept
/// that, so the wasm download is a fraction of its size.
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
    router.fallback_service(
        ServeDir::new(dir)
            .precompressed_br()
            .precompressed_gzip()
            .fallback(missing),
    )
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

/// Serves the game for `state` on `listener` until ctrl-c is pressed.
pub async fn serve(listener: TcpListener, state: AppState, web_dir: &Path) -> std::io::Result<()> {
    serve_router(listener, with_web_client(app_with_state(state), web_dir)).await
}

/// Reads the database address from the environment, falling back to
/// [`db::DEFAULT_DB`].
pub fn db_url() -> String {
    std::env::var(db::DB_ENV).unwrap_or_else(|_| db::DEFAULT_DB.to_owned())
}

/// Serves `router` on `listener` until ctrl-c is pressed or the process is
/// asked to stop (SIGTERM, as `docker stop` does). For tests that build
/// their own router.
pub async fn serve_router(listener: TcpListener, router: Router) -> std::io::Result<()> {
    axum::serve(listener, router)
        .with_graceful_shutdown(stop_signal())
        .await
}

/// Waits for ctrl-c or SIGTERM. If a signal handler cannot be installed,
/// that signal is simply not waited for.
async fn stop_signal() {
    let ctrl_c = async {
        if tokio::signal::ctrl_c().await.is_err() {
            std::future::pending::<()>().await;
        }
    };
    #[cfg(unix)]
    let term = async {
        use tokio::signal::unix::{SignalKind, signal};
        match signal(SignalKind::terminate()) {
            Ok(mut term) => {
                term.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let term = std::future::pending::<()>();
    tokio::select! {
        () = ctrl_c => {}
        () = term => {}
    }
}

/// Asks a running server at `addr` whether it is healthy (`GET /health`),
/// for the container's health check. A server that listens on all
/// interfaces (`0.0.0.0`) is asked on the loopback address.
pub async fn check_health(addr: SocketAddr) -> Result<(), String> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let mut addr = addr;
    if addr.ip().is_unspecified() {
        addr.set_ip(match addr {
            SocketAddr::V4(_) => std::net::Ipv4Addr::LOCALHOST.into(),
            SocketAddr::V6(_) => std::net::Ipv6Addr::LOCALHOST.into(),
        });
    }
    let ask = async {
        let mut stream = tokio::net::TcpStream::connect(addr).await?;
        stream
            .write_all(b"GET /health HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
            .await?;
        let mut answer = String::new();
        stream.read_to_string(&mut answer).await?;
        Ok::<_, std::io::Error>(answer)
    };
    let answer = tokio::time::timeout(std::time::Duration::from_secs(3), ask)
        .await
        .map_err(|_| format!("{addr} antwoordt niet"))?
        .map_err(|err| format!("{addr}: {err}"))?;
    if answer.starts_with("HTTP/1.1 200") && answer.trim_end().ends_with("ok") {
        Ok(())
    } else {
        Err(format!(
            "{addr} is niet gezond: {}",
            answer.lines().next().unwrap_or("")
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn router() -> Router {
        app_with_state(
            AppState::in_memory(ServerConfig::default())
                .await
                .expect("database"),
        )
    }

    #[tokio::test]
    async fn the_health_check_asks_the_server() {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let port = listener.local_addr().expect("local addr").port();
        tokio::spawn(axum::serve(listener, router().await).into_future());
        // Listening on every interface: the check asks on loopback.
        let all: SocketAddr = format!("0.0.0.0:{port}").parse().expect("addr");
        assert_eq!(check_health(all).await, Ok(()));

        let closed = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let gone = closed.local_addr().expect("local addr");
        drop(closed);
        assert!(check_health(gone).await.is_err());
    }

    #[tokio::test]
    async fn health_answers_ok() {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("local addr");
        tokio::spawn(axum::serve(listener, router().await).into_future());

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
        get_with(router, path, "").await
    }

    /// GET with extra header lines, each ending in `\r\n`.
    async fn get_with(router: Router, path: &str, headers: &str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("local addr");
        tokio::spawn(axum::serve(listener, router).into_future());
        let mut stream = tokio::net::TcpStream::connect(addr).await.expect("connect");
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let request =
            format!("GET {path} HTTP/1.1\r\nHost: localhost\r\n{headers}Connection: close\r\n\r\n");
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

        let page = get(with_web_client(router().await, &dir), "/").await;
        assert!(page.starts_with("HTTP/1.1 200"), "{page}");
        assert!(page.ends_with("<p>Pixelplein</p>"), "{page}");
        let js = get(with_web_client(router().await, &dir), "/spel.js").await;
        assert!(js.contains("text/javascript"), "{js}");
        // The game routes still win.
        let health = get(with_web_client(router().await, &dir), "/health").await;
        assert!(health.ends_with("ok"), "{health}");

        std::fs::remove_dir_all(&dir).expect("clean up");
    }

    #[tokio::test]
    async fn serves_precompressed_files_to_browsers_that_ask() {
        let dir = std::env::temp_dir().join(format!("pixelplein-br-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        std::fs::write(dir.join("spel.wasm"), "groot").expect("wasm");
        std::fs::write(dir.join("spel.wasm.br"), "br").expect("br");
        std::fs::write(dir.join("spel.wasm.gz"), "gz").expect("gz");

        let br = get_with(
            with_web_client(router().await, &dir),
            "/spel.wasm",
            "Accept-Encoding: gzip, br\r\n",
        )
        .await;
        assert!(br.contains("content-encoding: br"), "{br}");
        assert!(br.contains("application/wasm"), "{br}");
        assert!(br.ends_with("br"), "{br}");

        let gz = get_with(
            with_web_client(router().await, &dir),
            "/spel.wasm",
            "Accept-Encoding: gzip\r\n",
        )
        .await;
        assert!(gz.contains("content-encoding: gzip"), "{gz}");
        assert!(gz.ends_with("gz"), "{gz}");

        let plain = get(with_web_client(router().await, &dir), "/spel.wasm").await;
        assert!(!plain.contains("content-encoding"), "{plain}");
        assert!(plain.ends_with("groot"), "{plain}");

        std::fs::remove_dir_all(&dir).expect("clean up");
    }

    #[tokio::test]
    async fn explains_a_missing_web_client() {
        let page = get(
            with_web_client(router().await, Path::new("/bestaat/niet")),
            "/",
        )
        .await;
        assert!(page.starts_with("HTTP/1.1 404"), "{page}");
        assert!(page.contains("trunk build"), "{page}");
    }

    #[test]
    fn default_addr_parses() {
        assert!(DEFAULT_ADDR.parse::<SocketAddr>().is_ok());
    }
}

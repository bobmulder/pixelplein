//! Integration tests for accounts (M8): register and log in over HTTP,
//! enter the game with the token, and keep it all over a restart.

use std::net::SocketAddr;
use std::time::Duration;

use pixelplein_bot::{Bot, BotError, post_json};
use pixelplein_protocol::auth::{
    AuthError, AuthErrorCode, Credentials, LOGIN_PATH, LOGOUT_PATH, LoggedIn, Logout, REGISTER_PATH,
};
use pixelplein_protocol::{Appearance, ClientMsg, ErrorCode, ServerMsg};
use pixelplein_server::plein::PLEIN_ID;
use pixelplein_server::{AppState, Db, RoomTiming, ServerConfig, app_with_state};
use tokio::net::TcpListener;

type TestResult = Result<(), BotError>;

fn config() -> ServerConfig {
    ServerConfig {
        timing: RoomTiming {
            tick: Duration::from_millis(50),
            idle_timeout: Duration::from_secs(60),
        },
        ..ServerConfig::default()
    }
}

/// Starts a server on `db`; returns its address.
async fn start(db: Db) -> String {
    let state = AppState::new(config(), db);
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr: SocketAddr = listener.local_addr().expect("local addr");
    tokio::spawn(axum::serve(listener, app_with_state(state)).into_future());
    addr.to_string()
}

async fn memory() -> Db {
    Db::memory().await.expect("database")
}

fn ws(addr: &str) -> String {
    format!("ws://{addr}/ws")
}

fn creds(name: &str, password: &str) -> Credentials {
    Credentials {
        name: name.to_owned(),
        password: password.to_owned(),
    }
}

async fn logged_in(addr: &str, path: &str, name: &str, password: &str) -> LoggedIn {
    let (status, body) = post_json(addr, path, &creds(name, password))
        .await
        .expect("request");
    assert_eq!(status, 200, "{body}");
    serde_json::from_str(&body).expect("logged in")
}

async fn refused(addr: &str, path: &str, name: &str, password: &str) -> (u16, AuthErrorCode) {
    let (status, body) = post_json(addr, path, &creds(name, password))
        .await
        .expect("request");
    let err: AuthError = serde_json::from_str(&body).unwrap_or_else(|_| panic!("{body}"));
    assert!(!err.message.is_empty());
    (status, err.code)
}

#[tokio::test]
async fn register_log_in_and_play_with_the_token() -> TestResult {
    let addr = start(memory().await).await;
    let session = logged_in(&addr, REGISTER_PATH, "Tegelfan", "geheimpje").await;
    assert!(!session.user.guest);
    assert_eq!(session.user.name, "Tegelfan");

    let mut bot = Bot::login_token(&ws(&addr), &session.token).await?;
    let user = bot.user().cloned().ok_or(BotError::Timeout)?;
    assert_eq!(user, session.user);
    let snapshot = bot.join(PLEIN_ID).await?;
    assert!(snapshot.avatars.iter().any(|a| a.name == "Tegelfan"));

    // Logging in again gives another token for the same account.
    let again = logged_in(&addr, LOGIN_PATH, "TEGELFAN", "geheimpje").await;
    assert_eq!(again.user.id, session.user.id);
    assert_ne!(again.token, session.token);
    Ok(())
}

#[tokio::test]
async fn bad_registrations_and_wrong_passwords_are_refused() {
    let addr = start(memory().await).await;
    logged_in(&addr, REGISTER_PATH, "Tegelfan", "geheimpje").await;
    assert_eq!(
        refused(&addr, REGISTER_PATH, "tegelfan", "anderwachtwoord").await,
        (409, AuthErrorCode::NameTaken)
    );
    assert_eq!(
        refused(&addr, REGISTER_PATH, "Kortje", "kort").await,
        (400, AuthErrorCode::BadPassword)
    );
    assert_eq!(
        refused(&addr, REGISTER_PATH, "met spatie", "geheimpje").await,
        (400, AuthErrorCode::BadName)
    );
    assert_eq!(
        refused(&addr, LOGIN_PATH, "Tegelfan", "verkeerd!").await,
        (401, AuthErrorCode::WrongPassword)
    );
    assert_eq!(
        refused(&addr, LOGIN_PATH, "Niemand", "geheimpje").await,
        (401, AuthErrorCode::WrongPassword)
    );
}

#[tokio::test]
async fn guessing_passwords_is_slowed_down() {
    let addr = start(memory().await).await;
    logged_in(&addr, REGISTER_PATH, "Tegelfan", "geheimpje").await;
    // Registering counted as one try for the name.
    for _ in 0..4 {
        assert_eq!(
            refused(&addr, LOGIN_PATH, "Tegelfan", "raden1234").await.1,
            AuthErrorCode::WrongPassword
        );
    }
    assert_eq!(
        refused(&addr, LOGIN_PATH, "Tegelfan", "geheimpje").await,
        (429, AuthErrorCode::RateLimited)
    );
}

#[tokio::test]
async fn expired_and_logged_out_tokens_are_refused() -> TestResult {
    let addr = start(memory().await.with_token_lifetime(Duration::ZERO)).await;
    let session = logged_in(&addr, REGISTER_PATH, "Tegelfan", "geheimpje").await;
    let mut bot = Bot::connect(&ws(&addr)).await?;
    bot.send(&ClientMsg::Hello {
        version: pixelplein_protocol::PROTOCOL_VERSION,
        token: Some(session.token),
        guest_name: None,
    })
    .await?;
    bot.expect_error(ErrorCode::BadToken).await?;

    let addr = start(memory().await).await;
    let session = logged_in(&addr, REGISTER_PATH, "Tegelfan", "geheimpje").await;
    let (status, _) = post_json(
        &addr,
        LOGOUT_PATH,
        &Logout {
            token: session.token.clone(),
        },
    )
    .await?;
    assert_eq!(status, 204);
    let mut bot = Bot::connect(&ws(&addr)).await?;
    bot.send(&ClientMsg::Hello {
        version: pixelplein_protocol::PROTOCOL_VERSION,
        token: Some(session.token),
        guest_name: None,
    })
    .await?;
    bot.expect_error(ErrorCode::BadToken).await?;
    Ok(())
}

#[tokio::test]
async fn guests_cannot_take_account_names_and_accounts_play_once() -> TestResult {
    let addr = start(memory().await).await;
    let session = logged_in(&addr, REGISTER_PATH, "Tegelfan", "geheimpje").await;

    let mut guest = Bot::connect(&ws(&addr)).await?;
    guest
        .send(&ClientMsg::Hello {
            version: pixelplein_protocol::PROTOCOL_VERSION,
            token: None,
            guest_name: Some("tegelFAN".to_owned()),
        })
        .await?;
    guest.expect_error(ErrorCode::BadName).await?;

    let _first = Bot::login_token(&ws(&addr), &session.token).await?;
    let mut second = Bot::connect(&ws(&addr)).await?;
    second
        .send(&ClientMsg::Hello {
            version: pixelplein_protocol::PROTOCOL_VERSION,
            token: Some(session.token),
            guest_name: None,
        })
        .await?;
    second.expect_error(ErrorCode::BadName).await?;

    // Guests still play as before.
    let mut other = Bot::login(&ws(&addr), "Gastje").await?;
    assert!(other.user().is_some_and(|u| u.guest));
    other.join(PLEIN_ID).await?;
    Ok(())
}

#[tokio::test]
async fn accounts_and_looks_survive_a_restart() -> TestResult {
    let path = std::env::temp_dir().join(format!("pixelplein-restart-{}.db", std::process::id()));
    let url = format!("sqlite://{}", path.display());
    let look = Appearance::from_seed(99);

    let db = Db::open(&url).await.expect("open");
    let addr = start(db.clone()).await;
    let session = logged_in(&addr, REGISTER_PATH, "Blijvertje", "geheimpje").await;
    let mut bot = Bot::login_token(&ws(&addr), &session.token).await?;
    bot.send(&ClientMsg::SetAppearance { appearance: look })
        .await?;
    // The look is saved in the background; give it a moment.
    tokio::time::sleep(Duration::from_millis(300)).await;
    bot.close().await;
    db.close().await;

    // A new server on the same file.
    let addr = start(Db::open(&url).await.expect("open again")).await;
    let again = logged_in(&addr, LOGIN_PATH, "Blijvertje", "geheimpje").await;
    assert_eq!(again.user.id, session.user.id);
    let mut bot = Bot::login_token(&ws(&addr), &session.token).await?;
    let snapshot = bot.join(PLEIN_ID).await?;
    let me = snapshot
        .avatars
        .iter()
        .find(|a| a.name == "Blijvertje")
        .ok_or(BotError::Timeout)?;
    assert_eq!(me.appearance, look);
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
    }
    Ok(())
}

#[tokio::test]
async fn welcome_says_who_you_are() -> TestResult {
    let addr = start(memory().await).await;
    let session = logged_in(&addr, REGISTER_PATH, "Tegelfan", "geheimpje").await;
    let mut bot = Bot::connect(&ws(&addr)).await?;
    bot.send(&ClientMsg::Hello {
        version: pixelplein_protocol::PROTOCOL_VERSION,
        token: Some(session.token),
        guest_name: Some("Genegeerd".to_owned()),
    })
    .await?;
    let user = bot
        .expect(pixelplein_bot::DEFAULT_TIMEOUT, |m| match m {
            ServerMsg::Welcome { user, .. } => Some(user.clone()),
            _ => None,
        })
        .await?;
    assert_eq!(user.name, "Tegelfan", "a token wins over a guest name");
    Ok(())
}

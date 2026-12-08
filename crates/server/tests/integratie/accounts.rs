//! Integration tests for accounts (M8): register with an e-mailadres and
//! log in over HTTP, enter the game with the token (there are no guests),
//! and keep it all over a restart.

use std::net::SocketAddr;
use std::time::Duration;

use pixelplein_bot::{Bot, BotError, post_json};
use pixelplein_protocol::auth::{
    ACCOUNT_PATH, AccountDetails, AccountQuery, AuthError, AuthErrorCode, ChangeEmail, Credentials,
    EMAIL_PATH, LOGIN_PATH, LOGOUT_PATH, LoggedIn, Logout, REGISTER_PATH, Registration,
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
            ..RoomTiming::default()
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

/// A registration with `name`'s own address; the login endpoint reads its
/// name too.
fn creds(name: &str, password: &str) -> Registration {
    Registration {
        name: name.to_owned(),
        email: format!("{}@example.nl", name.to_lowercase()),
        password: password.to_owned(),
        age_confirmed: true,
    }
}

async fn refusal<T: serde::Serialize>(addr: &str, path: &str, body: &T) -> (u16, AuthErrorCode) {
    let (status, body) = post_json(addr, path, body).await.expect("request");
    let err: AuthError = serde_json::from_str(&body).unwrap_or_else(|_| panic!("{body}"));
    (status, err.code)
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
    })
    .await?;
    bot.expect_error(ErrorCode::BadToken).await?;
    Ok(())
}

#[tokio::test]
async fn nobody_comes_in_without_an_account_and_accounts_play_once() -> TestResult {
    let addr = start(memory().await).await;
    let session = logged_in(&addr, REGISTER_PATH, "Tegelfan", "geheimpje").await;

    // No token, no entry: the server says why and hangs up.
    let mut stranger = Bot::connect(&ws(&addr)).await?;
    stranger
        .send(&ClientMsg::Hello {
            version: pixelplein_protocol::PROTOCOL_VERSION,
            token: None,
        })
        .await?;
    stranger.expect_error(ErrorCode::NotLoggedIn).await?;
    assert!(matches!(stranger.recv().await, Err(BotError::Closed)));
    // An old client that still sends a guest name gets the same answer.
    let mut old = Bot::connect(&ws(&addr)).await?;
    old.send_raw(&format!(
        r#"{{"t":"hello","version":{},"guest_name":"Gastje"}}"#,
        pixelplein_protocol::PROTOCOL_VERSION
    ))
    .await?;
    old.expect_error(ErrorCode::NotLoggedIn).await?;

    // Logging in again sends the old connection away (a reloaded page or a
    // second tab): the newest login wins.
    let mut first = Bot::login_token(&ws(&addr), &session.token).await?;
    let _second = Bot::login_token(&ws(&addr), &session.token).await?;
    first.expect_error(ErrorCode::BadName).await?;
    assert!(matches!(first.recv().await, Err(BotError::Closed)));
    Ok(())
}

#[tokio::test]
async fn registering_needs_an_e_mailadres_and_it_logs_in() {
    let addr = start(memory().await).await;
    let first = Registration {
        name: "Tegelfan".to_owned(),
        email: " Tegel@Example.NL ".to_owned(),
        password: "geheimpje".to_owned(),
        age_confirmed: true,
    };
    let (status, body) = post_json(&addr, REGISTER_PATH, &first)
        .await
        .expect("request");
    assert_eq!(status, 200, "{body}");
    let session: LoggedIn = serde_json::from_str(&body).expect("logged in");

    let other = |email: &str| Registration {
        name: "Ander".to_owned(),
        email: email.to_owned(),
        password: "geheimpje".to_owned(),
        age_confirmed: true,
    };
    assert_eq!(
        refusal(&addr, REGISTER_PATH, &other("tegel@example.nl")).await,
        (409, AuthErrorCode::EmailTaken)
    );
    assert_eq!(
        refusal(&addr, REGISTER_PATH, &other("geen adres")).await,
        (400, AuthErrorCode::BadEmail)
    );
    // Pixelplein is for 16 and older: without saying so, no account.
    let young = Registration {
        age_confirmed: false,
        ..other("ander@example.nl")
    };
    assert_eq!(
        refusal(&addr, REGISTER_PATH, &young).await,
        (400, AuthErrorCode::TooYoung)
    );
    // Without an address at all the request is not even understood.
    let (status, _) = post_json(&addr, REGISTER_PATH, &creds_without_email("Ander"))
        .await
        .expect("request");
    assert_eq!(status, 422);

    // Logging in takes the address as well as the name.
    let by_mail = Credentials {
        login: "TEGEL@example.nl".to_owned(),
        password: "geheimpje".to_owned(),
    };
    let (status, body) = post_json(&addr, LOGIN_PATH, &by_mail)
        .await
        .expect("request");
    assert_eq!(status, 200, "{body}");
    let again: LoggedIn = serde_json::from_str(&body).expect("logged in");
    assert_eq!(again.user.id, session.user.id);

    // The owner sees the address and can change it, with the password.
    let details = |token: &str| {
        let addr = addr.clone();
        let query = AccountQuery {
            token: token.to_owned(),
        };
        async move {
            let (status, body) = post_json(&addr, ACCOUNT_PATH, &query)
                .await
                .expect("request");
            assert_eq!(status, 200, "{body}");
            serde_json::from_str::<AccountDetails>(&body).expect("details")
        }
    };
    let found = details(&session.token).await;
    assert_eq!(found.email.as_deref(), Some("tegel@example.nl"));
    assert!(!found.email_verified);
    assert_eq!(found.user, session.user);
    let change = |password: &str, email: &str| ChangeEmail {
        token: session.token.clone(),
        password: password.to_owned(),
        email: email.to_owned(),
    };
    assert_eq!(
        refusal(&addr, EMAIL_PATH, &change("verkeerd!", "nieuw@example.nl")).await,
        (401, AuthErrorCode::WrongPassword)
    );
    let (status, body) = post_json(&addr, EMAIL_PATH, &change("geheimpje", "nieuw@example.nl"))
        .await
        .expect("request");
    assert_eq!(status, 204, "{body}");
    assert_eq!(
        details(&session.token).await.email.as_deref(),
        Some("nieuw@example.nl")
    );
    assert_eq!(
        refusal(
            &addr,
            ACCOUNT_PATH,
            &AccountQuery {
                token: "onzin".to_owned()
            }
        )
        .await,
        (401, AuthErrorCode::NotLoggedIn)
    );
}

/// The registration of before e-mail was asked.
fn creds_without_email(name: &str) -> Credentials {
    Credentials {
        login: name.to_owned(),
        password: "geheimpje".to_owned(),
    }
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
    })
    .await?;
    let user = bot
        .expect(pixelplein_bot::DEFAULT_TIMEOUT, |m| match m {
            ServerMsg::Welcome { user, .. } => Some(user.clone()),
            _ => None,
        })
        .await?;
    assert_eq!(user.name, "Tegelfan");
    Ok(())
}

/// Starts a server that knows where connections come from, as on the
/// testserver behind Caddy; returns its address.
async fn start_behind_proxy(db: Db) -> String {
    let state = AppState::new(config(), db);
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr: SocketAddr = listener.local_addr().expect("local addr");
    tokio::spawn(pixelplein_server::serve_router(
        listener,
        app_with_state(state),
    ));
    addr.to_string()
}

/// Posts `body` as if Caddy passed it on from `visitor`.
async fn post_from(addr: &str, path: &str, visitor: &str, body: &Registration) -> u16 {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let body = serde_json::to_string(body).expect("json");
    let mut stream = tokio::net::TcpStream::connect(addr).await.expect("connect");
    let request = format!(
        "POST {path} HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\n\
         X-Forwarded-For: {visitor}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(request.as_bytes()).await.expect("write");
    let mut response = String::new();
    stream.read_to_string(&mut response).await.expect("read");
    response
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .expect("status")
}

#[tokio::test]
async fn one_visitor_cannot_make_heaps_of_accounts() {
    let addr = start_behind_proxy(memory().await).await;
    for i in 0..3 {
        let status = post_from(
            &addr,
            REGISTER_PATH,
            "203.0.113.7",
            &creds(&format!("Speler{i}"), "geheimpje"),
        )
        .await;
        assert_eq!(status, 200);
    }
    let status = post_from(
        &addr,
        REGISTER_PATH,
        "203.0.113.7",
        &creds("Speler3", "geheimpje"),
    )
    .await;
    assert_eq!(status, 429, "a fourth account from the same visitor");
    // Someone else can still sign up.
    let status = post_from(
        &addr,
        REGISTER_PATH,
        "198.51.100.1",
        &creds("Anders", "geheimpje"),
    )
    .await;
    assert_eq!(status, 200);
}

#[tokio::test]
async fn one_visitor_cannot_guess_for_many_names() {
    let addr = start_behind_proxy(memory().await).await;
    let mut refused = 0;
    for i in 0..40 {
        let status = post_from(
            &addr,
            LOGIN_PATH,
            "203.0.113.8",
            &creds(&format!("naam{i}"), "geheimpje"),
        )
        .await;
        if status == 429 {
            refused += 1;
        } else {
            assert_eq!(status, 401);
        }
    }
    assert_eq!(refused, 10, "30 tries a minute per visitor");
    let status = post_from(
        &addr,
        LOGIN_PATH,
        "198.51.100.2",
        &creds("naam0", "geheimpje"),
    )
    .await;
    assert_eq!(status, 401);
}

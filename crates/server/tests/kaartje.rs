//! Integration tests for the visitekaartje: anyone can look at the card
//! of a player with an account, a guest has none, and a player writes the
//! zin on their own card, through the word filter.

use std::net::SocketAddr;
use std::time::Duration;

use pixelplein_bot::{Bot, BotError, post_json};
use pixelplein_protocol::auth::{Credentials, LoggedIn, REGISTER_PATH};
use pixelplein_protocol::kaartje::MAX_ZIN_CHARS;
use pixelplein_protocol::{ClientMsg, ErrorCode, Kaartje, ServerMsg, UserId};
use pixelplein_server::{AppState, Db, ServerConfig, app_with_state};
use tokio::net::TcpListener;

type TestResult = Result<(), BotError>;

const WAIT: Duration = Duration::from_secs(5);

async fn server() -> String {
    let state = AppState::new(
        ServerConfig::default(),
        Db::memory().await.expect("database"),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr: SocketAddr = listener.local_addr().expect("local addr");
    tokio::spawn(axum::serve(listener, app_with_state(state)).into_future());
    addr.to_string()
}

async fn account(addr: &str, name: &str) -> Result<(Bot, UserId), BotError> {
    let creds = Credentials {
        name: name.to_owned(),
        password: "geheimpje".to_owned(),
    };
    let (status, body) = post_json(addr, REGISTER_PATH, &creds).await?;
    assert_eq!(status, 200, "{body}");
    let session: LoggedIn = serde_json::from_str(&body).expect("logged in");
    let bot = Bot::login_token(&format!("ws://{addr}/ws"), &session.token).await?;
    let id = bot.user().expect("welcome").id;
    Ok((bot, id))
}

async fn kaartje(bot: &mut Bot) -> Result<Kaartje, BotError> {
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::Kaartje { kaartje } => Some(kaartje.clone()),
        _ => None,
    })
    .await
}

#[tokio::test]
async fn cards_and_zinnen() -> TestResult {
    let addr = server().await;
    let (mut mira, mira_id) = account(&addr, "Mira").await?;
    let (mut noor, _) = account(&addr, "Noor").await?;
    let mut gast = Bot::login(&format!("ws://{addr}/ws"), "Zwerver").await?;
    let gast_id = gast.user().expect("welcome").id;

    // A new account: no zin, no plekken, made just now.
    noor.send(&ClientMsg::Kaartje { user: mira_id }).await?;
    let card = kaartje(&mut noor).await?;
    assert_eq!(card.name, "Mira");
    assert_eq!(card.zin, "");
    assert_eq!(card.plekken, 0);
    assert!(card.since > 1_700_000_000);

    // Mira writes her zin; the filter has the last word.
    mira.send(&ClientMsg::SetZin {
        zin: "  Altijd in voor Kleurvlak  ".into(),
    })
    .await?;
    assert_eq!(kaartje(&mut mira).await?.zin, "Altijd in voor Kleurvlak");
    mira.send(&ClientMsg::SetZin {
        zin: "a".repeat(MAX_ZIN_CHARS + 1),
    })
    .await?;
    mira.expect_error(ErrorCode::BadSettings).await?;
    mira.send(&ClientMsg::SetZin {
        zin: "Wat een kanker dag".into(),
    })
    .await?;
    let zin = kaartje(&mut mira).await?.zin;
    assert!(!zin.contains("kanker"), "{zin}");

    // A guest can look, but has no card and no zin of their own.
    gast.send(&ClientMsg::Kaartje { user: mira_id }).await?;
    assert_eq!(kaartje(&mut gast).await?.name, "Mira");
    noor.send(&ClientMsg::Kaartje { user: gast_id }).await?;
    noor.expect_error(ErrorCode::UnknownPlayer).await?;
    gast.send(&ClientMsg::SetZin { zin: "Hoi".into() }).await?;
    gast.expect_error(ErrorCode::NotLoggedIn).await?;
    noor.send(&ClientMsg::Kaartje { user: UserId(999) }).await?;
    noor.expect_error(ErrorCode::UnknownPlayer).await?;
    Ok(())
}

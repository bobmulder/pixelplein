//! Integration tests for the visitekaartje: anyone can look at the card
//! of a player, and a player writes the zin on their own card, through
//! the word filter.

use std::net::SocketAddr;
use std::time::Duration;

use pixelplein_bot::{Bot, BotError, post_json};
use pixelplein_protocol::auth::{LoggedIn, REGISTER_PATH, Registration};
use pixelplein_protocol::kaartje::{MAX_ZIN_CHARS, PLUIMEN_PER_DAG};
use pixelplein_protocol::{ClientMsg, ErrorCode, Kaartje, PLEIN_ID, ServerMsg, UserId};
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
    let creds = Registration {
        name: name.to_owned(),
        email: format!("{name}@example.nl").to_lowercase(),
        password: "geheimpje".to_owned(),
        age_confirmed: true,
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

    // A new account: no zin, only its ingerichte eerste plek, made just now.
    noor.send(&ClientMsg::Kaartje { user: mira_id }).await?;
    let card = kaartje(&mut noor).await?;
    assert_eq!(card.name, "Mira");
    assert_eq!(card.zin, "");
    assert_eq!(card.plekken, 1);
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

    // Noor sees the new zin; nobody has a card for an unknown account.
    noor.send(&ClientMsg::Kaartje { user: mira_id }).await?;
    assert_eq!(kaartje(&mut noor).await?.zin, zin);
    noor.send(&ClientMsg::Kaartje { user: UserId(999) }).await?;
    noor.expect_error(ErrorCode::UnknownPlayer).await?;
    Ok(())
}

#[tokio::test]
async fn pluimen_geven() -> TestResult {
    let addr = server().await;
    let (mut mira, mira_id) = account(&addr, "Mira").await?;
    let (mut noor, noor_id) = account(&addr, "Noor").await?;

    // Buiten dezelfde plek geen pluim.
    noor.send(&ClientMsg::GeefPluim { user: mira_id }).await?;
    noor.expect_error(ErrorCode::BadTarget).await?;

    mira.join(PLEIN_ID).await?;
    noor.join(PLEIN_ID).await?;
    mira.expect(WAIT, |msg| match msg {
        ServerMsg::AvatarJoined { avatar } if avatar.user == noor_id => Some(()),
        _ => None,
    })
    .await?;

    // Noor geeft Mira een pluim: het kaartje telt hem, Mira hoort het en
    // krijgt een Knoop.
    noor.send(&ClientMsg::GeefPluim { user: mira_id }).await?;
    let card = kaartje(&mut noor).await?;
    assert_eq!(card.pluimen, 1);
    assert!(card.pluim_gegeven);
    assert_eq!(card.pluimen_over, PLUIMEN_PER_DAG - 1);
    let (name, knopen) = mira
        .expect(WAIT, |msg| match msg {
            ServerMsg::PluimGekregen { name, knopen } => Some((name.clone(), *knopen)),
            _ => None,
        })
        .await?;
    assert_eq!((name.as_str(), knopen), ("Noor", 1));

    // Niet twee keer aan dezelfde, niet aan jezelf.
    noor.send(&ClientMsg::GeefPluim { user: mira_id }).await?;
    noor.expect_error(ErrorCode::RateLimited).await?;
    noor.send(&ClientMsg::GeefPluim { user: noor_id }).await?;
    noor.expect_error(ErrorCode::BadTarget).await?;

    // Op je eigen kaartje staat het totaal, zonder pluimen om te geven.
    mira.send(&ClientMsg::Kaartje { user: mira_id }).await?;
    let own = kaartje(&mut mira).await?;
    assert_eq!(own.pluimen, 1);
    assert_eq!(own.pluimen_over, 0);
    assert!(!own.pluim_gegeven);

    // Wie blokkeert, geeft en krijgt geen pluimen.
    mira.send(&ClientMsg::Block { user: noor_id }).await?;
    mira.expect(WAIT, |msg| match msg {
        ServerMsg::BlockList { .. } => Some(()),
        _ => None,
    })
    .await?;
    mira.send(&ClientMsg::GeefPluim { user: noor_id }).await?;
    mira.expect_error(ErrorCode::BadTarget).await?;
    Ok(())
}

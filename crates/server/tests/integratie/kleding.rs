//! Kleding: kopen in de Markt, aantrekken uit de rugzak of van een paspop
//! in de plek, en alleen kleding uit je eigen kledingkast dragen.

use std::net::SocketAddr;
use std::time::Duration;

use pixelplein_bot::{Bot, BotError, post_json};
use pixelplein_protocol::auth::{LOGIN_PATH, LoggedIn, REGISTER_PATH, Registration};
use pixelplein_protocol::kleding::{Gedragen, Stuk, Vak, kleding};
use pixelplein_protocol::{
    Appearance, ClientMsg, ErrorCode, ItemId, RoomSummary, RugzakItem, ServerMsg, TilePos,
};
use pixelplein_server::{AppState, Db, RoomTiming, ServerConfig, app_with_state};
use tokio::net::TcpListener;

type TestResult = Result<(), BotError>;

const WAIT: Duration = Duration::from_secs(5);

async fn server() -> String {
    let config = ServerConfig {
        timing: RoomTiming {
            tick: Duration::from_millis(50),
            idle_timeout: Duration::from_millis(300),
            ..RoomTiming::default()
        },
        ..ServerConfig::default()
    };
    let state = AppState::new(config, Db::memory().await.expect("database"));
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr: SocketAddr = listener.local_addr().expect("local addr");
    tokio::spawn(axum::serve(listener, app_with_state(state)).into_future());
    addr.to_string()
}

/// Logt in (eerst registreren met `path` = REGISTER_PATH) en geeft de bot
/// met de kledingkast die bij het welkom hoort.
async fn player(addr: &str, name: &str, path: &str) -> Result<(Bot, Vec<Stuk>), BotError> {
    let creds = Registration {
        name: name.to_owned(),
        email: format!("{}@example.nl", name).to_lowercase(),
        password: "geheimpje".to_owned(),
        age_confirmed: true,
    };
    let (status, body) = post_json(addr, path, &creds).await?;
    assert_eq!(status, 200, "{body}");
    let session: LoggedIn = serde_json::from_str(&body).expect("logged in");
    let mut bot = Bot::login_token(&format!("ws://{addr}/ws"), &session.token).await?;
    let kast = bot
        .expect(WAIT, |msg| match msg {
            ServerMsg::Kledingkast { stukken } => Some(stukken.clone()),
            _ => None,
        })
        .await?;
    Ok((bot, kast))
}

async fn buy(bot: &mut Bot, def: &str, key: u32) -> Result<RugzakItem, BotError> {
    bot.send(&ClientMsg::Buy {
        def: def.to_owned(),
        key,
    })
    .await?;
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::Bought { key: k, item } if *k == key => Some(item.clone()),
        _ => None,
    })
    .await
}

async fn erbij(bot: &mut Bot) -> Result<(Stuk, Option<ItemId>), BotError> {
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::KledingErbij { stuk, item } => Some((*stuk, *item)),
        _ => None,
    })
    .await
}

async fn create(bot: &mut Bot, name: &str) -> Result<RoomSummary, BotError> {
    bot.send(&ClientMsg::CreateRoom {
        name: name.to_owned(),
        layout: "woonkamer".to_owned(),
    })
    .await?;
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::RoomCreated { room } => Some(room.clone()),
        _ => None,
    })
    .await
}

fn met(vak: Vak, stuk: Stuk) -> Appearance {
    let mut kleding = Gedragen::default();
    kleding.set(vak, Some(stuk));
    Appearance {
        kleding,
        ..Appearance::default()
    }
}

#[tokio::test]
async fn kleding_kopen_aantrekken_en_dragen() -> TestResult {
    let addr = server().await;
    let (mut mira, kast) = player(&addr, "Mira", REGISTER_PATH).await?;
    assert!(kast.is_empty(), "een nieuw account heeft nog niets");
    let bril = kleding()
        .iter()
        .find(|k| k.vak() == Vak::Extra && k.colours >= 3)
        .expect("een bril");
    let stuk = Stuk {
        id: bril.id,
        kleur: 3,
    };

    // Wat niet in de kast zit, mag niet aan.
    mira.send(&ClientMsg::SetAppearance {
        appearance: met(Vak::Extra, stuk),
    })
    .await?;
    mira.expect_error(ErrorCode::BadAppearance).await?;

    let item = buy(&mut mira, &format!("{}#3", bril.def_key()), 1).await?;
    mira.send(&ClientMsg::Aantrekken { item: item.id }).await?;
    assert_eq!(erbij(&mut mira).await?, (stuk, Some(item.id)));
    // Op is op.
    mira.send(&ClientMsg::Aantrekken { item: item.id }).await?;
    mira.expect_error(ErrorCode::CannotUse).await?;

    // Nu mag hij aan, en anderen in de plek zien hem.
    let room = create(&mut mira, "Kledingzaak").await?;
    mira.join(room.id).await?;
    let look = met(Vak::Extra, stuk);
    mira.send(&ClientMsg::SetAppearance { appearance: look })
        .await?;
    let gezien = mira
        .expect(WAIT, |msg| match msg {
            ServerMsg::AvatarAppearance { appearance, .. } => Some(*appearance),
            _ => None,
        })
        .await?;
    assert_eq!(gezien.kleding, look.kleding);

    // Een paspop in de plek: alleen wie hem kocht, trekt hem aan.
    let hoed = kleding()
        .iter()
        .find(|k| k.vak() == Vak::Hoofd)
        .expect("een hoed");
    let paspop = buy(&mut mira, &hoed.def_key(), 2).await?;
    mira.send(&ClientMsg::PlaceOwned {
        id: paspop.id,
        pos: TilePos::new(3, 3),
        rot: 0,
    })
    .await?;
    mira.expect(WAIT, |msg| match msg {
        ServerMsg::ItemPlaced { item } if item.id == paspop.id => Some(()),
        _ => None,
    })
    .await?;
    let (mut noor, _) = player(&addr, "Noor", REGISTER_PATH).await?;
    noor.join(room.id).await?;
    noor.send(&ClientMsg::UseItem { id: paspop.id }).await?;
    noor.expect_error(ErrorCode::CannotUse).await?;
    noor.send(&ClientMsg::Aantrekken { item: paspop.id })
        .await?;
    noor.expect_error(ErrorCode::CannotUse).await?;

    mira.send(&ClientMsg::UseItem { id: paspop.id }).await?;
    let hoedje = Stuk {
        id: hoed.id,
        kleur: 0,
    };
    assert_eq!(erbij(&mut mira).await?, (hoedje, None));
    noor.expect(WAIT, |msg| match msg {
        ServerMsg::ItemRemoved { id } if *id == paspop.id => Some(()),
        _ => None,
    })
    .await?;

    // De kast blijft bewaard.
    mira.close().await;
    let (_mira, kast) = player(&addr, "Mira", LOGIN_PATH).await?;
    assert_eq!(kast.len(), 2);
    assert!(kast.contains(&stuk) && kast.contains(&hoedje));
    Ok(())
}

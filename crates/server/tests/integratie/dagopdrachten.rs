//! Integratietest voor de dagopdrachten: de lijst komt bij het inloggen,
//! wat een speler doet telt mee als het een opdracht van vandaag is, elke
//! opdracht betaalt één keer, en alle drie samen geven nog iets extra.
//!
//! Welke drie het vandaag zijn, hangt van het account en de dag af. De
//! test doet daarom alles wat zonder spel lukt, en rekent uit wat dat
//! vandaag moet opleveren.

use std::net::SocketAddr;
use std::time::Duration;

use pixelplein_bot::{Bot, BotError, post_json};
use pixelplein_protocol::auth::{LoggedIn, REGISTER_PATH, Registration};
use pixelplein_protocol::dagopdracht::{ALLES_KLAAR, BELONING, OpdrachtKind, PER_DAG};
use pixelplein_protocol::markt::{DAY_BONUS, START_KNOPEN};
use pixelplein_protocol::{
    ChatMode, ClientMsg, Dagopdracht, GestureKind, Markt, RoomSummary, ServerMsg, TilePos, UserId,
};
use pixelplein_server::{AppState, Db, RoomTiming, ServerConfig, app_with_state};
use tokio::net::TcpListener;

type TestResult = Result<(), BotError>;

const WAIT: Duration = Duration::from_secs(5);

async fn server() -> String {
    let config = ServerConfig {
        timing: RoomTiming {
            tick: Duration::from_millis(50),
            ..RoomTiming::default()
        },
        dagopdrachten: true,
        ..ServerConfig::default()
    };
    let state = AppState::new(config, Db::memory().await.expect("database"));
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr: SocketAddr = listener.local_addr().expect("local addr");
    tokio::spawn(axum::serve(listener, app_with_state(state)).into_future());
    addr.to_string()
}

async fn speler(addr: &str, name: &str) -> Result<(Bot, UserId, Vec<Dagopdracht>), BotError> {
    let creds = Registration {
        name: name.to_owned(),
        email: format!("{name}@example.nl").to_lowercase(),
        password: "geheimpje".to_owned(),
        age_confirmed: true,
    };
    let (status, body) = post_json(addr, REGISTER_PATH, &creds).await?;
    assert_eq!(status, 200, "{body}");
    let session: LoggedIn = serde_json::from_str(&body).expect("logged in");
    let mut bot = Bot::login_token(&format!("ws://{addr}/ws"), &session.token).await?;
    let id = bot.user().expect("welcome").id;
    let lijst = lijst(&mut bot).await?;
    Ok((bot, id, lijst))
}

async fn lijst(bot: &mut Bot) -> Result<Vec<Dagopdracht>, BotError> {
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::Dagopdrachten { opdrachten } => Some(opdrachten.clone()),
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

/// Alles wat binnenkomt tot het even stil is.
async fn drain(bot: &mut Bot) -> Result<Vec<ServerMsg>, BotError> {
    let mut msgs = Vec::new();
    while let Some(msg) = bot.recv_timeout(Duration::from_millis(400)).await? {
        msgs.push(msg);
    }
    Ok(msgs)
}

fn gehaald(msgs: &[ServerMsg]) -> usize {
    msgs.iter()
        .filter(
            |m| matches!(m, ServerMsg::Notice { text } if text.starts_with("Dagopdracht gehaald")),
        )
        .count()
}

fn saldo(msgs: &[ServerMsg]) -> Option<u32> {
    msgs.iter().rev().find_map(|m| match m {
        ServerMsg::Wallet { knopen, .. } => Some(*knopen),
        _ => None,
    })
}

#[tokio::test]
async fn opdrachten_halen_en_een_keer_betalen() -> TestResult {
    let addr = server().await;
    let (mut ada, _, vandaag) = speler(&addr, "Ada").await?;
    let (mut bas, bas_id, _) = speler(&addr, "Bas").await?;
    assert_eq!(vandaag.len(), PER_DAG);
    assert!(vandaag.iter().all(|o| !o.done), "een nieuwe dag");

    // Ada bezoekt de plek van Bas, en Bas komt erbij.
    let plek = create(&mut bas, "Basplek").await?;
    ada.join(plek.id).await?;
    let mut msgs = drain(&mut ada).await?;
    bas.join(plek.id).await?;
    ada.expect(WAIT, |msg| match msg {
        ServerMsg::AvatarJoined { avatar } if avatar.user == bas_id => Some(()),
        _ => None,
    })
    .await?;

    // Zwaaien, dansen en praten met Bas erbij; zijn kaartje bekijken.
    let doen = [
        ClientMsg::Gesture {
            kind: GestureKind::Wave,
        },
        ClientMsg::Gesture {
            kind: GestureKind::Dance,
        },
        ClientMsg::Chat {
            text: "Hoi Bas!".into(),
            mode: ChatMode::Say,
        },
        ClientMsg::Kaartje { user: bas_id },
    ];
    for msg in &doen {
        ada.send(msg).await?;
    }
    msgs.extend(drain(&mut ada).await?);

    // Iets kopen en in een eigen plek neerzetten.
    ada.send(&ClientMsg::Buy {
        def: "stoel".into(),
        key: 1,
    })
    .await?;
    let stoel = ada
        .expect(WAIT, |msg| match msg {
            ServerMsg::Bought { item, .. } => Some(item.clone()),
            other => {
                msgs.push(other.clone());
                None
            }
        })
        .await?;
    msgs.extend(drain(&mut ada).await?);
    let eigen = create(&mut ada, "Adaplek").await?;
    ada.join(eigen.id).await?;
    ada.send(&ClientMsg::PlaceOwned {
        id: stoel.id,
        pos: TilePos::new(3, 3),
        rot: 0,
    })
    .await?;
    msgs.extend(drain(&mut ada).await?);

    let gedaan = [
        OpdrachtKind::BezoekPlek,
        OpdrachtKind::Zwaai,
        OpdrachtKind::Dans,
        OpdrachtKind::Praat,
        OpdrachtKind::Kaartje,
        OpdrachtKind::Markt,
        OpdrachtKind::Inrichten,
    ];
    let verwacht = vandaag.iter().filter(|o| gedaan.contains(&o.kind)).count();
    assert_eq!(gehaald(&msgs), verwacht, "{vandaag:?}");
    let prijs = Markt::builtin().price("stoel").expect("te koop");
    let extra = if verwacht == PER_DAG { ALLES_KLAAR } else { 0 };
    let knopen = START_KNOPEN + DAY_BONUS - prijs
        + BELONING * u32::try_from(verwacht).expect("klein")
        + extra;
    assert_eq!(saldo(&msgs), Some(knopen), "{vandaag:?}");

    ada.send(&ClientMsg::ListDagopdrachten).await?;
    let nu = lijst(&mut ada).await?;
    for o in &nu {
        assert_eq!(o.done, gedaan.contains(&o.kind), "{nu:?}");
    }

    // Nog eens: betaalt niet opnieuw.
    ada.join(plek.id).await?;
    for msg in &doen {
        ada.send(msg).await?;
    }
    let msgs = drain(&mut ada).await?;
    assert_eq!(gehaald(&msgs), 0);
    assert_eq!(saldo(&msgs), None);
    Ok(())
}

#[tokio::test]
async fn zonder_dagopdrachten_geen_lijst() -> TestResult {
    let state = AppState::new(
        ServerConfig::default(),
        Db::memory().await.expect("database"),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("local addr").to_string();
    tokio::spawn(axum::serve(listener, app_with_state(state)).into_future());
    let token = pixelplein_bot::account_token(&format!("ws://{addr}/ws"), "Cor").await?;
    let mut cor = Bot::login_token(&format!("ws://{addr}/ws"), &token).await?;
    cor.send(&ClientMsg::ListDagopdrachten).await?;
    assert!(lijst(&mut cor).await?.is_empty());
    Ok(())
}

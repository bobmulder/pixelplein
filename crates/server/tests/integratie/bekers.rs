//! Integratietests voor bekers: wie mag bouwen, graveert er één keer een
//! tekst op; iedereen leest hem, ook later; met de flag uit kan graveren
//! niet.

use std::net::SocketAddr;
use std::time::Duration;

use pixelplein_bot::{Bot, BotError, post_json};
use pixelplein_protocol::auth::{LOGIN_PATH, LoggedIn, REGISTER_PATH, Registration};
use pixelplein_protocol::{
    ClientMsg, ItemId, ItemState, Opschrift, RoomSummary, ServerMsg, TilePos,
};
use pixelplein_server::{AppState, Db, RoomTiming, ServerConfig, app_with_state};
use tokio::net::TcpListener;

type TestResult = Result<(), BotError>;

const WAIT: Duration = Duration::from_secs(5);

async fn server() -> String {
    server_met_state().await.0
}

async fn server_met_state() -> (String, AppState) {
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
    tokio::spawn(axum::serve(listener, app_with_state(state.clone())).into_future());
    (addr.to_string(), state)
}

async fn player(addr: &str, name: &str, path: &str) -> Result<Bot, BotError> {
    let creds = Registration {
        name: name.to_owned(),
        email: format!("{}@example.nl", name).to_lowercase(),
        password: "geheimpje".to_owned(),
        age_confirmed: true,
    };
    let (status, body) = post_json(addr, path, &creds).await?;
    assert_eq!(status, 200, "{body}");
    let session: LoggedIn = serde_json::from_str(&body).expect("ingelogd");
    Bot::login_token(&format!("ws://{addr}/ws"), &session.token).await
}

async fn create(bot: &mut Bot, name: &str) -> Result<RoomSummary, BotError> {
    bot.send(&ClientMsg::CreateRoom {
        name: name.to_owned(),
        layout: "kamertje".to_owned(),
    })
    .await?;
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::RoomCreated { room } => Some(room.clone()),
        _ => None,
    })
    .await
}

/// Koopt `def` op de Markt en zet het neer, gedraaid `rot`.
async fn place(bot: &mut Bot, def: &str, pos: TilePos, rot: u8) -> Result<ItemState, BotError> {
    static KEYS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
    let key = KEYS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    bot.send(&ClientMsg::Buy {
        def: def.to_owned(),
        key,
    })
    .await?;
    let id = bot
        .expect(WAIT, |msg| match msg {
            ServerMsg::Bought { key: k, item } if *k == key => Some(item.id),
            _ => None,
        })
        .await?;
    bot.send(&ClientMsg::PlaceOwned { id, pos, rot }).await?;
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::ItemPlaced { item } if item.id == id => Some(item.clone()),
        _ => None,
    })
    .await
}

/// Dubbelklikt op beker `item` en geeft wat de server terugstuurt.
async fn lees(bot: &mut Bot, item: u64) -> Result<(Option<Opschrift>, bool), BotError> {
    bot.send(&ClientMsg::UseItem { id: ItemId(item) }).await?;
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::Beker {
            item: i,
            opschrift,
            mag_graveren,
        } if *i == item => Some((opschrift.clone(), *mag_graveren)),
        _ => None,
    })
    .await
}

async fn fout(bot: &mut Bot) -> Result<String, BotError> {
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::Error { message, .. } => Some(message.clone()),
        _ => None,
    })
    .await
}

#[tokio::test]
async fn graveren_kan_een_keer_en_iedereen_leest_het() -> TestResult {
    let addr = server().await;
    let mut owner = player(&addr, "Trainer", REGISTER_PATH).await?;
    let room = create(&mut owner, "Prijzenkast").await?;
    owner.join(room.id).await?;
    let beker = place(&mut owner, "trofee", TilePos::new(3, 3), 0)
        .await?
        .id
        .0;

    assert_eq!(lees(&mut owner, beker).await?, (None, true));
    owner
        .send(&ClientMsg::Graveer {
            item: beker,
            tekst: "  Kampioen\npingpong 2026 ".into(),
        })
        .await?;
    let (opschrift, mag) = owner
        .expect(WAIT, |msg| match msg {
            ServerMsg::Beker {
                opschrift: Some(o),
                mag_graveren,
                ..
            } => Some((o.clone(), *mag_graveren)),
            _ => None,
        })
        .await?;
    assert_eq!(opschrift.tekst, "Kampioen pingpong 2026");
    assert_eq!(opschrift.door, "Trainer");
    assert!(opschrift.op > 0);
    assert!(!mag, "een tweede keer graveren mag niet");

    owner
        .send(&ClientMsg::Graveer {
            item: beker,
            tekst: "Iets anders".into(),
        })
        .await?;
    assert!(fout(&mut owner).await?.contains("al iets"));

    let mut gast = player(&addr, "Supporter", REGISTER_PATH).await?;
    gast.join(room.id).await?;
    let (gelezen, mag) = lees(&mut gast, beker).await?;
    assert_eq!(
        gelezen.map(|o| o.tekst).as_deref(),
        Some("Kampioen pingpong 2026")
    );
    assert!(!mag);
    owner.close().await;
    gast.close().await;

    // De plek stopt als hij leeg is; het opschrift blijft.
    tokio::time::sleep(Duration::from_millis(1000)).await;
    let mut owner = player(&addr, "Trainer", LOGIN_PATH).await?;
    owner.join(room.id).await?;
    let (gelezen, _) = lees(&mut owner, beker).await?;
    assert_eq!(gelezen.map(|o| o.door).as_deref(), Some("Trainer"));
    Ok(())
}

#[tokio::test]
async fn een_gast_graveert_niet_in_andermans_plek() -> TestResult {
    let addr = server().await;
    let mut owner = player(&addr, "Kastbaas", REGISTER_PATH).await?;
    let room = create(&mut owner, "Vitrine").await?;
    owner.join(room.id).await?;
    let beker = place(&mut owner, "trofee", TilePos::new(2, 2), 0)
        .await?
        .id
        .0;
    let mut gast = player(&addr, "Kras", REGISTER_PATH).await?;
    gast.join(room.id).await?;
    assert_eq!(lees(&mut gast, beker).await?, (None, false));
    gast.send(&ClientMsg::Graveer {
        item: beker,
        tekst: "Was hier".into(),
    })
    .await?;
    assert!(fout(&mut gast).await?.contains("bouwen"));
    assert_eq!(lees(&mut owner, beker).await?, (None, true));
    Ok(())
}

#[tokio::test]
async fn met_de_flag_uit_kan_graveren_niet() -> TestResult {
    use pixelplein_protocol::{Flag, FlagStand};
    let (addr, state) = server_met_state().await;
    let mut owner = player(&addr, "Graveur", REGISTER_PATH).await?;
    let room = create(&mut owner, "Werkplaats").await?;
    owner.join(room.id).await?;
    let beker = place(&mut owner, "trofee", TilePos::new(2, 2), 0)
        .await?
        .id
        .0;
    state
        .flags
        .zet(&state.db, Flag::Bekers, FlagStand::Uit, None)
        .await
        .expect("flag");
    assert_eq!(lees(&mut owner, beker).await?, (None, false));
    owner
        .send(&ClientMsg::Graveer {
            item: beker,
            tekst: "Toch?".into(),
        })
        .await?;
    fout(&mut owner).await?;
    state
        .flags
        .zet(&state.db, Flag::Bekers, FlagStand::Aan, None)
        .await
        .expect("flag");
    assert_eq!(
        lees(&mut owner, beker).await?,
        (None, true),
        "niets bewaard"
    );
    Ok(())
}

//! Integratietests voor voetbal: wie op een bal stapt, schopt hem weg;
//! tegen een doel is het een goal; met de flag uit blijft hij liggen.

use std::net::SocketAddr;
use std::time::Duration;

use pixelplein_bot::{Bot, BotError, post_json};
use pixelplein_protocol::auth::{LOGIN_PATH, LoggedIn, REGISTER_PATH, Registration};
use pixelplein_protocol::{ClientMsg, ItemState, RoomSummary, ServerMsg, TilePos};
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

/// Laat `bot` naar `pos` lopen en wacht tot hij er staat.
async fn walk(bot: &mut Bot, pos: TilePos) -> TestResult {
    let me = bot.avatar().expect("avatar");
    bot.send(&ClientMsg::WalkTo { pos }).await?;
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::AvatarMoves { moves } => moves
            .iter()
            .any(|s| s.id == me && s.pos == pos)
            .then_some(()),
        _ => None,
    })
    .await
}

#[tokio::test]
async fn een_schop_brengt_de_bal_in_het_doel() -> TestResult {
    let addr = server().await;
    let mut owner = player(&addr, "Spits", REGISTER_PATH).await?;
    let room = create(&mut owner, "Veldje").await?;
    owner.join(room.id).await?;
    let bal = place(&mut owner, "voetbal", TilePos::new(2, 2), 0).await?;
    place(&mut owner, "voetbaldoel", TilePos::new(5, 2), 0).await?;
    walk(&mut owner, TilePos::new(1, 2)).await?;

    // Van links op de bal: hij rolt naar rechts, naar het doel.
    owner
        .send(&ClientMsg::WalkTo {
            pos: TilePos::new(2, 2),
        })
        .await?;
    for x in [3, 4] {
        let item = owner
            .expect(WAIT, |msg| match msg {
                ServerMsg::ItemMoved { item } if item.id == bal.id => Some(item.clone()),
                _ => None,
            })
            .await?;
        assert_eq!(item.pos, TilePos::new(x, 2), "één tegel per keer");
    }
    let text = owner
        .expect(WAIT, |msg| match msg {
            ServerMsg::Notice { text } => Some(text.clone()),
            _ => None,
        })
        .await?;
    assert!(text.contains("Goal"), "{text}");
    assert!(text.contains('1'), "het eerste doelpunt: {text}");
    Ok(())
}

#[tokio::test]
async fn een_bal_stuitert_terug_van_de_muur_en_blijft_bewaard() -> TestResult {
    let addr = server().await;
    let mut owner = player(&addr, "Verdediger", REGISTER_PATH).await?;
    let room = create(&mut owner, "Pleintje").await?;
    owner.join(room.id).await?;
    let bal = place(&mut owner, "voetbal", TilePos::new(5, 5), 0).await?;
    walk(&mut owner, TilePos::new(4, 5)).await?;
    owner
        .send(&ClientMsg::WalkTo {
            pos: TilePos::new(5, 5),
        })
        .await?;
    // Naar rechts is één tegel, dan de muur: terug, en daar staat de speler.
    let eerst = owner
        .expect(WAIT, |msg| match msg {
            ServerMsg::ItemMoved { item } if item.id == bal.id => Some(item.pos),
            _ => None,
        })
        .await?;
    assert_eq!(eerst, TilePos::new(6, 5));
    let stil = owner
        .expect(Duration::from_millis(800), |msg| match msg {
            ServerMsg::ItemMoved { item } if item.id == bal.id => Some(item.pos),
            _ => None,
        })
        .await;
    assert!(
        matches!(stil, Err(BotError::Timeout)),
        "hij botst op de speler en ligt stil: {stil:?}"
    );
    owner.close().await;

    tokio::time::sleep(Duration::from_millis(1000)).await;
    let mut owner = player(&addr, "Verdediger", LOGIN_PATH).await?;
    let joined = owner.join(room.id).await?;
    let bal = joined
        .items
        .iter()
        .find(|i| i.id == bal.id)
        .expect("de bal");
    assert_eq!(bal.pos, TilePos::new(6, 5), "waar hij stil kwam te liggen");
    Ok(())
}

#[tokio::test]
async fn met_de_flag_uit_blijft_de_bal_liggen() -> TestResult {
    use pixelplein_protocol::{Flag, FlagStand};
    let (addr, state) = server_met_state().await;
    let mut owner = player(&addr, "Bankzitter", REGISTER_PATH).await?;
    let room = create(&mut owner, "Rustig veld").await?;
    owner.join(room.id).await?;
    state
        .flags
        .zet(&state.db, Flag::Voetbal, FlagStand::Beheerders, None)
        .await
        .expect("flag");
    let bal = place(&mut owner, "voetbal", TilePos::new(2, 2), 0).await?;
    walk(&mut owner, TilePos::new(1, 2)).await?;
    walk(&mut owner, TilePos::new(2, 2)).await?;
    let rolde = owner
        .expect(Duration::from_millis(600), |msg| match msg {
            ServerMsg::ItemMoved { item } if item.id == bal.id => Some(()),
            _ => None,
        })
        .await;
    assert!(matches!(rolde, Err(BotError::Timeout)), "{rolde:?}");
    Ok(())
}

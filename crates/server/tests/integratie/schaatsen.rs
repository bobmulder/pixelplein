//! Integratietests voor schaatsijs: wie erop stapt, glijdt door tot hij
//! van het ijs af is of iets raakt; met de flag uit is ijs gewone vloer.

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

/// Wacht op de glijstappen van `bot` en geeft de tegels.
async fn glijden(bot: &mut Bot, n: usize) -> Result<Vec<TilePos>, BotError> {
    let me = bot.avatar().expect("avatar");
    let mut tegels = Vec::new();
    while tegels.len() < n {
        let pos = bot
            .expect(WAIT, |msg| match msg {
                ServerMsg::AvatarMoves { moves } => {
                    moves.iter().find(|s| s.id == me && s.rolled).map(|s| s.pos)
                }
                _ => None,
            })
            .await?;
        tegels.push(pos);
    }
    Ok(tegels)
}

async fn ijsbaan(bot: &mut Bot) -> TestResult {
    for x in 2..=5 {
        place(bot, "schaatsijs", TilePos::new(x, 2), 0).await?;
    }
    Ok(())
}

#[tokio::test]
async fn op_ijs_glijd_je_door_tot_het_ijs_ophoudt() -> TestResult {
    let addr = server().await;
    let mut owner = player(&addr, "Schaatser", REGISTER_PATH).await?;
    let room = create(&mut owner, "IJsbaan").await?;
    owner.join(room.id).await?;
    ijsbaan(&mut owner).await?;
    walk(&mut owner, TilePos::new(1, 2)).await?;
    owner
        .send(&ClientMsg::WalkTo {
            pos: TilePos::new(2, 2),
        })
        .await?;
    let tegels = glijden(&mut owner, 4).await?;
    assert_eq!(
        tegels,
        [3, 4, 5, 6].map(|x| TilePos::new(x, 2)),
        "over het ijs en de eerste tegel erna"
    );
    Ok(())
}

#[tokio::test]
async fn een_prullenbak_op_het_ijs_houdt_je_tegen() -> TestResult {
    let addr = server().await;
    let mut owner = player(&addr, "Glijder", REGISTER_PATH).await?;
    let room = create(&mut owner, "Glijpuzzel").await?;
    owner.join(room.id).await?;
    ijsbaan(&mut owner).await?;
    place(&mut owner, "prullenbak", TilePos::new(4, 2), 0).await?;
    walk(&mut owner, TilePos::new(1, 2)).await?;
    owner
        .send(&ClientMsg::WalkTo {
            pos: TilePos::new(2, 2),
        })
        .await?;
    assert_eq!(glijden(&mut owner, 1).await?, [TilePos::new(3, 2)]);
    let verder = glijden(&mut owner, 1).await;
    assert!(
        matches!(verder, Err(BotError::Timeout)),
        "hij staat stil voor de prullenbak: {verder:?}"
    );
    // Stilstaan op het ijs: gewoon weglopen kan.
    walk(&mut owner, TilePos::new(3, 3)).await?;
    Ok(())
}

#[tokio::test]
async fn met_de_flag_uit_is_ijs_gewone_vloer() -> TestResult {
    use pixelplein_protocol::{Flag, FlagStand};
    let (addr, state) = server_met_state().await;
    let mut owner = player(&addr, "Wandelaar", REGISTER_PATH).await?;
    let room = create(&mut owner, "Dooi").await?;
    owner.join(room.id).await?;
    state
        .flags
        .zet(&state.db, Flag::Schaatsen, FlagStand::Beheerders, None)
        .await
        .expect("flag");
    ijsbaan(&mut owner).await?;
    walk(&mut owner, TilePos::new(1, 2)).await?;
    walk(&mut owner, TilePos::new(2, 2)).await?;
    let gleed = glijden(&mut owner, 1).await;
    assert!(matches!(gleed, Err(BotError::Timeout)), "{gleed:?}");
    Ok(())
}

//! Integratietests voor het rolpad: het schuift wie erop stilstaat en
//! spul dat erop staat door, een rij is een lopende band, een
//! teleportplaat aan het eind stuurt je door, en waar het spul uitkwam
//! blijft bewaard.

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

#[tokio::test]
async fn een_band_van_rolpaden_brengt_je_naar_de_teleportplaat() -> TestResult {
    let addr = server().await;
    let mut owner = player(&addr, "Bandmeester", REGISTER_PATH).await?;
    let room = create(&mut owner, "Fabriekje").await?;
    owner.join(room.id).await?;
    // Twee rolpaden naar +x, dan een teleportplaat; de andere plaat verderop.
    place(&mut owner, "rolpad", TilePos::new(2, 2), 6).await?;
    place(&mut owner, "rolpad#2", TilePos::new(3, 2), 6).await?;
    place(&mut owner, "teleportplaat", TilePos::new(4, 2), 0).await?;
    let far = place(&mut owner, "teleportplaat", TilePos::new(5, 5), 0).await?;
    let me = owner.avatar().expect("avatar");

    owner
        .send(&ClientMsg::WalkTo {
            pos: TilePos::new(2, 2),
        })
        .await?;
    for to in [TilePos::new(3, 2), TilePos::new(4, 2)] {
        let step = owner
            .expect(WAIT, |msg| match msg {
                ServerMsg::AvatarMoves { moves } => {
                    moves.iter().find(|s| s.id == me && s.rolled).copied()
                }
                _ => None,
            })
            .await?;
        assert_eq!(step.pos, to, "het rolpad schuift één tegel per tick");
    }
    let pos = owner
        .expect(WAIT, |msg| match msg {
            ServerMsg::AvatarJoined { avatar } if avatar.id == me => Some(avatar.pos),
            _ => None,
        })
        .await?;
    assert_eq!(pos, far.pos, "de teleportplaat aan het eind stuurt je door");
    Ok(())
}

#[tokio::test]
async fn spul_rolt_mee_en_blijft_staan_waar_de_band_ophoudt() -> TestResult {
    let addr = server().await;
    let mut owner = player(&addr, "Lopendeband", REGISTER_PATH).await?;
    let room = create(&mut owner, "Inpakhal").await?;
    owner.join(room.id).await?;
    place(&mut owner, "rolpad", TilePos::new(2, 4), 6).await?;
    place(&mut owner, "rolpad", TilePos::new(3, 4), 6).await?;
    let kruk = place(&mut owner, "kruk", TilePos::new(2, 4), 2).await?;
    let end = TilePos::new(4, 4);
    let moved = owner
        .expect(WAIT, |msg| match msg {
            ServerMsg::ItemMoved { item } if item.id == kruk.id && item.pos == end => {
                Some(item.clone())
            }
            _ => None,
        })
        .await?;
    assert_eq!(
        (moved.rot, moved.z),
        (2, 0),
        "hij draait niet en staat op de vloer"
    );
    owner.close().await;

    // De Plek stopt als hij leeg is en schrijft dan weg waar alles staat.
    tokio::time::sleep(Duration::from_millis(1000)).await;
    let mut owner = player(&addr, "Lopendeband", LOGIN_PATH).await?;
    let joined = owner.join(room.id).await?;
    let kruk = joined
        .items
        .iter()
        .find(|i| i.id == kruk.id)
        .expect("de kruk");
    assert_eq!(kruk.pos, end);
    Ok(())
}

#[tokio::test]
async fn met_de_flag_uit_is_een_rolpad_gewone_vloer() -> TestResult {
    use pixelplein_protocol::{Flag, FlagStand};
    let (addr, state) = server_met_state().await;
    let mut owner = player(&addr, "Stilstaan", REGISTER_PATH).await?;
    let room = create(&mut owner, "Stille hal").await?;
    owner.join(room.id).await?;
    place(&mut owner, "rolpad", TilePos::new(2, 4), 6).await?;
    // Ook "alleen beheerders" zet wat de hele plek raakt uit.
    state
        .flags
        .zet(&state.db, Flag::Rolpad, FlagStand::Beheerders, None)
        .await
        .expect("flag");
    let kruk = place(&mut owner, "kruk", TilePos::new(2, 4), 2).await?;
    let rolde = owner
        .expect(Duration::from_millis(600), |msg| match msg {
            ServerMsg::ItemMoved { item } if item.id == kruk.id => Some(()),
            _ => None,
        })
        .await;
    assert!(matches!(rolde, Err(BotError::Timeout)), "{rolde:?}");

    state
        .flags
        .zet(&state.db, Flag::Rolpad, FlagStand::Aan, None)
        .await
        .expect("flag");
    owner
        .expect(WAIT, |msg| match msg {
            ServerMsg::ItemMoved { item } if item.id == kruk.id => Some(()),
            _ => None,
        })
        .await?;
    Ok(())
}

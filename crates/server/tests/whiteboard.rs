//! Integration tests for tekenen op het whiteboard: drawing together,
//! wiping, reporting, and that a drawing stays after a restart.

use std::net::SocketAddr;
use std::time::Duration;

use pixelplein_bot::{Bot, BotError, post_json};
use pixelplein_protocol::auth::{LOGIN_PATH, LoggedIn, REGISTER_PATH, Registration};
use pixelplein_protocol::tekening::{Drawing, MAX_DOTS, PIXELS};
use pixelplein_protocol::{
    ClientMsg, ErrorCode, ItemId, ItemState, RoomSummary, ServerMsg, TilePos,
};
use pixelplein_server::{AppState, Db, RoomTiming, ServerConfig, app_with_state};
use tokio::net::TcpListener;

type TestResult = Result<(), BotError>;

const WAIT: Duration = Duration::from_secs(5);

fn config() -> ServerConfig {
    ServerConfig {
        timing: RoomTiming {
            tick: Duration::from_millis(50),
            idle_timeout: Duration::from_millis(300),
            ..RoomTiming::default()
        },
        ..ServerConfig::default()
    }
}

async fn start(db: Db) -> String {
    let state = AppState::new(config(), db);
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr: SocketAddr = listener.local_addr().expect("local addr");
    tokio::spawn(axum::serve(listener, app_with_state(state)).into_future());
    addr.to_string()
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
    let session: LoggedIn = serde_json::from_str(&body).expect("logged in");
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

async fn place(bot: &mut Bot, def: &str, pos: TilePos, key: u32) -> Result<ItemState, BotError> {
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
    bot.send(&ClientMsg::PlaceOwned { id, pos, rot: 0 }).await?;
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::ItemPlaced { item } if item.pos == pos => Some(item.clone()),
        _ => None,
    })
    .await
}

/// The next whole drawing of `id`, with who drew on it last.
async fn drawing(bot: &mut Bot, id: ItemId) -> Result<(Drawing, Option<String>), BotError> {
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::Drawing { id: i, pixels, by } if *i == id => {
            Some((Drawing::decode(pixels).expect("drawing"), by.clone()))
        }
        _ => None,
    })
    .await
}

async fn notice(bot: &mut Bot) -> Result<String, BotError> {
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::Notice { text } => Some(text.clone()),
        _ => None,
    })
    .await
}

/// A Plek of `owner` with a whiteboard (and a lamp) in it.
async fn atelier(owner: &mut Bot, name: &str) -> Result<(RoomSummary, ItemId, ItemId), BotError> {
    let room = create(owner, name).await?;
    owner.join(room.id).await?;
    let board = place(owner, "whiteboard", TilePos::new(2, 2), 1).await?;
    let lamp = place(owner, "lamp", TilePos::new(4, 4), 2).await?;
    Ok((room, board.id, lamp.id))
}

#[tokio::test]
async fn everyone_draws_together_and_only_builders_wipe() -> TestResult {
    let addr = start(Db::memory().await.expect("database")).await;
    let mut owner = player(&addr, "Juf", REGISTER_PATH).await?;
    let (room, board, lamp) = atelier(&mut owner, "Klas").await?;
    let mut kid = player(&addr, "Tekenaar", REGISTER_PATH).await?;
    kid.join(room.id).await?;

    kid.send(&ClientMsg::Draw {
        id: board,
        dots: vec![(0, 1), (43, 5)],
    })
    .await?;
    let (dots, by) = owner
        .expect(WAIT, |msg| match msg {
            ServerMsg::DrawingDots { id, dots, by } if *id == board => {
                Some((dots.clone(), by.clone()))
            }
            _ => None,
        })
        .await?;
    assert_eq!(dots, vec![(0, 1), (43, 5)]);
    assert_eq!(by, "Tekenaar");

    // Someone who comes in later sees the drawing.
    let mut late = player(&addr, "Laatkomer", REGISTER_PATH).await?;
    late.join(room.id).await?;
    let (seen, by) = drawing(&mut late, board).await?;
    assert_eq!(seen.at(43), 5);
    assert_eq!(by.as_deref(), Some("Tekenaar"));

    // Not on a lamp, and not junk.
    kid.send(&ClientMsg::Draw {
        id: lamp,
        dots: vec![(0, 1)],
    })
    .await?;
    kid.expect_error(ErrorCode::CannotUse).await?;
    kid.send(&ClientMsg::Draw {
        id: board,
        dots: vec![(PIXELS as u16, 1)],
    })
    .await?;
    kid.expect_error(ErrorCode::BadMessage).await?;
    kid.send(&ClientMsg::Draw {
        id: board,
        dots: vec![(0, 1); MAX_DOTS + 1],
    })
    .await?;
    kid.expect_error(ErrorCode::BadMessage).await?;

    // A visitor cannot wipe the board; the owner can.
    kid.send(&ClientMsg::WipeDrawing { id: board }).await?;
    kid.expect_error(ErrorCode::NoRights).await?;
    owner.send(&ClientMsg::WipeDrawing { id: board }).await?;
    let (wiped, by) = drawing(&mut kid, board).await?;
    assert!(wiped.is_empty());
    assert_eq!(by, None);
    Ok(())
}

#[tokio::test]
async fn three_reports_wipe_a_drawing() -> TestResult {
    let addr = start(Db::memory().await.expect("database")).await;
    let mut owner = player(&addr, "Eigenaar", REGISTER_PATH).await?;
    let (room, board, _) = atelier(&mut owner, "Galerie").await?;
    let mut drawer = player(&addr, "Kladder", REGISTER_PATH).await?;
    drawer.join(room.id).await?;

    // Nothing to report on an empty board.
    owner.send(&ClientMsg::ReportDrawing { id: board }).await?;
    owner.expect_error(ErrorCode::BadTarget).await?;

    drawer
        .send(&ClientMsg::Draw {
            id: board,
            dots: vec![(10, 2)],
        })
        .await?;
    owner
        .expect(WAIT, |msg| {
            matches!(msg, ServerMsg::DrawingDots { id, .. } if *id == board).then_some(())
        })
        .await?;

    // Not your own drawing.
    drawer.send(&ClientMsg::ReportDrawing { id: board }).await?;
    drawer.expect_error(ErrorCode::BadTarget).await?;

    owner.send(&ClientMsg::ReportDrawing { id: board }).await?;
    assert!(notice(&mut owner).await?.contains("Kladder"));
    // Once per player.
    owner.send(&ClientMsg::ReportDrawing { id: board }).await?;
    owner.expect_error(ErrorCode::BadTarget).await?;

    let mut second = player(&addr, "Tweede", REGISTER_PATH).await?;
    second.join(room.id).await?;
    second.send(&ClientMsg::ReportDrawing { id: board }).await?;
    notice(&mut second).await?;
    let mut third = player(&addr, "Derde", REGISTER_PATH).await?;
    third.join(room.id).await?;
    third.send(&ClientMsg::ReportDrawing { id: board }).await?;

    let (wiped, _) = drawing(&mut owner, board).await?;
    assert!(wiped.is_empty(), "the third report wipes the board");
    Ok(())
}

#[tokio::test]
async fn a_drawing_stays_after_a_restart() -> TestResult {
    let path =
        std::env::temp_dir().join(format!("pixelplein-whiteboard-{}.db", std::process::id()));
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
    }
    let url = format!("sqlite://{}", path.display());

    let db = Db::open(&url).await.expect("open");
    let addr = start(db.clone()).await;
    let mut owner = player(&addr, "Kunstenaar", REGISTER_PATH).await?;
    let (room, board, _) = atelier(&mut owner, "Atelier").await?;
    owner
        .send(&ClientMsg::Draw {
            id: board,
            dots: vec![(100, 7), (101, 7)],
        })
        .await?;
    // The drawing is written within a tick; the Plek writes the rest
    // when it stops.
    tokio::time::sleep(Duration::from_millis(300)).await;
    owner.close().await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    db.close().await;

    let addr = start(Db::open(&url).await.expect("open again")).await;
    let mut owner = player(&addr, "Kunstenaar", LOGIN_PATH).await?;
    owner.join(room.id).await?;
    let (seen, by) = drawing(&mut owner, board).await?;
    assert_eq!(seen.at(100), 7);
    assert_eq!(seen.at(101), 7);
    assert_eq!(by.as_deref(), Some("Kunstenaar"));
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
    }
    Ok(())
}

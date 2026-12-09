//! Integration tests: a real server on a random port, played by
//! `pixelplein-bot`s.

use std::net::SocketAddr;
use std::time::Duration;

use pixelplein_bot::load::{self, LoadConfig};
use pixelplein_bot::{Bot, BotError, DEFAULT_TIMEOUT};
use pixelplein_protocol::{
    Appearance, AvatarId, BODY_COLOURS, ChatMode, ClientMsg, ErrorCode, Eyes, GestureKind, Hat,
    ItemId, ItemState, MAX_CHAT_CHARS, PROTOCOL_VERSION, Pattern, RoomId, SKIN_TONES, ServerMsg,
    TilePos,
};
use pixelplein_server::plein::{PLEIN_ID, PROEFPLEK_ID, PROEFPLEK_SPUL};
use pixelplein_server::{AppState, RoomTiming, ServerConfig, app_with_state};
use tokio::net::TcpListener;

type TestResult = Result<(), BotError>;

/// Starts a server with fast ticks and returns its WebSocket url.
async fn start_server(timing: RoomTiming) -> (String, AppState) {
    let state = AppState::in_memory(ServerConfig {
        timing,
        // Every bot makes an account; fifty of them in one test.
        new_accounts: 1000,
        ..ServerConfig::default()
    })
    .await
    .expect("database");
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr: SocketAddr = listener.local_addr().expect("local addr");
    tokio::spawn(axum::serve(listener, app_with_state(state.clone())).into_future());
    (format!("ws://{addr}/ws"), state)
}

fn fast() -> RoomTiming {
    RoomTiming {
        tick: Duration::from_millis(50),
        idle_timeout: Duration::from_secs(60),
        ..RoomTiming::default()
    }
}

async fn joined(url: &str, name: &str) -> Result<(Bot, AvatarId), BotError> {
    let mut bot = Bot::login(url, name).await?;
    bot.join(PLEIN_ID).await?;
    let id = bot.avatar().ok_or(BotError::Timeout)?;
    Ok((bot, id))
}

async fn expect_joined(bot: &mut Bot, who: AvatarId) -> TestResult {
    bot.expect(DEFAULT_TIMEOUT, |m| match m {
        ServerMsg::AvatarJoined { avatar } if avatar.id == who => Some(()),
        _ => None,
    })
    .await
}

/// Waits until `bot` has seen every avatar arrive at its goal, in any order.
async fn expect_arrivals(bot: &mut Bot, goals: &[(AvatarId, TilePos)]) -> TestResult {
    let mut missing = goals.to_vec();
    bot.expect(DEFAULT_TIMEOUT, |m| {
        if let ServerMsg::AvatarMoves { moves } = m {
            missing.retain(|&(who, pos)| !moves.iter().any(|s| s.id == who && s.pos == pos));
        }
        missing.is_empty().then_some(())
    })
    .await
}

/// Waits until `bot` has heard every line, in any order.
async fn expect_chats(bot: &mut Bot, lines: &[(AvatarId, &str)]) -> TestResult {
    let mut missing = lines.to_vec();
    bot.expect(DEFAULT_TIMEOUT, |m| {
        if let ServerMsg::ChatMessage { from, text, .. } = m {
            missing.retain(|&(who, t)| !(who == *from && t == text));
        }
        missing.is_empty().then_some(())
    })
    .await
}

#[tokio::test]
async fn three_bots_see_each_other_arrive_walk_and_talk() -> TestResult {
    let (url, _) = start_server(fast()).await;
    let (mut a, ida) = joined(&url, "Anna").await?;
    let (mut b, idb) = joined(&url, "Bram").await?;
    expect_joined(&mut a, idb).await?;

    let mut c = Bot::login(&url, "Cato").await?;
    let snapshot = c.join(PLEIN_ID).await?;
    let idc = c.avatar().ok_or(BotError::Timeout)?;
    let mut present: Vec<_> = snapshot.avatars.iter().map(|s| s.name.as_str()).collect();
    present.sort_unstable();
    assert_eq!(present, ["Anna", "Bram", "Cato"]);
    expect_joined(&mut a, idc).await?;
    expect_joined(&mut b, idc).await?;

    // Everyone walks somewhere else; everyone sees everyone arrive.
    let goals = [
        (ida, TilePos::new(3, 11)),
        (idb, TilePos::new(12, 4)),
        (idc, TilePos::new(7, 1)), // up the steps, on the terrace
    ];
    for (bot, (_, pos)) in [&mut a, &mut b, &mut c].into_iter().zip(goals) {
        bot.send(&ClientMsg::WalkTo { pos }).await?;
    }
    for bot in [&mut a, &mut b, &mut c] {
        expect_arrivals(bot, &goals).await?;
    }

    // Everyone says something; everyone hears it all.
    let lines = [(ida, "Hoi!"), (idb, "Hallo Anna"), (idc, "Mooi plein")];
    for (bot, (_, text)) in [&mut a, &mut b, &mut c].into_iter().zip(lines) {
        bot.send(&ClientMsg::Chat {
            text: text.to_owned(),
            mode: ChatMode::Say,
        })
        .await?;
    }
    for bot in [&mut a, &mut b, &mut c] {
        expect_chats(bot, &lines).await?;
    }
    Ok(())
}

fn crowned() -> Appearance {
    Appearance {
        skin: 1,
        body: 4,
        pattern: Pattern::Dots,
        hat: Hat::Crown,
        eyes: Eyes::Round,
        swim: false,
        ..Appearance::default()
    }
}

#[tokio::test]
async fn appearance_changes_reach_everyone_and_stay() -> TestResult {
    let (url, _) = start_server(fast()).await;
    let (mut a, ida) = joined(&url, "Anna").await?;
    let (mut b, idb) = joined(&url, "Bram").await?;
    expect_joined(&mut a, idb).await?;

    a.send(&ClientMsg::SetAppearance {
        appearance: crowned(),
    })
    .await?;
    for bot in [&mut a, &mut b] {
        bot.expect(DEFAULT_TIMEOUT, |m| match m {
            ServerMsg::AvatarAppearance { id, appearance } if *id == ida => Some(*appearance),
            _ => None,
        })
        .await
        .map(|look| assert_eq!(look, crowned()))?;
    }

    // Someone who arrives later sees the new look in the snapshot.
    let mut c = Bot::login(&url, "Cato").await?;
    let snapshot = c.join(PLEIN_ID).await?;
    let anna = snapshot
        .avatars
        .iter()
        .find(|s| s.id == ida)
        .ok_or(BotError::Timeout)?;
    assert_eq!(anna.appearance, crowned());

    // The look belongs to the session: it comes along to the next visit.
    a.send(&ClientMsg::LeaveRoom).await?;
    let again = a.join(PLEIN_ID).await?;
    let me = a.avatar().ok_or(BotError::Timeout)?;
    let mine = again.avatars.iter().find(|s| s.id == me);
    assert_eq!(mine.map(|s| s.appearance), Some(crowned()));
    Ok(())
}

#[tokio::test]
async fn appearance_set_before_entering_is_used() -> TestResult {
    let (url, _) = start_server(fast()).await;
    let mut a = Bot::login(&url, "Anna").await?;
    a.send(&ClientMsg::SetAppearance {
        appearance: crowned(),
    })
    .await?;
    let snapshot = a.join(PLEIN_ID).await?;
    let me = a.avatar().ok_or(BotError::Timeout)?;
    let mine = snapshot.avatars.iter().find(|s| s.id == me);
    assert_eq!(mine.map(|s| s.appearance), Some(crowned()));
    Ok(())
}

#[tokio::test]
async fn new_accounts_start_with_different_looks() -> TestResult {
    let (url, _) = start_server(fast()).await;
    let mut present = Vec::new();
    for name in ["Anna", "Bram", "Cato", "Dirk", "Eva"] {
        present.push(joined(&url, name).await?);
    }
    let mut last = Bot::login(&url, "Fien").await?;
    let snapshot = last.join(PLEIN_ID).await?;
    let distinct: std::collections::HashSet<Appearance> =
        snapshot.avatars.iter().map(|s| s.appearance).collect();
    assert!(distinct.len() >= 3, "{distinct:?}");
    assert!(distinct.iter().all(Appearance::is_valid));
    Ok(())
}

#[tokio::test]
async fn invalid_or_rapid_appearances_are_refused() -> TestResult {
    let (url, _) = start_server(fast()).await;
    let (mut a, _) = joined(&url, "Anna").await?;
    for bad in [
        Appearance {
            skin: SKIN_TONES,
            ..Appearance::default()
        },
        Appearance {
            body: BODY_COLOURS,
            ..Appearance::default()
        },
    ] {
        a.send(&ClientMsg::SetAppearance { appearance: bad })
            .await?;
        a.expect_error(ErrorCode::BadAppearance).await?;
    }
    for body in 0..BODY_COLOURS {
        a.send(&ClientMsg::SetAppearance {
            appearance: Appearance {
                body,
                ..Appearance::default()
            },
        })
        .await?;
    }
    a.expect_error(ErrorCode::RateLimited).await?;
    Ok(())
}

#[tokio::test]
async fn heights_and_directions_arrive_with_the_steps() -> TestResult {
    let (url, _) = start_server(fast()).await;
    let (mut a, ida) = joined(&url, "Klimmer").await?;
    // The terrace (row 1) is at floor level 2, i.e. 4 half steps. (1, 1)
    // has a café table on it; (2, 1) is free.
    a.send(&ClientMsg::WalkTo {
        pos: TilePos::new(2, 1),
    })
    .await?;
    let step = a
        .expect(DEFAULT_TIMEOUT, |m| match m {
            ServerMsg::AvatarMoves { moves } => moves
                .iter()
                .find(|s| s.id == ida && s.pos == TilePos::new(2, 1))
                .copied(),
            _ => None,
        })
        .await?;
    assert_eq!(step.z, 4);
    Ok(())
}

#[tokio::test]
async fn whispers_reach_only_the_target() -> TestResult {
    let (url, _) = start_server(fast()).await;
    let (mut a, ida) = joined(&url, "Fluisteraar").await?;
    let (mut b, idb) = joined(&url, "Luisteraar").await?;
    let (mut c, _) = joined(&url, "Buitenstaander").await?;

    a.send(&ClientMsg::Chat {
        text: "geheimpje".into(),
        mode: ChatMode::Whisper { target: idb },
    })
    .await?;
    expect_chats(&mut a, &[(ida, "geheimpje")]).await?;
    expect_chats(&mut b, &[(ida, "geheimpje")]).await?;
    // Then something public, which c must see first-and-only.
    a.send(&ClientMsg::Chat {
        text: "voor iedereen".into(),
        mode: ChatMode::Say,
    })
    .await?;
    let first = c
        .expect(DEFAULT_TIMEOUT, |m| match m {
            ServerMsg::ChatMessage { text, .. } => Some(text.clone()),
            _ => None,
        })
        .await?;
    assert_eq!(first, "voor iedereen");

    a.send(&ClientMsg::Chat {
        text: "hallo?".into(),
        mode: ChatMode::Whisper {
            target: AvatarId(9999),
        },
    })
    .await?;
    a.expect_error(ErrorCode::BadTarget).await?;
    Ok(())
}

#[tokio::test]
async fn leaving_and_disconnecting_are_announced() -> TestResult {
    let (url, state) = start_server(fast()).await;
    let (mut a, _) = joined(&url, "Blijver").await?;
    let (mut b, idb) = joined(&url, "Vertrekker").await?;
    let (c, idc) = joined(&url, "Wegloper").await?;

    b.send(&ClientMsg::LeaveRoom).await?;
    a.expect(DEFAULT_TIMEOUT, |m| {
        matches!(m, ServerMsg::AvatarLeft { id } if *id == idb).then_some(())
    })
    .await?;
    // Out of the Plek, walking is refused.
    b.send(&ClientMsg::WalkTo {
        pos: TilePos::new(2, 2),
    })
    .await?;
    b.expect_error(ErrorCode::NotInRoom).await?;

    c.close().await;
    a.expect(DEFAULT_TIMEOUT, |m| {
        matches!(m, ServerMsg::AvatarLeft { id } if *id == idc).then_some(())
    })
    .await?;

    // The name is free again once its session has ended.
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(state.online(), 2);
    let _again = Bot::login(&url, "Wegloper").await?;
    Ok(())
}

#[tokio::test]
async fn invalid_messages_get_errors() -> TestResult {
    let (url, _) = start_server(fast()).await;
    let mut bot = Bot::connect(&url).await?;

    bot.send_raw("dit is geen json").await?;
    bot.expect_error(ErrorCode::BadMessage).await?;
    bot.send_raw(r#"{"t":"vliegen"}"#).await?;
    bot.expect_error(ErrorCode::BadMessage).await?;

    // Ping works before logging in; everything else does not.
    bot.send(&ClientMsg::Ping { nonce: 7 }).await?;
    let nonce = bot
        .expect(DEFAULT_TIMEOUT, |m| match m {
            ServerMsg::Pong { nonce } => Some(*nonce),
            _ => None,
        })
        .await?;
    assert_eq!(nonce, 7);
    bot.send(&ClientMsg::JoinRoom {
        room_id: PLEIN_ID,
        password: None,
    })
    .await?;
    bot.expect_error(ErrorCode::NotLoggedIn).await?;

    bot.send(&ClientMsg::Hello {
        version: PROTOCOL_VERSION,
        token: Some("abc".into()),
    })
    .await?;
    bot.expect_error(ErrorCode::BadToken).await?;

    let token = pixelplein_bot::account_token(&url, "Proever").await?;
    bot.hello(&token).await?;
    bot.hello(&token)
        .await
        .err()
        .filter(|e| {
            matches!(
                e,
                BotError::Server {
                    code: ErrorCode::NotLoggedIn,
                    ..
                }
            )
        })
        .ok_or(BotError::Timeout)?;

    // The same account a second time: the newest login wins and the old
    // connection is sent away, so a reloaded page gets straight back in.
    let mut other = Bot::connect(&url).await?;
    other.hello(&token).await?;
    bot.expect_error(ErrorCode::BadName).await?;
    assert!(matches!(bot.recv().await, Err(BotError::Closed)));
    let mut bot = other;

    bot.send(&ClientMsg::Chat {
        text: "hoi".into(),
        mode: ChatMode::Say,
    })
    .await?;
    bot.expect_error(ErrorCode::NotInRoom).await?;

    bot.send(&ClientMsg::JoinRoom {
        room_id: RoomId(404),
        password: None,
    })
    .await?;
    bot.expect_error(ErrorCode::RoomNotFound).await?;

    bot.join(PLEIN_ID).await?;
    for pos in [
        TilePos::new(0, 0),
        TilePos::new(7, 7),
        TilePos::new(-3, 500),
    ] {
        bot.send(&ClientMsg::WalkTo { pos }).await?;
        bot.expect_error(ErrorCode::BadTile).await?;
    }
    for text in [String::new(), "   ".into(), "a".repeat(MAX_CHAT_CHARS + 1)] {
        bot.send(&ClientMsg::Chat {
            text,
            mode: ChatMode::Say,
        })
        .await?;
        bot.expect_error(ErrorCode::BadChat).await?;
    }
    bot.send(&ClientMsg::Gesture {
        kind: GestureKind::Wave,
    })
    .await?;
    bot.expect(DEFAULT_TIMEOUT, |m| {
        matches!(
            m,
            ServerMsg::AvatarGesture {
                kind: Some(GestureKind::Wave),
                ..
            }
        )
        .then_some(())
    })
    .await?;
    Ok(())
}

#[tokio::test]
async fn rate_limits_refuse_floods() -> TestResult {
    let (url, _) = start_server(fast()).await;
    let (mut bot, _) = joined(&url, "Spammer").await?;

    for i in 0..6 {
        bot.send(&ClientMsg::Chat {
            text: format!("bericht {i}"),
            mode: ChatMode::Say,
        })
        .await?;
    }
    bot.expect_error(ErrorCode::RateLimited).await?;

    for i in 0..11 {
        bot.send(&ClientMsg::WalkTo {
            pos: TilePos::new(1 + i % 5, 5),
        })
        .await?;
    }
    bot.expect_error(ErrorCode::RateLimited).await?;
    Ok(())
}

#[tokio::test]
async fn wrong_version_is_refused_and_closed() -> TestResult {
    let (url, _) = start_server(fast()).await;
    let mut bot = Bot::connect(&url).await?;
    bot.send(&ClientMsg::Hello {
        version: PROTOCOL_VERSION + 1,
        token: None,
    })
    .await?;
    bot.expect_error(ErrorCode::VersionMismatch).await?;
    assert!(matches!(bot.recv().await, Err(BotError::Closed)));
    Ok(())
}

#[tokio::test]
async fn an_empty_plek_stops_and_starts_again() -> TestResult {
    let (url, state) = start_server(RoomTiming {
        tick: Duration::from_millis(20),
        idle_timeout: Duration::from_millis(100),
        ..RoomTiming::default()
    })
    .await;
    let (mut bot, _) = joined(&url, "Sluiter").await?;
    assert_eq!(state.registry.running(), 1);

    bot.send(&ClientMsg::LeaveRoom).await?;
    let deadline = tokio::time::Instant::now() + DEFAULT_TIMEOUT;
    while state.registry.running() > 0 {
        assert!(tokio::time::Instant::now() < deadline, "plek did not stop");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    let room = bot.join(PLEIN_ID).await?;
    assert_eq!(room.avatars.len(), 1);
    assert_eq!(state.registry.running(), 1);
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn fifty_bots_walk_and_talk_without_errors() {
    let (url, _) = start_server(RoomTiming {
        tick: Duration::from_millis(100),
        idle_timeout: Duration::from_secs(60),
        ..RoomTiming::default()
    })
    .await;
    let report = load::run(LoadConfig {
        url,
        users: 50,
        duration: Duration::from_secs(4),
        room: PLEIN_ID,
        seed: 42,
    })
    .await;
    assert!(report.passed(), "{:#?}", report.errors);
    assert_eq!(report.joined, 50);
}

async fn in_proefplek(url: &str, name: &str) -> Result<(Bot, AvatarId), BotError> {
    let mut bot = Bot::login(url, name).await?;
    bot.join(PROEFPLEK_ID).await?;
    let id = bot.avatar().ok_or(BotError::Timeout)?;
    Ok((bot, id))
}

async fn expect_placed(bot: &mut Bot, def: &str, pos: TilePos) -> Result<ItemState, BotError> {
    bot.expect(DEFAULT_TIMEOUT, |m| match m {
        ServerMsg::ItemPlaced { item } if item.def == def && item.pos == pos => Some(item.clone()),
        _ => None,
    })
    .await
}

async fn expect_moved(bot: &mut Bot, id: ItemId) -> Result<ItemState, BotError> {
    bot.expect(DEFAULT_TIMEOUT, |m| match m {
        ServerMsg::ItemMoved { item } if item.id == id => Some(item.clone()),
        _ => None,
    })
    .await
}

#[tokio::test]
async fn placing_moving_and_picking_up_reach_every_bot() -> TestResult {
    let (url, _) = start_server(fast()).await;
    let (mut a, _) = in_proefplek(&url, "Anna").await?;
    let mut b = Bot::login(&url, "Bram").await?;
    let first = b.join(PROEFPLEK_ID).await?;
    assert!(first.may_build);
    assert_eq!(
        first.items.len(),
        PROEFPLEK_SPUL.len() + 1,
        "and the teleport plate"
    );
    let (mut c, _) = in_proefplek(&url, "Cato").await?;

    a.send(&ClientMsg::PlaceItem {
        def: "bord".into(),
        pos: TilePos::new(2, 7),
        rot: 0,
    })
    .await?;
    let mut id = None;
    for bot in [&mut a, &mut b, &mut c] {
        let item = expect_placed(bot, "bord", TilePos::new(2, 7)).await?;
        assert_eq!((item.z, item.rot), (0, 0));
        id = Some(item.id);
    }
    let id = id.ok_or(BotError::Timeout)?;

    b.send(&ClientMsg::MoveItem {
        id,
        pos: TilePos::new(8, 8),
        rot: 4,
    })
    .await?;
    for bot in [&mut a, &mut b, &mut c] {
        let item = expect_moved(bot, id).await?;
        assert_eq!((item.pos, item.rot), (TilePos::new(8, 8), 4));
    }

    c.send(&ClientMsg::RotateItem { id }).await?;
    for bot in [&mut a, &mut b, &mut c] {
        let item = expect_moved(bot, id).await?;
        assert_eq!((item.pos, item.rot), (TilePos::new(8, 8), 6));
    }

    // Stacking: a lamp on the table stands on top of it.
    a.send(&ClientMsg::PlaceItem {
        def: "lamp".into(),
        pos: TilePos::new(5, 6),
        rot: 0,
    })
    .await?;
    let lamp = expect_placed(&mut c, "lamp", TilePos::new(5, 6)).await?;
    assert_eq!(lamp.z, 2, "on top of the table");

    // A latecomer sees everything as it is now.
    let mut d = Bot::login(&url, "Dirk").await?;
    let snapshot = d.join(PROEFPLEK_ID).await?;
    assert_eq!(snapshot.items.len(), PROEFPLEK_SPUL.len() + 3);
    assert!(snapshot.items.iter().any(|i| i.id == id && i.rot == 6));

    a.send(&ClientMsg::PickupItem { id }).await?;
    for bot in [&mut a, &mut b, &mut c, &mut d] {
        bot.expect(DEFAULT_TIMEOUT, |m| match m {
            ServerMsg::ItemRemoved { id: gone } if *gone == id => Some(()),
            _ => None,
        })
        .await?;
    }
    Ok(())
}

#[tokio::test]
async fn bad_placements_and_the_plein_are_refused() -> TestResult {
    let (url, _) = start_server(fast()).await;
    let (mut plein, _) = joined(&url, "Anna").await?;
    plein
        .send(&ClientMsg::PlaceItem {
            def: "stoel".into(),
            pos: TilePos::new(3, 5),
            rot: 0,
        })
        .await?;
    plein.expect_error(ErrorCode::NoRights).await?;

    let (mut a, _) = in_proefplek(&url, "Bram").await?;
    for (def, pos, rot) in [
        ("stoel", TilePos::new(0, 5), 0),        // the door
        ("bestaat-niet", TilePos::new(3, 3), 0), // not in the catalogue
        ("stoel", TilePos::new(3, 3), 1),        // odd rotation
        ("kast", TilePos::new(9, 8), 0),         // sticks out of the room
        ("stoel", TilePos::new(5, 5), 0),        // on the table: allowed
        ("kruk", TilePos::new(5, 5), 0),         // on that chair: chairs take nothing
    ] {
        a.send(&ClientMsg::PlaceItem {
            def: def.into(),
            pos,
            rot,
        })
        .await?;
        if def == "stoel" && pos == TilePos::new(5, 5) {
            expect_placed(&mut a, def, pos).await?;
        } else {
            a.expect_error(ErrorCode::BadPlacement).await?;
        }
    }
    // Something stands on the table now, so it cannot be picked up.
    let snapshot = Bot::login(&url, "Cato").await?.join(PROEFPLEK_ID).await?;
    let table = snapshot
        .items
        .iter()
        .find(|i| i.def == "tafel")
        .ok_or(BotError::Timeout)?;
    a.send(&ClientMsg::PickupItem { id: table.id }).await?;
    a.expect_error(ErrorCode::BadPlacement).await?;
    a.send(&ClientMsg::PickupItem { id: ItemId(9999) }).await?;
    a.expect_error(ErrorCode::BadPlacement).await?;
    Ok(())
}

#[tokio::test]
async fn bots_walk_around_spul_and_sit_on_chairs() -> TestResult {
    let (url, _) = start_server(fast()).await;
    let (mut a, me) = in_proefplek(&url, "Anna").await?;
    let (mut b, _) = in_proefplek(&url, "Bram").await?;

    // A wall across the way from the door.
    a.send(&ClientMsg::PlaceItem {
        def: "wand".into(),
        pos: TilePos::new(2, 4),
        rot: 2,
    })
    .await?;
    let wall = expect_placed(&mut a, "wand", TilePos::new(2, 4)).await?;
    let blocked = [TilePos::new(2, 4), TilePos::new(2, 5)];
    assert_eq!(wall.rot, 2);

    let goal = TilePos::new(3, 5);
    a.send(&ClientMsg::WalkTo { pos: goal }).await?;
    a.expect(DEFAULT_TIMEOUT, |m| match m {
        ServerMsg::AvatarMoves { moves } => {
            for step in moves.iter().filter(|s| s.id == me) {
                assert!(
                    !blocked.contains(&step.pos),
                    "walked through the wall at {:?}",
                    step.pos
                );
            }
            moves
                .iter()
                .any(|s| s.id == me && s.pos == goal)
                .then_some(())
        }
        _ => None,
    })
    .await?;

    // Walking onto a chair sits down, and everyone sees it.
    let chair = PROEFPLEK_SPUL
        .iter()
        .find(|(def, pos, _)| *def == "stoel" && pos.x == 7)
        .map(|&(_, pos, _)| pos)
        .ok_or(BotError::Timeout)?;
    a.send(&ClientMsg::WalkTo { pos: chair }).await?;
    for bot in [&mut a, &mut b] {
        bot.expect(DEFAULT_TIMEOUT, |m| match m {
            ServerMsg::AvatarGesture {
                id,
                kind: Some(GestureKind::Sit),
            } if *id == me => Some(()),
            _ => None,
        })
        .await?;
    }
    let snapshot = Bot::login(&url, "Cato").await?.join(PROEFPLEK_ID).await?;
    let anna = snapshot
        .avatars
        .iter()
        .find(|s| s.id == me)
        .ok_or(BotError::Timeout)?;
    assert_eq!(anna.gesture, Some(GestureKind::Sit));
    assert_eq!(anna.pos, chair);
    assert_eq!(anna.z, 1, "on the seat");

    // Walking away stands up again.
    a.send(&ClientMsg::WalkTo {
        pos: TilePos::new(8, 3),
    })
    .await?;
    b.expect(DEFAULT_TIMEOUT, |m| match m {
        ServerMsg::AvatarGesture { id, kind: None } if *id == me => Some(()),
        _ => None,
    })
    .await?;
    Ok(())
}

#[tokio::test]
async fn faces_jumps_and_falling_asleep() -> TestResult {
    let (url, _) = start_server(RoomTiming {
        tick: Duration::from_millis(50),
        idle_timeout: Duration::from_secs(60),
        doze: Duration::from_millis(400),
    })
    .await;
    let (mut a, me) = joined(&url, "Slaper").await?;
    let sleeps = |m: &ServerMsg| match m {
        ServerMsg::AvatarGesture {
            id,
            kind: Some(GestureKind::Sleep),
        } if *id == me => Some(()),
        _ => None,
    };

    // Doing nothing for a while: asleep, and a newcomer sees it.
    a.expect(DEFAULT_TIMEOUT, sleeps).await?;
    let snapshot = Bot::login(&url, "Kijker").await?.join(PLEIN_ID).await?;
    let slaper = snapshot
        .avatars
        .iter()
        .find(|s| s.id == me)
        .ok_or(BotError::Timeout)?;
    assert!(slaper.asleep);
    assert_eq!(slaper.gesture, None);

    // Talking wakes up.
    a.send(&ClientMsg::Chat {
        text: "hoi".into(),
        mode: ChatMode::Say,
    })
    .await?;
    a.expect(DEFAULT_TIMEOUT, |m| match m {
        ServerMsg::AvatarGesture { id, kind: None } if *id == me => Some(()),
        _ => None,
    })
    .await?;

    // A brief gesture goes to everyone and changes nothing that lasts.
    a.send(&ClientMsg::Gesture {
        kind: GestureKind::Laugh,
    })
    .await?;
    a.expect(DEFAULT_TIMEOUT, |m| match m {
        ServerMsg::AvatarGesture {
            id,
            kind: Some(GestureKind::Laugh),
        } if *id == me => Some(()),
        _ => None,
    })
    .await?;

    // Sleeping by choice stops dancing.
    for kind in [GestureKind::Dance, GestureKind::Sleep] {
        a.send(&ClientMsg::Gesture { kind }).await?;
    }
    a.expect(DEFAULT_TIMEOUT, sleeps).await?;
    let snapshot = Bot::login(&url, "Kijker2").await?.join(PLEIN_ID).await?;
    let slaper = snapshot
        .avatars
        .iter()
        .find(|s| s.id == me)
        .ok_or(BotError::Timeout)?;
    assert!(slaper.asleep);
    assert_eq!(slaper.gesture, None, "no longer dancing");
    Ok(())
}

#[tokio::test]
async fn gestures_and_plek_hopping_are_limited() -> TestResult {
    let (url, _) = start_server(fast()).await;
    let (mut bot, _) = joined(&url, "Zwaaier").await?;
    for _ in 0..6 {
        bot.send(&ClientMsg::Gesture {
            kind: GestureKind::Wave,
        })
        .await?;
    }
    bot.expect_error(ErrorCode::RateLimited).await?;

    // One join happened already, to the Plein.
    for i in 0..10 {
        let room_id = if i % 2 == 0 { PROEFPLEK_ID } else { PLEIN_ID };
        bot.send(&ClientMsg::JoinRoom {
            room_id,
            password: None,
        })
        .await?;
    }
    bot.expect_error(ErrorCode::RateLimited).await?;
    Ok(())
}

#[tokio::test]
async fn a_flooding_connection_is_closed() -> TestResult {
    let (url, _) = start_server(fast()).await;
    let mut bot = Bot::login(&url, "Vloed").await?;
    for nonce in 0..200 {
        bot.send(&ClientMsg::Ping { nonce }).await?;
    }
    bot.expect_error(ErrorCode::RateLimited).await?;
    // After the error the server closes the connection.
    let closed = loop {
        match bot.recv_timeout(DEFAULT_TIMEOUT).await {
            Ok(Some(ServerMsg::Pong { .. })) => {}
            Ok(Some(other)) => panic!("unexpected {other:?}"),
            Ok(None) => break false,
            Err(_) => break true,
        }
    };
    assert!(closed, "the connection stayed open");
    Ok(())
}

/// Opens a game connection as if Caddy passed it on from `visitor`.
async fn connect_from(url: &str, visitor: &str) -> bool {
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;
    let mut request = url.into_client_request().expect("request");
    request
        .headers_mut()
        .insert("x-forwarded-for", visitor.parse().expect("header"));
    match tokio_tungstenite::connect_async(request).await {
        Ok((socket, _)) => {
            // Keep it open until the test ends.
            std::mem::forget(socket);
            true
        }
        Err(_) => false,
    }
}

#[tokio::test]
async fn one_address_gets_a_few_connections() {
    let state = AppState::in_memory(ServerConfig {
        timing: fast(),
        connections_per_ip: 3,
        ..ServerConfig::default()
    })
    .await
    .expect("database");
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr: SocketAddr = listener.local_addr().expect("local addr");
    tokio::spawn(pixelplein_server::serve_router(
        listener,
        app_with_state(state),
    ));
    let url = format!("ws://{addr}/ws");
    for _ in 0..3 {
        assert!(connect_from(&url, "203.0.113.5").await);
    }
    assert!(
        !connect_from(&url, "203.0.113.5").await,
        "one connection too many"
    );
    assert!(connect_from(&url, "198.51.100.5").await, "someone else");
    // On the machine itself (a local loadtest) there is no limit.
    for _ in 0..5 {
        Bot::connect(&url).await.expect("local connection");
    }
}

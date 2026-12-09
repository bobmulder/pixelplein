//! Integration tests for players' own Plekken (M9): making them, the
//! Plattegrond, building rights, the door, a full Plek, and spul that is
//! still there after a restart.

use std::net::SocketAddr;
use std::time::Duration;

use pixelplein_bot::{Bot, BotError, post_json};
use pixelplein_protocol::auth::{LoggedIn, REGISTER_PATH, Registration};
use pixelplein_protocol::rooms::{DEFAULT_ROOM_USERS, MAX_OWN_ROOMS};
use pixelplein_protocol::{
    ClientMsg, DoorMode, ErrorCode, ItemId, ItemState, RoomId, RoomInfo, RoomSettings, RoomSummary,
    RoomTab, ServerMsg, TilePos,
};
use pixelplein_server::plein::{PLEIN_ID, PROEFPLEK_ID};
use pixelplein_server::{AppState, Db, RoomTiming, ServerConfig, app_with_state};
use pixelplein_tekst::{Tekst, tekst};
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

async fn server() -> String {
    start(Db::memory().await.expect("database")).await
}

/// Registers an account and connects a bot with its token.
async fn player(addr: &str, name: &str) -> Result<Bot, BotError> {
    let creds = Registration {
        name: name.to_owned(),
        email: format!("{}@example.nl", name).to_lowercase(),
        password: "geheimpje".to_owned(),
        age_confirmed: true,
    };
    let (status, body) = post_json(addr, REGISTER_PATH, &creds).await?;
    assert_eq!(status, 200, "{body}");
    let session: LoggedIn = serde_json::from_str(&body).expect("logged in");
    Bot::login_token(&format!("ws://{addr}/ws"), &session.token).await
}

async fn create(bot: &mut Bot, name: &str, layout: &str) -> Result<RoomSummary, BotError> {
    bot.send(&ClientMsg::CreateRoom {
        name: name.to_owned(),
        layout: layout.to_owned(),
    })
    .await?;
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::RoomCreated { room } => Some(room.clone()),
        _ => None,
    })
    .await
}

async fn list(bot: &mut Bot, tab: RoomTab) -> Result<Vec<RoomSummary>, BotError> {
    bot.send(&ClientMsg::ListRooms { tab: tab.clone() }).await?;
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::RoomList { tab: t, rooms } if *t == tab => Some(rooms.clone()),
        _ => None,
    })
    .await
}

async fn updated(bot: &mut Bot) -> Result<RoomInfo, BotError> {
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::RoomUpdated { room } => Some(room.clone()),
        _ => None,
    })
    .await
}

async fn rights(bot: &mut Bot) -> Result<Vec<String>, BotError> {
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::RoomRights { names } => Some(names.clone()),
        _ => None,
    })
    .await
}

/// Buys `def` in the Markt and puts it down from the rugzak.
async fn place(bot: &mut Bot, def: &str, pos: TilePos) -> Result<ItemState, BotError> {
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
    bot.send(&ClientMsg::PlaceOwned { id, pos, rot: 0 }).await?;
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::ItemPlaced { item } if item.pos == pos => Some(item.clone()),
        _ => None,
    })
    .await
}

fn settings(name: &str) -> RoomSettings {
    RoomSettings {
        name: name.to_owned(),
        description: String::new(),
        door: DoorMode::Open,
        password: None,
        max_users: DEFAULT_ROOM_USERS,
        wall: 0,
        floor: 0,
        ..RoomSettings::default()
    }
}

async fn save(bot: &mut Bot, settings: RoomSettings) -> Result<RoomInfo, BotError> {
    bot.send(&ClientMsg::UpdateRoom { settings }).await?;
    updated(bot).await
}

#[tokio::test]
async fn bad_plek_requests_are_refused() -> TestResult {
    let addr = server().await;

    let mut owner = player(&addr, "Bouwer").await?;
    for (name, layout) in [("ab", "kamertje"), ("Prima naam", "kasteel")] {
        owner
            .send(&ClientMsg::CreateRoom {
                name: name.into(),
                layout: layout.into(),
            })
            .await?;
        owner.expect_error(ErrorCode::BadSettings).await?;
    }
    // A Plek that does not exist cannot be entered.
    owner
        .send(&ClientMsg::JoinRoom {
            room_id: RoomId(4242),
            password: None,
        })
        .await?;
    owner.expect_error(ErrorCode::RoomNotFound).await?;
    Ok(())
}

#[tokio::test]
async fn an_account_owns_at_most_ten_plekken() -> TestResult {
    let addr = server().await;
    let mut owner = player(&addr, "Verzamelaar").await?;
    // The ingerichte eerste plek counts as one.
    for i in 1..MAX_OWN_ROOMS {
        if i > 1 && (i - 1) % 5 == 0 {
            // New Plekken are rate limited: 5 per 30 seconds. Use a fresh
            // connection rather than waiting.
            owner.close().await;
            owner = reconnect(&addr, "Verzamelaar").await?;
        }
        create(&mut owner, &format!("Plek nummer {i}"), "kamertje").await?;
    }
    owner.close().await;
    let mut owner = reconnect(&addr, "Verzamelaar").await?;
    owner
        .send(&ClientMsg::CreateRoom {
            name: "Eentje te veel".into(),
            layout: "gang".into(),
        })
        .await?;
    owner.expect_error(ErrorCode::TooManyRooms).await?;
    assert_eq!(list(&mut owner, RoomTab::Mine).await?.len(), MAX_OWN_ROOMS);
    Ok(())
}

/// Logs an existing account in again.
async fn reconnect(addr: &str, name: &str) -> Result<Bot, BotError> {
    let creds = Registration {
        name: name.to_owned(),
        email: format!("{}@example.nl", name).to_lowercase(),
        password: "geheimpje".to_owned(),
        age_confirmed: true,
    };
    let (status, body) = post_json(addr, pixelplein_protocol::auth::LOGIN_PATH, &creds).await?;
    assert_eq!(status, 200, "{body}");
    let session: LoggedIn = serde_json::from_str(&body).expect("logged in");
    Bot::login_token(&format!("ws://{addr}/ws"), &session.token).await
}

#[tokio::test]
async fn the_plattegrond_lists_plekken() -> TestResult {
    let addr = server().await;
    let mut owner = player(&addr, "Eigenaar").await?;
    let mut visitor = player(&addr, "Bezoeker").await?;

    let plein = list(&mut visitor, RoomTab::Plein).await?;
    let ids: Vec<RoomId> = plein.iter().map(|r| r.id).collect();
    assert_eq!(ids, pixelplein_server::plein::BUILTIN_ROOMS);
    assert!(ids.contains(&PROEFPLEK_ID) && ids.contains(&pixelplein_protocol::KLEURVLAK_ID));
    assert!(plein.iter().all(|r| r.owner.is_none()));

    let kelder = create(&mut owner, "Kelderbar", "woonkamer").await?;
    let zolder = create(&mut owner, "Zolderkamer", "zolder").await?;
    assert!(kelder.id.0 >= 100);
    assert_eq!(kelder.owner.as_deref(), Some("Eigenaar"));
    assert_eq!((kelder.users, kelder.max_users), (0, DEFAULT_ROOM_USERS));

    // Newest first; last the ingerichte eerste plek every account gets.
    let mine = list(&mut owner, RoomTab::Mine).await?;
    assert_eq!(
        mine.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
        ["Zolderkamer", "Kelderbar", "Plek van Eigenaar"]
    );
    assert_eq!(
        &mine[..2].iter().map(|r| r.id).collect::<Vec<_>>(),
        &[zolder.id, kelder.id]
    );
    let theirs = list(&mut visitor, RoomTab::Mine).await?;
    assert_eq!(
        theirs.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
        ["Plek van Bezoeker"]
    );

    let found = list(
        &mut visitor,
        RoomTab::Search {
            query: "KELDER".into(),
        },
    )
    .await?;
    assert_eq!(found.iter().map(|r| r.id).collect::<Vec<_>>(), [kelder.id]);

    // Popular: by visitors right now.
    assert!(list(&mut visitor, RoomTab::Popular).await?.is_empty());
    owner.join(zolder.id).await?;
    visitor.join(kelder.id).await?;
    let mut third = player(&addr, "Derde").await?;
    third.join(kelder.id).await?;
    let popular = list(&mut owner, RoomTab::Popular).await?;
    let counts: Vec<(RoomId, u16)> = popular.iter().map(|r| (r.id, r.users)).collect();
    assert_eq!(counts, [(kelder.id, 2), (zolder.id, 1)]);
    Ok(())
}

#[tokio::test]
async fn only_owner_and_helpers_may_build() -> TestResult {
    let addr = server().await;
    let mut owner = player(&addr, "Eigenaar").await?;
    let mut visitor = player(&addr, "Bezoeker").await?;
    let room = create(&mut owner, "Werkplaats", "woonkamer").await?;

    let joined = owner.join(room.id).await?;
    assert!(joined.may_build);
    assert!(joined.info.is_owner);
    assert_eq!(joined.info.owner.as_deref(), Some("Eigenaar"));
    assert!(rights(&mut owner).await?.is_empty());
    place(&mut owner, "tafel", TilePos::new(3, 3)).await?;

    let joined = visitor.join(room.id).await?;
    assert!(!joined.may_build);
    assert!(!joined.info.is_owner);
    assert_eq!(joined.items.len(), 1);
    visitor
        .send(&ClientMsg::PlaceItem {
            def: "stoel".into(),
            pos: TilePos::new(5, 5),
            rot: 0,
        })
        .await?;
    visitor.expect_error(ErrorCode::NoRights).await?;
    let table = joined.items[0].id;
    visitor.send(&ClientMsg::PickupItem { id: table }).await?;
    visitor.expect_error(ErrorCode::NoRights).await?;
    // Visitors cannot change the Plek or hand out rights either.
    visitor
        .send(&ClientMsg::UpdateRoom {
            settings: settings("Overgenomen"),
        })
        .await?;
    visitor.expect_error(ErrorCode::NoRights).await?;
    visitor
        .send(&ClientMsg::GiveRights {
            name: "Bezoeker".into(),
        })
        .await?;
    visitor.expect_error(ErrorCode::NoRights).await?;

    // Rights only go to accounts that exist.
    owner
        .send(&ClientMsg::GiveRights {
            name: "Niemand".into(),
        })
        .await?;
    owner.expect_error(ErrorCode::UnknownPlayer).await?;
    owner
        .send(&ClientMsg::GiveRights {
            name: "bezoeker".into(),
        })
        .await?;
    assert_eq!(rights(&mut owner).await?, ["Bezoeker"]);
    assert!(updated(&mut visitor).await?.may_build);
    let chair = place(&mut visitor, "stoel", TilePos::new(5, 5)).await?;
    // The owner sees it too.
    owner
        .expect(WAIT, |msg| match msg {
            ServerMsg::ItemPlaced { item } if item.id == chair.id => Some(()),
            _ => None,
        })
        .await?;

    owner
        .send(&ClientMsg::TakeRights {
            name: "Bezoeker".into(),
        })
        .await?;
    assert!(rights(&mut owner).await?.is_empty());
    assert!(!updated(&mut visitor).await?.may_build);
    visitor
        .send(&ClientMsg::RotateItem { id: chair.id })
        .await?;
    visitor.expect_error(ErrorCode::NoRights).await?;
    Ok(())
}

#[tokio::test]
async fn the_door_can_be_locked_or_need_a_password() -> TestResult {
    let addr = server().await;
    let mut owner = player(&addr, "Eigenaar").await?;
    let mut helper = player(&addr, "Helper").await?;
    let mut visitor = player(&addr, "Bezoeker").await?;
    let room = create(&mut owner, "Geheime kamer", "kamertje").await?;
    owner.join(room.id).await?;
    owner
        .send(&ClientMsg::GiveRights {
            name: "Helper".into(),
        })
        .await?;
    rights(&mut owner).await?;

    // A password door needs a password.
    let mut door = settings("Geheime kamer");
    door.door = DoorMode::Password;
    owner
        .send(&ClientMsg::UpdateRoom {
            settings: door.clone(),
        })
        .await?;
    owner.expect_error(ErrorCode::BadSettings).await?;
    door.password = Some("sesam".into());
    let info = save(&mut owner, door.clone()).await?;
    assert_eq!(info.door, DoorMode::Password);
    assert!(info.is_owner);

    visitor.join(PLEIN_ID).await?;
    let err = visitor.join(room.id).await;
    assert!(
        matches!(
            &err,
            Err(BotError::Server {
                code: ErrorCode::PasswordNeeded,
                ..
            })
        ),
        "{err:?}"
    );
    let err = visitor.join_with(room.id, Some("verkeerd")).await;
    assert!(
        matches!(&err, Err(BotError::Server { code: ErrorCode::PasswordNeeded, message })
            if message.contains("klopt niet")),
        "{err:?}"
    );
    // Refused at the door, the visitor is still on the Plein.
    visitor
        .send(&ClientMsg::Chat {
            text: "nog hier".into(),
            mode: pixelplein_protocol::ChatMode::Say,
        })
        .await?;
    visitor
        .expect(WAIT, |msg| match msg {
            ServerMsg::ChatMessage { text, .. } if text == "nog hier" => Some(()),
            _ => None,
        })
        .await?;
    let joined = visitor.join_with(room.id, Some("sesam")).await?;
    assert_eq!(joined.info.door, DoorMode::Password);
    visitor.send(&ClientMsg::LeaveRoom).await?;

    // Locked: only the owner and helpers get in.
    door.door = DoorMode::Locked;
    door.password = None;
    save(&mut owner, door.clone()).await?;
    let err = visitor.join_with(room.id, Some("sesam")).await;
    assert!(
        matches!(
            &err,
            Err(BotError::Server {
                code: ErrorCode::RoomLocked,
                ..
            })
        ),
        "{err:?}"
    );
    let joined = helper.join(room.id).await?;
    assert!(joined.may_build);

    // The password stays when the door opens and closes again.
    door.door = DoorMode::Password;
    save(&mut owner, door).await?;
    visitor.join_with(room.id, Some("sesam")).await?;
    Ok(())
}

async fn guests(bot: &mut Bot) -> Result<Vec<String>, BotError> {
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::RoomGuests { names } => Some(names.clone()),
        _ => None,
    })
    .await
}

#[tokio::test]
async fn a_private_plek_lets_only_guests_in_and_stays_off_the_lists() -> TestResult {
    let addr = server().await;
    let mut owner = player(&addr, "Hutbaas").await?;
    let mut guest = player(&addr, "Gastje").await?;
    let mut stranger = player(&addr, "Vreemde").await?;
    let room = create(&mut owner, "Geheime hut", "kamertje").await?;
    owner.join(room.id).await?;
    assert_eq!(guests(&mut owner).await?, Vec::<String>::new());

    let mut door = settings("Geheime hut");
    door.door = DoorMode::Private;
    let info = save(&mut owner, door.clone()).await?;
    assert_eq!(info.door, DoorMode::Private);

    // Names must exist.
    owner
        .send(&ClientMsg::AddGuest {
            name: "Niemand".into(),
        })
        .await?;
    let err = guests(&mut owner).await;
    assert!(
        matches!(
            &err,
            Err(BotError::Server {
                code: ErrorCode::UnknownPlayer,
                ..
            })
        ),
        "{err:?}"
    );
    owner
        .send(&ClientMsg::AddGuest {
            name: "gastje".into(),
        })
        .await?;
    assert_eq!(guests(&mut owner).await?, ["Gastje"]);

    // Nobody else finds it on the Plattegrond.
    for tab in [
        RoomTab::Popular,
        RoomTab::Search {
            query: "Geheime".into(),
        },
    ] {
        let rooms = list(&mut stranger, tab.clone()).await?;
        assert!(rooms.iter().all(|r| r.id != room.id), "{tab:?}: {rooms:?}");
    }
    // The guest finds it under Mijn plekken; the owner too.
    let mine = list(&mut guest, RoomTab::Mine).await?;
    assert!(mine.iter().any(|r| r.id == room.id), "{mine:?}");
    let mine = list(&mut owner, RoomTab::Mine).await?;
    assert!(mine.iter().any(|r| r.id == room.id), "{mine:?}");
    let theirs = list(&mut stranger, RoomTab::Mine).await?;
    assert!(theirs.iter().all(|r| r.id != room.id), "{theirs:?}");

    // The stranger is refused, even with ringing; the guest walks in.
    let err = stranger.join(room.id).await;
    assert!(
        matches!(
            &err,
            Err(BotError::Server {
                code: ErrorCode::RoomPrivate,
                ..
            })
        ),
        "{err:?}"
    );
    stranger
        .send(&ClientMsg::RingBell { room_id: room.id })
        .await?;
    let rang = guests(&mut stranger).await;
    assert!(
        matches!(
            &rang,
            Err(BotError::Server {
                code: ErrorCode::RoomPrivate,
                ..
            })
        ),
        "{rang:?}"
    );
    let joined = guest.join(room.id).await?;
    assert!(!joined.may_build, "a guest does not build");
    guest.send(&ClientMsg::LeaveRoom).await?;

    // The owner changes settings at most five times in two seconds.
    tokio::time::sleep(Duration::from_millis(2100)).await;

    // A guest also skips a locked door, where others must ring.
    door.door = DoorMode::Locked;
    save(&mut owner, door.clone()).await?;
    guest.join(room.id).await?;
    guest.send(&ClientMsg::LeaveRoom).await?;
    let err = stranger.join(room.id).await;
    assert!(
        matches!(
            &err,
            Err(BotError::Server {
                code: ErrorCode::RoomLocked,
                ..
            })
        ),
        "{err:?}"
    );

    // Off the list, the private door is shut for them too.
    door.door = DoorMode::Private;
    save(&mut owner, door).await?;
    owner
        .send(&ClientMsg::RemoveGuest {
            name: "Gastje".into(),
        })
        .await?;
    assert!(guests(&mut owner).await?.is_empty());
    let err = guest.join(room.id).await;
    assert!(
        matches!(
            &err,
            Err(BotError::Server {
                code: ErrorCode::RoomPrivate,
                ..
            })
        ),
        "{err:?}"
    );
    Ok(())
}

#[tokio::test]
async fn a_full_plek_refuses_visitors() -> TestResult {
    let addr = server().await;
    let mut owner = player(&addr, "Eigenaar").await?;
    let mut first = player(&addr, "Eerste").await?;
    let mut second = player(&addr, "Tweede").await?;
    let room = create(&mut owner, "Klein hokje", "kamertje").await?;
    owner.join(room.id).await?;
    let mut small = settings("Klein hokje");
    small.max_users = 2;
    small.wall = 4;
    small.floor = 2;
    let info = save(&mut owner, small).await?;
    assert_eq!((info.max_users, info.wall, info.floor), (2, 4, 2));

    first.join(room.id).await?;
    let err = second.join(room.id).await;
    assert!(
        matches!(
            &err,
            Err(BotError::Server {
                code: ErrorCode::RoomFull,
                ..
            })
        ),
        "{err:?}"
    );
    first.send(&ClientMsg::LeaveRoom).await?;
    // Leaving is handled by the Plek's actor; try until there is room.
    let mut joined = None;
    for _ in 0..20 {
        match second.join(room.id).await {
            Ok(room) => {
                joined = Some(room);
                break;
            }
            Err(BotError::Server {
                code: ErrorCode::RoomFull,
                ..
            }) => tokio::time::sleep(Duration::from_millis(50)).await,
            Err(err) => return Err(err),
        }
    }
    assert!(joined.is_some(), "second visitor never got in");
    Ok(())
}

#[tokio::test]
async fn plekken_and_their_spul_survive_a_restart() -> TestResult {
    let path = std::env::temp_dir().join(format!("pixelplein-plekken-{}.db", std::process::id()));
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
    }
    let url = format!("sqlite://{}", path.display());

    let db = Db::open(&url).await.expect("open");
    let addr = start(db.clone()).await;
    let mut owner = player(&addr, "Blijver").await?;
    let room = create(&mut owner, "Blijfplek", "binnenplaats").await?;
    owner.join(room.id).await?;
    let table = place(&mut owner, "tafel", TilePos::new(2, 2)).await?;
    let plant = place(&mut owner, "plant", TilePos::new(2, 2)).await?;
    assert!(plant.z > 0, "the plant stands on the table");
    let gone = place(&mut owner, "kruk", TilePos::new(8, 6)).await?;
    let chair = place(&mut owner, "stoel", TilePos::new(9, 1)).await?;
    owner
        .send(&ClientMsg::MoveItem {
            id: chair.id,
            pos: TilePos::new(9, 6),
            rot: 4,
        })
        .await?;
    owner
        .expect(WAIT, |msg| match msg {
            ServerMsg::ItemMoved { item } if item.id == chair.id => Some(()),
            _ => None,
        })
        .await?;
    owner.send(&ClientMsg::PickupItem { id: gone.id }).await?;
    owner
        .expect(WAIT, |msg| match msg {
            ServerMsg::ItemRemoved { id } if *id == gone.id => Some(()),
            _ => None,
        })
        .await?;
    let mut kept = settings("Blijvende plek");
    kept.description = "Komt na een herstart terug".into();
    kept.wall = 3;
    save(&mut owner, kept).await?;
    owner.close().await;
    db.close().await;

    // A new server on the same file.
    let addr = start(Db::open(&url).await.expect("open again")).await;
    let mut owner = reconnect(&addr, "Blijver").await?;
    let joined = owner.join(room.id).await?;
    assert_eq!(joined.info.name, "Blijvende plek");
    assert_eq!(joined.info.description, "Komt na een herstart terug");
    assert_eq!(joined.info.wall, 3);
    assert!(joined.info.is_owner);
    let mut items: Vec<(ItemId, String, TilePos, i16, u8)> = joined
        .items
        .iter()
        .map(|i| (i.id, i.def.clone(), i.pos, i.z, i.rot))
        .collect();
    items.sort();
    let mut expected = vec![
        (table.id, "tafel".to_owned(), table.pos, table.z, 0),
        (plant.id, "plant".to_owned(), plant.pos, plant.z, 0),
        (chair.id, "stoel".to_owned(), TilePos::new(9, 6), 0, 4),
    ];
    expected.sort();
    assert_eq!(items, expected);
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
    }
    Ok(())
}

#[tokio::test]
async fn the_owner_picks_everything_up_at_once() -> TestResult {
    let addr = server().await;
    let mut owner = player(&addr, "Opruimer").await?;
    let mut helper = player(&addr, "Helper").await?;
    let room = create(&mut owner, "Rommelplek", "woonkamer").await?;
    owner.join(room.id).await?;
    assert!(rights(&mut owner).await?.is_empty());
    helper.join(room.id).await?;
    owner
        .send(&ClientMsg::GiveRights {
            name: "Helper".into(),
        })
        .await?;
    assert_eq!(rights(&mut owner).await?, ["Helper"]);
    let table = place(&mut owner, "tafel", TilePos::new(2, 2)).await?;
    let plant = place(&mut owner, "plant", TilePos::new(2, 2)).await?;
    assert!(plant.z > 0, "the plant stands on the table");
    assert!(updated(&mut helper).await?.may_build);
    let chair = place(&mut helper, "stoel", TilePos::new(5, 5)).await?;

    // Helpers pick up one by one, not all at once.
    helper.send(&ClientMsg::PickupAll).await?;
    helper.expect_error(ErrorCode::NoRights).await?;

    owner.send(&ClientMsg::PickupAll).await?;
    let mut gone = Vec::new();
    while gone.len() < 3 {
        let id = owner
            .expect(WAIT, |msg| match msg {
                ServerMsg::ItemRemoved { id } => Some(*id),
                _ => None,
            })
            .await?;
        gone.push(id);
    }
    // The top of the stack first.
    assert_eq!(gone.iter().position(|&id| id == plant.id), Some(0));
    gone.sort();
    let mut all = vec![table.id, plant.id, chair.id];
    all.sort();
    assert_eq!(gone, all);
    // The chair goes back to the helper who put it there.
    helper
        .expect(WAIT, |msg| match msg {
            ServerMsg::RugzakAdded { item } if item.id == chair.id => Some(()),
            _ => None,
        })
        .await?;
    let joined = owner.join(room.id).await?;
    assert!(joined.items.is_empty());
    Ok(())
}

#[tokio::test]
async fn the_owner_draws_the_floor_plan() -> TestResult {
    let addr = server().await;
    let mut owner = player(&addr, "Tekenaar").await?;
    let mut visitor = player(&addr, "Kijker").await?;
    let room = create(&mut owner, "Tekenhok", "tekenvel").await?;
    let joined = owner.join(room.id).await?;
    assert_eq!(joined.layout.door(), TilePos::new(0, 2));
    let table = place(&mut owner, "tafel", TilePos::new(2, 1)).await?;
    let chair = place(&mut owner, "stoel", TilePos::new(4, 1)).await?;
    visitor.join(room.id).await?;
    let me = visitor.avatar().expect("visitor's avatar");
    let corner = TilePos::new(4, 3);
    visitor.send(&ClientMsg::WalkTo { pos: corner }).await?;
    visitor
        .expect(WAIT, |msg| match msg {
            ServerMsg::AvatarMoves { moves } => moves
                .iter()
                .any(|s| s.id == me && s.pos == corner)
                .then_some(()),
            _ => None,
        })
        .await?;

    // Only the owner draws, and only a plan that works.
    visitor
        .send(&ClientMsg::SaveLayout {
            layout: "d000\n0000".into(),
        })
        .await?;
    visitor.expect_error(ErrorCode::NoRights).await?;
    owner
        .send(&ClientMsg::SaveLayout {
            layout: "d00d\n0000".into(),
        })
        .await?;
    let why = owner.expect_error(ErrorCode::BadSettings).await?;
    assert_eq!(why, Tekst::PlattegrondEenDeur.tekst());

    // Column 4 goes and the table's tiles go up one level.
    let plan = "xxxx\nx011\nd011\nx000\n";
    owner
        .send(&ClientMsg::SaveLayout {
            layout: plan.into(),
        })
        .await?;
    let seen = owner.arrival().await?;
    assert_eq!(seen.layout.to_text(), plan);
    assert_eq!(seen.avatars.len(), 2);
    let items: Vec<(ItemId, i16)> = seen.items.iter().map(|i| (i.id, i.z)).collect();
    assert_eq!(
        items,
        [(table.id, 2)],
        "the table stands higher, the chair is gone"
    );
    let back = owner
        .expect(WAIT, |msg| match msg {
            ServerMsg::RugzakAdded { item } => Some(item.clone()),
            _ => None,
        })
        .await?;
    assert_eq!((back.id, back.def.as_str()), (chair.id, "stoel"));
    let notice = owner
        .expect(WAIT, |msg| match msg {
            ServerMsg::Notice { text } => Some(text.clone()),
            _ => None,
        })
        .await?;
    assert_eq!(notice, tekst!(PlattegrondBewaardSpulTerug, n = 1));

    let seen = visitor.arrival().await?;
    let mine = seen
        .avatars
        .iter()
        .find(|a| a.id == me)
        .expect("still here");
    assert_eq!(
        mine.pos,
        TilePos::new(0, 2),
        "its tile is gone: to the door"
    );
    let notice = visitor
        .expect(WAIT, |msg| match msg {
            ServerMsg::Notice { text } => Some(text.clone()),
            _ => None,
        })
        .await?;
    assert_eq!(notice, Tekst::PlattegrondVeranderd.tekst());

    // The plan and the new height of the table stay after the plek stops.
    owner.join(PLEIN_ID).await?;
    visitor.join(PLEIN_ID).await?;
    tokio::time::sleep(Duration::from_millis(800)).await;
    let again = owner.join(room.id).await?;
    assert_eq!(again.layout.to_text(), plan);
    let items: Vec<(ItemId, i16)> = again.items.iter().map(|i| (i.id, i.z)).collect();
    assert_eq!(items, [(table.id, 2)]);
    owner.send(&ClientMsg::ListRugzak).await?;
    let rugzak = owner
        .expect(WAIT, |msg| match msg {
            ServerMsg::Rugzak { items } => Some(items.clone()),
            _ => None,
        })
        .await?;
    assert!(rugzak.iter().any(|i| i.id == chair.id));

    // A loose part, only to be reached by teleport plate, is fine, and
    // it is still there when the plek starts again.
    let islands = "xxxx\nx011\nd011\nx000\nxxxx\nx00x\n";
    owner
        .send(&ClientMsg::SaveLayout {
            layout: islands.into(),
        })
        .await?;
    let seen = owner.arrival().await?;
    assert_eq!(seen.layout.to_text(), islands);
    assert!(!seen.layout.all_reachable());
    owner.join(PLEIN_ID).await?;
    tokio::time::sleep(Duration::from_millis(800)).await;
    let again = owner.join(room.id).await?;
    assert_eq!(again.layout.to_text(), islands);

    // Pixelplein's own Plekken cannot be redrawn.
    owner.join(PLEIN_ID).await?;
    owner
        .send(&ClientMsg::SaveLayout {
            layout: plan.into(),
        })
        .await?;
    owner.expect_error(ErrorCode::NoRights).await?;
    Ok(())
}

#[tokio::test]
async fn een_nieuwe_speler_heeft_meteen_een_ingerichte_plek() -> TestResult {
    use pixelplein_server::startplek::STARTPLEK_SPUL;

    let addr = server().await;
    let mut noor = player(&addr, "Noor").await?;
    let mine = list(&mut noor, RoomTab::Mine).await?;
    assert_eq!(mine.len(), 1, "{mine:?}");
    assert_eq!(mine[0].name, "Plek van Noor");
    assert_eq!(mine[0].owner.as_deref(), Some("Noor"));

    let joined = noor.join(mine[0].id).await?;
    assert!(joined.info.is_owner && joined.may_build);
    let mut defs: Vec<&str> = joined.items.iter().map(|i| i.def.as_str()).collect();
    defs.sort_unstable();
    let mut expected: Vec<&str> = STARTPLEK_SPUL.iter().map(|(d, _, _)| *d).collect();
    expected.sort_unstable();
    assert_eq!(defs, expected);

    // Het spul is van Noor zelf: oppakken zet het in haar rugzak.
    let lamp = joined
        .items
        .iter()
        .find(|i| i.def == "lamp")
        .expect("lamp")
        .id;
    noor.send(&ClientMsg::PickupItem { id: lamp }).await?;
    let back = noor
        .expect(WAIT, |msg| match msg {
            ServerMsg::RugzakAdded { item } => Some(item.clone()),
            _ => None,
        })
        .await?;
    assert_eq!((back.id, back.def.as_str()), (lamp, "lamp"));
    Ok(())
}

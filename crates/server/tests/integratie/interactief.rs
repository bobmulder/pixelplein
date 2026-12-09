//! Integration tests for spul you can use (M13): the lamp, the dice,
//! teleport plates between Plekken and the deurmat, and that their state
//! is still there after a restart.

use std::net::SocketAddr;
use std::time::Duration;

use pixelplein_bot::{Bot, BotError, JoinedRoom, post_json};
use pixelplein_protocol::auth::{LoggedIn, REGISTER_PATH, Registration};
use pixelplein_protocol::rooms::DEFAULT_ROOM_USERS;
use pixelplein_protocol::{
    AvatarId, ClientMsg, DICE_ROLLING, DoorMode, ErrorCode, GestureKind, ItemId, ItemState, RoomId,
    RoomSettings, RoomSummary, ServerMsg, Snack, TilePos,
};
use pixelplein_server::plein::{
    BUILTIN_TELEPORT, CAFE_ID, PLEIN_ID, PLEIN_TELEPORT_AT, PROEFPLEK_ID, PROEFPLEK_TELEPORT_AT,
    PUBLIC_PLEKKEN,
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

async fn server() -> String {
    start(Db::memory().await.expect("database")).await
}

async fn guest(addr: &str, name: &str) -> Result<Bot, BotError> {
    Bot::login(&format!("ws://{addr}/ws"), name).await
}

/// Registers an account (or logs in to it) and connects a bot.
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

async fn changed(bot: &mut Bot, id: ItemId) -> Result<u8, BotError> {
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::ItemChanged { id: i, state } if *i == id => Some(*state),
        _ => None,
    })
    .await
}

/// What avatar `who` holds now, from the next message about it.
async fn held(bot: &mut Bot, who: AvatarId) -> Result<Option<Snack>, BotError> {
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::AvatarHolds { id, snack } if *id == who => Some(*snack),
        _ => None,
    })
    .await
}

async fn use_item(bot: &mut Bot, id: ItemId) -> TestResult {
    bot.send(&ClientMsg::UseItem { id }).await
}

/// Where the bot's own avatar stands in the Plek it just entered.
fn own_pos(bot: &Bot, joined: &JoinedRoom) -> Option<TilePos> {
    let me = bot.avatar()?;
    joined.avatars.iter().find(|a| a.id == me).map(|a| a.pos)
}

fn find(joined: &JoinedRoom, def: &str) -> ItemState {
    joined
        .items
        .iter()
        .find(|i| i.def == def)
        .cloned()
        .unwrap_or_else(|| panic!("no {def} in {:?}", joined.id))
}

#[tokio::test]
async fn the_lamp_switches_and_the_dice_rolls_for_everyone() -> TestResult {
    let addr = server().await;
    let mut a = guest(&addr, "Lampje").await?;
    let joined = a.join(PROEFPLEK_ID).await?;
    let mut b = guest(&addr, "Kijker").await?;
    b.join(PROEFPLEK_ID).await?;
    let lamp = find(&joined, "lamp");
    assert_eq!(lamp.state, 0, "the lamp starts off");

    use_item(&mut a, lamp.id).await?;
    assert_eq!(changed(&mut b, lamp.id).await?, 1);
    assert_eq!(changed(&mut a, lamp.id).await?, 1);
    use_item(&mut b, lamp.id).await?;
    assert_eq!(changed(&mut a, lamp.id).await?, 0);

    let dice = find(&joined, "dobbelsteen");
    use_item(&mut a, dice.id).await?;
    assert_eq!(changed(&mut b, dice.id).await?, DICE_ROLLING);
    let mut rolled = changed(&mut b, dice.id).await?;
    assert!((1..=6).contains(&rolled), "rolled {rolled}");
    // Every throw shows another number.
    for _ in 0..6 {
        tokio::time::sleep(Duration::from_millis(250)).await;
        use_item(&mut a, dice.id).await?;
        assert_eq!(changed(&mut b, dice.id).await?, DICE_ROLLING);
        let next = changed(&mut b, dice.id).await?;
        assert!(
            (1..=6).contains(&next) && next != rolled,
            "{rolled} then {next}"
        );
        rolled = next;
    }

    // A plant does nothing; an unknown id is refused too.
    let plant = find(&joined, "plant");
    use_item(&mut a, plant.id).await?;
    a.expect_error(ErrorCode::CannotUse).await?;
    use_item(&mut a, ItemId(999_999)).await?;
    a.expect_error(ErrorCode::BadPlacement).await?;
    Ok(())
}

#[tokio::test]
async fn a_jukebox_goes_round_its_songs_and_a_piano_never_stops() -> TestResult {
    let addr = server().await;
    let mut owner = player(&addr, "Muzikant", REGISTER_PATH).await?;
    let room = create(&mut owner, "Muziekkamer", "woonkamer").await?;
    owner.join(room.id).await?;
    let jukebox = place(&mut owner, "jukebox", TilePos::new(2, 2)).await?;
    let mut states = Vec::new();
    for _ in 0..5 {
        tokio::time::sleep(Duration::from_millis(250)).await;
        use_item(&mut owner, jukebox.id).await?;
        states.push(changed(&mut owner, jukebox.id).await?);
    }
    assert_eq!(states, [1, 2, 3, 4, 0], "four songs, then off");
    tokio::time::sleep(Duration::from_millis(250)).await;
    let piano = place(&mut owner, "piano", TilePos::new(4, 4)).await?;
    let mut states = Vec::new();
    for _ in 0..5 {
        tokio::time::sleep(Duration::from_millis(250)).await;
        use_item(&mut owner, piano.id).await?;
        states.push(changed(&mut owner, piano.id).await?);
    }
    assert_eq!(states, [1, 2, 3, 4, 1], "another tune every time");
    Ok(())
}

#[tokio::test]
async fn a_fridge_gives_something_to_hold_that_newcomers_see_too() -> TestResult {
    let addr = server().await;
    let mut owner = player(&addr, "Smulpaap", REGISTER_PATH).await?;
    let room = create(&mut owner, "Keuken", "woonkamer").await?;
    owner.join(room.id).await?;
    let me = owner.avatar().expect("an avatar");
    let fridge = place(&mut owner, "koelkast", TilePos::new(2, 2)).await?;
    tokio::time::sleep(Duration::from_millis(250)).await;
    use_item(&mut owner, fridge.id).await?;
    let first = held(&mut owner, me).await?.expect("something to hold");
    assert_eq!(changed(&mut owner, fridge.id).await?, 1, "the door opens");
    assert_eq!(changed(&mut owner, fridge.id).await?, 0, "and shuts again");
    tokio::time::sleep(Duration::from_millis(250)).await;
    use_item(&mut owner, fridge.id).await?;
    let second = held(&mut owner, me).await?.expect("something else");
    assert_ne!(first, second, "another snack each time");

    let mut guest = player(&addr, "Binnenloper", REGISTER_PATH).await?;
    guest.join(room.id).await?;
    assert_eq!(
        held(&mut guest, me).await?,
        Some(second),
        "a newcomer sees it"
    );
    Ok(())
}

#[tokio::test]
async fn the_plein_and_the_proefplek_are_joined_by_a_teleport() -> TestResult {
    let addr = server().await;
    let mut bot = guest(&addr, "Reiziger").await?;
    let mut watcher = guest(&addr, "Wachter").await?;
    watcher.join(PROEFPLEK_ID).await?;
    bot.join(PLEIN_ID).await?;

    // Not on the plate yet: the avatar walks there first.
    use_item(&mut bot, ItemId(BUILTIN_TELEPORT)).await?;
    let there = bot.arrival().await?;
    assert_eq!(there.id, PROEFPLEK_ID);
    assert_eq!(own_pos(&bot, &there), Some(PROEFPLEK_TELEPORT_AT));
    watcher
        .expect(WAIT, |msg| match msg {
            ServerMsg::AvatarJoined { avatar } if avatar.name == "Reiziger" => Some(avatar.pos),
            _ => None,
        })
        .await
        .map(|pos| assert_eq!(pos, PROEFPLEK_TELEPORT_AT))?;

    // Standing on it: straight back.
    use_item(&mut bot, ItemId(BUILTIN_TELEPORT)).await?;
    let back = bot.arrival().await?;
    assert_eq!(back.id, PLEIN_ID);
    assert_eq!(own_pos(&bot, &back), Some(PLEIN_TELEPORT_AT));
    Ok(())
}

#[tokio::test]
async fn plates_of_one_owner_pair_up_and_a_closed_door_keeps_you_home() -> TestResult {
    let addr = server().await;
    let mut owner = player(&addr, "Eigenaar", REGISTER_PATH).await?;
    let a = create(&mut owner, "Kamer A", "kamertje").await?;
    let b = create(&mut owner, "Kamer B", "gang").await?;
    owner.join(a.id).await?;
    let plate_a = place(&mut owner, "teleportplaat", TilePos::new(3, 3)).await?;
    // Alone, a plate goes nowhere.
    use_item(&mut owner, plate_a.id).await?;
    owner.expect_error(ErrorCode::CannotUse).await?;
    owner.join(b.id).await?;
    let plate_b = place(&mut owner, "teleportplaat", TilePos::new(5, 2)).await?;

    let mut visitor = guest(&addr, "Bezoeker").await?;
    visitor.join(a.id).await?;
    use_item(&mut visitor, plate_a.id).await?;
    let joined = visitor.arrival().await?;
    assert_eq!(joined.id, b.id);
    assert_eq!(own_pos(&visitor, &joined), Some(plate_b.pos));

    // The owner locks B; the visitor goes back to A and tries again.
    owner
        .send(&ClientMsg::UpdateRoom {
            settings: RoomSettings {
                name: "Kamer B".into(),
                description: String::new(),
                door: DoorMode::Locked,
                password: None,
                max_users: DEFAULT_ROOM_USERS,
                wall: 0,
                floor: 0,
                ..RoomSettings::default()
            },
        })
        .await?;
    owner
        .expect(WAIT, |msg| match msg {
            ServerMsg::RoomUpdated { room } if room.door == DoorMode::Locked => Some(()),
            _ => None,
        })
        .await?;
    use_item(&mut visitor, plate_b.id).await?;
    let joined = visitor.arrival().await?;
    assert_eq!(joined.id, a.id, "A is still open");
    use_item(&mut visitor, plate_a.id).await?;
    let text = visitor.expect_error(ErrorCode::RoomLocked).await?;
    assert_eq!(text, "De deur aan de andere kant is op slot.");
    // Still in A: chatting there works.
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
    Ok(())
}

#[tokio::test]
async fn a_deurmat_takes_you_where_it_points() -> TestResult {
    let addr = server().await;
    let mut owner = player(&addr, "Matman", REGISTER_PATH).await?;
    let room = create(&mut owner, "Halletje", "kamertje").await?;
    owner.join(room.id).await?;
    let mat = place(&mut owner, "deurmat", TilePos::new(2, 2)).await?;
    let lamp = place(&mut owner, "lamp", TilePos::new(5, 5)).await?;

    let mut visitor = guest(&addr, "Stapper").await?;
    visitor.join(room.id).await?;
    visitor
        .send(&ClientMsg::SetItemTarget {
            id: mat.id,
            room_id: PLEIN_ID,
        })
        .await?;
    visitor.expect_error(ErrorCode::NoRights).await?;
    for (id, target, code) in [
        (mat.id, RoomId(424_242), ErrorCode::RoomNotFound),
        (lamp.id, PLEIN_ID, ErrorCode::CannotUse),
        (mat.id, room.id, ErrorCode::BadSettings),
    ] {
        owner
            .send(&ClientMsg::SetItemTarget {
                id,
                room_id: target,
            })
            .await?;
        owner.expect_error(code).await?;
    }
    owner
        .send(&ClientMsg::SetItemTarget {
            id: mat.id,
            room_id: PLEIN_ID,
        })
        .await?;
    let moved = visitor
        .expect(WAIT, |msg| match msg {
            ServerMsg::ItemMoved { item } if item.id == mat.id => Some(item.clone()),
            _ => None,
        })
        .await?;
    assert_eq!(moved.target, Some(PLEIN_ID));

    // Stepping on it is enough.
    visitor.send(&ClientMsg::WalkTo { pos: mat.pos }).await?;
    let joined = visitor.arrival().await?;
    assert_eq!(joined.id, PLEIN_ID);
    Ok(())
}

#[tokio::test]
async fn the_pleinplekken_are_furnished_and_their_mats_lead_to_the_plein() -> TestResult {
    let addr = server().await;
    let mut bot = guest(&addr, "Wandelaar").await?;
    for plek in &PUBLIC_PLEKKEN {
        let joined = bot.join(plek.id).await?;
        assert_eq!(joined.info.name, plek.name);
        assert!(!joined.may_build, "nobody builds in {}", plek.name);
        assert_eq!(
            joined.items.len(),
            plek.spul.len() + plek.mats.len(),
            "all spul of {} is there",
            plek.name
        );
    }

    // From the Plein, the deurmat to the café; from the café, back.
    let plein = bot.join(PLEIN_ID).await?;
    let to_cafe = plein
        .items
        .iter()
        .find(|i| i.def == "deurmat" && i.target == Some(CAFE_ID))
        .expect("a mat to the café")
        .pos;
    bot.send(&ClientMsg::WalkTo { pos: to_cafe }).await?;
    let cafe = bot.arrival().await?;
    assert_eq!(cafe.id, CAFE_ID);
    let home = cafe
        .items
        .iter()
        .find(|i| i.def == "deurmat" && i.target == Some(PLEIN_ID))
        .expect("a mat to the Plein")
        .pos;
    bot.send(&ClientMsg::WalkTo { pos: home }).await?;
    assert_eq!(bot.arrival().await?.id, PLEIN_ID);
    Ok(())
}

#[tokio::test]
async fn states_and_destinations_survive_a_restart() -> TestResult {
    let path =
        std::env::temp_dir().join(format!("pixelplein-interactief-{}.db", std::process::id()));
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
    }
    let url = format!("sqlite://{}", path.display());

    let db = Db::open(&url).await.expect("open");
    let addr = start(db.clone()).await;
    let mut owner = player(&addr, "Bewaarder", REGISTER_PATH).await?;
    let room = create(&mut owner, "Lichtplek", "kamertje").await?;
    owner.join(room.id).await?;
    let lamp = place(&mut owner, "lamp", TilePos::new(4, 4)).await?;
    let mat = place(&mut owner, "deurmat", TilePos::new(2, 2)).await?;
    use_item(&mut owner, lamp.id).await?;
    assert_eq!(changed(&mut owner, lamp.id).await?, 1);
    owner
        .send(&ClientMsg::SetItemTarget {
            id: mat.id,
            room_id: PROEFPLEK_ID,
        })
        .await?;
    owner
        .expect(WAIT, |msg| match msg {
            ServerMsg::ItemMoved { item } if item.id == mat.id => Some(()),
            _ => None,
        })
        .await?;
    owner.close().await;
    db.close().await;

    let addr = start(Db::open(&url).await.expect("open again")).await;
    let mut owner = player(&addr, "Bewaarder", pixelplein_protocol::auth::LOGIN_PATH).await?;
    let joined = owner.join(room.id).await?;
    let lamp = joined.items.iter().find(|i| i.id == lamp.id).expect("lamp");
    assert_eq!(lamp.state, 1, "the lamp is still on");
    let mat = joined.items.iter().find(|i| i.id == mat.id).expect("mat");
    assert_eq!(mat.target, Some(PROEFPLEK_ID));
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
    }
    Ok(())
}

#[tokio::test]
async fn two_plates_in_one_plek_hop_you_across() -> TestResult {
    let addr = server().await;
    let mut owner = player(&addr, "Hopper", REGISTER_PATH).await?;
    let room = create(&mut owner, "Hopkamer", "kamertje").await?;
    owner.join(room.id).await?;
    let a = place(&mut owner, "teleportplaat", TilePos::new(2, 2)).await?;
    let b = place(&mut owner, "teleportplaat", TilePos::new(5, 5)).await?;
    let me = owner.avatar().expect("avatar");
    use_item(&mut owner, a.id).await?;
    let pos = owner
        .expect(WAIT, |msg| match msg {
            ServerMsg::AvatarJoined { avatar } if avatar.id == me => Some(avatar.pos),
            _ => None,
        })
        .await?;
    assert_eq!(pos, b.pos);
    Ok(())
}

/// Uses `def` from across the room: the avatar walks up to it, turns to
/// it and makes `kind`, and the item runs through `states`.
async fn hit_from_afar(def: &str, kind: GestureKind, states: [u8; 4]) -> TestResult {
    let addr = server().await;
    let mut owner = player(&addr, &format!("Sporter{}", states[2]), REGISTER_PATH).await?;
    let room = create(&mut owner, "Sportzaal", "woonkamer").await?;
    let joined = owner.join(room.id).await?;
    let me = owner.avatar().expect("an avatar");
    let start = own_pos(&owner, &joined).expect("a place");
    let target = TilePos::new(4, 4);
    let item = place(&mut owner, def, target).await?;
    tokio::time::sleep(Duration::from_millis(250)).await;
    use_item(&mut owner, item.id).await?;
    let mut at = start;
    let mut faced = None;
    owner
        .expect(WAIT, |msg| match msg {
            ServerMsg::AvatarMoves { moves } => {
                for step in moves.iter().filter(|s| s.id == me) {
                    at = step.pos;
                    faced = Some(step.dir);
                }
                None
            }
            ServerMsg::AvatarGesture { id, kind: Some(k) } if *id == me && *k == kind => Some(()),
            _ => None,
        })
        .await?;
    assert_ne!(at, start, "it walked up");
    assert!(
        (at.x - target.x).abs() <= 1 && (at.y - target.y).abs() <= 1 && at != target,
        "{at:?} is next to {target:?}"
    );
    let dx = (target.x - at.x).signum();
    let dy = (target.y - at.y).signum();
    let towards = match (dx, dy) {
        (1, 1) => pixelplein_protocol::Direction::South,
        (1, 0) => pixelplein_protocol::Direction::SouthEast,
        (1, -1) => pixelplein_protocol::Direction::East,
        (0, -1) => pixelplein_protocol::Direction::NorthEast,
        (-1, -1) => pixelplein_protocol::Direction::North,
        (-1, 0) => pixelplein_protocol::Direction::NorthWest,
        (-1, 1) => pixelplein_protocol::Direction::West,
        _ => pixelplein_protocol::Direction::SouthWest,
    };
    assert_eq!(faced, Some(towards), "it turned to the {def}");
    let mut seen = Vec::new();
    for _ in 0..4 {
        seen.push(changed(&mut owner, item.id).await?);
    }
    assert_eq!(seen, states);

    // Standing next to it now: once more, at once and without walking.
    tokio::time::sleep(Duration::from_millis(250)).await;
    use_item(&mut owner, item.id).await?;
    owner
        .expect(WAIT, |msg| match msg {
            ServerMsg::AvatarGesture { id, kind: Some(k) } if *id == me && *k == kind => Some(()),
            _ => None,
        })
        .await?;
    assert_eq!(changed(&mut owner, item.id).await?, states[0]);
    Ok(())
}

#[tokio::test]
async fn the_avatar_walks_to_the_hoop_and_throws_the_ball_through_it() -> TestResult {
    hit_from_afar("basketbalpaal", GestureKind::Throw, [1, 2, 3, 0]).await
}

#[tokio::test]
async fn the_avatar_walks_to_the_punching_bag_and_it_swings() -> TestResult {
    hit_from_afar("boksbal", GestureKind::Punch, [1, 2, 1, 0]).await
}

#[tokio::test]
async fn the_pedals_turn_while_someone_sits_on_the_hometrainer() -> TestResult {
    let addr = server().await;
    let mut owner = player(&addr, "Fietser", REGISTER_PATH).await?;
    let room = create(&mut owner, "Fitness", "woonkamer").await?;
    let joined = owner.join(room.id).await?;
    let me = owner.avatar().expect("an avatar");
    let start = own_pos(&owner, &joined).expect("a place");
    let bike = place(&mut owner, "hometrainer", TilePos::new(4, 4)).await?;
    owner.send(&ClientMsg::WalkTo { pos: bike.pos }).await?;
    owner
        .expect(WAIT, |msg| match msg {
            ServerMsg::AvatarGesture {
                id,
                kind: Some(GestureKind::Sit),
            } if *id == me => Some(()),
            _ => None,
        })
        .await?;
    let mut seen = Vec::new();
    for _ in 0..4 {
        seen.push(changed(&mut owner, bike.id).await?);
    }
    assert_eq!(seen, [1, 2, 1, 2], "round and round");

    // Getting off stops the pedals.
    owner.send(&ClientMsg::WalkTo { pos: start }).await?;
    let mut last = 1;
    while last != 0 {
        last = changed(&mut owner, bike.id).await?;
    }
    Ok(())
}

/// Uses `def` (placed at (4, 4), facing `y + 1`) from wherever the avatar
/// came in: it walks up to the tile in front first, and only there does
/// the spul change.
async fn walk_up_and_use(def: &str, name: &str) -> Result<(), BotError> {
    let addr = server().await;
    let mut owner = player(&addr, name, REGISTER_PATH).await?;
    let room = create(&mut owner, "Loopkamer", "woonkamer").await?;
    let joined = owner.join(room.id).await?;
    let me = owner.avatar().expect("an avatar");
    let start = own_pos(&owner, &joined).expect("a place");
    let target = TilePos::new(4, 4);
    assert!(
        (start.x - target.x).abs() > 1 || (start.y - target.y).abs() > 1,
        "the avatar starts away from it"
    );
    let item = place(&mut owner, def, target).await?;
    tokio::time::sleep(Duration::from_millis(250)).await;
    use_item(&mut owner, item.id).await?;
    let mut at = start;
    owner
        .expect(WAIT, |msg| match msg {
            ServerMsg::AvatarMoves { moves } => {
                for step in moves.iter().filter(|s| s.id == me) {
                    at = step.pos;
                }
                None
            }
            ServerMsg::ItemChanged { id, .. } if *id == item.id => Some(()),
            ServerMsg::AvatarHolds { id, .. } if *id == me => Some(()),
            _ => None,
        })
        .await?;
    assert_eq!(
        at,
        TilePos::new(4, 5),
        "the {def} is used only from right in front of it"
    );
    Ok(())
}

#[tokio::test]
async fn the_fridge_is_only_opened_from_in_front_of_it() -> TestResult {
    walk_up_and_use("koelkast", "Loper1").await
}

#[tokio::test]
async fn a_lamp_is_switched_by_walking_up_to_it() -> TestResult {
    walk_up_and_use("lamp", "Loper2").await
}

#[tokio::test]
async fn the_jukebox_plays_once_you_stand_at_it() -> TestResult {
    walk_up_and_use("jukebox", "Loper3").await
}

#[tokio::test]
async fn a_lamp_does_not_switch_while_you_walk_away() -> TestResult {
    let addr = server().await;
    let mut owner = player(&addr, "Wegloper", REGISTER_PATH).await?;
    let room = create(&mut owner, "Wegkamer", "woonkamer").await?;
    let joined = owner.join(room.id).await?;
    let start = own_pos(&owner, &joined).expect("a place");
    let lamp = place(&mut owner, "lamp", TilePos::new(4, 4)).await?;
    tokio::time::sleep(Duration::from_millis(250)).await;
    use_item(&mut owner, lamp.id).await?;
    // Changing your mind on the way: the lamp stays off.
    owner.send(&ClientMsg::WalkTo { pos: start }).await?;
    let early = owner
        .expect(Duration::from_secs(2), |msg| match msg {
            ServerMsg::ItemChanged { id, state } if *id == lamp.id => Some(*state),
            _ => None,
        })
        .await;
    assert!(early.is_err(), "the lamp switched from afar: {early:?}");
    Ok(())
}

#[tokio::test]
async fn erop_lopen_is_genoeg_en_de_plaat_licht_op() -> TestResult {
    let addr = server().await;
    let mut bot = guest(&addr, "Stapper").await?;
    let mut watcher = guest(&addr, "Kijker").await?;
    watcher.join(PLEIN_ID).await?;
    bot.join(PLEIN_ID).await?;

    // Eén klik op de plaat: lopen, en daar gaat hij vanzelf.
    bot.send(&ClientMsg::WalkTo {
        pos: PLEIN_TELEPORT_AT,
    })
    .await?;
    // Wie kijkt, ziet de plaat eerst oplichten.
    watcher
        .expect(WAIT, |msg| match msg {
            ServerMsg::ItemChanged { id, state } if *id == ItemId(BUILTIN_TELEPORT) => {
                (*state == 1).then_some(())
            }
            _ => None,
        })
        .await?;
    let there = bot.arrival().await?;
    assert_eq!(there.id, PROEFPLEK_ID);
    assert_eq!(own_pos(&bot, &there), Some(PROEFPLEK_TELEPORT_AT));
    Ok(())
}

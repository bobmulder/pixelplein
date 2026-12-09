//! Online mode, headless: server messages become avatars that glide from
//! tile to tile, and a client and a bot on a real server see each other
//! walk and talk.

use std::net::SocketAddr;
use std::time::{Duration, Instant};

use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use pixelplein_bot::Bot;
use pixelplein_client::avatar::{
    AvatarMotion, AvatarPlugin, AvatarView, Gesture, Look, standing_translation,
};
use pixelplein_client::chat::{Balloon, ChatInput, ChatPlugin};
use pixelplein_client::input::TileClicked;
use pixelplein_client::net::{Incoming, NetConfig, NetLogicPlugin, NetPlugin, Outgoing};
use pixelplein_client::room::{
    BuildRequest, ChatTyped, CurrentRoom, GestureChosen, LookChosen, RoomChosen, RoomSpul,
    TICK_SECONDS,
};
use pixelplein_protocol::{
    Appearance, AvatarId, AvatarState, AvatarStep, ChatMode, ClientMsg, Direction, Eyes,
    GestureKind, Hat, ItemId, ItemState, PLEIN_ID, PROEFPLEK_ID, PROTOCOL_VERSION, Pattern,
    RoomInfo, ServerMsg, TilePos, UserId, UserInfo,
};
use pixelplein_server::{AppState, RoomTiming, ServerConfig, app_with_state};

const LAYOUT: &str = "\
xxxxxx
x00000
d00000
x00011
";

fn avatar(id: u32, user: u64, name: &str, pos: TilePos, z: i16) -> AvatarState {
    AvatarState {
        id: AvatarId(id),
        user: UserId(user),
        name: name.to_owned(),
        pos,
        z,
        dir: Direction::South,
        gesture: None,
        asleep: false,
        appearance: Appearance::from_seed(u64::from(id)),
        bot: None,
    }
}

/// The net logic and the avatars, without a socket, window or GPU. Each
/// update advances time by a quarter of a tick.
fn logic_app() -> App {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
            TICK_SECONDS / 4.0,
        )))
        .add_plugins((NetLogicPlugin, AvatarPlugin, ChatPlugin));
    app.update();
    app
}

fn receive(app: &mut App, msg: ServerMsg) {
    app.world_mut().write_message(Incoming(msg));
}

fn sent(app: &mut App) -> Vec<ClientMsg> {
    let messages = app.world().resource::<Messages<Outgoing>>();
    let mut cursor = messages.get_cursor();
    cursor.read(messages).map(|m| m.0.clone()).collect()
}

fn motion_of(app: &mut App, id: u32) -> Option<AvatarMotion> {
    let mut query = app.world_mut().query::<(&AvatarView, &AvatarMotion)>();
    query
        .iter(app.world())
        .find(|(view, _)| view.id == id)
        .map(|(_, motion)| *motion)
}

fn avatar_ids(app: &mut App) -> Vec<u32> {
    let mut query = app.world_mut().query::<&AvatarView>();
    let mut ids: Vec<u32> = query.iter(app.world()).map(|v| v.id).collect();
    ids.sort_unstable();
    ids
}

fn balloon_texts(app: &mut App) -> Vec<String> {
    let mut query = app.world_mut().query::<&Balloon>();
    query.iter(app.world()).map(|b| b.line.clone()).collect()
}

/// Welcome and a snapshot with us (avatar 1) and Noor (avatar 2).
fn enter_room(app: &mut App) {
    receive(
        app,
        ServerMsg::Welcome {
            user: UserInfo {
                id: UserId(10),
                name: "Mira".to_owned(),
            },
            protocol: PROTOCOL_VERSION,
            admin: false,
        },
    );
    app.update();
    // An account has its saved look: we go straight into the Plein.
    assert_eq!(
        sent(app),
        vec![ClientMsg::JoinRoom {
            room_id: PLEIN_ID,
            password: None
        }]
    );
    receive(
        app,
        ServerMsg::RoomSnapshot {
            room: RoomInfo {
                id: PLEIN_ID,
                name: "Het Plein".to_owned(),
                description: String::new(),
                max_users: 10,
                may_build: false,
                ..RoomInfo::default()
            },
            layout: LAYOUT.to_owned(),
            avatars: vec![
                avatar(1, 10, "Mira", TilePos::new(0, 2), 0),
                avatar(2, 11, "Noor", TilePos::new(2, 2), 0),
            ],
            items: Vec::new(),
        },
    );
    app.update();
}

#[test]
fn snapshot_draws_the_plek_and_its_avatars() {
    let mut app = logic_app();
    enter_room(&mut app);
    let current = app.world().resource::<CurrentRoom>();
    assert_eq!(current.name, "Het Plein");
    assert_eq!(current.own, Some(1));
    assert!(current.layout.is_some());
    assert_eq!(avatar_ids(&mut app), vec![1, 2]);

    // Someone arrives and someone leaves.
    receive(
        &mut app,
        ServerMsg::AvatarJoined {
            avatar: avatar(3, 12, "Sem", TilePos::new(0, 2), 0),
        },
    );
    receive(&mut app, ServerMsg::AvatarLeft { id: AvatarId(2) });
    app.update();
    assert_eq!(avatar_ids(&mut app), vec![1, 3]);
}

#[test]
fn a_teleport_within_the_plek_keeps_the_avatar() {
    let mut app = logic_app();
    enter_room(&mut app);
    // Two plates in one Plek: the server takes Noor away and puts her
    // back on the other plate, in the same tick.
    receive(&mut app, ServerMsg::AvatarLeft { id: AvatarId(2) });
    receive(
        &mut app,
        ServerMsg::AvatarJoined {
            avatar: avatar(2, 11, "Noor", TilePos::new(4, 1), 0),
        },
    );
    app.update();
    assert_eq!(avatar_ids(&mut app), vec![1, 2]);
    let there = standing_translation(TilePos::new(4, 1), 0);
    assert_eq!(motion_of(&mut app, 2).map(|m| m.translation()), Some(there));

    // Who comes in and goes again before we look is not drawn.
    receive(
        &mut app,
        ServerMsg::AvatarJoined {
            avatar: avatar(3, 12, "Sem", TilePos::new(0, 2), 0),
        },
    );
    receive(&mut app, ServerMsg::AvatarLeft { id: AvatarId(3) });
    app.update();
    assert_eq!(avatar_ids(&mut app), vec![1, 2]);
}

#[test]
fn avatar_moves_glide_from_tile_to_tile() {
    let mut app = logic_app();
    enter_room(&mut app);
    let start = standing_translation(TilePos::new(2, 2), 0);
    assert_eq!(motion_of(&mut app, 2).map(|m| m.translation()), Some(start));

    // Noor steps up onto the raised corner: one tile right-down, height 2.
    let to = TilePos::new(3, 3);
    receive(
        &mut app,
        ServerMsg::AvatarMoves {
            moves: vec![AvatarStep {
                id: AvatarId(2),
                pos: to,
                z: 2,
                dir: Direction::SouthEast,
                rolled: false,
            }],
        },
    );
    let end = standing_translation(to, 2);
    // Each update is a quarter of the 500 ms step.
    for quarter in 1..=4 {
        app.update();
        let motion = motion_of(&mut app, 2).expect("Noor is there");
        let t = quarter as f32 / 4.0;
        let expected = start.truncate().lerp(end.truncate(), t);
        assert!(
            motion.translation().truncate().distance(expected) < 1e-3,
            "after {quarter}/4: {:?}, expected {expected:?}",
            motion.translation()
        );
        // In front of both tiles while walking, on the new tile after.
        assert_eq!(motion.translation().z, start.z.max(end.z));
    }
    // We did not move.
    assert_eq!(
        motion_of(&mut app, 1).map(|m| m.translation()),
        Some(standing_translation(TilePos::new(0, 2), 0))
    );
}

#[test]
fn chat_becomes_balloons_and_actions_become_messages() {
    let mut app = logic_app();
    enter_room(&mut app);
    receive(
        &mut app,
        ServerMsg::ChatMessage {
            from: AvatarId(2),
            text: "Hallo!".to_owned(),
            mode: ChatMode::Say,
        },
    );
    app.update();
    assert_eq!(balloon_texts(&mut app), vec!["Noor: Hallo!".to_owned()]);
    // Every kind of cloud stays until it fades: the older ones are not
    // pushed away by the newer ones.
    for (text, mode) in [
        ("roep", ChatMode::Shout),
        ("denk", ChatMode::Think),
        ("omroep", ChatMode::Announce),
    ] {
        receive(
            &mut app,
            ServerMsg::ChatMessage {
                from: AvatarId(2),
                text: text.to_owned(),
                mode,
            },
        );
        app.update();
    }
    let mut texts = balloon_texts(&mut app);
    texts.sort();
    assert_eq!(
        texts,
        [
            "Noor denkt: denk",
            "Noor: Hallo!",
            "Noor: ROEP",
            "Noor: omroep"
        ]
    );

    app.world_mut()
        .write_message(ChatTyped("!Hoi Noor".to_owned()));
    app.world_mut()
        .write_message(TileClicked(TilePos::new(4, 1)));
    app.update();
    let out = sent(&mut app);
    assert!(out.contains(&ClientMsg::Chat {
        text: "Hoi Noor".to_owned(),
        mode: ChatMode::Shout
    }));
    assert!(out.contains(&ClientMsg::WalkTo {
        pos: TilePos::new(4, 1)
    }));

    // Without a screen nothing leaves the top, so the clouds go after
    // the longest time a cloud stays (updates of 125 ms).
    for _ in 0..(pixelplein_client::chat::BALLOON_SECONDS / 0.125) as usize + 5 {
        app.update();
    }
    assert!(balloon_texts(&mut app).is_empty());
}

#[test]
fn an_at_name_whispers_and_the_balloon_says_to_whom() {
    let mut app = logic_app();
    enter_room(&mut app);
    // Names count without upper and lower case.
    app.world_mut()
        .write_message(ChatTyped("@noor psst".to_owned()));
    app.update();
    assert!(sent(&mut app).contains(&ClientMsg::Chat {
        text: "psst".to_owned(),
        mode: ChatMode::Whisper {
            target: AvatarId(2)
        }
    }));

    // Nobody by that name: nothing goes, and a melding says so.
    *app.world_mut().resource_mut::<ChatInput>() = ChatInput("@Pim ".to_owned());
    app.world_mut()
        .write_message(ChatTyped("@Pim hoi".to_owned()));
    app.update();
    assert!(
        !sent(&mut app)
            .iter()
            .any(|m| matches!(m, ClientMsg::Chat { text, .. } if text == "hoi"))
    );
    {
        use pixelplein_client::melding::{Melding, Soort};
        let messages = app.world().resource::<Messages<Melding>>();
        let said: Vec<_> = messages
            .get_cursor()
            .read(messages)
            .map(|m| (m.soort, m.tekst.clone()))
            .collect();
        assert!(said.contains(&(
            Soort::LetOp,
            "Er is niemand die Pim heet in deze plek.".to_owned()
        )));
    }
    assert!(app.world().resource::<ChatInput>().0.is_empty());

    receive(
        &mut app,
        ServerMsg::ChatMessage {
            from: AvatarId(2),
            text: "geheim".to_owned(),
            mode: ChatMode::Whisper {
                target: AvatarId(1),
            },
        },
    );
    app.update();
    assert_eq!(
        balloon_texts(&mut app),
        vec!["Noor fluistert tegen Mira: geheim".to_owned()]
    );
}

fn look_of(app: &mut App, id: u32) -> Option<Appearance> {
    let mut query = app.world_mut().query::<(&AvatarView, &Look)>();
    query
        .iter(app.world())
        .find(|(view, _)| view.id == id)
        .map(|(_, look)| look.0)
}

/// The gesture an avatar shows: a brief one first, else a lasting one.
fn gesture_of(app: &mut App, id: u32) -> Option<GestureKind> {
    let mut query = app.world_mut().query::<(&AvatarView, &Gesture)>();
    query
        .iter(app.world())
        .find(|(view, _)| view.id == id)
        .and_then(|(_, gesture)| gesture.brief.or(gesture.kind))
}

fn crowned() -> Appearance {
    Appearance {
        skin: 3,
        body: 6,
        pattern: Pattern::Stripes,
        hat: Hat::Crown,
        eyes: Eyes::Happy,
        swim: false,
        ..Appearance::default()
    }
}

#[test]
fn looks_and_gestures_follow_the_server() {
    let mut app = logic_app();
    enter_room(&mut app);
    assert_eq!(look_of(&mut app, 2), Some(Appearance::from_seed(2)));

    receive(
        &mut app,
        ServerMsg::AvatarAppearance {
            id: AvatarId(2),
            appearance: crowned(),
        },
    );
    receive(
        &mut app,
        ServerMsg::AvatarGesture {
            id: AvatarId(2),
            kind: Some(GestureKind::Dance),
        },
    );
    app.update();
    assert_eq!(look_of(&mut app, 2), Some(crowned()));
    assert_eq!(gesture_of(&mut app, 2), Some(GestureKind::Dance));

    // Walking ends the dance (the server says so).
    receive(
        &mut app,
        ServerMsg::AvatarGesture {
            id: AvatarId(2),
            kind: None,
        },
    );
    // A wave ends by itself after two seconds (16 updates of 125 ms).
    receive(
        &mut app,
        ServerMsg::AvatarGesture {
            id: AvatarId(1),
            kind: Some(GestureKind::Wave),
        },
    );
    app.update();
    assert_eq!(gesture_of(&mut app, 2), None);
    assert_eq!(gesture_of(&mut app, 1), Some(GestureKind::Wave));
    for _ in 0..17 {
        app.update();
    }
    assert_eq!(gesture_of(&mut app, 1), None);
}

#[test]
fn editor_choices_become_messages() {
    let mut app = logic_app();
    enter_room(&mut app);
    app.world_mut().write_message(LookChosen(crowned()));
    app.world_mut()
        .write_message(GestureChosen(GestureKind::Sit));
    app.update();
    let out = sent(&mut app);
    assert!(out.contains(&ClientMsg::SetAppearance {
        appearance: crowned()
    }));
    assert!(out.contains(&ClientMsg::Gesture {
        kind: GestureKind::Sit
    }));
}

// --- Against a real server ------------------------------------------------

fn start_server(rt: &tokio::runtime::Runtime) -> String {
    rt.block_on(async {
        let state = AppState::in_memory(ServerConfig {
            timing: RoomTiming {
                tick: Duration::from_millis(50),
                idle_timeout: Duration::from_secs(60),
                ..RoomTiming::default()
            },
            ..ServerConfig::default()
        })
        .await
        .expect("database");
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let addr: SocketAddr = listener.local_addr().expect("local addr");
        tokio::spawn(axum_serve(listener, state));
        format!("ws://{addr}/ws")
    })
}

async fn axum_serve(listener: tokio::net::TcpListener, state: AppState) {
    let _ = pixelplein_server::serve_router(listener, app_with_state(state)).await;
}

/// Runs the client until `done` holds, for at most five seconds.
fn run_until(app: &mut App, what: &str, mut done: impl FnMut(&mut App) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !done(app) {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        app.update();
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn client_and_bot_see_each_other_walk_and_talk() {
    let rt = tokio::runtime::Runtime::new().expect("runtime");
    let url = start_server(&rt);
    let mut bot = rt.block_on(async {
        let mut bot = Bot::login(&url, "Robot").await.expect("bot logs in");
        bot.join(PLEIN_ID).await.expect("bot joins");
        bot
    });
    let robot = bot.avatar().expect("bot has an avatar").0;
    let token = rt
        .block_on(pixelplein_bot::account_token(&url, "Mens"))
        .expect("an account for the client");

    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(NetConfig {
            url: url.clone(),
            token: Some(token),
        })
        .add_plugins((NetPlugin, AvatarPlugin, ChatPlugin));

    run_until(&mut app, "the client in the plek", |app| {
        app.world().resource::<CurrentRoom>().own.is_some() && avatar_ids(app).len() == 2
    });
    let me = app
        .world()
        .resource::<CurrentRoom>()
        .own
        .expect("own avatar");
    assert!(avatar_ids(&mut app).contains(&robot));

    // The bot talks and walks; the client sees both.
    let goal = TilePos::new(5, 12);
    rt.block_on(async {
        bot.send(&ClientMsg::Chat {
            text: "hallo mens".to_owned(),
            mode: ChatMode::Say,
        })
        .await
        .expect("chat");
        bot.send(&ClientMsg::WalkTo { pos: goal })
            .await
            .expect("walk");
    });
    run_until(&mut app, "the bot's balloon", |app| {
        balloon_texts(app)
            .iter()
            .any(|t| t.contains("Robot: hallo mens"))
    });
    let z = 0;
    run_until(&mut app, "the bot to arrive", |app| {
        motion_of(app, robot).is_some_and(|m| m.to == standing_translation(goal, z))
    });

    // The client talks and walks; the bot sees both.
    app.world_mut()
        .write_message(ChatTyped("hallo robot".to_owned()));
    app.world_mut()
        .write_message(TileClicked(TilePos::new(3, 13)));
    for _ in 0..5 {
        app.update();
    }
    rt.block_on(async {
        bot.expect(Duration::from_secs(5), |m| match m {
            ServerMsg::ChatMessage { from, text, .. } if from.0 == me && text == "hallo robot" => {
                Some(())
            }
            _ => None,
        })
        .await
        .expect("bot hears the client");
        bot.expect(Duration::from_secs(5), |m| match m {
            ServerMsg::AvatarMoves { moves } if moves.iter().any(|s| s.id.0 == me) => Some(()),
            _ => None,
        })
        .await
        .expect("bot sees the client walk");
    });

    // The client changes its look and sits; the bot sees both.
    app.world_mut().write_message(LookChosen(crowned()));
    app.world_mut()
        .write_message(GestureChosen(GestureKind::Sit));
    for _ in 0..5 {
        app.update();
    }
    rt.block_on(async {
        bot.expect(Duration::from_secs(5), |m| match m {
            ServerMsg::AvatarAppearance { id, appearance } if id.0 == me => Some(*appearance),
            _ => None,
        })
        .await
        .map(|look| assert_eq!(look, crowned()))
        .expect("bot sees the new look");
        bot.expect(Duration::from_secs(5), |m| match m {
            ServerMsg::AvatarGesture {
                id,
                kind: Some(GestureKind::Sit),
            } if id.0 == me => Some(()),
            _ => None,
        })
        .await
        .expect("bot sees the client sit");
    });
    run_until(&mut app, "our own new look", |app| {
        look_of(app, me) == Some(crowned())
    });

    // The bot leaves; the client sees it go.
    rt.block_on(bot.close());
    run_until(&mut app, "the bot to leave", |app| {
        avatar_ids(app) == vec![me]
    });
}

#[test]
fn spul_arrives_moves_and_goes_and_building_becomes_messages() {
    let mut app = logic_app();
    receive(
        &mut app,
        ServerMsg::Welcome {
            user: UserInfo {
                id: UserId(10),
                name: "Mira".to_owned(),
            },
            protocol: PROTOCOL_VERSION,
            admin: false,
        },
    );
    let table = ItemState {
        id: ItemId(3),
        def: "tafel".to_owned(),
        pos: TilePos::new(2, 1),
        z: 0,
        rot: 0,
        ..ItemState::default()
    };
    receive(
        &mut app,
        ServerMsg::RoomSnapshot {
            room: RoomInfo {
                id: PROEFPLEK_ID,
                name: "De Proefplek".to_owned(),
                description: String::new(),
                max_users: 10,
                may_build: true,
                ..RoomInfo::default()
            },
            layout: LAYOUT.to_owned(),
            avatars: vec![avatar(1, 10, "Mira", TilePos::new(0, 2), 0)],
            items: vec![table.clone()],
        },
    );
    app.update();
    let current = app.world().resource::<CurrentRoom>();
    assert!(current.may_build);
    assert_eq!(current.id, PROEFPLEK_ID.0);
    assert_eq!(app.world().resource::<RoomSpul>().furniture.len(), 1);

    receive(
        &mut app,
        ServerMsg::ItemMoved {
            item: ItemState {
                pos: TilePos::new(3, 1),
                rot: 2,
                ..table
            },
        },
    );
    receive(
        &mut app,
        ServerMsg::ItemPlaced {
            item: ItemState {
                id: ItemId(4),
                def: "lamp".to_owned(),
                pos: TilePos::new(3, 1),
                z: 3,
                rot: 0,
                ..ItemState::default()
            },
        },
    );
    app.update();
    {
        let spul = app.world().resource::<RoomSpul>();
        let moved = spul.furniture.get(3).expect("table");
        assert_eq!((moved.pos, moved.rot), (TilePos::new(3, 1), 2));
        assert_eq!(
            spul.furniture
                .top_at(TilePos::new(3, 1), None)
                .map(|(id, _)| id),
            Some(4)
        );
    }
    receive(&mut app, ServerMsg::ItemRemoved { id: ItemId(4) });
    app.update();
    assert_eq!(app.world().resource::<RoomSpul>().furniture.len(), 1);

    app.world_mut().write_message(BuildRequest::Place {
        def: "stoel".to_owned(),
        pos: TilePos::new(1, 1),
        rot: 4,
    });
    app.world_mut()
        .write_message(BuildRequest::Pickup { id: 3 });
    app.world_mut().write_message(RoomChosen(PLEIN_ID.0));
    app.update();
    let out = sent(&mut app);
    assert!(out.contains(&ClientMsg::PlaceItem {
        def: "stoel".to_owned(),
        pos: TilePos::new(1, 1),
        rot: 4
    }));
    assert!(out.contains(&ClientMsg::PickupItem { id: ItemId(3) }));
    assert!(out.contains(&ClientMsg::JoinRoom {
        room_id: PLEIN_ID,
        password: None
    }));
}

#[test]
fn without_an_account_the_form_asks_to_log_in_or_register() {
    use pixelplein_client::account::{AccountButton, AccountForm, AccountPlugin, Mode};
    use pixelplein_client::net::{Session, log_in_first};
    use pixelplein_client::room::StatusLine;

    let rt = tokio::runtime::Runtime::new().expect("runtime");
    let url = start_server(&rt);
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(NetConfig { url, token: None })
        .add_plugins((NetPlugin, AccountPlugin, AvatarPlugin, ChatPlugin));
    let user = |app: &App| app.world().resource::<Session>().user.clone();

    // No guests: without a token nobody connects, and the form is open.
    for _ in 0..20 {
        app.update();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(user(&app).is_none());
    assert_eq!(app.world().resource::<StatusLine>().0, log_in_first());
    {
        let form = app.world().resource::<AccountForm>();
        assert!(form.open && form.mode == Mode::LogIn);
    }
    // It cannot be closed while logged out.
    click(&mut app, AccountButton::Toggle);
    assert!(app.world().resource::<AccountForm>().open);

    // A new account, with an e-mailadres.
    click(&mut app, AccountButton::Show(Mode::Register));
    {
        let mut form = app.world_mut().resource_mut::<AccountForm>();
        assert_eq!(form.mode, Mode::Register);
        form.name = "Formfan".to_owned();
        form.email = "geen-adres".to_owned();
        form.password = "geheimpje".to_owned();
    }
    click(&mut app, AccountButton::Register);
    assert!(
        app.world()
            .resource::<AccountForm>()
            .message
            .contains("e-mailadres"),
        "checked before it goes"
    );
    app.world_mut().resource_mut::<AccountForm>().email = "Formfan@Example.nl".to_owned();
    click(&mut app, AccountButton::Register);
    assert!(
        app.world()
            .resource::<AccountForm>()
            .message
            .contains("16 jaar"),
        "the age is asked"
    );
    click(&mut app, AccountButton::ConfirmAge);
    assert!(app.world().resource::<AccountForm>().age_confirmed);
    click(&mut app, AccountButton::Register);
    run_until(&mut app, "playing as the new account", |app| {
        user(app).is_some_and(|u| u.name == "Formfan")
            && app.world().resource::<CurrentRoom>().own.is_some()
    });
    let config = app.world().resource::<NetConfig>();
    assert!(config.token.as_ref().is_some_and(|t| t.len() == 64));
    run_until(&mut app, "the account details", |app| {
        app.world().resource::<AccountForm>().known_email() == Some("formfan@example.nl")
    });
    assert!(
        !app.world().resource::<AccountForm>().open,
        "an account with an address is not asked again"
    );

    // Logging out leaves the plek and opens the form again.
    click(&mut app, AccountButton::Toggle);
    click(&mut app, AccountButton::LogOut);
    run_until(&mut app, "logged out", |app| {
        user(app).is_none() && app.world().resource::<AccountForm>().mode == Mode::LogIn
    });
    assert!(app.world().resource::<AccountForm>().open);
    assert!(app.world().resource::<NetConfig>().token.is_none());

    // A wrong password shows why.
    {
        let mut form = app.world_mut().resource_mut::<AccountForm>();
        form.login = "formfan@example.nl".to_owned();
        form.password = "verkeerd!!".to_owned();
    }
    click(&mut app, AccountButton::LogIn);
    run_until(&mut app, "the refusal", |app| {
        app.world()
            .resource::<AccountForm>()
            .message
            .contains("klopt niet")
    });

    // Logging in with the e-mailadres works.
    app.world_mut().resource_mut::<AccountForm>().password = "geheimpje".to_owned();
    click(&mut app, AccountButton::LogIn);
    run_until(&mut app, "back as the account", |app| {
        user(app).is_some_and(|u| u.name == "Formfan")
            && app.world().resource::<CurrentRoom>().own.is_some()
    });
    assert!(!app.world().resource::<AccountForm>().open);
}

fn click<B: Component + PartialEq>(app: &mut App, button: B) {
    use pixelplein_client::ui_hit::ButtonClicked;
    let entity = app
        .world_mut()
        .query::<(Entity, &B)>()
        .iter(app.world())
        .find(|(_, b)| **b == button)
        .map(|(e, _)| e)
        .expect("button");
    app.world_mut().write_message(ButtonClicked(entity));
    app.update();
}

#[test]
fn the_plattegrond_and_the_plek_settings_become_messages() {
    use pixelplein_client::plekken::{PlekButton, Plekken, PlekkenPlugin, Tab};
    use pixelplein_client::room::PlekDetails;
    use pixelplein_protocol::{DoorMode, ErrorCode, RoomId, RoomSummary, RoomTab};

    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
            TICK_SECONDS / 4.0,
        )))
        .add_plugins((
            NetLogicPlugin,
            AvatarPlugin,
            ChatPlugin,
            PlekkenPlugin,
            pixelplein_client::hud::HudPlugin,
        ));
    app.update();
    enter_room(&mut app);
    app.update();
    app.update();

    // The map asks for the Plekken of the Plein.
    click(&mut app, PlekButton::ToggleMap);
    assert!(app.world().resource::<Plekken>().map_open);
    assert!(sent(&mut app).contains(&ClientMsg::ListRooms {
        tab: RoomTab::Plein
    }));
    let kelder = RoomSummary {
        id: RoomId(100),
        name: "Kelderbar".to_owned(),
        owner: Some("Mira".to_owned()),
        users: 0,
        max_users: 25,
        door: DoorMode::Password,
        favorite: false,
        buren: Vec::new(),
    };
    click(&mut app, PlekButton::Tab(Tab::Search));
    receive(
        &mut app,
        ServerMsg::RoomList {
            tab: RoomTab::Search {
                query: String::new(),
            },
            rooms: vec![kelder.clone()],
        },
    );
    app.update();
    assert_eq!(
        app.world().resource::<Plekken>().rooms,
        vec![kelder.clone()]
    );

    // The star puts the plek in the favorieten, and the answer lights it.
    click(&mut app, PlekButton::Star(0));
    assert!(sent(&mut app).contains(&ClientMsg::SetFavorite {
        room_id: RoomId(100),
        favorite: true
    }));
    receive(
        &mut app,
        ServerMsg::Favorite {
            room_id: RoomId(100),
            favorite: true,
        },
    );
    app.update();
    assert!(app.world().resource::<Plekken>().rooms[0].favorite);
    click(&mut app, PlekButton::Star(0));
    assert!(sent(&mut app).contains(&ClientMsg::SetFavorite {
        room_id: RoomId(100),
        favorite: false
    }));
    receive(
        &mut app,
        ServerMsg::Favorite {
            room_id: RoomId(100),
            favorite: false,
        },
    );
    app.update();
    assert_eq!(
        app.world().resource::<Plekken>().rooms,
        vec![kelder.clone()]
    );
    click(&mut app, PlekButton::Tab(Tab::Favorites));
    assert!(sent(&mut app).contains(&ClientMsg::ListRooms {
        tab: RoomTab::Favorites
    }));
    click(&mut app, PlekButton::Tab(Tab::Search));
    receive(
        &mut app,
        ServerMsg::RoomList {
            tab: RoomTab::Search {
                query: String::new(),
            },
            rooms: vec![kelder.clone()],
        },
    );
    app.update();

    // A door with a password asks for it.
    click(&mut app, PlekButton::Row(0));
    assert!(sent(&mut app).contains(&ClientMsg::JoinRoom {
        room_id: RoomId(100),
        password: None
    }));
    receive(
        &mut app,
        ServerMsg::Error {
            code: ErrorCode::PasswordNeeded,
            message: "Deze plek heeft een wachtwoord.".to_owned(),
        },
    );
    app.update();
    assert!(app.world().resource::<Plekken>().asks_password);
    app.world_mut().resource_mut::<Plekken>().door_password = "sesam".to_owned();
    click(&mut app, PlekButton::EnterWithPassword);
    assert!(sent(&mut app).contains(&ClientMsg::JoinRoom {
        room_id: RoomId(100),
        password: Some("sesam".to_owned())
    }));

    // Inside our own plek the settings open.
    let mine = RoomInfo {
        id: RoomId(100),
        name: "Kelderbar".to_owned(),
        max_users: 25,
        may_build: true,
        owner: Some("Mira".to_owned()),
        is_owner: true,
        door: DoorMode::Password,
        ..RoomInfo::default()
    };
    receive(
        &mut app,
        ServerMsg::RoomSnapshot {
            room: mine.clone(),
            layout: LAYOUT.to_owned(),
            avatars: vec![
                avatar(1, 10, "Mira", TilePos::new(0, 2), 0),
                avatar(2, 11, "Noor", TilePos::new(2, 2), 0),
            ],
            items: Vec::new(),
        },
    );
    app.update();
    assert!(!app.world().resource::<Plekken>().map_open);
    click(&mut app, PlekButton::ToggleSettings);
    assert!(app.world().resource::<Plekken>().settings_open);
    click(&mut app, PlekButton::Wall);
    click(&mut app, PlekButton::MoreUsers);
    click(&mut app, PlekButton::Save);
    let saved = sent(&mut app).into_iter().find_map(|m| match m {
        ClientMsg::UpdateRoom { settings } => Some(settings),
        _ => None,
    });
    let saved = saved.expect("settings sent");
    assert_eq!(
        (saved.wall, saved.max_users, saved.door),
        (1, 26, DoorMode::Password)
    );
    assert_eq!(saved.password, None);

    // The new settings arrive; the avatars stay.
    receive(
        &mut app,
        ServerMsg::RoomUpdated {
            room: RoomInfo {
                wall: 1,
                max_users: 26,
                ..mine
            },
        },
    );
    receive(
        &mut app,
        ServerMsg::RoomRights {
            names: vec!["Noor".to_owned()],
        },
    );
    app.update();
    app.update();
    let details = app.world().resource::<PlekDetails>().clone();
    assert_eq!(details.info.wall, 1);
    assert_eq!(details.rights, ["Noor"]);
    assert_eq!(avatar_ids(&mut app), vec![1, 2]);
    assert_eq!(
        app.world().resource::<Plekken>().settings_message,
        "Bewaard."
    );
    click(&mut app, PlekButton::RemovePerson(0));
    assert!(sent(&mut app).contains(&ClientMsg::TakeRights {
        name: "Noor".to_owned()
    }));

    // Guests come after the builders; Weg on their line takes them off.
    receive(
        &mut app,
        ServerMsg::RoomGuests {
            names: vec!["Sam".to_owned()],
        },
    );
    app.update();
    click(&mut app, PlekButton::RemovePerson(1));
    assert!(sent(&mut app).contains(&ClientMsg::RemoveGuest {
        name: "Sam".to_owned()
    }));

    // The door is four buttons: a click chooses one.
    click(&mut app, PlekButton::Door(DoorMode::Private));
    assert_eq!(
        app.world().resource::<Plekken>().draft.door,
        DoorMode::Private
    );
}

#[test]
fn spul_states_follow_the_server_and_use_becomes_messages() {
    use pixelplein_client::plekken::{PICK_TEXT, PlekButton, Plekken, PlekkenPlugin};
    use pixelplein_client::room::DestinationWanted;
    use pixelplein_protocol::{DoorMode, RoomId, RoomSummary, RoomTab};

    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
            TICK_SECONDS / 4.0,
        )))
        .add_plugins((
            NetLogicPlugin,
            AvatarPlugin,
            ChatPlugin,
            PlekkenPlugin,
            pixelplein_client::hud::HudPlugin,
        ));
    app.update();
    enter_room(&mut app);
    let lamp = ItemState {
        id: ItemId(5),
        def: "lamp".into(),
        pos: TilePos::new(4, 1),
        state: 1,
        ..ItemState::default()
    };
    let mat = ItemState {
        id: ItemId(6),
        def: "deurmat".into(),
        pos: TilePos::new(1, 1),
        target: Some(RoomId(120)),
        ..ItemState::default()
    };
    receive(&mut app, ServerMsg::ItemPlaced { item: lamp });
    receive(&mut app, ServerMsg::ItemPlaced { item: mat });
    app.update();
    {
        let spul = app.world().resource::<RoomSpul>();
        assert_eq!(spul.state(5), 1, "the lamp arrives on");
        assert_eq!(spul.targets.get(&6), Some(&120));
    }
    receive(
        &mut app,
        ServerMsg::ItemChanged {
            id: ItemId(5),
            state: 0,
        },
    );
    app.update();
    assert_eq!(app.world().resource::<RoomSpul>().state(5), 0);

    // Using becomes a message.
    app.world_mut().write_message(BuildRequest::Use { id: 5 });
    app.update();
    assert!(sent(&mut app).contains(&ClientMsg::UseItem { id: ItemId(5) }));

    // Choosing a destination opens the Plattegrond; a plek there points
    // the mat at it instead of going there.
    app.world_mut().write_message(DestinationWanted(6));
    app.update();
    assert!(app.world().resource::<Plekken>().map_open);
    let hal = RoomSummary {
        id: RoomId(130),
        name: "De hal".to_owned(),
        owner: Some("Mira".to_owned()),
        users: 0,
        max_users: 25,
        door: DoorMode::Open,
        favorite: false,
        buren: Vec::new(),
    };
    receive(
        &mut app,
        ServerMsg::RoomList {
            tab: RoomTab::Plein,
            rooms: vec![hal],
        },
    );
    app.update();
    assert_eq!(
        app.world().resource::<Plekken>().map_message,
        PICK_TEXT.tekst()
    );
    click(&mut app, PlekButton::Row(0));
    let out = sent(&mut app);
    assert!(out.contains(&ClientMsg::SetItemTarget {
        id: ItemId(6),
        room_id: RoomId(130),
    }));
    assert!(
        !out.iter()
            .any(|m| matches!(m, ClientMsg::JoinRoom { room_id, .. } if *room_id == RoomId(130)))
    );
    let plekken = app.world().resource::<Plekken>();
    assert!(!plekken.map_open && plekken.picking.is_none());
}

#[test]
fn vorige_plek_and_zomaar_ergens_heen_become_messages() {
    use pixelplein_client::plekken::{PlekButton, Plekken, PlekkenPlugin, Tab};
    use pixelplein_protocol::{RoomId, RoomTab};

    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
            TICK_SECONDS / 4.0,
        )))
        .add_plugins((
            NetLogicPlugin,
            AvatarPlugin,
            ChatPlugin,
            PlekkenPlugin,
            pixelplein_client::hud::HudPlugin,
        ));
    app.update();
    enter_room(&mut app);
    app.update();
    click(&mut app, PlekButton::ToggleMap);

    // The lists about you ask for themselves.
    for (tab, request) in [
        (Tab::Recent, RoomTab::Recent),
        (Tab::Frequent, RoomTab::Frequent),
        (Tab::Buren, RoomTab::Buren),
    ] {
        click(&mut app, PlekButton::Tab(tab));
        assert!(sent(&mut app).contains(&ClientMsg::ListRooms { tab: request }));
    }

    // Nowhere to go back to yet.
    click(&mut app, PlekButton::Previous);
    assert!(
        !sent(&mut app)
            .iter()
            .any(|m| matches!(m, ClientMsg::JoinRoom { .. }))
    );

    // Somewhere at random: the server picks.
    click(&mut app, PlekButton::Random);
    assert!(sent(&mut app).contains(&ClientMsg::RandomRoom));
    let cafe = RoomId(4);
    receive(
        &mut app,
        ServerMsg::RoomSnapshot {
            room: RoomInfo {
                id: cafe,
                name: "Café".to_owned(),
                max_users: 10,
                ..RoomInfo::default()
            },
            layout: LAYOUT.to_owned(),
            avatars: vec![avatar(1, 10, "Mira", TilePos::new(0, 2), 0)],
            items: Vec::new(),
        },
    );
    app.update();
    assert!(!app.world().resource::<Plekken>().map_open);

    // Back to the Plein.
    click(&mut app, PlekButton::ToggleMap);
    click(&mut app, PlekButton::Previous);
    assert!(sent(&mut app).contains(&ClientMsg::JoinRoom {
        room_id: PLEIN_ID,
        password: None,
    }));
}

#[test]
fn knopen_rugzak_and_the_markt_follow_the_server() {
    use pixelplein_client::markt::{MarktButton, MarktPlugin, MarktUi};
    use pixelplein_client::room::{MyKnopen, MyRugzak};
    use pixelplein_protocol::RugzakItem;

    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
            TICK_SECONDS / 4.0,
        )))
        .add_plugins((NetLogicPlugin, AvatarPlugin, ChatPlugin, MarktPlugin));
    app.update();

    // Before the server said welcome, nobody can buy: no message goes out.
    click(&mut app, MarktButton::Toggle);
    assert!(app.world().resource::<MarktUi>().open);
    click(&mut app, MarktButton::Offer(0));
    assert!(
        !sent(&mut app)
            .iter()
            .any(|m| matches!(m, ClientMsg::Buy { .. }))
    );
    assert!(app.world().resource::<MarktUi>().message.contains("Log in"));
    enter_room(&mut app);

    // A member gets a wallet and a rugzak.
    receive(
        &mut app,
        ServerMsg::Welcome {
            user: UserInfo {
                id: UserId(10),
                name: "Mira".to_owned(),
            },
            protocol: PROTOCOL_VERSION,
            admin: false,
        },
    );
    receive(
        &mut app,
        ServerMsg::Wallet {
            knopen: 225,
            bonus: 25,
        },
    );
    let kruk = RugzakItem {
        id: ItemId(40),
        def: "kruk".into(),
    };
    receive(
        &mut app,
        ServerMsg::Rugzak {
            items: vec![kruk.clone()],
        },
    );
    app.update();
    assert_eq!(app.world().resource::<MyKnopen>().0, Some(225));
    assert_eq!(app.world().resource::<MyRugzak>().count("kruk"), 1);

    // A click on an offer buys one.
    for _ in 0..4 {
        app.update();
    }
    click(&mut app, MarktButton::Offer(0));
    let buys = |app: &mut App| -> Vec<ClientMsg> {
        sent(app)
            .into_iter()
            .filter(|m| matches!(m, ClientMsg::Buy { .. }))
            .collect()
    };
    let first = buys(&mut app);
    assert_eq!(first.len(), 1, "{first:?}");
    let ClientMsg::Buy { def, key } = first[0].clone() else {
        unreachable!()
    };
    assert_eq!(def, "stoel");
    receive(
        &mut app,
        ServerMsg::Bought {
            key,
            item: RugzakItem {
                id: ItemId(41),
                def: "stoel".into(),
            },
        },
    );
    receive(
        &mut app,
        ServerMsg::Wallet {
            knopen: 215,
            bonus: 0,
        },
    );
    app.update();
    assert_eq!(app.world().resource::<MyKnopen>().0, Some(215));
    assert_eq!(app.world().resource::<MyRugzak>().count("stoel"), 1);
    let ui = app.world().resource::<MarktUi>();
    assert_eq!(ui.wachtend(), 0);
    assert!(ui.message.contains("gekocht"), "{}", ui.message);

    // Placed spul leaves the rugzak; picked up spul comes back.
    receive(
        &mut app,
        ServerMsg::ItemPlaced {
            item: ItemState {
                id: ItemId(40),
                def: "kruk".into(),
                pos: TilePos::new(3, 1),
                ..ItemState::default()
            },
        },
    );
    app.update();
    assert_eq!(app.world().resource::<MyRugzak>().count("kruk"), 0);
    receive(&mut app, ServerMsg::RugzakAdded { item: kruk });
    app.update();
    assert_eq!(app.world().resource::<MyRugzak>().count("kruk"), 1);
}

#[test]
fn vrienden_and_chats_follow_the_server() {
    use pixelplein_client::buren::{BurenButton, BurenPlugin, BurenUi};
    use pixelplein_protocol::{Buur, BuurPlace, BuurRequest, PrivateMessage, RoomId};

    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
            TICK_SECONDS / 4.0,
        )))
        .add_plugins((NetLogicPlugin, AvatarPlugin, ChatPlugin, BurenPlugin));
    app.update();
    receive(
        &mut app,
        ServerMsg::Welcome {
            user: UserInfo {
                id: UserId(10),
                name: "Mira".to_owned(),
            },
            protocol: PROTOCOL_VERSION,
            admin: false,
        },
    );
    let noor = Buur {
        user: UserId(11),
        name: "Noor".to_owned(),
        online: true,
        place: Some(BuurPlace {
            id: RoomId(120),
            name: "De hal".to_owned(),
        }),
    };
    receive(
        &mut app,
        ServerMsg::Buren {
            buren: vec![noor.clone()],
            requests: vec![BuurRequest {
                user: UserId(12),
                name: "Sem".to_owned(),
            }],
        },
    );
    receive(
        &mut app,
        ServerMsg::PrivateMsg {
            msg: PrivateMessage {
                from: UserId(11),
                to: UserId(10),
                text: "Kom je?".to_owned(),
                sent_at: 1,
                id: 5,
            },
        },
    );
    app.update();
    assert_eq!(app.world().resource::<BurenUi>().waiting(), 1);
    assert_eq!(app.world().resource::<BurenUi>().unread(), 1);

    // Saying yes to Sem, then opening the chat with Noor and answering.
    click(&mut app, BurenButton::Toggle);
    click(&mut app, BurenButton::TabVerzoeken);
    click(&mut app, BurenButton::Accept(0));
    assert!(sent(&mut app).contains(&ClientMsg::AnswerBuur {
        user: UserId(12),
        accept: true
    }));
    click(&mut app, BurenButton::Talk(0));
    assert_eq!(app.world().resource::<BurenUi>().unread(), 0);
    let asked = sent(&mut app);
    assert!(asked.contains(&ClientMsg::ChatHistory {
        with: UserId(11),
        before: None
    }));
    assert!(asked.contains(&ClientMsg::ChatRead {
        with: UserId(11),
        upto: 5
    }));
    assert!(
        app.world()
            .resource::<pixelplein_client::room::KeyboardTaken>()
            .buren,
        "typing goes to the message"
    );
    app.world_mut()
        .resource_mut::<BurenUi>()
        .chats
        .get_mut(&11)
        .expect("conversation")
        .line = "Ik kom eraan".to_owned();
    click(&mut app, BurenButton::Send(0));
    assert!(sent(&mut app).contains(&ClientMsg::SendPrivate {
        to: UserId(11),
        text: "Ik kom eraan".to_owned()
    }));

    // Following Noor closes the lade; the chat window stays.
    click(&mut app, BurenButton::Follow(0));
    assert!(sent(&mut app).contains(&ClientMsg::FollowBuur { user: UserId(11) }));
    assert!(!app.world().resource::<BurenUi>().open);
    assert_eq!(app.world().resource::<BurenUi>().windows, [11]);

    // Noor goes offline: no following any more.
    receive(
        &mut app,
        ServerMsg::BuurChanged {
            buur: Buur {
                online: false,
                place: None,
                ..noor
            },
        },
    );
    app.update();
    let ui = app.world().resource::<BurenUi>();
    assert!(!ui.list[0].online && ui.list[0].place.is_none());
}

#[test]
fn a_ruil_follows_the_server_and_buttons_become_messages() {
    use pixelplein_client::room::MyRugzak;
    use pixelplein_client::ruil::{RuilButton, RuilPlugin, RuilUi};
    use pixelplein_protocol::{RugzakItem, RuilView};

    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
            TICK_SECONDS / 4.0,
        )))
        .add_plugins((NetLogicPlugin, AvatarPlugin, ChatPlugin, RuilPlugin));
    app.update();
    let stoel = RugzakItem {
        id: ItemId(40),
        def: "stoel".into(),
    };
    let lamp = RugzakItem {
        id: ItemId(50),
        def: "lamp".into(),
    };
    receive(
        &mut app,
        ServerMsg::Rugzak {
            items: vec![stoel.clone()],
        },
    );
    receive(
        &mut app,
        ServerMsg::RuilAsked {
            user: UserId(11),
            name: "Noor".into(),
        },
    );
    app.update();
    click(&mut app, RuilButton::Yes);
    assert!(sent(&mut app).contains(&ClientMsg::RuilAnswer {
        user: UserId(11),
        accept: true
    }));
    let mut view = RuilView {
        with: UserId(11),
        name: "Noor".into(),
        mine: Vec::new(),
        theirs: vec![lamp.clone()],
        i_agree: false,
        they_agree: false,
        i_confirm: false,
        they_confirm: false,
    };
    receive(&mut app, ServerMsg::RuilState { ruil: view.clone() });
    app.update();
    click(&mut app, RuilButton::Add(0));
    assert!(sent(&mut app).contains(&ClientMsg::RuilOffer {
        items: vec![ItemId(40)]
    }));
    view.mine = vec![stoel.clone()];
    receive(&mut app, ServerMsg::RuilState { ruil: view });
    app.update();
    click(&mut app, RuilButton::Agree);
    assert!(sent(&mut app).contains(&ClientMsg::RuilAgree));

    // Done: the stoel goes, the lamp comes.
    receive(
        &mut app,
        ServerMsg::RuilDone {
            gave: vec![ItemId(40)],
            got: vec![lamp],
        },
    );
    app.update();
    assert!(!app.world().resource::<RuilUi>().open());
    let rugzak = app.world().resource::<MyRugzak>();
    assert_eq!((rugzak.count("stoel"), rugzak.count("lamp")), (0, 1));
}

#[test]
fn a_hop_leaves_and_joins_in_one_go_and_stays_drawn() {
    // A teleportplaat or the springplank: the server says left and joined
    // again at once, and the avatar must still be there afterwards.
    let mut app = logic_app();
    enter_room(&mut app);
    receive(&mut app, ServerMsg::AvatarLeft { id: AvatarId(2) });
    receive(
        &mut app,
        ServerMsg::AvatarJoined {
            avatar: avatar(2, 11, "Noor", TilePos::new(3, 1), 0),
        },
    );
    app.update();
    app.update();
    assert_eq!(avatar_ids(&mut app), vec![1, 2]);
    let at = motion_of(&mut app, 2).expect("drawn").to;
    assert_eq!(at, standing_translation(TilePos::new(3, 1), 0));
}

#[test]
fn het_spaarpad_volgt_de_server_en_opent_met_het_knopje() {
    use pixelplein_client::hud::HudPlugin;
    use pixelplein_client::markt::{MarktPlugin, MarktUi};
    use pixelplein_client::spaarpad::{MijnPaden, SpaarpadButton, SpaarpadPlugin, SpaarpadUi};
    use pixelplein_protocol::{PadStand, Teller, TellerStand};

    let mut app = App::new();
    app.add_plugins(MinimalPlugins).add_plugins((
        NetLogicPlugin,
        HudPlugin,
        MarktPlugin,
        SpaarpadPlugin,
    ));
    app.update();
    app.update();

    receive(
        &mut app,
        ServerMsg::Spaarpad {
            paden: vec![
                PadStand {
                    pad: "start".into(),
                    tellers: vec![TellerStand {
                        teller: Teller::Praat,
                        aantal: 1,
                    }],
                },
                PadStand {
                    pad: "december-2026".into(),
                    tellers: Vec::new(),
                },
            ],
        },
    );
    app.update();
    assert_eq!(app.world().resource::<MijnPaden>().paden().len(), 2);
    let pill: Vec<String> = app
        .world_mut()
        .query::<&Text>()
        .iter(app.world())
        .map(|t| t.0.clone())
        .filter(|t| t.starts_with("Volgende:"))
        .collect();
    assert_eq!(pill, ["Volgende: Zwaai naar iemand"]);

    // Het knopje opent het venster op het seizoenspad en vraagt de stand.
    click(&mut app, SpaarpadButton::Toggle);
    let ui = app.world().resource::<SpaarpadUi>().clone();
    assert!(ui.open);
    assert_eq!(ui.tab, 1, "het Winterpad eerst");
    assert!(sent(&mut app).contains(&ClientMsg::ListSpaarpad));

    // De Markt en het Spaarpad staan op dezelfde plek: één tegelijk.
    app.world_mut().resource_mut::<MarktUi>().open = true;
    app.update();
    assert!(!app.world().resource::<SpaarpadUi>().open);
}

#[test]
fn snel_achter_elkaar_klikken_in_de_markt_koopt_elke_klik() {
    use pixelplein_client::markt::{MarktButton, MarktPlugin, MarktUi};
    use pixelplein_client::room::{MyKnopen, MyRugzak};
    use pixelplein_protocol::RugzakItem;

    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
            TICK_SECONDS / 4.0,
        )))
        .add_plugins((NetLogicPlugin, AvatarPlugin, ChatPlugin, MarktPlugin));
    app.update();
    enter_room(&mut app);
    receive(
        &mut app,
        ServerMsg::Wallet {
            knopen: 225,
            bonus: 0,
        },
    );
    receive(&mut app, ServerMsg::Rugzak { items: Vec::new() });
    app.update();
    click(&mut app, MarktButton::Toggle);

    // Wat er naar de server ging sinds de vorige keer kijken.
    let mut cursor = app
        .world()
        .resource::<Messages<Outgoing>>()
        .get_cursor_current();
    let mut buys = |app: &mut App| -> Vec<(String, u32)> {
        let messages = app.world().resource::<Messages<Outgoing>>();
        cursor
            .read(messages)
            .filter_map(|m| match &m.0 {
                ClientMsg::Buy { def, key } => Some((def.clone(), *key)),
                _ => None,
            })
            .collect()
    };

    // Vijf klikken vlak achter elkaar (elk 1/8 seconde), zonder op de
    // server te wachten: geen enkele klik gaat verloren.
    let mut gestuurd = Vec::new();
    for _ in 0..5 {
        click(&mut app, MarktButton::Offer(0));
        gestuurd.extend(buys(&mut app));
    }
    let ui = app.world().resource::<MarktUi>();
    assert_eq!(
        ui.wachtend(),
        5,
        "alle vijf de klikken staan klaar of zijn onderweg"
    );
    assert_eq!(
        ui.saldo(Some(225)),
        Some(175),
        "het saldo telt de klikken al mee"
    );

    // De server antwoordt op elke aankoop; de wachtrij loopt leeg.
    let mut knopen = 225;
    let mut id = 100;
    for _ in 0..40 {
        for (def, key) in std::mem::take(&mut gestuurd) {
            knopen -= 10;
            id += 1;
            receive(
                &mut app,
                ServerMsg::Bought {
                    key,
                    item: RugzakItem {
                        id: ItemId(id),
                        def,
                    },
                },
            );
            receive(&mut app, ServerMsg::Wallet { knopen, bonus: 0 });
        }
        app.update();
        gestuurd.extend(buys(&mut app));
    }
    assert_eq!(knopen, 175, "vijf keer gekocht");
    app.update();
    assert_eq!(app.world().resource::<MyRugzak>().count("stoel"), 5);
    assert_eq!(app.world().resource::<MyKnopen>().0, Some(175));
    let ui = app.world().resource::<MarktUi>();
    assert_eq!(ui.wachtend(), 0);
    assert_eq!(ui.saldo(Some(175)), Some(175));
}

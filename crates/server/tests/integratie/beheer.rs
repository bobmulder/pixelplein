//! Integration tests for account and plek management: throwing a Plek
//! away, a new password, deleting an account, and ringing the bell at a
//! locked door.

use std::net::SocketAddr;
use std::time::Duration;

use pixelplein_bot::{Bot, BotError, post_json};
use pixelplein_protocol::auth::{
    AuthError, AuthErrorCode, ChangePassword, DELETE_ACCOUNT_PATH, DeleteAccount, LOGIN_PATH,
    LoggedIn, PASSWORD_PATH, REGISTER_PATH, Registration,
};
use pixelplein_protocol::rooms::DEFAULT_ROOM_USERS;
use pixelplein_protocol::{
    ClientMsg, DoorMode, ErrorCode, ItemId, RoomId, RoomSettings, RoomSummary, RoomTab, ServerMsg,
    TilePos,
};
use pixelplein_server::plein::PLEIN_ID;
use pixelplein_server::{AppState, Db, RoomTiming, ServerConfig, app_with_state};
use tokio::net::TcpListener;

type TestResult = Result<(), BotError>;

const WAIT: Duration = Duration::from_secs(5);
const PASSWORD: &str = "geheimpje";

async fn server() -> String {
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
    tokio::spawn(axum::serve(listener, app_with_state(state)).into_future());
    addr.to_string()
}

fn ws(addr: &str) -> String {
    format!("ws://{addr}/ws")
}

async fn register(addr: &str, name: &str) -> LoggedIn {
    let creds = Registration {
        name: name.to_owned(),
        email: format!("{}@example.nl", name).to_lowercase(),
        password: PASSWORD.to_owned(),
        age_confirmed: true,
    };
    let (status, body) = post_json(addr, REGISTER_PATH, &creds)
        .await
        .expect("request");
    assert_eq!(status, 200, "{body}");
    serde_json::from_str(&body).expect("logged in")
}

/// Registers an account and connects a bot with its token.
async fn player(addr: &str, name: &str) -> Result<(Bot, String), BotError> {
    let session = register(addr, name).await;
    let bot = Bot::login_token(&ws(addr), &session.token).await?;
    Ok((bot, session.token))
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

/// Buys `def` and puts it down from the rugzak; returns its id.
async fn place(bot: &mut Bot, def: &str, pos: TilePos, key: u32) -> Result<ItemId, BotError> {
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
        ServerMsg::ItemPlaced { item } if item.id == id => Some(()),
        _ => None,
    })
    .await?;
    Ok(id)
}

async fn notice(bot: &mut Bot) -> Result<String, BotError> {
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::Notice { text } => Some(text.clone()),
        _ => None,
    })
    .await
}

async fn lock(bot: &mut Bot, name: &str) -> TestResult {
    bot.send(&ClientMsg::UpdateRoom {
        settings: RoomSettings {
            name: name.to_owned(),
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
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::RoomUpdated { room } if room.door == DoorMode::Locked => Some(()),
        _ => None,
    })
    .await
}

/// Reads until the server closes the connection; the last error code.
async fn closed(bot: &mut Bot) -> Option<ErrorCode> {
    let mut last = None;
    loop {
        match bot.recv_timeout(WAIT).await {
            Ok(Some(ServerMsg::Error { code, .. })) => last = Some(code),
            Ok(Some(_)) => {}
            Ok(None) => panic!("the connection stayed open"),
            Err(_) => return last,
        }
    }
}

async fn refusal<T: serde::Serialize>(addr: &str, path: &str, body: &T) -> (u16, AuthErrorCode) {
    let (status, body) = post_json(addr, path, body).await.expect("request");
    let err: AuthError = serde_json::from_str(&body).unwrap_or_else(|_| panic!("{body}"));
    (status, err.code)
}

#[tokio::test]
async fn a_thrown_away_plek_sends_everyone_out_and_gives_spul_back() -> TestResult {
    let addr = server().await;
    let (mut owner, _) = player(&addr, "Eigenaar").await?;
    let (mut helper, _) = player(&addr, "Helper").await?;
    let mut guest = Bot::login(&ws(&addr), "Bezoeker").await?;
    let room = create(&mut owner, "Kelderbar").await?;
    owner.join(room.id).await?;
    owner
        .send(&ClientMsg::GiveRights {
            name: "Helper".into(),
        })
        .await?;
    helper.join(room.id).await?;
    let mine = place(&mut owner, "tafel", TilePos::new(2, 2), 1).await?;
    let theirs = place(&mut helper, "plant", TilePos::new(3, 3), 2).await?;
    guest.join(room.id).await?;

    // Only the owner may throw it away.
    helper
        .send(&ClientMsg::DeleteRoom { room_id: room.id })
        .await?;
    helper.expect_error(ErrorCode::NoRights).await?;
    guest
        .send(&ClientMsg::DeleteRoom { room_id: room.id })
        .await?;
    guest.expect_error(ErrorCode::NoRights).await?;

    owner
        .send(&ClientMsg::DeleteRoom { room_id: room.id })
        .await?;
    let deleted = owner
        .expect(WAIT, |msg| match msg {
            ServerMsg::RoomDeleted { room_id, name } => Some((*room_id, name.clone())),
            _ => None,
        })
        .await?;
    assert_eq!(deleted, (room.id, "Kelderbar".to_owned()));

    // Everyone inside, the owner too, ends up on Het Plein.
    assert!(notice(&mut guest).await?.contains("weggegooid"));
    assert_eq!(guest.arrival().await?.id, PLEIN_ID);
    assert_eq!(owner.arrival().await?.id, PLEIN_ID);
    // Two ways in, so in either order: the plant back, and Het Plein.
    let (mut back, mut arrived) = (None, None);
    while back.is_none() || arrived.is_none() {
        match helper.recv_timeout(WAIT).await? {
            Some(ServerMsg::RugzakAdded { item }) => back = Some(item.id),
            Some(ServerMsg::RoomSnapshot { room, .. }) => arrived = Some(room.id),
            Some(_) => {}
            None => panic!("back {back:?}, arrived {arrived:?}"),
        }
    }
    assert_eq!((back, arrived), (Some(theirs), Some(PLEIN_ID)));

    owner.send(&ClientMsg::ListRugzak).await?;
    let rugzak = owner
        .expect(WAIT, |msg| match msg {
            ServerMsg::Rugzak { items } => Some(items.iter().map(|i| i.id).collect::<Vec<_>>()),
            _ => None,
        })
        .await?;
    assert_eq!(rugzak, [mine]);
    owner
        .send(&ClientMsg::ListRooms { tab: RoomTab::Mine })
        .await?;
    let mine = owner
        .expect(WAIT, |msg| match msg {
            ServerMsg::RoomList { rooms, .. } => Some(rooms.len()),
            _ => None,
        })
        .await?;
    // Only the ingerichte eerste plek is left.
    assert_eq!(mine, 1);

    // It is gone for good.
    guest
        .send(&ClientMsg::JoinRoom {
            room_id: room.id,
            password: None,
        })
        .await?;
    guest.expect_error(ErrorCode::RoomNotFound).await?;
    owner
        .send(&ClientMsg::DeleteRoom { room_id: room.id })
        .await?;
    owner.expect_error(ErrorCode::RoomNotFound).await?;
    // Pixelplein's own Plekken cannot be thrown away.
    owner
        .send(&ClientMsg::DeleteRoom { room_id: PLEIN_ID })
        .await?;
    owner.expect_error(ErrorCode::RoomNotFound).await?;
    Ok(())
}

#[tokio::test]
async fn a_new_password_needs_the_old_one_and_ends_other_sessions() -> TestResult {
    let addr = server().await;
    let first = register(&addr, "Wisselaar").await;
    let creds = |password: &str| Registration {
        name: "Wisselaar".to_owned(),
        email: "wisselaar@example.nl".to_owned(),
        password: password.to_owned(),
        age_confirmed: true,
    };
    let (_, body) = post_json(&addr, LOGIN_PATH, &creds(PASSWORD)).await?;
    let second: LoggedIn = serde_json::from_str(&body).expect("logged in");

    let change = |token: &str, old: &str, new: &str| ChangePassword {
        token: token.to_owned(),
        old_password: old.to_owned(),
        new_password: new.to_owned(),
    };
    assert_eq!(
        refusal(
            &addr,
            PASSWORD_PATH,
            &change(&first.token, "verkeerd!", "nieuwwachtwoord")
        )
        .await,
        (401, AuthErrorCode::WrongPassword)
    );
    assert_eq!(
        refusal(
            &addr,
            PASSWORD_PATH,
            &change(&first.token, PASSWORD, "kort")
        )
        .await,
        (400, AuthErrorCode::BadPassword)
    );
    assert_eq!(
        refusal(
            &addr,
            PASSWORD_PATH,
            &change("onzin", PASSWORD, "nieuwwachtwoord")
        )
        .await,
        (401, AuthErrorCode::NotLoggedIn)
    );
    let (status, body) = post_json(
        &addr,
        PASSWORD_PATH,
        &change(&first.token, PASSWORD, "nieuwwachtwoord"),
    )
    .await?;
    assert_eq!(status, 204, "{body}");

    // This session goes on; the other one ended.
    let mut bot = Bot::login_token(&ws(&addr), &first.token).await?;
    assert_eq!(bot.user().map(|u| u.name.as_str()), Some("Wisselaar"));
    let mut other = Bot::connect(&ws(&addr)).await?;
    other
        .send(&ClientMsg::Hello {
            version: pixelplein_bot::protocol_version(),
            token: Some(second.token),
        })
        .await?;
    other.expect_error(ErrorCode::BadToken).await?;
    assert_eq!(
        refusal(&addr, LOGIN_PATH, &creds(PASSWORD)).await,
        (401, AuthErrorCode::WrongPassword)
    );
    let (status, _) = post_json(&addr, LOGIN_PATH, &creds("nieuwwachtwoord")).await?;
    assert_eq!(status, 200);
    bot.send(&ClientMsg::Ping { nonce: 1 }).await?;
    bot.expect(WAIT, |msg| {
        matches!(msg, ServerMsg::Pong { .. }).then_some(())
    })
    .await
}

#[tokio::test]
async fn a_deleted_account_leaves_nothing_behind() -> TestResult {
    let addr = server().await;
    let (mut leaver, token) = player(&addr, "Vertrekker").await?;
    let (mut stayer, _) = player(&addr, "Blijver").await?;
    let stayer_id = stayer.user().expect("welcome").id;
    let leaver_id = leaver.user().expect("welcome").id;

    // Buren, and each builds in the other's Plek.
    leaver
        .send(&ClientMsg::AskBuur {
            name: "Blijver".into(),
        })
        .await?;
    stayer
        .expect(WAIT, |msg| {
            matches!(msg, ServerMsg::BuurRequested { .. }).then_some(())
        })
        .await?;
    stayer
        .send(&ClientMsg::AnswerBuur {
            user: leaver_id,
            accept: true,
        })
        .await?;
    let own = create(&mut leaver, "Weg").await?;
    let theirs = create(&mut stayer, "Blijft").await?;
    stayer.join(theirs.id).await?;
    stayer
        .send(&ClientMsg::GiveRights {
            name: "Vertrekker".into(),
        })
        .await?;
    leaver.join(theirs.id).await?;
    let left_behind = place(&mut leaver, "tafel", TilePos::new(2, 2), 1).await?;
    leaver.join(own.id).await?;
    leaver
        .send(&ClientMsg::GiveRights {
            name: "Blijver".into(),
        })
        .await?;
    stayer.join(own.id).await?;
    let lent = place(&mut stayer, "plant", TilePos::new(3, 3), 2).await?;
    stayer.join(theirs.id).await?;

    let delete = |password: &str| DeleteAccount {
        token: token.clone(),
        password: password.to_owned(),
    };
    assert_eq!(
        refusal(&addr, DELETE_ACCOUNT_PATH, &delete("verkeerd!")).await,
        (401, AuthErrorCode::WrongPassword)
    );
    let (status, body) = post_json(&addr, DELETE_ACCOUNT_PATH, &delete(PASSWORD)).await?;
    assert_eq!(status, 204, "{body}");

    // The leaver's connection closes.
    assert_eq!(closed(&mut leaver).await, Some(ErrorCode::AccountDeleted));
    // The stayer sees the table go, gets the plant back and loses a Buur.
    let mut removed = false;
    let mut back = None;
    let mut buur_gone = false;
    while !(removed && back.is_some() && buur_gone) {
        match stayer.recv_timeout(WAIT).await? {
            Some(ServerMsg::ItemRemoved { id }) if id == left_behind => removed = true,
            Some(ServerMsg::RugzakAdded { item }) => back = Some(item.id),
            Some(ServerMsg::BuurRemoved { user }) if user == leaver_id => buur_gone = true,
            Some(_) => {}
            None => panic!("removed {removed}, back {back:?}, buur gone {buur_gone}"),
        }
    }
    assert_eq!(back, Some(lent));
    assert_ne!(stayer_id, leaver_id);

    // The account, its token and its Plek are gone; the name is free.
    assert_eq!(
        refusal(
            &addr,
            LOGIN_PATH,
            &Registration {
                name: "Vertrekker".into(),
                email: "vertrekker@example.nl".into(),
                password: PASSWORD.into(),
                age_confirmed: true,
            }
        )
        .await,
        (401, AuthErrorCode::WrongPassword)
    );
    assert_eq!(
        refusal(&addr, DELETE_ACCOUNT_PATH, &delete(PASSWORD)).await,
        (401, AuthErrorCode::NotLoggedIn)
    );
    stayer
        .send(&ClientMsg::JoinRoom {
            room_id: own.id,
            password: None,
        })
        .await?;
    stayer.expect_error(ErrorCode::RoomNotFound).await?;
    register(&addr, "Vertrekker").await;
    Ok(())
}

async fn bell(bot: &mut Bot) -> Result<(pixelplein_protocol::UserId, String), BotError> {
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::Doorbell { user, name } => Some((*user, name.clone())),
        _ => None,
    })
    .await
}

async fn answer(bot: &mut Bot) -> Result<(RoomId, bool), BotError> {
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::BellAnswer { room_id, open } => Some((*room_id, *open)),
        _ => None,
    })
    .await
}

#[tokio::test]
async fn ringing_at_a_locked_door() -> TestResult {
    let addr = server().await;
    let (mut owner, _) = player(&addr, "Eigenaar").await?;
    let mut visitor = Bot::login(&ws(&addr), "Bezoeker").await?;
    let mut other = Bot::login(&ws(&addr), "Anderman").await?;
    let room = create(&mut owner, "Kelderbar").await?;

    // Nobody home: nobody to open.
    visitor
        .send(&ClientMsg::RingBell { room_id: room.id })
        .await?;
    visitor.expect_error(ErrorCode::NoAnswer).await?;
    visitor
        .send(&ClientMsg::RingBell {
            room_id: RoomId(9999),
        })
        .await?;
    visitor.expect_error(ErrorCode::RoomNotFound).await?;

    owner.join(room.id).await?;
    lock(&mut owner, "Kelderbar").await?;
    visitor
        .send(&ClientMsg::JoinRoom {
            room_id: room.id,
            password: None,
        })
        .await?;
    visitor.expect_error(ErrorCode::RoomLocked).await?;

    // Ring; the owner opens.
    visitor
        .send(&ClientMsg::RingBell { room_id: room.id })
        .await?;
    assert!(notice(&mut visitor).await?.contains("Kelderbar"));
    let (user, name) = bell(&mut owner).await?;
    assert_eq!(name, "Bezoeker");
    owner
        .send(&ClientMsg::AnswerBell { user, open: true })
        .await?;
    owner
        .expect(WAIT, |msg| match msg {
            ServerMsg::DoorbellDone { user: u } if *u == user => Some(()),
            _ => None,
        })
        .await?;
    assert_eq!(answer(&mut visitor).await?, (room.id, true));
    assert_eq!(visitor.arrival().await?.id, room.id);

    // The open door was for once: back out, and the door is locked again.
    visitor.join(PLEIN_ID).await?;
    visitor
        .send(&ClientMsg::JoinRoom {
            room_id: room.id,
            password: None,
        })
        .await?;
    visitor.expect_error(ErrorCode::RoomLocked).await?;

    // Ring; the owner says no. A visitor without rights cannot answer.
    other
        .send(&ClientMsg::RingBell { room_id: room.id })
        .await?;
    notice(&mut other).await?;
    let (user, _) = bell(&mut owner).await?;
    owner
        .send(&ClientMsg::AnswerBell { user, open: false })
        .await?;
    assert_eq!(answer(&mut other).await?, (room.id, false));

    // Nobody left who can open: whoever waits hears no.
    other
        .send(&ClientMsg::RingBell { room_id: room.id })
        .await?;
    notice(&mut other).await?;
    bell(&mut owner).await?;
    owner.join(PLEIN_ID).await?;
    assert_eq!(answer(&mut other).await?, (room.id, false));
    Ok(())
}

#[tokio::test]
async fn ringing_at_an_open_door_just_goes_in() -> TestResult {
    let addr = server().await;
    let (mut owner, _) = player(&addr, "Eigenaar").await?;
    let mut visitor = Bot::login(&ws(&addr), "Bezoeker").await?;
    let room = create(&mut owner, "Kelderbar").await?;
    owner.join(room.id).await?;
    visitor
        .send(&ClientMsg::RingBell { room_id: room.id })
        .await?;
    assert_eq!(visitor.arrival().await?.id, room.id);
    visitor
        .send(&ClientMsg::RingBell { room_id: room.id })
        .await?;
    visitor.expect_error(ErrorCode::BadTarget).await?;
    Ok(())
}

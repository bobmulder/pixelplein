//! Integratietests voor uitnodigen: een vriend uitnodigen naar je plek, de
//! melding met de plek erin, een dichte deur die één keer opengaat, en wat
//! geweigerd wordt.

use std::net::SocketAddr;
use std::time::Duration;

use pixelplein_bot::{Bot, BotError, post_json};
use pixelplein_protocol::auth::{LoggedIn, REGISTER_PATH, Registration};
use pixelplein_protocol::rooms::DEFAULT_ROOM_USERS;
use pixelplein_protocol::{
    BuurPlace, ClientMsg, DoorMode, ErrorCode, PLEIN_ID, RoomId, RoomSettings, ServerMsg, UserId,
};
use pixelplein_server::{AppState, Db, RoomTiming, ServerConfig, app_with_state};
use tokio::net::TcpListener;

type TestResult = Result<(), BotError>;

const WAIT: Duration = Duration::from_secs(5);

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

async fn player(addr: &str, name: &str) -> Result<(Bot, UserId), BotError> {
    let creds = Registration {
        name: name.to_owned(),
        email: format!("{}@example.nl", name).to_lowercase(),
        password: "geheimpje".to_owned(),
        age_confirmed: true,
    };
    let (status, body) = post_json(addr, REGISTER_PATH, &creds).await?;
    assert_eq!(status, 200, "{body}");
    let session: LoggedIn = serde_json::from_str(&body).expect("logged in");
    let bot = Bot::login_token(&format!("ws://{addr}/ws"), &session.token).await?;
    let id = bot.user().expect("welcome").id;
    Ok((bot, id))
}

/// `a` en `b` worden vrienden.
async fn vrienden(a: &mut Bot, a_id: UserId, b: &mut Bot, b_name: &str) -> TestResult {
    a.send(&ClientMsg::AskBuur {
        name: b_name.to_owned(),
    })
    .await?;
    b.expect(WAIT, |msg| {
        matches!(msg, ServerMsg::BuurRequested { request } if request.user == a_id).then_some(())
    })
    .await?;
    b.send(&ClientMsg::AnswerBuur {
        user: a_id,
        accept: true,
    })
    .await?;
    a.expect(WAIT, |msg| {
        matches!(msg, ServerMsg::BuurChanged { buur } if buur.name == b_name).then_some(())
    })
    .await
}

async fn enter(bot: &mut Bot, room_id: RoomId) -> TestResult {
    bot.send(&ClientMsg::JoinRoom {
        room_id,
        password: None,
    })
    .await?;
    bot.expect(WAIT, |msg| {
        matches!(msg, ServerMsg::RoomSnapshot { room, .. } if room.id == room_id).then_some(())
    })
    .await
}

async fn refused(bot: &mut Bot) -> Result<ErrorCode, BotError> {
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::Error { code, .. } => Some(*code),
        _ => None,
    })
    .await
}

async fn invite(bot: &mut Bot, user: UserId) -> TestResult {
    bot.send(&ClientMsg::Invite { user }).await
}

#[tokio::test]
async fn een_vriend_uitnodigen_door_een_dichte_deur() -> TestResult {
    let addr = server().await;
    let (mut mira, mira_id) = player(&addr, "Mira").await?;
    let (mut sem, sem_id) = player(&addr, "Sem").await?;
    let (mut lot, lot_id) = player(&addr, "Lot").await?;
    vrienden(&mut mira, mira_id, &mut sem, "Sem").await?;
    vrienden(&mut sem, sem_id, &mut lot, "Lot").await?;

    // Niet in een plek: niemand om naartoe uit te nodigen.
    invite(&mut mira, sem_id).await?;
    assert_eq!(refused(&mut mira).await?, ErrorCode::NotInRoom);

    // Mira maakt een privé plek; Sem staat op Het Plein.
    mira.send(&ClientMsg::CreateRoom {
        name: "Zolder van Mira".to_owned(),
        layout: "kamertje".to_owned(),
    })
    .await?;
    let zolder = mira
        .expect(WAIT, |msg| match msg {
            ServerMsg::RoomCreated { room } => Some(room.id),
            _ => None,
        })
        .await?;
    enter(&mut mira, zolder).await?;
    mira.send(&ClientMsg::UpdateRoom {
        settings: RoomSettings {
            name: "Zolder van Mira".to_owned(),
            description: String::new(),
            door: DoorMode::Private,
            password: None,
            max_users: DEFAULT_ROOM_USERS,
            wall: 0,
            floor: 0,
            ..RoomSettings::default()
        },
    })
    .await?;
    mira.expect(WAIT, |msg| {
        matches!(msg, ServerMsg::RoomUpdated { room } if room.door == DoorMode::Private)
            .then_some(())
    })
    .await?;
    enter(&mut sem, PLEIN_ID).await?;
    sem.send(&ClientMsg::JoinRoom {
        room_id: zolder,
        password: None,
    })
    .await?;
    assert_eq!(refused(&mut sem).await?, ErrorCode::RoomPrivate);

    // Lot is geen vriend van Mira.
    invite(&mut mira, lot_id).await?;
    assert_eq!(refused(&mut mira).await?, ErrorCode::NotBuren);

    // Mira nodigt Sem uit: Sem krijgt de plek, Mira een bevestiging.
    invite(&mut mira, sem_id).await?;
    let notice = mira
        .expect(WAIT, |msg| match msg {
            ServerMsg::Notice { text } => Some(text.clone()),
            _ => None,
        })
        .await?;
    assert!(notice.contains("Sem"), "{notice}");
    let (from, name, room) = sem
        .expect(WAIT, |msg| match msg {
            ServerMsg::Invited { user, name, room } => Some((*user, name.clone(), room.clone())),
            _ => None,
        })
        .await?;
    assert_eq!((from, name.as_str()), (mira_id, "Mira"));
    assert_eq!(
        room,
        BuurPlace {
            id: zolder,
            name: "Zolder van Mira".to_owned()
        }
    );

    // Ga erheen: de privé deur gaat voor Sem open.
    enter(&mut sem, zolder).await?;

    // Wie er al is, hoeft niet uitgenodigd.
    invite(&mut mira, sem_id).await?;
    assert_eq!(refused(&mut mira).await?, ErrorCode::BadTarget);

    // Sem mag hier niet bouwen en kan Lot dus niet door de dichte deur
    // uitnodigen.
    invite(&mut sem, lot_id).await?;
    assert_eq!(refused(&mut sem).await?, ErrorCode::NoRights);

    // De uitnodiging is opgebruikt: wie weggaat, moet opnieuw uitgenodigd.
    enter(&mut sem, PLEIN_ID).await?;
    sem.send(&ClientMsg::JoinRoom {
        room_id: zolder,
        password: None,
    })
    .await?;
    assert_eq!(refused(&mut sem).await?, ErrorCode::RoomPrivate);
    Ok(())
}

#[tokio::test]
async fn naar_een_open_plek_niet_na_blokkeren_en_niet_naar_wie_offline_is() -> TestResult {
    let addr = server().await;
    let (mut mira, mira_id) = player(&addr, "Mira").await?;
    let (mut sem, sem_id) = player(&addr, "Sem").await?;
    vrienden(&mut mira, mira_id, &mut sem, "Sem").await?;

    // Het Plein is open: iedere vriend mag uitnodigen.
    enter(&mut mira, PLEIN_ID).await?;
    invite(&mut mira, sem_id).await?;
    let room = sem
        .expect(WAIT, |msg| match msg {
            ServerMsg::Invited { room, .. } => Some(room.id),
            _ => None,
        })
        .await?;
    assert_eq!(room, PLEIN_ID);

    // Wie blokkeert, is geen vriend meer: geen uitnodigingen meer.
    sem.send(&ClientMsg::Block { user: mira_id }).await?;
    mira.expect(WAIT, |msg| {
        matches!(msg, ServerMsg::BuurRemoved { user } if *user == sem_id).then_some(())
    })
    .await?;
    invite(&mut mira, sem_id).await?;
    assert_eq!(refused(&mut mira).await?, ErrorCode::NotBuren);
    sem.send(&ClientMsg::Unblock { user: mira_id }).await?;
    vrienden(&mut mira, mira_id, &mut sem, "Sem").await?;

    // Wie offline is, krijgt geen uitnodiging.
    drop(sem);
    mira.expect(WAIT, |msg| {
        matches!(msg, ServerMsg::BuurChanged { buur } if buur.user == sem_id && !buur.online)
            .then_some(())
    })
    .await?;
    invite(&mut mira, sem_id).await?;
    assert_eq!(refused(&mut mira).await?, ErrorCode::BuurAway);
    Ok(())
}

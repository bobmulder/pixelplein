//! De lijsten van de Plattegrond die over de speler zelf gaan (Net
//! bezocht, Vaak hier, Bij buren) en de knop Zomaar ergens heen.

use std::net::SocketAddr;
use std::time::Duration;

use pixelplein_bot::{Bot, BotError, account_token};
use pixelplein_protocol::rooms::DEFAULT_ROOM_USERS;
use pixelplein_protocol::{
    ClientMsg, DoorMode, ErrorCode, RoomId, RoomSettings, RoomSummary, RoomTab, ServerMsg,
};
use pixelplein_server::plein::{CAFE_ID, PLEIN_ID};
use pixelplein_server::{AppState, Db, ServerConfig, app_with_state};
use tokio::net::TcpListener;

type TestResult = Result<(), BotError>;

const WAIT: Duration = Duration::from_secs(5);

async fn server() -> String {
    let db = Db::memory().await.expect("database");
    let state = AppState::new(ServerConfig::default(), db);
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr: SocketAddr = listener.local_addr().expect("local addr");
    tokio::spawn(axum::serve(listener, app_with_state(state)).into_future());
    addr.to_string()
}

async fn player(addr: &str, name: &str) -> Result<Bot, BotError> {
    let url = format!("ws://{addr}/ws");
    let token = account_token(&url, name).await?;
    Bot::login_token(&url, &token).await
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

async fn list(bot: &mut Bot, tab: RoomTab) -> Result<Vec<RoomSummary>, BotError> {
    bot.send(&ClientMsg::ListRooms { tab: tab.clone() }).await?;
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::RoomList { tab: t, rooms } if *t == tab => Some(rooms.clone()),
        _ => None,
    })
    .await
}

fn ids(rooms: &[RoomSummary]) -> Vec<RoomId> {
    rooms.iter().map(|r| r.id).collect()
}

/// Visits are saved without waiting for them.
async fn saved() {
    tokio::time::sleep(Duration::from_millis(200)).await;
}

async fn set_door(owner: &mut Bot, name: &str, door: DoorMode) -> TestResult {
    owner
        .send(&ClientMsg::UpdateRoom {
            settings: RoomSettings {
                name: name.into(),
                description: String::new(),
                door,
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
            ServerMsg::RoomUpdated { room } if room.door == door => Some(()),
            _ => None,
        })
        .await
}

#[tokio::test]
async fn net_bezocht_and_vaak_hier_follow_where_you_go() -> TestResult {
    let addr = server().await;
    let mut owner = player(&addr, "Bouwer").await?;
    let mut fan = player(&addr, "Fan").await?;
    let kelder = create(&mut owner, "Kelderbar").await?;
    let zolder = create(&mut owner, "Zolderkamer").await?;

    // Nothing yet.
    assert!(list(&mut fan, RoomTab::Recent).await?.is_empty());
    assert!(list(&mut fan, RoomTab::Frequent).await?.is_empty());

    for room in [kelder.id, PLEIN_ID, kelder.id, zolder.id] {
        fan.join(room).await?;
    }
    saved().await;
    // Last first; where you are now is not in it.
    let recent = list(&mut fan, RoomTab::Recent).await?;
    assert_eq!(ids(&recent), [kelder.id, PLEIN_ID]);
    assert_eq!(recent[0].owner.as_deref(), Some("Bouwer"));
    assert_eq!(recent[1].owner, None);
    // Only where you came twice or more.
    assert_eq!(ids(&list(&mut fan, RoomTab::Frequent).await?), [kelder.id]);
    // Someone else's visits are not yours.
    assert!(list(&mut owner, RoomTab::Recent).await?.is_empty());

    // A Plek that turns private leaves the lists of who is not welcome.
    owner.join(kelder.id).await?;
    set_door(&mut owner, "Kelderbar", DoorMode::Private).await?;
    assert!(list(&mut fan, RoomTab::Frequent).await?.is_empty());
    Ok(())
}

#[tokio::test]
async fn bij_buren_shows_where_your_buren_are() -> TestResult {
    let addr = server().await;
    let mut mira = player(&addr, "Mira").await?;
    let mut noor = player(&addr, "Noor").await?;
    let mut sem = player(&addr, "Sem").await?;
    let noor_id = noor.user().expect("welcome").id;
    let mira_id = mira.user().expect("welcome").id;
    mira.send(&ClientMsg::AskBuur {
        name: "Noor".into(),
    })
    .await?;
    noor.expect(WAIT, |msg| match msg {
        ServerMsg::BuurRequested { request } if request.user == mira_id => Some(()),
        _ => None,
    })
    .await?;
    noor.send(&ClientMsg::AnswerBuur {
        user: mira_id,
        accept: true,
    })
    .await?;
    mira.expect(WAIT, |msg| match msg {
        ServerMsg::BuurChanged { buur } if buur.user == noor_id => Some(()),
        _ => None,
    })
    .await?;

    assert!(list(&mut mira, RoomTab::Buren).await?.is_empty());
    noor.join(CAFE_ID).await?;
    sem.join(PLEIN_ID).await?;
    let places = list(&mut mira, RoomTab::Buren).await?;
    // Only Noor is a Buur; Sem on the Plein is not.
    assert_eq!(ids(&places), [CAFE_ID]);
    assert_eq!(places[0].buren, ["Noor"]);
    assert_eq!(places[0].users, 1);
    // The other lists name no Buren.
    let plein = list(&mut mira, RoomTab::Plein).await?;
    assert!(plein.iter().all(|r| r.buren.is_empty()));
    Ok(())
}

#[tokio::test]
async fn zomaar_ergens_heen_picks_an_open_plek_with_people() -> TestResult {
    let addr = server().await;
    let mut owner = player(&addr, "Bouwer").await?;
    let mut fan = player(&addr, "Fan").await?;
    let kelder = create(&mut owner, "Kelderbar").await?;
    owner.join(kelder.id).await?;
    fan.join(PLEIN_ID).await?;

    // The only other Plek with people.
    fan.send(&ClientMsg::RandomRoom).await?;
    assert_eq!(fan.arrival().await?.id, kelder.id);

    // A locked door is not for everyone: Het Plein then.
    set_door(&mut owner, "Kelderbar", DoorMode::Locked).await?;
    fan.send(&ClientMsg::RandomRoom).await?;
    assert_eq!(fan.arrival().await?.id, PLEIN_ID);

    // From Het Plein there is nowhere else to go.
    fan.send(&ClientMsg::RandomRoom).await?;
    let message = fan.expect_error(ErrorCode::RoomNotFound).await?;
    assert!(message.contains("nergens anders"), "{message}");
    Ok(())
}

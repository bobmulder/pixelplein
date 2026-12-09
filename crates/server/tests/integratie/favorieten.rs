//! Favoriete plekken: een ster bij een plek, en de tab Favorieten van de
//! Plattegrond.

use std::net::SocketAddr;
use std::time::Duration;

use pixelplein_bot::{Bot, BotError, account_token};
use pixelplein_protocol::rooms::DEFAULT_ROOM_USERS;
use pixelplein_protocol::{
    ClientMsg, DoorMode, ErrorCode, RoomId, RoomSettings, RoomSummary, RoomTab, ServerMsg,
};
use pixelplein_server::plein::PLEIN_ID;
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

/// Lists and stars share one limit: five per two seconds.
async fn breather() {
    tokio::time::sleep(Duration::from_millis(2100)).await;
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

async fn star(bot: &mut Bot, room_id: RoomId, favorite: bool) -> Result<(), BotError> {
    bot.send(&ClientMsg::SetFavorite { room_id, favorite })
        .await?;
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::Favorite {
            room_id: r,
            favorite: f,
        } if *r == room_id && *f == favorite => Some(()),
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

#[tokio::test]
async fn a_star_puts_a_plek_in_the_favorieten() -> TestResult {
    let addr = server().await;
    let mut owner = player(&addr, "Bouwer").await?;
    let mut fan = player(&addr, "Fan").await?;
    let kelder = create(&mut owner, "Kelderbar").await?;
    let zolder = create(&mut owner, "Zolderkamer").await?;

    // Nothing yet.
    assert!(list(&mut fan, RoomTab::Favorites).await?.is_empty());

    // Players' Plekken and Pixelplein's own both take a star; the last
    // star comes first.
    star(&mut fan, kelder.id, true).await?;
    star(&mut fan, PLEIN_ID, true).await?;
    star(&mut fan, zolder.id, true).await?;
    breather().await;
    let favorites = list(&mut fan, RoomTab::Favorites).await?;
    assert_eq!(ids(&favorites), [zolder.id, PLEIN_ID, kelder.id]);
    assert!(favorites.iter().all(|r| r.favorite));
    assert_eq!(favorites[1].owner, None);

    // The other tabs show the star too, but only to who set it.
    let plein = list(&mut fan, RoomTab::Plein).await?;
    assert!(plein.iter().any(|r| r.id == PLEIN_ID && r.favorite));
    assert!(
        plein
            .iter()
            .filter(|r| r.id != PLEIN_ID)
            .all(|r| !r.favorite)
    );
    let search = RoomTab::Search {
        query: "kamer".into(),
    };
    let found = list(&mut fan, search.clone()).await?;
    assert_eq!(ids(&found), [zolder.id]);
    assert!(found[0].favorite);
    let found = list(&mut owner, search).await?;
    assert!(!found[0].favorite);

    // A Plek that does not exist gets no star.
    fan.send(&ClientMsg::SetFavorite {
        room_id: RoomId(9999),
        favorite: true,
    })
    .await?;
    fan.expect_error(ErrorCode::RoomNotFound).await?;
    breather().await;

    // Off again.
    star(&mut fan, zolder.id, false).await?;
    assert_eq!(
        ids(&list(&mut fan, RoomTab::Favorites).await?),
        [PLEIN_ID, kelder.id]
    );

    // A Plek that turns private leaves the list of who is not welcome
    // there, and comes back when it opens again.
    let mut private = RoomSettings {
        name: "Kelderbar".into(),
        description: String::new(),
        door: DoorMode::Private,
        password: None,
        max_users: DEFAULT_ROOM_USERS,
        wall: 0,
        floor: 0,
        ..RoomSettings::default()
    };
    owner.join(kelder.id).await?;
    owner
        .send(&ClientMsg::UpdateRoom {
            settings: private.clone(),
        })
        .await?;
    owner
        .expect(WAIT, |msg| match msg {
            ServerMsg::RoomUpdated { room } if room.door == DoorMode::Private => Some(()),
            _ => None,
        })
        .await?;
    assert_eq!(ids(&list(&mut fan, RoomTab::Favorites).await?), [PLEIN_ID]);
    private.door = DoorMode::Open;
    owner
        .send(&ClientMsg::UpdateRoom { settings: private })
        .await?;
    owner
        .expect(WAIT, |msg| match msg {
            ServerMsg::RoomUpdated { room } if room.door == DoorMode::Open => Some(()),
            _ => None,
        })
        .await?;
    assert_eq!(
        ids(&list(&mut fan, RoomTab::Favorites).await?),
        [PLEIN_ID, kelder.id]
    );
    Ok(())
}

//! Integration tests for Knopen, the Markt and the rugzak (M10): the daily
//! bonus, buying (a double click buys once, quick clicks each buy one up
//! to the limit, the balance never goes below zero) and putting spul down from the rugzak and picking it up again.

use std::net::SocketAddr;
use std::time::Duration;

use pixelplein_bot::{Bot, BotError, post_json};
use pixelplein_protocol::auth::{LOGIN_PATH, LoggedIn, REGISTER_PATH, Registration};
use pixelplein_protocol::markt::{DAY_BONUS, PAY, START_KNOPEN};
use pixelplein_protocol::{
    ClientMsg, ErrorCode, ItemId, ItemState, PROEFPLEK_ID, RoomSummary, RugzakItem, ServerMsg,
    TilePos,
};
use pixelplein_server::{AppState, Db, RoomTiming, ServerConfig, app_with_state};
use tokio::net::TcpListener;

type TestResult = Result<(), BotError>;

const WAIT: Duration = Duration::from_secs(5);

async fn server() -> String {
    server_paying_every(Duration::from_secs(600)).await
}

async fn server_paying_every(pay_interval: Duration) -> String {
    let config = ServerConfig {
        pay_interval,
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

/// Logs in (registering first with `path` = REGISTER_PATH) and returns the
/// bot with the wallet and rugzak that came with the welcome.
async fn player(
    addr: &str,
    name: &str,
    path: &str,
) -> Result<(Bot, (u32, u32), Vec<RugzakItem>), BotError> {
    let creds = Registration {
        name: name.to_owned(),
        email: format!("{}@example.nl", name).to_lowercase(),
        password: "geheimpje".to_owned(),
        age_confirmed: true,
    };
    let (status, body) = post_json(addr, path, &creds).await?;
    assert_eq!(status, 200, "{body}");
    let session: LoggedIn = serde_json::from_str(&body).expect("logged in");
    let mut bot = Bot::login_token(&format!("ws://{addr}/ws"), &session.token).await?;
    let wallet = wallet(&mut bot).await?;
    let rugzak = bot
        .expect(WAIT, |msg| match msg {
            ServerMsg::Rugzak { items } => Some(items.clone()),
            _ => None,
        })
        .await?;
    Ok((bot, wallet, rugzak))
}

async fn wallet(bot: &mut Bot) -> Result<(u32, u32), BotError> {
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::Wallet { knopen, bonus } => Some((*knopen, *bonus)),
        _ => None,
    })
    .await
}

async fn bought(bot: &mut Bot, key: u32) -> Result<RugzakItem, BotError> {
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::Bought { key: k, item } if *k == key => Some(item.clone()),
        _ => None,
    })
    .await
}

async fn buy(bot: &mut Bot, def: &str, key: u32) -> TestResult {
    bot.send(&ClientMsg::Buy {
        def: def.to_owned(),
        key,
    })
    .await
}

async fn rugzak(bot: &mut Bot) -> Result<Vec<RugzakItem>, BotError> {
    bot.send(&ClientMsg::ListRugzak).await?;
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::Rugzak { items } => Some(items.clone()),
        _ => None,
    })
    .await
}

async fn create(bot: &mut Bot, name: &str) -> Result<RoomSummary, BotError> {
    bot.send(&ClientMsg::CreateRoom {
        name: name.to_owned(),
        layout: "woonkamer".to_owned(),
    })
    .await?;
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::RoomCreated { room } => Some(room.clone()),
        _ => None,
    })
    .await
}

async fn placed(bot: &mut Bot, id: ItemId) -> Result<ItemState, BotError> {
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::ItemPlaced { item } if item.id == id => Some(item.clone()),
        _ => None,
    })
    .await
}

#[tokio::test]
async fn the_daily_bonus_comes_once_a_day() -> TestResult {
    let addr = server().await;
    let (bot, wallet, items) = player(&addr, "Vroegop", REGISTER_PATH).await?;
    assert_eq!(wallet, (START_KNOPEN + DAY_BONUS, DAY_BONUS));
    assert!(items.is_empty());
    bot.close().await;
    let (_bot, wallet, _) = player(&addr, "Vroegop", LOGIN_PATH).await?;
    assert_eq!(
        wallet,
        (START_KNOPEN + DAY_BONUS, 0),
        "only the first visit"
    );
    Ok(())
}

#[tokio::test]
async fn time_in_a_plek_earns_knopen() -> TestResult {
    let addr = server_paying_every(Duration::from_millis(300)).await;
    let (mut bot, (start, _), _) = player(&addr, "Blijver", REGISTER_PATH).await?;
    bot.send(&ClientMsg::JoinRoom {
        room_id: PROEFPLEK_ID,
        password: None,
    })
    .await?;
    assert_eq!(wallet(&mut bot).await?, (start + PAY, 0));
    let notice = bot
        .expect(WAIT, |msg| match msg {
            ServerMsg::Notice { text } => Some(text.clone()),
            _ => None,
        })
        .await?;
    assert!(notice.contains("Knopen erbij"), "{notice}");
    assert_eq!(wallet(&mut bot).await?, (start + 2 * PAY, 0));
    Ok(())
}

#[tokio::test]
async fn a_double_click_buys_once() -> TestResult {
    let addr = server().await;
    let (mut bot, (start, _), _) = player(&addr, "Dubbel", REGISTER_PATH).await?;
    // The same purchase twice, straight after each other.
    buy(&mut bot, "stoel", 1).await?;
    buy(&mut bot, "stoel", 1).await?;
    let first = bought(&mut bot, 1).await?;
    assert_eq!(wallet(&mut bot).await?.0, start - 10);
    let second = bought(&mut bot, 1).await?;
    assert_eq!(wallet(&mut bot).await?.0, start - 10, "not charged again");
    assert_eq!(first, second);
    assert_eq!(rugzak(&mut bot).await?, vec![first.clone()]);

    // A new click is a new purchase.
    buy(&mut bot, "stoel", 2).await?;
    let third = bought(&mut bot, 2).await?;
    assert_ne!(third.id, first.id);
    assert_eq!(wallet(&mut bot).await?.0, start - 20);
    Ok(())
}

#[tokio::test]
async fn snel_achter_elkaar_kopen_lukt_tot_de_limiet() -> TestResult {
    use pixelplein_server::limits::BUY_LIMIT;

    let addr = server().await;
    let (mut bot, (start, _), _) = player(&addr, "Snelle", REGISTER_PATH).await?;
    // Alle aankopen meteen achter elkaar, zonder op een antwoord te wachten.
    let limit = u32::try_from(BUY_LIMIT).expect("klein");
    for key in 1..=limit + 1 {
        buy(&mut bot, "stoel", key).await?;
    }
    for key in 1..=limit {
        bought(&mut bot, key).await?;
        assert_eq!(wallet(&mut bot).await?.0, start - 10 * key);
    }
    // Eén te veel: niet afgerekend.
    bot.expect_error(ErrorCode::RateLimited).await?;
    assert_eq!(rugzak(&mut bot).await?.len(), BUY_LIMIT);

    // Kopen telt niet mee voor het bouwen: zetten mag meteen.
    let room = create(&mut bot, "Snelle kamer").await?;
    bot.join(room.id).await?;
    let stoel = rugzak(&mut bot).await?[0].id;
    bot.send(&ClientMsg::PlaceOwned {
        id: stoel,
        pos: TilePos::new(3, 3),
        rot: 0,
    })
    .await?;
    placed(&mut bot, stoel).await?;
    Ok(())
}

#[tokio::test]
async fn odd_purchases_are_refused_and_knopen_never_go_below_zero() -> TestResult {
    let addr = server().await;

    let (mut bot, (start, _), _) = player(&addr, "Zuinig", REGISTER_PATH).await?;
    buy(&mut bot, "kasteel", 1).await?;
    bot.expect_error(ErrorCode::NotForSale).await?;
    let mut left = start;
    let mut key = 10;
    loop {
        key += 1;
        buy(&mut bot, "teleportplaat", key).await?;
        let answer = bot
            .expect(WAIT, |msg| match msg {
                ServerMsg::Wallet { knopen, .. } => Some(Ok(*knopen)),
                ServerMsg::Error { code, .. } => Some(Err(*code)),
                _ => None,
            })
            .await?;
        match answer {
            Ok(knopen) => {
                assert_eq!(knopen, left - 30);
                left = knopen;
            }
            Err(code) => {
                assert_eq!(code, ErrorCode::NotEnoughKnopen);
                break;
            }
        }
        // Stay under the rate limit for buying.
        tokio::time::sleep(Duration::from_millis(120)).await;
    }
    assert!(left < 30);
    assert_eq!(rugzak(&mut bot).await?.len(), (start / 30) as usize);
    Ok(())
}

#[tokio::test]
async fn spul_goes_from_the_rugzak_into_a_plek_and_back() -> TestResult {
    let addr = server().await;
    let (mut owner, _, _) = player(&addr, "Woner", REGISTER_PATH).await?;
    let (mut helper, _, _) = player(&addr, "Helper", REGISTER_PATH).await?;
    let room = create(&mut owner, "Woonkamer").await?;
    owner.join(room.id).await?;

    // New spul from the catalogue only goes where everyone builds.
    owner
        .send(&ClientMsg::PlaceItem {
            def: "stoel".into(),
            pos: TilePos::new(2, 2),
            rot: 0,
        })
        .await?;
    owner.expect_error(ErrorCode::NotForSale).await?;

    buy(&mut owner, "tafel", 1).await?;
    let table = bought(&mut owner, 1).await?;
    owner
        .send(&ClientMsg::PlaceOwned {
            id: table.id,
            pos: TilePos::new(3, 3),
            rot: 0,
        })
        .await?;
    let item = placed(&mut owner, table.id).await?;
    assert_eq!((item.def.as_str(), item.pos), ("tafel", TilePos::new(3, 3)));
    assert!(rugzak(&mut owner).await?.is_empty());
    // Once placed, it is no longer in the rugzak.
    owner
        .send(&ClientMsg::PlaceOwned {
            id: table.id,
            pos: TilePos::new(5, 5),
            rot: 0,
        })
        .await?;
    owner.expect_error(ErrorCode::NotForSale).await?;

    // A helper puts down spul of their own; not someone else's.
    owner
        .send(&ClientMsg::GiveRights {
            name: "Helper".into(),
        })
        .await?;
    helper.join(room.id).await?;
    buy(&mut helper, "lamp", 1).await?;
    let lamp = bought(&mut helper, 1).await?;
    buy(&mut owner, "plant", 2).await?;
    let plant = bought(&mut owner, 2).await?;
    helper
        .send(&ClientMsg::PlaceOwned {
            id: plant.id,
            pos: TilePos::new(1, 1),
            rot: 0,
        })
        .await?;
    helper.expect_error(ErrorCode::NotForSale).await?;
    helper
        .send(&ClientMsg::PlaceOwned {
            id: lamp.id,
            pos: TilePos::new(1, 1),
            rot: 0,
        })
        .await?;
    placed(&mut owner, lamp.id).await?;

    // The owner tidies up: the lamp goes back into the helper's rugzak.
    owner.send(&ClientMsg::PickupItem { id: lamp.id }).await?;
    let back = helper
        .expect(WAIT, |msg| match msg {
            ServerMsg::RugzakAdded { item } => Some(item.clone()),
            _ => None,
        })
        .await?;
    assert_eq!(back, lamp);
    assert_eq!(rugzak(&mut helper).await?, vec![lamp.clone()]);
    assert_eq!(rugzak(&mut owner).await?, vec![plant.clone()]);

    // Spul from the rugzak does not go into the Proefplek.
    helper.join(PROEFPLEK_ID).await?;
    helper
        .send(&ClientMsg::PlaceOwned {
            id: lamp.id,
            pos: TilePos::new(3, 3),
            rot: 0,
        })
        .await?;
    helper.expect_error(ErrorCode::NotForSale).await?;
    Ok(())
}

#[tokio::test]
async fn spul_comes_in_colours_for_the_same_price() -> TestResult {
    let addr = server().await;
    let (mut owner, (start, _), _) = player(&addr, "Kleurtje", REGISTER_PATH).await?;
    buy(&mut owner, "stoel#2", 1).await?;
    let chair = bought(&mut owner, 1).await?;
    assert_eq!(chair.def, "stoel#2");
    assert_eq!(wallet(&mut owner).await?.0, start - 10, "as a stoel costs");
    // Colours an item does not come in are not for sale.
    buy(&mut owner, "stoel#9", 2).await?;
    owner.expect_error(ErrorCode::NotForSale).await?;
    buy(&mut owner, "stoel#x", 3).await?;
    owner.expect_error(ErrorCode::NotForSale).await?;

    let room = create(&mut owner, "Kleurkamer").await?;
    owner.join(room.id).await?;
    owner
        .send(&ClientMsg::PlaceOwned {
            id: chair.id,
            pos: TilePos::new(3, 3),
            rot: 0,
        })
        .await?;
    let item = placed(&mut owner, chair.id).await?;
    assert_eq!(item.def, "stoel#2", "it keeps its colour in the plek");
    Ok(())
}

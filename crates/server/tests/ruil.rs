//! Integration tests for ruilen (M12): a whole ruil, a change after
//! agreeing or confirming, stopping, a connection that breaks in the
//! middle, spul that disappears before the swap, and what is refused.

use std::net::SocketAddr;
use std::time::Duration;

use pixelplein_bot::{Bot, BotError, post_json};
use pixelplein_protocol::auth::{LoggedIn, REGISTER_PATH, Registration};
use pixelplein_protocol::{
    ClientMsg, ErrorCode, ItemId, PLEIN_ID, RoomSummary, RugzakItem, RuilView, ServerMsg, TilePos,
    UserId,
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

struct Player {
    bot: Bot,
    id: UserId,
    name: String,
}

/// A new account that bought `defs` and stands on the Plein.
async fn player(
    addr: &str,
    name: &str,
    defs: &[&str],
) -> Result<(Player, Vec<RugzakItem>), BotError> {
    let creds = Registration {
        name: name.to_owned(),
        email: format!("{}@example.nl", name).to_lowercase(),
        password: "geheimpje".to_owned(),
        age_confirmed: true,
    };
    let (status, body) = post_json(addr, REGISTER_PATH, &creds).await?;
    assert_eq!(status, 200, "{body}");
    let session: LoggedIn = serde_json::from_str(&body).expect("logged in");
    let mut bot = Bot::login_token(&format!("ws://{addr}/ws"), &session.token).await?;
    let id = bot.user().expect("welcome").id;
    bot.expect(WAIT, |msg| {
        matches!(msg, ServerMsg::Buren { .. }).then_some(())
    })
    .await?;
    let mut items = Vec::new();
    for (key, def) in (1..).zip(defs) {
        bot.send(&ClientMsg::Buy {
            def: (*def).to_owned(),
            key,
        })
        .await?;
        items.push(
            bot.expect(WAIT, |msg| match msg {
                ServerMsg::Bought { item, .. } => Some(item.clone()),
                _ => None,
            })
            .await?,
        );
    }
    bot.join(PLEIN_ID).await?;
    Ok((
        Player {
            bot,
            id,
            name: name.to_owned(),
        },
        items,
    ))
}

async fn make_buren(a: &mut Player, b: &mut Player) -> TestResult {
    a.bot
        .send(&ClientMsg::AskBuur {
            name: b.name.clone(),
        })
        .await?;
    b.bot
        .expect(WAIT, |msg| {
            matches!(msg, ServerMsg::BuurRequested { .. }).then_some(())
        })
        .await?;
    b.bot
        .send(&ClientMsg::AnswerBuur {
            user: a.id,
            accept: true,
        })
        .await?;
    let b_id = b.id;
    a.bot
        .expect(WAIT, |msg| match msg {
            ServerMsg::BuurChanged { buur } if buur.user == b_id => Some(()),
            _ => None,
        })
        .await
}

async fn state(bot: &mut Bot) -> Result<RuilView, BotError> {
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::RuilState { ruil } => Some(ruil.clone()),
        _ => None,
    })
    .await
}

async fn closed(bot: &mut Bot) -> Result<String, BotError> {
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::RuilClosed { reason } => Some(reason.clone()),
        _ => None,
    })
    .await
}

async fn done(bot: &mut Bot) -> Result<(Vec<ItemId>, Vec<RugzakItem>), BotError> {
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::RuilDone { gave, got } => Some((gave.clone(), got.clone())),
        _ => None,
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

/// `a` asks `b` to ruil and `b` says yes: both see an empty ruil.
async fn open(a: &mut Player, b: &mut Player) -> TestResult {
    a.bot.send(&ClientMsg::RuilAsk { user: b.id }).await?;
    let a_id = a.id;
    let name = b
        .bot
        .expect(WAIT, |msg| match msg {
            ServerMsg::RuilAsked { user, name } if *user == a_id => Some(name.clone()),
            _ => None,
        })
        .await?;
    assert_eq!(name, a.name);
    b.bot
        .send(&ClientMsg::RuilAnswer {
            user: a.id,
            accept: true,
        })
        .await?;
    let seen_by_a = state(&mut a.bot).await?;
    let seen_by_b = state(&mut b.bot).await?;
    assert_eq!((seen_by_a.with, seen_by_b.with), (b.id, a.id));
    assert!(seen_by_a.mine.is_empty() && seen_by_a.theirs.is_empty());
    Ok(())
}

async fn offer(p: &mut Player, items: &[&RugzakItem]) -> TestResult {
    p.bot
        .send(&ClientMsg::RuilOffer {
            items: items.iter().map(|i| i.id).collect(),
        })
        .await
}

/// Both press the button once: agree, or confirm when both agreed.
async fn both_press(a: &mut Player, b: &mut Player) -> Result<(RuilView, RuilView), BotError> {
    a.bot.send(&ClientMsg::RuilAgree).await?;
    state(&mut a.bot).await?;
    state(&mut b.bot).await?;
    b.bot.send(&ClientMsg::RuilAgree).await?;
    Ok((state(&mut a.bot).await?, state(&mut b.bot).await?))
}

async fn two(addr: &str) -> Result<(Player, Vec<RugzakItem>, Player, Vec<RugzakItem>), BotError> {
    let (mut mira, mira_items) = player(addr, "Mira", &["stoel", "plant"]).await?;
    let (mut noor, noor_items) = player(addr, "Noor", &["lamp"]).await?;
    make_buren(&mut mira, &mut noor).await?;
    Ok((mira, mira_items, noor, noor_items))
}

#[tokio::test]
async fn a_whole_ruil_and_a_change_after_confirming() -> TestResult {
    let addr = server().await;
    let (mut mira, mira_items, mut noor, noor_items) = two(&addr).await?;
    let (stoel, plant, lamp) = (&mira_items[0], &mira_items[1], &noor_items[0]);
    open(&mut mira, &mut noor).await?;

    offer(&mut mira, &[stoel]).await?;
    assert_eq!(state(&mut mira.bot).await?.mine, vec![stoel.clone()]);
    assert_eq!(state(&mut noor.bot).await?.theirs, vec![stoel.clone()]);
    offer(&mut noor, &[lamp]).await?;
    state(&mut mira.bot).await?;
    state(&mut noor.bot).await?;

    // Both agree, Mira confirms; then Mira adds the plant: everything
    // starts over.
    let (a, b) = both_press(&mut mira, &mut noor).await?;
    assert!(a.both_agree() && b.both_agree());
    mira.bot.send(&ClientMsg::RuilAgree).await?;
    assert!(state(&mut mira.bot).await?.i_confirm);
    assert!(state(&mut noor.bot).await?.they_confirm);
    offer(&mut mira, &[stoel, plant]).await?;
    let a = state(&mut mira.bot).await?;
    let b = state(&mut noor.bot).await?;
    for view in [&a, &b] {
        assert!(!view.i_agree && !view.they_agree && !view.i_confirm && !view.they_confirm);
    }
    assert_eq!(b.theirs.len(), 2);

    // Agree twice; then the swap.
    both_press(&mut mira, &mut noor).await?;
    mira.bot.send(&ClientMsg::RuilAgree).await?;
    state(&mut mira.bot).await?;
    state(&mut noor.bot).await?;
    noor.bot.send(&ClientMsg::RuilAgree).await?;
    let (mira_gave, mira_got) = done(&mut mira.bot).await?;
    let (noor_gave, noor_got) = done(&mut noor.bot).await?;
    assert_eq!(mira_gave, vec![stoel.id, plant.id]);
    assert_eq!(mira_got, vec![lamp.clone()]);
    assert_eq!(noor_gave, vec![lamp.id]);
    assert_eq!(noor_got, vec![stoel.clone(), plant.clone()]);
    assert_eq!(rugzak(&mut mira.bot).await?, vec![lamp.clone()]);
    assert_eq!(
        rugzak(&mut noor.bot).await?,
        vec![stoel.clone(), plant.clone()]
    );

    // The ruil is over.
    mira.bot.send(&ClientMsg::RuilAgree).await?;
    mira.bot.expect_error(ErrorCode::NoRuil).await?;
    Ok(())
}

#[tokio::test]
async fn saying_no_stopping_and_a_broken_connection() -> TestResult {
    let addr = server().await;
    let (mut mira, mira_items, mut noor, _) = two(&addr).await?;

    // Noor says no.
    mira.bot.send(&ClientMsg::RuilAsk { user: noor.id }).await?;
    noor.bot
        .expect(WAIT, |msg| {
            matches!(msg, ServerMsg::RuilAsked { .. }).then_some(())
        })
        .await?;
    noor.bot
        .send(&ClientMsg::RuilAnswer {
            user: mira.id,
            accept: false,
        })
        .await?;
    assert!(closed(&mut mira.bot).await?.contains("Noor"));
    // That request is used up.
    noor.bot
        .send(&ClientMsg::RuilAnswer {
            user: mira.id,
            accept: true,
        })
        .await?;
    noor.bot.expect_error(ErrorCode::NoRuil).await?;

    // Noor stops a ruil underway: nothing moves.
    open(&mut mira, &mut noor).await?;
    offer(&mut mira, &[&mira_items[0]]).await?;
    state(&mut noor.bot).await?;
    noor.bot.send(&ClientMsg::RuilStop).await?;
    assert_eq!(closed(&mut noor.bot).await?, "Je stopte de ruil.");
    assert!(closed(&mut mira.bot).await?.contains("Noor stopte"));
    assert_eq!(rugzak(&mut mira.bot).await?.len(), 2);

    // Noor's connection breaks in the middle of a ruil.
    open(&mut mira, &mut noor).await?;
    let (agreed, _) = both_press(&mut mira, &mut noor).await?;
    assert!(agreed.both_agree());
    noor.bot.close().await;
    assert!(closed(&mut mira.bot).await?.contains("Noor is weg"));
    assert_eq!(rugzak(&mut mira.bot).await?.len(), 2);
    // Mira is free to ruil again.
    mira.bot.send(&ClientMsg::RuilStop).await?;
    mira.bot.expect_error(ErrorCode::NoRuil).await?;
    Ok(())
}

#[tokio::test]
async fn spul_that_disappears_stops_the_swap() -> TestResult {
    let addr = server().await;
    let (mut mira, mira_items, mut noor, noor_items) = two(&addr).await?;
    let (stoel, lamp) = (&mira_items[0], &noor_items[0]);
    open(&mut mira, &mut noor).await?;
    offer(&mut mira, &[stoel]).await?;
    state(&mut mira.bot).await?;
    state(&mut noor.bot).await?;
    offer(&mut noor, &[lamp]).await?;
    state(&mut mira.bot).await?;
    state(&mut noor.bot).await?;
    both_press(&mut mira, &mut noor).await?;

    // Before confirming, Mira puts the stoel down in a plek of her own.
    mira.bot
        .send(&ClientMsg::CreateRoom {
            name: "Mira's kamer".to_owned(),
            layout: "woonkamer".to_owned(),
        })
        .await?;
    let room: RoomSummary = mira
        .bot
        .expect(WAIT, |msg| match msg {
            ServerMsg::RoomCreated { room } => Some(room.clone()),
            _ => None,
        })
        .await?;
    mira.bot.join(room.id).await?;
    mira.bot
        .send(&ClientMsg::PlaceOwned {
            id: stoel.id,
            pos: TilePos::new(2, 2),
            rot: 0,
        })
        .await?;
    let stoel_id = stoel.id;
    mira.bot
        .expect(WAIT, |msg| match msg {
            ServerMsg::ItemPlaced { item } if item.id == stoel_id => Some(()),
            _ => None,
        })
        .await?;

    // Both confirm: nothing is swapped.
    mira.bot.send(&ClientMsg::RuilAgree).await?;
    state(&mut mira.bot).await?;
    state(&mut noor.bot).await?;
    noor.bot.send(&ClientMsg::RuilAgree).await?;
    assert!(closed(&mut mira.bot).await?.contains("verdwenen"));
    assert!(closed(&mut noor.bot).await?.contains("verdwenen"));
    assert_eq!(rugzak(&mut noor.bot).await?, vec![lamp.clone()]);
    assert_eq!(rugzak(&mut mira.bot).await?, vec![mira_items[1].clone()]);
    Ok(())
}

#[tokio::test]
async fn what_is_refused() -> TestResult {
    let addr = server().await;
    let (mut mira, _, mut noor, noor_items) = two(&addr).await?;
    let (mut sem, _) = player(&addr, "Sem", &[]).await?;

    // Not only with a Buur: anyone with an account in the same plek, who
    // may say no.
    mira.bot.send(&ClientMsg::RuilAsk { user: sem.id }).await?;
    let mira_id = mira.id;
    sem.bot
        .expect(WAIT, |msg| match msg {
            ServerMsg::RuilAsked { user, .. } if *user == mira_id => Some(()),
            _ => None,
        })
        .await?;
    sem.bot
        .send(&ClientMsg::RuilAnswer {
            user: mira.id,
            accept: false,
        })
        .await?;
    assert!(closed(&mut mira.bot).await?.contains("Sem"));
    // Not with yourself, and only in the same plek.
    mira.bot.send(&ClientMsg::RuilAsk { user: mira.id }).await?;
    mira.bot.expect_error(ErrorCode::NoRuil).await?;
    noor.bot
        .send(&ClientMsg::JoinRoom {
            room_id: pixelplein_protocol::PROEFPLEK_ID,
            password: None,
        })
        .await?;
    noor.bot
        .expect(WAIT, |msg| {
            matches!(msg, ServerMsg::RoomSnapshot { .. }).then_some(())
        })
        .await?;
    // Mira hears that Noor moved before she asks.
    let noor_id = noor.id;
    mira.bot
        .expect(WAIT, |msg| match msg {
            ServerMsg::BuurChanged { buur }
                if buur.user == noor_id
                    && buur.place.as_ref().map(|p| p.id)
                        == Some(pixelplein_protocol::PROEFPLEK_ID) =>
            {
                Some(())
            }
            _ => None,
        })
        .await?;
    mira.bot.send(&ClientMsg::RuilAsk { user: noor.id }).await?;
    mira.bot.expect_error(ErrorCode::NoRuil).await?;
    noor.bot.join(PLEIN_ID).await?;
    mira.bot
        .expect(WAIT, |msg| match msg {
            ServerMsg::BuurChanged { buur }
                if buur.user == noor_id && buur.place.as_ref().map(|p| p.id) == Some(PLEIN_ID) =>
            {
                Some(())
            }
            _ => None,
        })
        .await?;

    // Not in a ruil: nothing to offer.
    mira.bot
        .send(&ClientMsg::RuilOffer { items: Vec::new() })
        .await?;
    mira.bot.expect_error(ErrorCode::NoRuil).await?;

    // Only what is in your own rugzak.
    open(&mut mira, &mut noor).await?;
    offer(&mut mira, &[&noor_items[0]]).await?;
    mira.bot.expect_error(ErrorCode::NotForSale).await?;

    // Someone in a ruil cannot be asked for another.
    sem.bot.send(&ClientMsg::RuilAsk { user: noor.id }).await?;
    sem.bot.expect_error(ErrorCode::NoRuil).await?;
    Ok(())
}

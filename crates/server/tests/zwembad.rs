//! Integration test for the zwembad: two bots go to Buitenbad De Plons.
//! Without swimwear the water is off limits; the kleedhokje changes that.
//! One jumps off the springplank, the other holds up a score, and the
//! result comes back.

use std::net::SocketAddr;
use std::time::Duration;

use pixelplein_bot::{Bot, BotError, JoinedRoom, post_json};
use pixelplein_protocol::auth::{LoggedIn, REGISTER_PATH, Registration};
use pixelplein_protocol::zwembad::landing;
use pixelplein_protocol::{
    AvatarId, ClientMsg, DiveMove, ErrorCode, ItemState, ServerMsg, Springplank, TilePos,
};
use pixelplein_server::plein::ZWEMBAD_ID;
use pixelplein_server::{AppState, Db, RoomTiming, ServerConfig, app_with_state};
use tokio::net::TcpListener;

type TestResult = Result<(), BotError>;

const WAIT: Duration = Duration::from_secs(10);

async fn server() -> String {
    let config = ServerConfig {
        timing: RoomTiming {
            tick: Duration::from_millis(20),
            doze: Duration::from_secs(120),
            idle_timeout: Duration::from_millis(500),
        },
        ..ServerConfig::default()
    };
    let state = AppState::new(config, Db::memory().await.expect("database"));
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr: SocketAddr = listener.local_addr().expect("local addr");
    tokio::spawn(axum::serve(listener, app_with_state(state)).into_future());
    addr.to_string()
}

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

fn item<'a>(room: &'a JoinedRoom, def: &str) -> &'a ItemState {
    room.items
        .iter()
        .find(|i| i.def == def)
        .unwrap_or_else(|| panic!("a {def} in the bad"))
}

async fn plank(
    bot: &mut Bot,
    done: impl Fn(&Springplank) -> bool,
) -> Result<Springplank, BotError> {
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::Springplank { plank } if done(plank) => Some(plank.clone()),
        _ => None,
    })
    .await
}

/// Walks into the kleedhokje at `hokje` and waits for the swimwear.
async fn change(bot: &mut Bot, hokje: TilePos, swim: bool) -> TestResult {
    let me = bot.avatar().expect("in the bad");
    bot.send(&ClientMsg::WalkTo { pos: hokje }).await?;
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::AvatarAppearance { id, appearance } if *id == me => {
            (appearance.swim == swim).then_some(())
        }
        _ => None,
    })
    .await
}

#[tokio::test]
async fn change_queue_jump_and_score() -> TestResult {
    let addr = server().await;
    let mut noor = player(&addr, "Noor").await?;
    let mut sem = player(&addr, "Sem").await?;
    let bad = noor.join(ZWEMBAD_ID).await?;
    sem.join(ZWEMBAD_ID).await?;
    let me: AvatarId = noor.avatar().expect("in");
    let springplank = item(&bad, "springplank").clone();
    let hokje = item(&bad, "kleedhokje").pos;
    let water = landing(springplank.pos, springplank.rot).expect("in front of the plank");
    assert!(bad.layout.is_water(water), "the plank points at the water");

    // In clothes: no water, no queue.
    noor.send(&ClientMsg::WalkTo { pos: water }).await?;
    noor.expect_error(ErrorCode::BadTile).await?;
    noor.send(&ClientMsg::DiveQueue { join: true }).await?;
    noor.expect_error(ErrorCode::CannotUse).await?;
    // Editing your look does not put swimwear on.
    let mut look = bad
        .avatars
        .iter()
        .find(|a| a.id == me)
        .expect("Noor")
        .appearance;
    look.swim = true;
    look.body = (look.body + 1) % pixelplein_protocol::BODY_COLOURS;
    noor.send(&ClientMsg::SetAppearance { appearance: look })
        .await?;
    let restyled = noor
        .expect(WAIT, |msg| match msg {
            ServerMsg::AvatarAppearance { id, appearance } if *id == me => Some(*appearance),
            _ => None,
        })
        .await?;
    assert!(!restyled.swim);

    // The kleedhokje: swimwear on, and in the queue by using the plank.
    change(&mut noor, hokje, true).await?;
    noor.send(&ClientMsg::UseItem { id: springplank.id })
        .await?;
    let up = plank(&mut noor, |p| p.on_plank == Some(me)).await?;
    assert!(up.ticks_left > 0);

    // On the plank there is no walking off; jumping is the way down.
    noor.send(&ClientMsg::Dive {
        moves: vec![DiveMove::Salto; 4],
    })
    .await?;
    noor.expect_error(ErrorCode::CannotUse).await?;
    noor.send(&ClientMsg::Dive {
        moves: vec![DiveMove::Salto, DiveMove::Schroef],
    })
    .await?;
    let (to, moves) = sem
        .expect(WAIT, |msg| match msg {
            ServerMsg::Dived {
                avatar, to, moves, ..
            } if *avatar == me => Some((*to, moves.clone())),
            _ => None,
        })
        .await?;
    assert_eq!(to, water);
    assert_eq!(moves, vec![DiveMove::Salto, DiveMove::Schroef]);

    // Sem is jury once Noor is in the water.
    plank(&mut sem, |p| {
        p.judging.as_ref().is_some_and(|j| j.avatar == me)
    })
    .await?;
    sem.send(&ClientMsg::DiveScore { score: 8 }).await?;
    let card = noor
        .expect(WAIT, |msg| match msg {
            ServerMsg::ScoreCard { score, .. } => Some(*score),
            _ => None,
        })
        .await?;
    assert_eq!(card, 8);
    noor.send(&ClientMsg::DiveScore { score: 10 }).await?;
    noor.expect_error(ErrorCode::CannotUse).await?;

    let done = plank(&mut noor, |p| p.judging.is_none() && p.last.is_some()).await?;
    let last = done.last.expect("a result");
    assert_eq!(
        (last.name.as_str(), last.tenths, last.scores),
        ("Noor", 80, 1)
    );
    assert_eq!(done.best.map(|b| b.tenths), Some(80));

    // In the water now, Noor swims; back in the hokje she dresses again.
    change(&mut noor, hokje, false).await?;
    Ok(())
}

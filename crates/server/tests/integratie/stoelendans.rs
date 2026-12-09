//! Integratietest voor Stoelendans: drie bots spelen een heel spel. Anna
//! en Bram zoeken steeds een stoel, Cleo blijft staan en valt in de eerste
//! ronde af; in de tweede ronde zoekt alleen Anna nog, dus zij wint.

use std::net::SocketAddr;
use std::time::Duration;

use pixelplein_bot::{Bot, BotError, post_json};
use pixelplein_protocol::auth::{LoggedIn, REGISTER_PATH, Registration};
use pixelplein_protocol::markt::{DAY_BONUS, START_KNOPEN};
use pixelplein_protocol::stoelendans::REWARD;
use pixelplein_protocol::{
    AvatarId, ClientMsg, ErrorCode, PLEIN_ID, STOELENDANS_ID, ServerMsg, StoelendansPhase,
    StoelendansState, TilePos,
};
use pixelplein_server::{AppState, Db, RoomTiming, ServerConfig, app_with_state};
use tokio::net::TcpListener;

type TestResult = Result<(), BotError>;

const WAIT: Duration = Duration::from_secs(10);

async fn server() -> String {
    let config = ServerConfig {
        timing: RoomTiming {
            // Langzaam genoeg om in de zoektijd bij een stoel te komen.
            tick: Duration::from_millis(80),
            idle_timeout: Duration::from_millis(500),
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
    let mut bot = Bot::login_token(&format!("ws://{addr}/ws"), &session.token).await?;
    bot.expect(WAIT, |msg| {
        matches!(msg, ServerMsg::Buren { .. }).then_some(())
    })
    .await?;
    Ok(bot)
}

async fn game(bot: &mut Bot, phase: StoelendansPhase) -> Result<StoelendansState, BotError> {
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::Stoelendans { game } if game.phase == phase => Some(game.clone()),
        _ => None,
    })
    .await
}

/// Wacht tot de muziek stopt; geeft de stoelen die neergezet werden.
async fn chairs(bot: &mut Bot) -> Result<Vec<TilePos>, BotError> {
    let mut chairs = Vec::new();
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::ItemPlaced { item } if item.def == "stoel" => {
            chairs.push(item.pos);
            None
        }
        ServerMsg::Stoelendans { game } if game.phase == StoelendansPhase::Search => Some(()),
        _ => None,
    })
    .await?;
    Ok(chairs)
}

/// Loopt naar `to` en wacht tot hij er is.
async fn walk(bot: &mut Bot, to: TilePos) -> TestResult {
    let me = bot.avatar().expect("in a plek");
    bot.send(&ClientMsg::WalkTo { pos: to }).await?;
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::AvatarMoves { moves } => moves
            .iter()
            .any(|s| s.id == me && s.pos == to)
            .then_some(()),
        _ => None,
    })
    .await
}

fn nearest(from: TilePos, chairs: &[TilePos], not: Option<TilePos>) -> TilePos {
    chairs
        .iter()
        .copied()
        .filter(|&c| Some(c) != not)
        .min_by_key(|c| (c.x - from.x).abs().max((c.y - from.y).abs()))
        .expect("een stoel")
}

#[tokio::test]
async fn three_bots_play_a_whole_game() -> TestResult {
    let addr = server().await;
    let mut bots = Vec::new();
    for name in ["Anna", "Bram", "Cleo"] {
        let mut bot = player(&addr, name).await?;
        bot.join(STOELENDANS_ID).await?;
        let state = game(&mut bot, StoelendansPhase::Waiting).await?;
        assert!(state.players.is_empty());
        bots.push(bot);
    }
    let ids: Vec<AvatarId> = bots.iter().map(|b| b.avatar().expect("in")).collect();

    // Iedereen het veld op, tussen de plekken van de stoelen in.
    let spots = [TilePos::new(5, 5), TilePos::new(7, 5), TilePos::new(9, 3)];
    for (bot, to) in bots.iter_mut().zip(spots) {
        walk(bot, to).await?;
    }

    bots[0].send(&ClientMsg::StoelendansStart).await?;
    for bot in &mut bots {
        game(bot, StoelendansPhase::Countdown).await?;
    }
    // De jukebox gaat aan als de muziek begint.
    let mut music = false;
    let state = bots[0]
        .expect(WAIT, |msg| match msg {
            ServerMsg::ItemChanged { state, .. } if *state > 0 => {
                music = true;
                None
            }
            ServerMsg::Stoelendans { game } if game.phase == StoelendansPhase::Music => {
                Some(game.clone())
            }
            _ => None,
        })
        .await?;
    assert!(music, "de jukebox speelt");
    assert_eq!(state.round, 1);
    assert_eq!(state.players, ids);
    assert_eq!(state.ticks_left, 0, "geheim hoe lang de muziek speelt");

    // De muziek stopt: twee stoelen. Anna en Bram nemen er elk een.
    let first = chairs(&mut bots[0]).await?;
    assert_eq!(first.len(), 2, "een stoel minder dan spelers");
    let anna = nearest(spots[0], &first, None);
    let bram = nearest(spots[1], &first, Some(anna));
    bots[0].send(&ClientMsg::WalkTo { pos: anna }).await?;
    bots[1].send(&ClientMsg::WalkTo { pos: bram }).await?;
    let mut over = Vec::new();
    for bot in &mut bots {
        over.push(game(bot, StoelendansPhase::RoundOver).await?);
    }
    assert!(
        over.iter().all(|o| o == &over[0]),
        "iedereen ziet hetzelfde"
    );
    assert_eq!(over[0].out, vec![ids[2]], "Cleo zat niet");
    assert_eq!(over[0].players, vec![ids[0], ids[1]]);

    // Cleo kijkt nu mee en mag het veld niet meer op.
    bots[2]
        .send(&ClientMsg::WalkTo {
            pos: TilePos::new(6, 6),
        })
        .await?;
    let why = bots[2].expect_error(ErrorCode::BadTile).await?;
    assert!(why.contains("tribune"), "{why}");

    // Ronde twee: één stoel, en alleen Anna zoekt.
    let second = chairs(&mut bots[0]).await?;
    assert_eq!(second.len(), 1);
    bots[0].send(&ClientMsg::WalkTo { pos: second[0] }).await?;
    let over = game(&mut bots[0], StoelendansPhase::RoundOver).await?;
    assert_eq!(over.out, vec![ids[1]]);
    assert_eq!(over.round, 2);

    let mut results = Vec::new();
    for bot in &mut bots {
        results.push(game(bot, StoelendansPhase::Result).await?);
    }
    assert_eq!(results[0].winner, Some(ids[0]));
    assert!(results.iter().all(|r| r == &results[0]));

    // De winnaar krijgt Knopen.
    let knopen = bots[0]
        .expect(WAIT, |msg| match msg {
            ServerMsg::Wallet { knopen, .. } => Some(*knopen),
            _ => None,
        })
        .await?;
    assert_eq!(knopen, START_KNOPEN + DAY_BONUS + REWARD);

    // Daarna kan er een nieuw spel beginnen.
    let waiting = game(&mut bots[1], StoelendansPhase::Waiting).await?;
    assert!(waiting.players.is_empty() && waiting.winner.is_none());
    Ok(())
}

#[tokio::test]
async fn a_game_needs_two_players_and_the_jukebox_is_the_games() -> TestResult {
    let addr = server().await;
    let mut bot = Bot::login(&format!("ws://{addr}/ws"), "Alleen").await?;
    bot.join(PLEIN_ID).await?;
    bot.send(&ClientMsg::StoelendansStart).await?;
    bot.expect_error(ErrorCode::CannotUse).await?;
    let joined = bot.join(STOELENDANS_ID).await?;
    bot.send(&ClientMsg::StoelendansStart).await?;
    let why = bot.expect_error(ErrorCode::CannotUse).await?;
    assert!(why.contains("twee"), "{why}");

    let jukebox = joined
        .items
        .iter()
        .find(|i| i.def.starts_with("jukebox"))
        .expect("een jukebox")
        .id;
    bot.send(&ClientMsg::UseItem { id: jukebox }).await?;
    let why = bot.expect_error(ErrorCode::CannotUse).await?;
    assert!(why.contains("jukebox"), "{why}");
    Ok(())
}

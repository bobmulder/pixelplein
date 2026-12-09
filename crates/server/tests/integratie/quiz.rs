//! Integratietest voor de Quiz: twee bots spelen een heel spel. Anna loopt
//! steeds naar het vak van het goede antwoord, Bram naar het vak ernaast;
//! Anna wint en krijgt Knopen.

use std::net::SocketAddr;
use std::time::Duration;

use pixelplein_bot::{Bot, BotError, post_json};
use pixelplein_protocol::auth::{LoggedIn, REGISTER_PATH, Registration};
use pixelplein_protocol::markt::{DAY_BONUS, START_KNOPEN};
use pixelplein_protocol::quiz::{ANSWERS, QUESTIONS, REWARD, VAK_COLUMNS};
use pixelplein_protocol::{
    AvatarId, ClientMsg, ErrorCode, PLEIN_ID, QUIZ_ID, QuizPhase, QuizState, ServerMsg, TilePos,
};
use pixelplein_server::{AppState, Db, RoomTiming, ServerConfig, app_with_state};
use pixelplein_tekst::vragen::VRAGEN;
use tokio::net::TcpListener;

type TestResult = Result<(), BotError>;

const WAIT: Duration = Duration::from_secs(10);

async fn server() -> String {
    let config = ServerConfig {
        timing: RoomTiming {
            // Snel, maar langzaam genoeg om in de tijd van een vraag bij een
            // vak te komen.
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

async fn game(bot: &mut Bot, phase: QuizPhase) -> Result<QuizState, BotError> {
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::Quiz { game } if game.phase == phase => Some(game.clone()),
        _ => None,
    })
    .await
}

/// Een tegel midden in vak `vak`, op rij `y`.
fn in_vak(vak: u8, y: i16) -> TilePos {
    TilePos::new(VAK_COLUMNS[usize::from(vak)].0 + 1, y)
}

#[tokio::test]
async fn twee_bots_spelen_een_hele_quiz() -> TestResult {
    let addr = server().await;
    let mut anna = player(&addr, "Anna").await?;
    let mut bram = player(&addr, "Bram").await?;
    for bot in [&mut anna, &mut bram] {
        bot.join(QUIZ_ID).await?;
        let state = game(bot, QuizPhase::Waiting).await?;
        assert!(state.scores.is_empty() && state.question.is_empty());
    }
    let (a, b): (AvatarId, AvatarId) = (
        anna.avatar().expect("binnen"),
        bram.avatar().expect("binnen"),
    );

    anna.send(&ClientMsg::QuizStart).await?;
    game(&mut bram, QuizPhase::Countdown).await?;

    for number in 1..=QUESTIONS {
        let vraag = game(&mut anna, QuizPhase::Question).await?;
        assert_eq!(game(&mut bram, QuizPhase::Question).await?.number, number);
        assert_eq!(vraag.number, number);
        assert_eq!(vraag.answers.len(), ANSWERS);
        assert_eq!(vraag.correct, None, "het antwoord blijft geheim");
        let goed = VRAGEN
            .iter()
            .find(|v| v.vraag == vraag.question)
            .and_then(|v| vraag.answers.iter().position(|a| a == v.antwoorden[0]))
            .and_then(|i| u8::try_from(i).ok())
            .expect("een vraag uit de bank");
        let fout = (goed + 1) % 3;
        anna.send(&ClientMsg::WalkTo {
            pos: in_vak(goed, 4),
        })
        .await?;
        bram.send(&ClientMsg::WalkTo {
            pos: in_vak(fout, 6),
        })
        .await?;

        let uitslag = game(&mut anna, QuizPhase::Reveal).await?;
        assert_eq!(game(&mut bram, QuizPhase::Reveal).await?, uitslag);
        assert_eq!(uitslag.correct, Some(goed));
        assert_eq!(uitslag.right, vec![a]);
        assert_eq!(uitslag.score_of(a), Some(number));
        assert_eq!(uitslag.score_of(b), Some(0));
    }

    let einde = game(&mut anna, QuizPhase::Result).await?;
    assert_eq!(einde.winners, vec![a]);
    assert_eq!(game(&mut bram, QuizPhase::Result).await?, einde);
    let knopen = anna
        .expect(WAIT, |msg| match msg {
            ServerMsg::Wallet { knopen, .. } => Some(*knopen),
            _ => None,
        })
        .await?;
    assert_eq!(knopen, START_KNOPEN + DAY_BONUS + REWARD);

    // Daarna kan er een nieuw spel beginnen.
    let wacht = game(&mut bram, QuizPhase::Waiting).await?;
    assert!(wacht.winners.is_empty() && wacht.scores.is_empty());
    Ok(())
}

#[tokio::test]
async fn een_quiz_kan_alleen_in_de_quiz_en_met_twee() -> TestResult {
    let addr = server().await;
    let mut bot = Bot::login(&format!("ws://{addr}/ws"), "Alleen").await?;
    bot.join(PLEIN_ID).await?;
    bot.send(&ClientMsg::QuizStart).await?;
    bot.expect_error(ErrorCode::CannotUse).await?;
    bot.join(QUIZ_ID).await?;
    bot.send(&ClientMsg::QuizStart).await?;
    let why = bot.expect_error(ErrorCode::CannotUse).await?;
    assert!(why.contains("twee"), "{why}");
    Ok(())
}

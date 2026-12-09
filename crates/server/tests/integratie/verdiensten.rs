//! Integratietest voor Wat je verdiende: een speler met een account vraagt
//! zijn overzicht en ziet het welkomstcadeau, de dagbonus en een aankoop.

use std::time::Duration;

use pixelplein_bot::{Bot, BotError};
use pixelplein_protocol::markt::{DAY_BONUS, START_KNOPEN};
use pixelplein_protocol::verdiensten::{Bron, Mutatie, Verdienste};
use pixelplein_protocol::{ClientMsg, Markt, ServerMsg};
use pixelplein_server::{AppState, Db, ServerConfig, app_with_state};
use tokio::net::TcpListener;

type TestResult = Result<(), BotError>;

const WAIT: Duration = Duration::from_secs(5);

async fn server() -> String {
    let state = AppState::new(
        ServerConfig::default(),
        Db::memory().await.expect("database"),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("local addr").to_string();
    tokio::spawn(axum::serve(listener, app_with_state(state)).into_future());
    addr
}

async fn overzicht(bot: &mut Bot) -> Result<(Vec<Verdienste>, u32, Vec<Mutatie>), BotError> {
    bot.send(&ClientMsg::ListVerdiensten).await?;
    bot.expect(WAIT, |msg| match msg {
        ServerMsg::Verdiensten {
            bronnen,
            uitgegeven,
            recent,
        } => Some((bronnen.clone(), *uitgegeven, recent.clone())),
        _ => None,
    })
    .await
}

fn van(bronnen: &[Verdienste], bron: Bron) -> Verdienste {
    *bronnen.iter().find(|v| v.bron == bron).expect("elke bron")
}

#[tokio::test]
async fn een_speler_ziet_waar_zijn_knopen_vandaan_komen() -> TestResult {
    let addr = server().await;
    let url = format!("ws://{addr}/ws");
    let token = pixelplein_bot::account_token(&url, "Ada").await?;
    let mut ada = Bot::login_token(&url, &token).await?;

    let (bronnen, uitgegeven, recent) = overzicht(&mut ada).await?;
    let volgorde: Vec<Bron> = bronnen.iter().map(|v| v.bron).collect();
    assert_eq!(volgorde, Bron::ALL, "elke bron, in vaste volgorde");
    assert_eq!(van(&bronnen, Bron::Dagelijks).vandaag, DAY_BONUS);
    assert_eq!(van(&bronnen, Bron::Overig).totaal, START_KNOPEN);
    assert_eq!(uitgegeven, 0);
    assert_eq!(recent[0].reden, "dagbonus", "nieuwste eerst");

    let prijs = Markt::builtin().price("stoel").expect("te koop");
    ada.send(&ClientMsg::Buy {
        def: "stoel".into(),
        key: 1,
    })
    .await?;
    ada.expect(WAIT, |msg| {
        matches!(msg, ServerMsg::Bought { .. }).then_some(())
    })
    .await?;
    let (_, uitgegeven, recent) = overzicht(&mut ada).await?;
    assert_eq!(uitgegeven, prijs);
    assert_eq!(recent[0].gekocht(), Some("stoel"));
    assert_eq!(recent[0].delta, -i32::try_from(prijs).expect("klein"));
    Ok(())
}

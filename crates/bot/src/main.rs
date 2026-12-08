//! `pixelplein-bot`: load test for a running Pixelplein server.
//!
//! ```text
//! pixelplein-bot [--url ws://127.0.0.1:8080/ws] [--users 50] [--seconds 60] [--seed 1]
//! ```
//!
//! Exits with status 1 if any bot got an error or lost its connection.
//!
//! Every bot plays with its own account (`bot_0000`, `bot_0001`, ...),
//! made on the first run. A server allows only a few new accounts per ten
//! minutes; start it with `PIXELPLEIN_NIEUWE_ACCOUNTS=1000` for a load test
//! with many bots.

use std::process::ExitCode;
use std::time::Duration;

use pixelplein_bot::load::{self, LoadConfig};
use pixelplein_protocol::RoomId;

const USAGE: &str =
    "gebruik: pixelplein-bot [--url ws://127.0.0.1:8080/ws] [--users 50] [--seconds 60] [--seed 1]";

fn parse_args() -> Result<LoadConfig, String> {
    let mut config = LoadConfig {
        url: "ws://127.0.0.1:8080/ws".to_owned(),
        users: 50,
        duration: Duration::from_secs(60),
        room: RoomId(1),
        seed: 1,
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "-h" || arg == "--help" {
            return Err(USAGE.to_owned());
        }
        let value = args
            .next()
            .ok_or_else(|| format!("{arg} heeft een waarde nodig\n{USAGE}"))?;
        let number = || {
            value
                .parse::<u64>()
                .map_err(|_| format!("{arg}: {value} is geen getal"))
        };
        match arg.as_str() {
            "--url" => config.url = value.clone(),
            "--users" => config.users = usize::try_from(number()?).map_err(|e| e.to_string())?,
            "--seconds" => config.duration = Duration::from_secs(number()?),
            "--seed" => config.seed = number()?,
            _ => return Err(format!("onbekende optie {arg}\n{USAGE}")),
        }
    }
    Ok(config)
}

#[tokio::main]
async fn main() -> ExitCode {
    let config = match parse_args() {
        Ok(config) => config,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::FAILURE;
        }
    };
    println!(
        "pixelplein-bot v{}: {} bots, {} s, {}",
        env!("CARGO_PKG_VERSION"),
        config.users,
        config.duration.as_secs(),
        config.url
    );
    let report = load::run(config).await;
    println!(
        "binnen: {}, gelopen: {}, gepraat: {}, ontvangen: {}, stappen van anderen: {}, chats van anderen: {}",
        report.joined,
        report.walks_sent,
        report.chats_sent,
        report.messages_received,
        report.moves_seen,
        report.chats_seen
    );
    if report.passed() {
        println!("geen fouten");
        ExitCode::SUCCESS
    } else {
        eprintln!("{} fouten:", report.errors.len());
        for err in report.errors.iter().take(20) {
            eprintln!("  {err}");
        }
        ExitCode::FAILURE
    }
}

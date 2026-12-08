//! Load test: many bots walk and talk in the Plein at the same time. Each
//! bot logs in to its own account, made on the first run.
//!
//! Every bot stays within the server's limits (it walks at most every
//! 0.5 s and chats at most every 2 s), so any `Error` from the server or
//! any dropped connection counts as a failure.

use std::time::Duration;

use pixelplein_protocol::{ChatMode, ClientMsg, RoomId, ServerMsg, TilePos};
use tokio::time::Instant;

use crate::{Bot, BotError};

/// Settings of a load test.
#[derive(Debug, Clone)]
pub struct LoadConfig {
    /// WebSocket address of the server.
    pub url: String,
    /// Number of bots.
    pub users: usize,
    /// How long the bots keep walking and talking.
    pub duration: Duration,
    /// The Plek to meet in.
    pub room: RoomId,
    /// Seed for the bots' random choices, so a run can be repeated.
    pub seed: u64,
}

/// What one load test saw.
#[derive(Debug, Clone, Default)]
pub struct LoadReport {
    /// Bots that logged in and entered the Plek.
    pub joined: usize,
    pub walks_sent: u64,
    pub chats_sent: u64,
    pub messages_received: u64,
    /// Steps of other bots seen, summed over all bots.
    pub moves_seen: u64,
    /// Chat messages of other bots seen, summed over all bots.
    pub chats_seen: u64,
    /// Every failure, one line each. Empty means the test passed.
    pub errors: Vec<String>,
}

impl LoadReport {
    pub fn passed(&self) -> bool {
        self.errors.is_empty()
    }

    fn add(&mut self, other: Self) {
        self.joined += other.joined;
        self.walks_sent += other.walks_sent;
        self.chats_sent += other.chats_sent;
        self.messages_received += other.messages_received;
        self.moves_seen += other.moves_seen;
        self.chats_seen += other.chats_seen;
        self.errors.extend(other.errors);
    }
}

/// Runs the load test and collects what all bots saw.
pub async fn run(config: LoadConfig) -> LoadReport {
    let start = Instant::now();
    let tasks: Vec<_> = (0..config.users)
        .map(|i| {
            let config = config.clone();
            tokio::spawn(async move {
                // Spread the logins a little, as real players would arrive.
                tokio::time::sleep(Duration::from_millis(10 * i as u64)).await;
                let mut report = LoadReport::default();
                if let Err(err) = run_bot(i, &config, start, &mut report).await {
                    report.errors.push(format!("bot {i}: {err}"));
                }
                report
            })
        })
        .collect();

    let mut total = LoadReport::default();
    for (i, task) in tasks.into_iter().enumerate() {
        match task.await {
            Ok(report) => total.add(report),
            Err(err) => total.errors.push(format!("bot {i}: task failed: {err}")),
        }
    }
    if total.passed() && config.users > 1 && (total.moves_seen == 0 || total.chats_seen == 0) {
        total
            .errors
            .push("bots did not see each other walk and talk".to_owned());
    }
    total
}

async fn run_bot(
    i: usize,
    config: &LoadConfig,
    start: Instant,
    report: &mut LoadReport,
) -> Result<(), BotError> {
    let mut rng = Rng::new(config.seed ^ (i as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15));
    let mut bot = Bot::login(&config.url, &format!("bot_{i:04}")).await?;
    let room = bot.join(config.room).await?;
    report.joined += 1;
    let me = bot.avatar();
    // Free floor only: spul is in the way, and a deurmat or teleport plate
    // would take the bot out of the room.
    let catalogue = pixelplein_protocol::Catalogue::builtin();
    let covered: std::collections::HashSet<TilePos> = room
        .items
        .iter()
        .filter_map(|item| {
            let def = catalogue.get(&item.def)?;
            Some(pixelplein_world::footprint(
                &def.shape(),
                item.pos,
                item.rot,
            ))
        })
        .flatten()
        .collect();
    let tiles: Vec<TilePos> = room
        .layout
        .tiles()
        .map(|(pos, _)| pos)
        .filter(|pos| !covered.contains(pos))
        .collect();

    // Everyone keeps going until the same moment, however late they joined.
    let end = start + config.duration;
    let mut next_walk = Instant::now() + jitter(&mut rng, 500, 1500);
    let mut next_chat = Instant::now() + jitter(&mut rng, 2000, 4000);

    while Instant::now() < end {
        let wake = next_walk.min(next_chat).min(end);
        tokio::select! {
            msg = bot.recv() => {
                report.messages_received += 1;
                match msg? {
                    ServerMsg::AvatarMoves { moves } => {
                        report.moves_seen +=
                            moves.iter().filter(|m| Some(m.id) != me).count() as u64;
                    }
                    ServerMsg::ChatMessage { from, .. } if Some(from) != me => {
                        report.chats_seen += 1;
                    }
                    ServerMsg::Error { code, message } => {
                        report.errors.push(format!("bot {i}: {code:?}: {message}"));
                    }
                    _ => {}
                }
            }
            () = tokio::time::sleep_until(wake) => {
                let now = Instant::now();
                if now >= next_walk && !tiles.is_empty() {
                    let pos = tiles[rng.below(tiles.len())];
                    bot.send(&ClientMsg::WalkTo { pos }).await?;
                    report.walks_sent += 1;
                    next_walk = now + jitter(&mut rng, 500, 2000);
                }
                if now >= next_chat {
                    let text = format!("Hoi van bot {i} ({})", report.chats_sent + 1);
                    bot.send(&ClientMsg::Chat { text, mode: ChatMode::Say }).await?;
                    report.chats_sent += 1;
                    next_chat = now + jitter(&mut rng, 2000, 5000);
                }
            }
        }
    }
    bot.close().await;
    Ok(())
}

fn jitter(rng: &mut Rng, min_ms: u64, max_ms: u64) -> Duration {
    Duration::from_millis(min_ms + rng.next() % (max_ms - min_ms + 1))
}

/// A tiny xorshift generator; good enough to spread bots around.
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed.max(1))
    }

    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

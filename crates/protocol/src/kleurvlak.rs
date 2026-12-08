//! Kleurvlak (design 2.4, milestone M14): a plek with a field of tiles.
//! Two to four teams; every tile a player steps on takes their team's
//! colour. After 90 seconds the team with the most tiles wins, and every
//! winner with an account gets Knopen.

use serde::{Deserialize, Serialize};

use crate::{AvatarId, TilePos};
use pixelplein_tekst::Tekst;

/// The names of the teams, in order.
pub const TEAM_NAMES: [Tekst; 4] = [Tekst::Oranje, Tekst::Blauw, Tekst::Groen, Tekst::Paars];

/// Knopen for every winner with an account.
pub const REWARD: u32 = 15;

/// Games won per account per day (UTC) that pay [`REWARD`]: so 120
/// Knopen a day. More would pay for standing still: two accounts that do
/// nothing draw every game, and a draw is a win for both.
pub const REWARDS_PER_DAY: u32 = 8;

/// Fewest players to start a game.
pub const MIN_PLAYERS: usize = 2;

/// Ticks from the start button to the game.
pub const COUNTDOWN_TICKS: u16 = 6;

/// Ticks a game lasts: 90 seconds at the normal tick.
pub const GAME_TICKS: u16 = 180;

/// Ticks the result stays up before the next game can start.
pub const RESULT_TICKS: u16 = 16;

/// How many teams `players` players make: two per team, two to four
/// teams.
pub fn teams_for(players: usize) -> usize {
    (players / 2).clamp(2, TEAM_NAMES.len())
}

/// Where a game is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KleurvlakPhase {
    /// Waiting for someone to press start.
    #[default]
    Waiting,
    /// Started; the game begins when the countdown ends.
    Countdown,
    Playing,
    /// Over; the result shows until the next game can start.
    Result,
}

/// One team and its tiles.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KleurvlakTeam {
    /// Index in [`TEAM_NAMES`].
    pub team: u8,
    pub score: u16,
    pub players: Vec<AvatarId>,
}

/// How a game stands.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct KleurvlakState {
    pub phase: KleurvlakPhase,
    /// Ticks until the phase ends; 0 while waiting.
    pub ticks_left: u16,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub teams: Vec<KleurvlakTeam>,
    /// The teams with the most tiles, once the game is over.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub winners: Vec<u8>,
}

impl KleurvlakState {
    /// The team of `avatar`, if it plays.
    pub fn team_of(&self, avatar: AvatarId) -> Option<u8> {
        self.teams
            .iter()
            .find(|t| t.players.contains(&avatar))
            .map(|t| t.team)
    }
}

/// A tile that took a team's colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColouredTile {
    pub pos: TilePos,
    pub team: u8,
}

/// The name of team `team`.
pub fn team_name(team: u8) -> &'static str {
    TEAM_NAMES
        .get(usize::from(team))
        .map_or("?", |name| name.tekst())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_players_per_team_two_to_four_teams() {
        assert_eq!(teams_for(2), 2);
        assert_eq!(teams_for(3), 2);
        assert_eq!(teams_for(4), 2);
        assert_eq!(teams_for(6), 3);
        assert_eq!(teams_for(8), 4);
        assert_eq!(teams_for(20), 4);
        assert_eq!(team_name(1), "Blauw");
    }
}

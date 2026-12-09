//! Stoelendans: een plek met een speelveld en een tribune. De muziek uit
//! de jukebox speelt en iedereen loopt rond; als de muziek stopt, komen er
//! stoelen op het veld, één minder dan er spelers zijn. Wie niet op tijd
//! op een stoel zit, valt af en gaat naar de tribune. Wie als laatste
//! overblijft, wint.

use serde::{Deserialize, Serialize};

use crate::AvatarId;

/// Knopen voor de winnaar met een account.
pub const REWARD: u32 = 15;

/// Gewonnen spellen per account per dag (UTC) die [`REWARD`] opleveren.
/// Met twee accounts wint er altijd een; zo blijft dat bij 90 per dag.
pub const REWARDS_PER_DAY: u32 = 6;

/// Minste aantal spelers om te beginnen.
pub const MIN_PLAYERS: usize = 2;

/// Ticks van de startknop tot de eerste ronde.
pub const COUNTDOWN_TICKS: u16 = 6;

/// Kortste tijd dat de muziek speelt, in ticks (4 seconden).
pub const MIN_MUSIC_TICKS: u16 = 8;

/// Langste tijd dat de muziek speelt, in ticks (11 seconden).
pub const MAX_MUSIC_TICKS: u16 = 22;

/// Ticks om een stoel te vinden nadat de muziek stopt (7 seconden).
pub const SEARCH_TICKS: u16 = 14;

/// Ticks dat de stoelen na een ronde blijven staan, zodat iedereen ziet
/// wie er afviel.
pub const ROUND_OVER_TICKS: u16 = 5;

/// Ticks dat de uitslag blijft staan voor een nieuw spel kan beginnen.
pub const RESULT_TICKS: u16 = 16;

/// Waar een spel is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StoelendansPhase {
    /// Wacht tot iemand op start drukt.
    #[default]
    Waiting,
    /// Gestart; de eerste ronde begint als het aftellen klaar is.
    Countdown,
    /// De muziek speelt. Hoe lang nog, blijft geheim.
    Music,
    /// De muziek is gestopt: zoek een stoel.
    Search,
    /// De ronde is voorbij; [`StoelendansState::out`] viel net af.
    RoundOver,
    /// Het spel is voorbij; de uitslag staat tot er een nieuw spel kan.
    Result,
}

/// Hoe een spel staat.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoelendansState {
    pub phase: StoelendansPhase,
    /// Ticks tot de fase eindigt; 0 tijdens het wachten en de muziek.
    pub ticks_left: u16,
    /// De ronde, vanaf 1; 0 voor het spel begint.
    #[serde(default)]
    pub round: u16,
    /// Stoelen in deze ronde.
    #[serde(default)]
    pub chairs: u16,
    /// Wie nog meedoet.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub players: Vec<AvatarId>,
    /// Wie in de laatste ronde afviel.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub out: Vec<AvatarId>,
    /// De winnaar, als het spel voorbij is en er een is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub winner: Option<AvatarId>,
}

impl StoelendansState {
    /// Of `avatar` nog meedoet.
    pub fn plays(&self, avatar: AvatarId) -> bool {
        self.players.contains(&avatar)
    }
}

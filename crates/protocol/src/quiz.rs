//! De Quiz: een plek met een tribune en een veld met drie gekleurde
//! vakken. De server stelt een vraag met drie antwoorden, één per vak; wie
//! als de tijd om is in het vak van het goede antwoord staat, krijgt een
//! punt. Na een paar vragen wint wie de meeste punten heeft.

use serde::{Deserialize, Serialize};

use crate::{AvatarId, TilePos};

/// Hoeveel antwoorden (en vakken) een vraag heeft.
pub const ANSWERS: usize = 3;

/// Knopen voor elke winnaar.
pub const REWARD: u32 = 10;

/// Gewonnen spellen per account per dag (UTC) die [`REWARD`] opleveren.
pub const REWARDS_PER_DAY: u32 = 6;

/// Minste aantal spelers om te beginnen.
pub const MIN_PLAYERS: usize = 2;

/// Vragen per spel.
pub const QUESTIONS: u16 = 6;

/// Ticks van de startknop tot de eerste vraag.
pub const COUNTDOWN_TICKS: u16 = 6;

/// Ticks om naar een vak te lopen (12 seconden).
pub const QUESTION_TICKS: u16 = 24;

/// Ticks dat het goede antwoord in beeld blijft (4 seconden).
pub const REVEAL_TICKS: u16 = 8;

/// Ticks dat de uitslag blijft staan voor een nieuw spel kan beginnen.
pub const RESULT_TICKS: u16 = 16;

/// De kolommen van de vakken op het veld, van links naar rechts. Tussen
/// de vakken ligt een kolom zonder antwoord.
pub const VAK_COLUMNS: [(i16, i16); ANSWERS] = [(3, 5), (7, 9), (11, 13)];

/// De rijen van de vakken.
pub const VAK_ROWS: (i16, i16) = (1, 8);

/// Het vak (0, 1 of 2) waar `pos` in ligt, als het in een vak ligt.
pub fn vak(pos: TilePos) -> Option<u8> {
    if pos.y < VAK_ROWS.0 || pos.y > VAK_ROWS.1 {
        return None;
    }
    VAK_COLUMNS
        .iter()
        .position(|&(from, to)| (from..=to).contains(&pos.x))
        .and_then(|i| u8::try_from(i).ok())
}

/// Alle tegels van vak `vak`.
pub fn vak_tiles(vak: u8) -> impl Iterator<Item = TilePos> {
    let (from, to) = VAK_COLUMNS.get(usize::from(vak)).copied().unwrap_or((1, 0));
    (VAK_ROWS.0..=VAK_ROWS.1).flat_map(move |y| (from..=to).map(move |x| TilePos::new(x, y)))
}

/// Waar een spel is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuizPhase {
    /// Wacht tot iemand op start drukt.
    #[default]
    Waiting,
    /// Gestart; de eerste vraag komt als het aftellen klaar is.
    Countdown,
    /// Een vraag staat in beeld: loop naar het vak van je antwoord.
    Question,
    /// De tijd is om: [`QuizState::correct`] is het goede antwoord.
    Reveal,
    /// Het spel is voorbij; de uitslag staat tot er een nieuw spel kan.
    Result,
}

/// De punten van één speler.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuizScore {
    pub avatar: AvatarId,
    pub score: u16,
}

/// Hoe een spel staat.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuizState {
    pub phase: QuizPhase,
    /// Ticks tot de fase eindigt; 0 tijdens het wachten.
    pub ticks_left: u16,
    /// De vraag, vanaf 1; 0 voor het spel begint.
    #[serde(default)]
    pub number: u16,
    /// Hoeveel vragen het spel heeft.
    #[serde(default)]
    pub total: u16,
    /// De vraag van nu, tijdens [`QuizPhase::Question`] en
    /// [`QuizPhase::Reveal`].
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub question: String,
    /// De antwoorden, in de volgorde van de vakken.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub answers: Vec<String>,
    /// Het vak van het goede antwoord; pas tijdens [`QuizPhase::Reveal`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub correct: Option<u8>,
    /// Wie de vraag goed had; tijdens [`QuizPhase::Reveal`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub right: Vec<AvatarId>,
    /// De punten, van hoog naar laag.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scores: Vec<QuizScore>,
    /// Wie won, als het spel voorbij is; bij gelijkspel meer dan één.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub winners: Vec<AvatarId>,
}

impl QuizState {
    /// De punten van `avatar`, als die meedoet.
    pub fn score_of(&self, avatar: AvatarId) -> Option<u16> {
        self.scores
            .iter()
            .find(|s| s.avatar == avatar)
            .map(|s| s.score)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn de_vakken_liggen_naast_elkaar() {
        assert_eq!(vak(TilePos::new(3, 1)), Some(0));
        assert_eq!(vak(TilePos::new(5, 8)), Some(0));
        assert_eq!(vak(TilePos::new(6, 4)), None, "tussen de vakken");
        assert_eq!(vak(TilePos::new(8, 4)), Some(1));
        assert_eq!(vak(TilePos::new(13, 4)), Some(2));
        assert_eq!(vak(TilePos::new(2, 4)), None, "tribune");
        assert_eq!(vak(TilePos::new(8, 9)), None);
        for v in 0..3 {
            assert_eq!(vak_tiles(v).count(), 24);
            assert!(vak_tiles(v).all(|pos| vak(pos) == Some(v)));
        }
        assert_eq!(vak_tiles(7).count(), 0);
    }
}

//! Het zwembad: Buitenbad De Plons. Water to swim in, kleedhokjes to put
//! on swimwear, and a springplank with a queue: one player at a time
//! stands on the plank, picks up to [`MAX_MOVES`] moves and jumps, and
//! everyone else in the bad holds up a score from 1 to 10.
//!
//! The queue and the plank belong to the server, so nobody can block the
//! plank by standing on it, and nobody stands on it longer than
//! [`PLANK_TICKS`].

use serde::{Deserialize, Serialize};

use crate::{AvatarId, TilePos};
use pixelplein_tekst::Tekst;

/// Most moves in one jump.
pub const MAX_MOVES: usize = 3;

/// Ticks a player may stand on the plank before jumping by itself: 10
/// seconds at the normal tick.
pub const PLANK_TICKS: u16 = 20;

/// Ticks in the air: from the plank to the water.
pub const AIR_TICKS: u16 = 3;

/// Ticks the jury has for its scores after the jumper lands.
pub const JURY_TICKS: u16 = 12;

/// Most players in the queue.
pub const MAX_QUEUE: usize = 30;

/// Lowest and highest score.
pub const SCORES: std::ops::RangeInclusive<u8> = 1..=10;

/// With this many scores or more, the highest and the lowest one do not
/// count, as in real diving: one friend or one bully cannot make a jump.
pub const TRIM_FROM: usize = 4;

/// One move of a jump.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiveMove {
    /// Knees pulled up: a big splash.
    Bommetje,
    /// A somersault.
    Salto,
    /// A turn around the body's own length.
    Schroef,
    /// Arms and legs wide, like a star.
    Spreid,
}

impl DiveMove {
    pub const ALL: [Self; 4] = [Self::Bommetje, Self::Salto, Self::Schroef, Self::Spreid];

    /// The name players see.
    pub fn name(self) -> &'static str {
        match self {
            Self::Bommetje => Tekst::Bommetje,
            Self::Salto => Tekst::Salto,
            Self::Schroef => Tekst::Schroef,
            Self::Spreid => Tekst::Spreidsprong,
        }
        .tekst()
    }
}

/// The moves of a jump as players read them, such as `Salto + Schroef`.
pub fn moves_text(moves: &[DiveMove]) -> String {
    moves
        .iter()
        .map(|m| m.name())
        .collect::<Vec<_>>()
        .join(" + ")
}

/// How a jump scored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiveResult {
    pub name: String,
    pub moves: Vec<DiveMove>,
    /// The score in tenths: 83 is 8,3. 0 when nobody gave one.
    pub tenths: u16,
    /// How many scores were given.
    pub scores: u8,
}

impl DiveResult {
    /// The score as players read it, such as `8,3`.
    pub fn score_text(&self) -> String {
        format!("{},{}", self.tenths / 10, self.tenths % 10)
    }
}

/// The jump the jury scores now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Judging {
    pub avatar: AvatarId,
    pub name: String,
    pub moves: Vec<DiveMove>,
    /// Ticks left to give a score.
    pub ticks_left: u16,
}

/// How the springplank stands: who is on it, who waits, what the jury
/// scores and the last and best results.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Springplank {
    /// Who stands on the plank, or is in the air.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_plank: Option<AvatarId>,
    /// Ticks the one on the plank has left to jump.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub ticks_left: u16,
    /// Who waits, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub queue: Vec<AvatarId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub judging: Option<Judging>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last: Option<DiveResult>,
    /// The best jump since the bad opened.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub best: Option<DiveResult>,
}

impl Springplank {
    /// Where `avatar` is in the queue: 1 is next.
    pub fn place_of(&self, avatar: AvatarId) -> Option<usize> {
        self.queue.iter().position(|&a| a == avatar).map(|i| i + 1)
    }
}

fn is_zero(n: &u16) -> bool {
    *n == 0
}

/// The score of a jump in tenths, from the scores the jury gave: the
/// average, without the highest and the lowest once there are
/// [`TRIM_FROM`] or more. 0 when there are none.
pub fn score_tenths(scores: &[u8]) -> u16 {
    let mut sorted: Vec<u16> = scores.iter().map(|&s| u16::from(s)).collect();
    sorted.sort_unstable();
    let counted = if sorted.len() >= TRIM_FROM {
        &sorted[1..sorted.len() - 1]
    } else {
        &sorted[..]
    };
    if counted.is_empty() {
        return 0;
    }
    let sum: u32 = counted.iter().map(|&s| u32::from(s) * 10).sum();
    let n = u32::try_from(counted.len()).unwrap_or(u32::MAX);
    // Rounded to the nearest tenth.
    u16::try_from((sum * 2 + n) / (2 * n)).unwrap_or(u16::MAX)
}

/// The step in tiles in front of an item with rotation `rot`: the way a
/// plank points. Rotation 0 faces `+y`, each step of 2 a quarter turn
/// clockwise on screen.
pub fn forward(rot: u8) -> (i16, i16) {
    match rot {
        2 => (-1, 0),
        4 => (0, -1),
        6 => (1, 0),
        _ => (0, 1),
    }
}

/// Where someone who jumps off a springplank on `pos` with rotation `rot`
/// lands: two tiles in front of it.
pub fn landing(pos: TilePos, rot: u8) -> Option<TilePos> {
    let (dx, dy) = forward(rot);
    pos.offset(dx * 2, dy * 2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scores_drop_the_highest_and_lowest_from_four_on() {
        assert_eq!(score_tenths(&[]), 0);
        assert_eq!(score_tenths(&[7]), 70);
        assert_eq!(score_tenths(&[8, 9]), 85);
        assert_eq!(score_tenths(&[7, 8, 8]), 77);
        // 1 and 10 do not count: (8 + 8) / 2.
        assert_eq!(score_tenths(&[10, 8, 1, 8]), 80);
        // A group that all gives 1 still counts.
        assert_eq!(score_tenths(&[1, 1, 1, 1, 9]), 10);
        let result = DiveResult {
            name: "Noor".into(),
            moves: vec![DiveMove::Salto, DiveMove::Schroef],
            tenths: 83,
            scores: 5,
        };
        assert_eq!(result.score_text(), "8,3");
        assert_eq!(moves_text(&result.moves), "Salto + Schroef");
    }

    #[test]
    fn the_plank_points_where_the_item_faces() {
        assert_eq!(landing(TilePos::new(5, 1), 0), Some(TilePos::new(5, 3)));
        assert_eq!(landing(TilePos::new(5, 5), 2), Some(TilePos::new(3, 5)));
        assert_eq!(landing(TilePos::new(0, 0), 4), Some(TilePos::new(0, -2)));
        let plank = Springplank {
            queue: vec![AvatarId(4), AvatarId(2)],
            ..Springplank::default()
        };
        assert_eq!(plank.place_of(AvatarId(2)), Some(2));
        assert_eq!(plank.place_of(AvatarId(9)), None);
    }
}

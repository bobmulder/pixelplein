//! The springplank of the zwembad: the queue, who stands on the plank,
//! the jump and the jury. Pure state; the Plek actor moves the avatars and
//! sends the messages (see `room.rs`).

use std::collections::{BTreeMap, VecDeque};

use pixelplein_protocol::AvatarId;
use pixelplein_protocol::zwembad::{
    AIR_TICKS, DiveMove, DiveResult, JURY_TICKS, Judging, MAX_MOVES, MAX_QUEUE, PLANK_TICKS,
    SCORES, Springplank, score_tenths,
};
use pixelplein_tekst::{Tekst, tekst};

/// What the one on the plank is doing.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Turn {
    /// Standing on the plank, with ticks left to jump.
    Standing { ticks_left: u16 },
    /// In the air with these moves, ticks left to the water.
    Flying {
        ticks_left: u16,
        moves: Vec<DiveMove>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct OnPlank {
    avatar: AvatarId,
    name: String,
    turn: Turn,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Jury {
    avatar: AvatarId,
    name: String,
    moves: Vec<DiveMove>,
    ticks_left: u16,
    scores: BTreeMap<AvatarId, u8>,
}

/// What a tick changed, for the actor to act on.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tick {
    /// The state changed: tell everyone.
    pub changed: bool,
    /// This avatar now stands on the plank.
    pub on_plank: Option<AvatarId>,
    /// This avatar waited too long and jumps by itself, with these moves.
    pub jumped: Option<(AvatarId, Vec<DiveMove>)>,
    /// This avatar landed in the water.
    pub landed: Option<AvatarId>,
}

/// The springplank of a zwembad.
#[derive(Debug, Default)]
pub struct Bad {
    queue: VecDeque<AvatarId>,
    on: Option<OnPlank>,
    jury: Option<Jury>,
    last: Option<DiveResult>,
    best: Option<DiveResult>,
}

impl Bad {
    /// How it stands, as the clients see it.
    pub fn state(&self) -> Springplank {
        let (on_plank, ticks_left) = match &self.on {
            Some(OnPlank {
                avatar,
                turn: Turn::Standing { ticks_left },
                ..
            }) => (Some(*avatar), *ticks_left),
            Some(OnPlank { avatar, .. }) => (Some(*avatar), 0),
            None => (None, 0),
        };
        Springplank {
            on_plank,
            ticks_left,
            queue: self.queue.iter().copied().collect(),
            judging: self.jury.as_ref().map(|j| Judging {
                avatar: j.avatar,
                name: j.name.clone(),
                moves: j.moves.clone(),
                ticks_left: j.ticks_left,
            }),
            last: self.last.clone(),
            best: self.best.clone(),
        }
    }

    /// Whether `avatar` stands on the plank or flies off it: it cannot
    /// walk now.
    pub fn is_busy(&self, avatar: AvatarId) -> bool {
        self.on.as_ref().is_some_and(|o| o.avatar == avatar)
    }

    /// The moves of `avatar` if it is in the air.
    pub fn flying(&self, avatar: AvatarId) -> Option<Vec<DiveMove>> {
        match &self.on {
            Some(OnPlank {
                avatar: a,
                turn: Turn::Flying { moves, .. },
                ..
            }) if *a == avatar => Some(moves.clone()),
            _ => None,
        }
    }

    /// Puts `avatar` at the back of the queue.
    pub fn join(&mut self, avatar: AvatarId) -> Result<(), String> {
        if self.queue.contains(&avatar) || self.is_busy(avatar) {
            return Err(Tekst::AlInDeRij.tekst().to_owned());
        }
        if self.queue.len() >= MAX_QUEUE {
            return Err(Tekst::RijIsVol.tekst().to_owned());
        }
        self.queue.push_back(avatar);
        Ok(())
    }

    /// Takes `avatar` out of the queue, and off the plank if it stood
    /// there. Returns whether anything changed.
    pub fn leave(&mut self, avatar: AvatarId) -> bool {
        let before = self.queue.len();
        self.queue.retain(|&a| a != avatar);
        let mut changed = self.queue.len() != before;
        if self.is_busy(avatar) {
            self.on = None;
            changed = true;
        }
        changed
    }

    /// Takes `avatar` out of the bad altogether: queue, plank and jury.
    pub fn gone(&mut self, avatar: AvatarId) -> bool {
        let mut changed = self.leave(avatar);
        if let Some(jury) = &mut self.jury {
            changed |= jury.scores.remove(&avatar).is_some();
        }
        changed
    }

    /// The one on the plank jumps with `moves`.
    pub fn dive(&mut self, avatar: AvatarId, moves: Vec<DiveMove>) -> Result<(), String> {
        let Some(on) = self.on.as_mut().filter(|o| o.avatar == avatar) else {
            return Err(Tekst::NietOpDePlank.tekst().to_owned());
        };
        if !matches!(on.turn, Turn::Standing { .. }) {
            return Err(Tekst::NietOpDePlank.tekst().to_owned());
        }
        if moves.len() > MAX_MOVES {
            return Err(tekst!(HoogstensBewegingen, max = MAX_MOVES));
        }
        let moves = if moves.is_empty() {
            vec![DiveMove::Bommetje]
        } else {
            moves
        };
        on.turn = Turn::Flying {
            ticks_left: AIR_TICKS + u16::try_from(moves.len()).unwrap_or(0),
            moves,
        };
        Ok(())
    }

    /// `avatar` gives the jump the jury scores now a score.
    pub fn score(&mut self, avatar: AvatarId, score: u8) -> Result<(), String> {
        if !SCORES.contains(&score) {
            return Err(Tekst::CijferVanTot.tekst().to_owned());
        }
        let Some(jury) = self.jury.as_mut() else {
            return Err(Tekst::GeenCijferNu.tekst().to_owned());
        };
        if jury.avatar == avatar {
            return Err(Tekst::NietVoorJezelf.tekst().to_owned());
        }
        if jury.scores.contains_key(&avatar) {
            return Err(Tekst::AlEenCijfer.tekst().to_owned());
        }
        jury.scores.insert(avatar, score);
        Ok(())
    }

    /// One tick: count down, land, end the jury and call the next one.
    /// `name_of` gives the name of an avatar that is still in the plek.
    pub fn tick(&mut self, name_of: impl Fn(AvatarId) -> Option<String>) -> Tick {
        let mut out = Tick::default();

        let mut landed = None;
        if let Some(on) = self.on.as_mut() {
            match &mut on.turn {
                Turn::Standing { ticks_left } => {
                    *ticks_left = ticks_left.saturating_sub(1);
                    if *ticks_left == 0 {
                        let moves = vec![DiveMove::Bommetje];
                        out.jumped = Some((on.avatar, moves.clone()));
                        on.turn = Turn::Flying {
                            ticks_left: AIR_TICKS + 1,
                            moves,
                        };
                        out.changed = true;
                    }
                }
                Turn::Flying { ticks_left, moves } => {
                    *ticks_left = ticks_left.saturating_sub(1);
                    if *ticks_left == 0 {
                        landed = Some(Jury {
                            avatar: on.avatar,
                            name: on.name.clone(),
                            moves: std::mem::take(moves),
                            ticks_left: JURY_TICKS,
                            scores: BTreeMap::new(),
                        });
                    }
                }
            }
        }
        if let Some(jury) = landed {
            out.landed = Some(jury.avatar);
            // A new jump: the last one is scored now.
            self.finish_jury();
            self.jury = Some(jury);
            self.on = None;
            out.changed = true;
        } else if let Some(jury) = self.jury.as_mut() {
            jury.ticks_left = jury.ticks_left.saturating_sub(1);
            if jury.ticks_left == 0 {
                self.finish_jury();
                out.changed = true;
            }
        }

        if self.on.is_none() {
            while let Some(next) = self.queue.pop_front() {
                out.changed = true;
                if let Some(name) = name_of(next) {
                    self.on = Some(OnPlank {
                        avatar: next,
                        name,
                        turn: Turn::Standing {
                            ticks_left: PLANK_TICKS,
                        },
                    });
                    out.on_plank = Some(next);
                    break;
                }
            }
        }
        out
    }

    /// Ends the jury: the result becomes the last one, and the best if
    /// it beats it.
    fn finish_jury(&mut self) {
        let Some(jury) = self.jury.take() else {
            return;
        };
        let scores: Vec<u8> = jury.scores.values().copied().collect();
        let result = DiveResult {
            name: jury.name,
            moves: jury.moves,
            tenths: score_tenths(&scores),
            scores: u8::try_from(scores.len()).unwrap_or(u8::MAX),
        };
        if result.scores > 0
            && self
                .best
                .as_ref()
                .is_none_or(|best| result.tenths > best.tenths)
        {
            self.best = Some(result.clone());
        }
        self.last = Some(result);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(a: AvatarId) -> Option<String> {
        Some(format!("speler{}", a.0))
    }

    /// Ticks until `done` says so, at most `most` times.
    fn tick_until(bad: &mut Bad, most: usize, done: impl Fn(&Tick) -> bool) -> Option<Tick> {
        (0..most).map(|_| bad.tick(named)).find(|t| done(t))
    }

    #[test]
    fn a_whole_jump_from_queue_to_score() {
        let mut bad = Bad::default();
        let (a, b, c, d) = (AvatarId(1), AvatarId(2), AvatarId(3), AvatarId(4));
        assert!(bad.join(a).is_ok());
        assert!(bad.join(b).is_ok());
        assert!(bad.join(a).is_err(), "only once in the queue");

        let tick = bad.tick(named);
        assert_eq!(tick.on_plank, Some(a));
        assert!(bad.is_busy(a));
        assert_eq!(bad.state().queue, vec![b]);
        assert!(bad.dive(b, vec![]).is_err(), "b is not on the plank");
        assert!(
            bad.dive(a, vec![DiveMove::Salto; 4]).is_err(),
            "at most three moves"
        );
        assert!(
            bad.dive(a, vec![DiveMove::Salto, DiveMove::Schroef])
                .is_ok()
        );
        assert!(bad.dive(a, vec![]).is_err(), "already in the air");

        let landed = tick_until(&mut bad, 10, |t| t.landed.is_some());
        assert_eq!(
            landed.and_then(|t| t.on_plank),
            Some(b),
            "the next one is up"
        );
        let state = bad.state();
        assert_eq!(state.on_plank, Some(b));
        assert_eq!(state.judging.as_ref().map(|j| j.avatar), Some(a));

        assert!(bad.score(a, 10).is_err(), "not for yourself");
        assert!(bad.score(c, 11).is_err());
        assert!(bad.score(c, 8).is_ok());
        assert!(bad.score(c, 9).is_err(), "only once");
        assert!(bad.score(d, 9).is_ok());
        assert!(bad.score(b, 6).is_ok(), "the next jumper is jury too");

        for _ in 0..JURY_TICKS {
            bad.tick(named);
        }
        let state = bad.state();
        let last = state.last.expect("a result");
        assert_eq!(last.name, "speler1");
        assert_eq!(last.moves, vec![DiveMove::Salto, DiveMove::Schroef]);
        assert_eq!(last.tenths, 77, "(8 + 9 + 6) / 3");
        assert_eq!(state.best.map(|b| b.tenths), Some(77));
    }

    #[test]
    fn waiting_too_long_jumps_by_itself_and_leaving_frees_the_plank() {
        let mut bad = Bad::default();
        let (a, b) = (AvatarId(1), AvatarId(2));
        assert!(bad.join(a).is_ok());
        assert!(bad.join(b).is_ok());
        bad.tick(named);
        let jumped = tick_until(&mut bad, usize::from(PLANK_TICKS) + 1, |t| {
            t.jumped.is_some()
        });
        assert_eq!(
            jumped.and_then(|t| t.jumped),
            Some((a, vec![DiveMove::Bommetje]))
        );
        assert!(tick_until(&mut bad, 10, |t| t.landed == Some(a)).is_some());
        assert!(bad.is_busy(b));
        assert!(bad.gone(b), "b leaves the plek");
        assert!(!bad.is_busy(b));
        assert_eq!(bad.state().on_plank, None);
    }

    #[test]
    fn the_queue_skips_who_left_and_has_a_limit() {
        let mut bad = Bad::default();
        for i in 0..MAX_QUEUE {
            let id = u32::try_from(i).unwrap_or(0) + 10;
            assert!(bad.join(AvatarId(id)).is_ok());
        }
        assert!(bad.join(AvatarId(1)).is_err(), "full");
        // The first two have left the plek.
        let tick = bad.tick(|a| (a.0 >= 12).then(|| "iemand".to_owned()));
        assert_eq!(tick.on_plank, Some(AvatarId(12)));
        assert!(bad.leave(AvatarId(20)));
        assert!(!bad.leave(AvatarId(20)));
        assert_eq!(bad.state().queue.len(), MAX_QUEUE - 4);
    }

    #[test]
    fn nobody_scores_no_best() {
        let mut bad = Bad::default();
        assert!(bad.join(AvatarId(1)).is_ok());
        bad.tick(named);
        assert!(bad.dive(AvatarId(1), vec![]).is_ok());
        for _ in 0..40 {
            bad.tick(named);
        }
        let state = bad.state();
        assert_eq!(state.last.map(|l| (l.tenths, l.scores)), Some((0, 0)));
        assert!(state.best.is_none());
        assert!(state.judging.is_none());
    }
}

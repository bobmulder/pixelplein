//! The game of Kleurvlak (milestone M14), as a mode of the Kleurvlak plek:
//! the phases, the teams and the coloured tiles. The plek's actor feeds it
//! a tick at a time with where everyone stands; it answers with what to
//! tell the players.

use std::collections::{BTreeMap, HashMap};

use pixelplein_protocol::kleurvlak::{
    COUNTDOWN_TICKS, GAME_TICKS, MIN_PLAYERS, RESULT_TICKS, teams_for,
};
use pixelplein_protocol::{
    AvatarId, ColouredTile, KleurvlakPhase, KleurvlakState, KleurvlakTeam, TilePos,
};
use pixelplein_tekst::Tekst;

/// Send the state this often during a countdown or a game, in ticks.
pub const STATE_EVERY: u16 = 2;

/// What one tick changed.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Tick {
    pub coloured: Vec<ColouredTile>,
    /// Send the state to everyone.
    pub state: bool,
    /// The game just ended: these avatars won.
    pub winners: Option<Vec<AvatarId>>,
    /// The game just ended: everyone who played in it.
    pub played: Vec<AvatarId>,
}

/// One game of Kleurvlak, again and again.
#[derive(Debug, Default)]
pub struct Kleurvlak {
    phase: KleurvlakPhase,
    ticks_left: u16,
    /// The team of every player in this game.
    teams: BTreeMap<AvatarId, u8>,
    team_count: u8,
    tiles: HashMap<TilePos, u8>,
    winners: Vec<u8>,
}

impl Kleurvlak {
    /// Someone pressed start with `players` in the plek.
    pub fn start(&mut self, players: usize) -> Result<(), &'static str> {
        match self.phase {
            KleurvlakPhase::Waiting if players >= MIN_PLAYERS => {
                self.phase = KleurvlakPhase::Countdown;
                self.ticks_left = COUNTDOWN_TICKS;
                Ok(())
            }
            KleurvlakPhase::Waiting => Err(Tekst::ZijnMinstensTweeSpelers.tekst()),
            KleurvlakPhase::Countdown | KleurvlakPhase::Playing => {
                Err(Tekst::SpelAlBegonnen.tekst())
            }
            KleurvlakPhase::Result => Err(Tekst::WachtEvenVolgendeSpel.tekst()),
        }
    }

    /// One tick: `present` are the avatars in the plek with the tile they
    /// stand on, in order of arrival; `field` tells which tiles count.
    pub fn tick(
        &mut self,
        present: &[(AvatarId, TilePos)],
        field: impl Fn(TilePos) -> bool,
    ) -> Tick {
        let mut out = Tick::default();
        match self.phase {
            KleurvlakPhase::Waiting => {}
            KleurvlakPhase::Countdown => {
                if present.len() < MIN_PLAYERS {
                    self.reset();
                    out.state = true;
                    return out;
                }
                self.ticks_left = self.ticks_left.saturating_sub(1);
                if self.ticks_left == 0 {
                    self.begin(present);
                    out.state = true;
                    out.coloured = self.colour(present, &field);
                } else {
                    out.state = self.ticks_left.is_multiple_of(STATE_EVERY);
                }
            }
            KleurvlakPhase::Playing => {
                out.coloured = self.colour(present, &field);
                self.ticks_left = self.ticks_left.saturating_sub(1);
                if self.ticks_left == 0 {
                    let scores = self.scores();
                    let best = scores.iter().copied().max().unwrap_or(0);
                    self.winners = (0..self.team_count)
                        .filter(|&t| scores[usize::from(t)] == best)
                        .collect();
                    self.phase = KleurvlakPhase::Result;
                    self.ticks_left = RESULT_TICKS;
                    out.winners = Some(
                        self.teams
                            .iter()
                            .filter(|(_, t)| self.winners.contains(t))
                            .map(|(&a, _)| a)
                            .collect(),
                    );
                    out.played = self.teams.keys().copied().collect();
                    out.state = true;
                } else {
                    out.state = self.ticks_left.is_multiple_of(STATE_EVERY);
                }
            }
            KleurvlakPhase::Result => {
                self.ticks_left = self.ticks_left.saturating_sub(1);
                if self.ticks_left == 0 {
                    self.reset();
                    out.state = true;
                }
            }
        }
        out
    }

    fn reset(&mut self) {
        *self = Self::default();
    }

    /// The countdown ended: teams by order of arrival, an empty field.
    fn begin(&mut self, present: &[(AvatarId, TilePos)]) {
        let count = teams_for(present.len());
        self.team_count = u8::try_from(count).unwrap_or(2);
        self.teams = present
            .iter()
            .enumerate()
            .map(|(i, &(avatar, _))| (avatar, u8::try_from(i % count).unwrap_or(0)))
            .collect();
        self.tiles.clear();
        self.winners.clear();
        self.phase = KleurvlakPhase::Playing;
        self.ticks_left = GAME_TICKS;
    }

    /// Colours the tiles players stand on; returns the tiles that changed.
    fn colour(
        &mut self,
        present: &[(AvatarId, TilePos)],
        field: &impl Fn(TilePos) -> bool,
    ) -> Vec<ColouredTile> {
        let mut changed = Vec::new();
        for (avatar, pos) in present {
            let Some(&team) = self.teams.get(avatar) else {
                continue;
            };
            if !field(*pos) {
                continue;
            }
            if self.tiles.insert(*pos, team) != Some(team) {
                changed.retain(|c: &ColouredTile| c.pos != *pos);
                changed.push(ColouredTile { pos: *pos, team });
            }
        }
        changed
    }

    fn scores(&self) -> Vec<u16> {
        let mut scores = vec![0u16; usize::from(self.team_count)];
        for &team in self.tiles.values() {
            if let Some(score) = scores.get_mut(usize::from(team)) {
                *score = score.saturating_add(1);
            }
        }
        scores
    }

    pub fn phase(&self) -> KleurvlakPhase {
        self.phase
    }

    /// The game as the players see it.
    pub fn state(&self) -> KleurvlakState {
        let scores = self.scores();
        let teams = (0..self.team_count)
            .map(|team| KleurvlakTeam {
                team,
                score: scores[usize::from(team)],
                players: self
                    .teams
                    .iter()
                    .filter(|(_, t)| **t == team)
                    .map(|(&a, _)| a)
                    .collect(),
            })
            .collect();
        KleurvlakState {
            phase: self.phase,
            ticks_left: self.ticks_left,
            teams,
            winners: self.winners.clone(),
        }
    }

    /// Every coloured tile, for someone who comes in during a game.
    pub fn tiles(&self) -> Vec<ColouredTile> {
        let mut tiles: Vec<ColouredTile> = self
            .tiles
            .iter()
            .map(|(&pos, &team)| ColouredTile { pos, team })
            .collect();
        tiles.sort_by_key(|t| (t.pos.y, t.pos.x));
        tiles
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(pos: TilePos) -> bool {
        pos.x > 0
    }

    fn run_to(game: &mut Kleurvlak, phase: KleurvlakPhase, present: &[(AvatarId, TilePos)]) {
        for _ in 0..1000 {
            if game.phase() == phase {
                return;
            }
            game.tick(present, field);
        }
        panic!("never reached {phase:?}");
    }

    #[test]
    fn a_whole_game() {
        let mut game = Kleurvlak::default();
        let (a, b, c) = (AvatarId(1), AvatarId(2), AvatarId(3));
        assert!(game.start(1).is_err(), "two players needed");
        assert!(game.start(3).is_ok());
        assert!(game.start(3).is_err(), "already started");
        let mut present = vec![
            (a, TilePos::new(1, 1)),
            (b, TilePos::new(1, 2)),
            (c, TilePos::new(0, 3)),
        ];
        run_to(&mut game, KleurvlakPhase::Playing, &present);
        let state = game.state();
        assert_eq!(state.team_of(a), Some(0));
        assert_eq!(state.team_of(b), Some(1));
        assert_eq!(state.team_of(c), Some(0), "round robin");
        // A walks two more tiles; C stands off the field.
        for x in 2..4 {
            present[0].1 = TilePos::new(x, 1);
            let tick = game.tick(&present, field);
            assert_eq!(
                tick.coloured,
                vec![ColouredTile {
                    pos: TilePos::new(x, 1),
                    team: 0
                }]
            );
        }
        // A steps off the field; B takes one of A's tiles.
        present[0].1 = TilePos::new(0, 1);
        present[1].1 = TilePos::new(3, 1);
        game.tick(&present, field);
        let scores: Vec<u16> = game.state().teams.iter().map(|t| t.score).collect();
        assert_eq!(scores, [2, 2]);
        present[1].1 = TilePos::new(4, 4);
        let mut winners = None;
        while game.phase() == KleurvlakPhase::Playing {
            if let Some(w) = game.tick(&present, field).winners {
                winners = Some(w);
            }
        }
        assert_eq!(winners, Some(vec![b]), "Blauw has three tiles");
        assert_eq!(game.state().winners, vec![1]);
        run_to(&mut game, KleurvlakPhase::Waiting, &present);
        assert!(game.tiles().is_empty());
    }

    #[test]
    fn the_countdown_stops_when_players_leave() {
        let mut game = Kleurvlak::default();
        assert!(game.start(2).is_ok());
        let tick = game.tick(&[(AvatarId(1), TilePos::new(1, 1))], field);
        assert!(tick.state);
        assert_eq!(game.phase(), KleurvlakPhase::Waiting);
    }
}

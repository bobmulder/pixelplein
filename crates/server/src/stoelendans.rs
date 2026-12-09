//! Het spel Stoelendans, als spel van de plek van Stoelendans: de fasen,
//! wie nog meedoet en wie afvalt. De actor van de plek geeft het elke tick
//! wie er is en wie er zit; het antwoordt met wat de plek moet doen: de
//! muziek aan of uit, stoelen neerzetten of weghalen, en wie er naar de
//! tribune moet.

use pixelplein_protocol::AvatarId;
use pixelplein_protocol::stoelendans::{
    COUNTDOWN_TICKS, MAX_MUSIC_TICKS, MIN_MUSIC_TICKS, MIN_PLAYERS, RESULT_TICKS, ROUND_OVER_TICKS,
    SEARCH_TICKS, StoelendansPhase, StoelendansState,
};
use pixelplein_tekst::Tekst;

/// Stuur de stand zo vaak tijdens het aftellen en het zoeken, in ticks.
pub const STATE_EVERY: u16 = 2;

/// Wat één tick veranderde, en wat de plek nu moet doen.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Tick {
    /// Stuur iedereen de stand.
    pub state: bool,
    /// Zet de muziek aan (`Some(true)`) of uit (`Some(false)`).
    pub music: Option<bool>,
    /// Zet zoveel stoelen neer; vertel daarna met
    /// [`Stoelendans::set_chairs`] hoeveel het er werden.
    pub place_chairs: Option<u16>,
    /// Haal alle stoelen weg.
    pub clear_chairs: bool,
    /// Deze spelers vielen af: naar de tribune.
    pub out: Vec<AvatarId>,
    /// Het spel is net voorbij en deze speler won een beloning.
    pub winner: Option<AvatarId>,
}

/// Steeds weer een spel Stoelendans.
#[derive(Debug, Default)]
pub struct Stoelendans {
    phase: StoelendansPhase,
    ticks_left: u16,
    round: u16,
    chairs: u16,
    /// Wie nog meedoet, in volgorde van binnenkomst.
    players: Vec<AvatarId>,
    /// Wie in de laatste ronde afviel.
    out: Vec<AvatarId>,
    winner: Option<AvatarId>,
    /// Met hoeveel spelers het spel begon.
    started_with: usize,
}

impl Stoelendans {
    /// Iemand drukte op start, met `players` in de plek.
    pub fn start(&mut self, players: usize) -> Result<(), &'static str> {
        match self.phase {
            StoelendansPhase::Waiting if players >= MIN_PLAYERS => {
                self.phase = StoelendansPhase::Countdown;
                self.ticks_left = COUNTDOWN_TICKS;
                Ok(())
            }
            StoelendansPhase::Waiting => Err(Tekst::ZijnMinstensTweeSpelers.tekst()),
            StoelendansPhase::Result => Err(Tekst::WachtEvenVolgendeSpel.tekst()),
            _ => Err(Tekst::SpelAlBegonnen.tekst()),
        }
    }

    /// Of er een spel bezig is waar alleen spelers het veld op mogen.
    pub fn is_running(&self) -> bool {
        matches!(
            self.phase,
            StoelendansPhase::Music | StoelendansPhase::Search | StoelendansPhase::RoundOver
        )
    }

    /// Of `avatar` meedoet aan het spel van nu.
    pub fn plays(&self, avatar: AvatarId) -> bool {
        self.players.contains(&avatar)
    }

    pub fn phase(&self) -> StoelendansPhase {
        self.phase
    }

    /// Er kwamen `chairs` stoelen te staan; soms minder dan gevraagd, als
    /// er te weinig plek vrij was.
    pub fn set_chairs(&mut self, chairs: u16) {
        self.chairs = chairs;
    }

    /// Eén tick. `present` zijn de avatars in de plek, in volgorde van
    /// binnenkomst, met of ze stil op een stoel zitten. `random` geeft
    /// een willekeurig getal, voor hoe lang de muziek speelt.
    pub fn tick(&mut self, present: &[(AvatarId, bool)], mut random: impl FnMut() -> u16) -> Tick {
        let mut out = Tick::default();
        // Wie wegging, doet niet meer mee.
        self.players
            .retain(|p| present.iter().any(|(avatar, _)| avatar == p));
        match self.phase {
            StoelendansPhase::Waiting => {}
            StoelendansPhase::Countdown => {
                if present.len() < MIN_PLAYERS {
                    *self = Self::default();
                    out.state = true;
                    return out;
                }
                self.ticks_left = self.ticks_left.saturating_sub(1);
                if self.ticks_left == 0 {
                    self.players = present.iter().map(|&(avatar, _)| avatar).collect();
                    self.started_with = self.players.len();
                    self.round = 0;
                    self.music(&mut out, random());
                } else {
                    out.state = self.ticks_left.is_multiple_of(STATE_EVERY);
                }
            }
            StoelendansPhase::Music => {
                if self.players.len() <= 1 {
                    self.finish(&mut out);
                    return out;
                }
                self.ticks_left = self.ticks_left.saturating_sub(1);
                if self.ticks_left == 0 {
                    // De muziek stopt: één stoel minder dan er spelers zijn.
                    let chairs = u16::try_from(self.players.len() - 1).unwrap_or(u16::MAX);
                    self.chairs = chairs;
                    self.phase = StoelendansPhase::Search;
                    self.ticks_left = SEARCH_TICKS;
                    out.music = Some(false);
                    out.place_chairs = Some(chairs);
                    out.state = true;
                }
            }
            StoelendansPhase::Search => {
                if self.players.len() <= 1 {
                    self.finish(&mut out);
                    return out;
                }
                let seated: Vec<AvatarId> = self
                    .players
                    .iter()
                    .copied()
                    .filter(|p| present.iter().any(|(a, sits)| a == p && *sits))
                    .collect();
                self.ticks_left = self.ticks_left.saturating_sub(1);
                let all_taken = seated.len() >= usize::from(self.chairs);
                if self.ticks_left == 0 || all_taken {
                    let (stay, gone): (Vec<AvatarId>, Vec<AvatarId>) =
                        self.players.iter().partition(|p| seated.contains(p));
                    self.players = stay;
                    self.out.clone_from(&gone);
                    out.out = gone;
                    if self.players.is_empty() {
                        // Niemand vond een stoel: geen winnaar.
                        self.finish(&mut out);
                        return out;
                    }
                    self.phase = StoelendansPhase::RoundOver;
                    self.ticks_left = ROUND_OVER_TICKS;
                    out.state = true;
                } else {
                    out.state = self.ticks_left.is_multiple_of(STATE_EVERY);
                }
            }
            StoelendansPhase::RoundOver => {
                self.ticks_left = self.ticks_left.saturating_sub(1);
                if self.ticks_left == 0 {
                    out.clear_chairs = true;
                    if self.players.len() <= 1 {
                        self.finish(&mut out);
                    } else {
                        self.music(&mut out, random());
                    }
                }
            }
            StoelendansPhase::Result => {
                self.ticks_left = self.ticks_left.saturating_sub(1);
                if self.ticks_left == 0 {
                    *self = Self::default();
                    out.state = true;
                }
            }
        }
        out
    }

    /// Een nieuwe ronde: de muziek speelt een willekeurige tijd.
    fn music(&mut self, out: &mut Tick, random: u16) {
        let spread = MAX_MUSIC_TICKS - MIN_MUSIC_TICKS + 1;
        self.round = self.round.saturating_add(1);
        self.phase = StoelendansPhase::Music;
        self.ticks_left = MIN_MUSIC_TICKS + random % spread;
        self.chairs = 0;
        self.out.clear();
        out.music = Some(true);
        out.state = true;
    }

    /// Het spel is uit: wie overblijft, wint.
    fn finish(&mut self, out: &mut Tick) {
        self.winner = match self.players.as_slice() {
            [one] => Some(*one),
            _ => None,
        };
        if self.started_with >= MIN_PLAYERS {
            out.winner = self.winner;
        }
        self.phase = StoelendansPhase::Result;
        self.ticks_left = RESULT_TICKS;
        self.chairs = 0;
        out.music = Some(false);
        out.clear_chairs = true;
        out.state = true;
    }

    /// Het spel zoals de spelers het zien. Hoe lang de muziek nog speelt,
    /// blijft geheim.
    pub fn state(&self) -> StoelendansState {
        StoelendansState {
            phase: self.phase,
            ticks_left: if self.phase == StoelendansPhase::Music {
                0
            } else {
                self.ticks_left
            },
            round: self.round,
            chairs: self.chairs,
            players: self.players.clone(),
            out: self.out.clone(),
            winner: self.winner,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run_to(game: &mut Stoelendans, phase: StoelendansPhase, present: &[(AvatarId, bool)]) {
        for _ in 0..200 {
            if game.phase() == phase {
                return;
            }
            game.tick(present, || 0);
        }
        panic!("never reached {phase:?}");
    }

    #[test]
    fn a_whole_game() {
        let (a, b, c) = (AvatarId(1), AvatarId(2), AvatarId(3));
        let mut game = Stoelendans::default();
        assert!(game.start(1).is_err(), "twee spelers nodig");
        assert!(game.start(3).is_ok());
        assert!(game.start(3).is_err(), "al begonnen");

        let standing = [(a, false), (b, false), (c, false)];
        run_to(&mut game, StoelendansPhase::Music, &standing);
        assert_eq!(game.state().round, 1);
        assert_eq!(game.state().ticks_left, 0, "de muziek stopt onverwacht");
        assert!(game.is_running());

        // De muziek stopt: twee stoelen voor drie spelers.
        let mut stopped = None;
        for _ in 0..MIN_MUSIC_TICKS {
            let tick = game.tick(&standing, || 0);
            if tick.place_chairs.is_some() {
                stopped = Some(tick);
            }
        }
        let stopped = stopped.expect("de muziek stopte");
        assert_eq!(stopped.place_chairs, Some(2));
        assert_eq!(stopped.music, Some(false));
        assert_eq!(game.phase(), StoelendansPhase::Search);

        // A en C zitten: alle stoelen bezet, dus B valt meteen af.
        let tick = game.tick(&[(a, true), (b, false), (c, true)], || 0);
        assert_eq!(tick.out, vec![b]);
        assert_eq!(game.phase(), StoelendansPhase::RoundOver);
        assert_eq!(game.state().players, vec![a, c]);
        assert_eq!(game.state().out, vec![b]);

        // Ronde twee: één stoel. Niemand zit op tijd behalve C.
        let two = [(a, false), (b, false), (c, false)];
        run_to(&mut game, StoelendansPhase::Search, &two);
        assert_eq!(game.state().round, 2);
        assert_eq!(game.state().chairs, 1);
        let mut winner = None;
        for _ in 0..=SEARCH_TICKS {
            let tick = game.tick(&[(a, false), (b, true), (c, true)], || 0);
            if tick.winner.is_some() {
                winner = tick.winner;
            }
            if !tick.out.is_empty() {
                assert_eq!(tick.out, vec![a], "B zit, maar doet niet meer mee");
            }
        }
        assert_eq!(game.phase(), StoelendansPhase::Result);
        assert_eq!(winner, Some(c));
        assert_eq!(game.state().winner, Some(c));
        run_to(&mut game, StoelendansPhase::Waiting, &two);
    }

    #[test]
    fn whoever_stays_wins_when_the_others_leave() {
        let (a, b) = (AvatarId(1), AvatarId(2));
        let mut game = Stoelendans::default();
        assert!(game.start(2).is_ok());
        run_to(
            &mut game,
            StoelendansPhase::Music,
            &[(a, false), (b, false)],
        );
        let tick = game.tick(&[(a, false)], || 0);
        assert_eq!(tick.winner, Some(a));
        assert!(tick.clear_chairs);
        assert_eq!(game.phase(), StoelendansPhase::Result);
    }

    #[test]
    fn nobody_seated_means_no_winner() {
        let (a, b) = (AvatarId(1), AvatarId(2));
        let present = [(a, false), (b, false)];
        let mut game = Stoelendans::default();
        assert!(game.start(2).is_ok());
        run_to(&mut game, StoelendansPhase::Search, &present);
        let mut winner = None;
        while game.phase() == StoelendansPhase::Search {
            winner = winner.or(game.tick(&present, || 0).winner);
        }
        assert_eq!(game.phase(), StoelendansPhase::Result);
        assert_eq!(winner, None);
        assert_eq!(game.state().winner, None);
    }

    #[test]
    fn the_countdown_stops_when_players_leave() {
        let mut game = Stoelendans::default();
        assert!(game.start(2).is_ok());
        let tick = game.tick(&[(AvatarId(1), false)], || 0);
        assert!(tick.state);
        assert_eq!(game.phase(), StoelendansPhase::Waiting);
    }
}

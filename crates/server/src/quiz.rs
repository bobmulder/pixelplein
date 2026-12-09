//! De Quiz, als spel van de plek van de Quiz: de fasen, de vragen en de
//! punten. De actor van de plek geeft het elke tick wie er is en in welk
//! vak die staat; het antwoordt met of iedereen de stand moet horen en wie
//! er won.

use pixelplein_protocol::AvatarId;
use pixelplein_protocol::quiz::{
    ANSWERS, COUNTDOWN_TICKS, MIN_PLAYERS, QUESTION_TICKS, QUESTIONS, QuizPhase, QuizScore,
    QuizState, RESULT_TICKS, REVEAL_TICKS,
};
use pixelplein_tekst::Tekst;
use pixelplein_tekst::vragen::{VRAGEN, Vraag};

/// Stuur de stand zo vaak tijdens het aftellen en een vraag, in ticks.
pub const STATE_EVERY: u16 = 2;

/// Wat één tick veranderde.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Tick {
    /// Stuur iedereen de stand.
    pub state: bool,
    /// Het spel is net voorbij en deze spelers wonnen een beloning.
    pub winners: Vec<AvatarId>,
}

/// De vraag van nu, met de antwoorden in de volgorde van de vakken.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Gesteld {
    vraag: String,
    antwoorden: Vec<String>,
    /// Het vak van het goede antwoord.
    goed: u8,
}

/// Steeds weer een Quiz.
#[derive(Debug)]
pub struct Quiz {
    /// Waar de vragen uit komen.
    bank: &'static [Vraag],
    phase: QuizPhase,
    ticks_left: u16,
    number: u16,
    /// Wie meedoet, in volgorde van binnenkomst, met de punten.
    scores: Vec<QuizScore>,
    vraag: Option<Gesteld>,
    /// De vragen die dit spel al gesteld zijn, als plek in de bank.
    used: Vec<usize>,
    /// Wie de laatste vraag goed had.
    right: Vec<AvatarId>,
    winners: Vec<AvatarId>,
    /// Met hoeveel spelers het spel begon.
    started_with: usize,
}

impl Default for Quiz {
    fn default() -> Self {
        Self::with_bank(VRAGEN)
    }
}

impl Quiz {
    /// Een Quiz met de vragen uit `bank`.
    pub fn with_bank(bank: &'static [Vraag]) -> Self {
        Self {
            bank,
            phase: QuizPhase::Waiting,
            ticks_left: 0,
            number: 0,
            scores: Vec::new(),
            vraag: None,
            used: Vec::new(),
            right: Vec::new(),
            winners: Vec::new(),
            started_with: 0,
        }
    }

    /// Iemand drukte op start, met `players` in de plek.
    pub fn start(&mut self, players: usize) -> Result<(), &'static str> {
        match self.phase {
            QuizPhase::Waiting if players >= MIN_PLAYERS => {
                self.phase = QuizPhase::Countdown;
                self.ticks_left = COUNTDOWN_TICKS;
                Ok(())
            }
            QuizPhase::Waiting => Err(Tekst::ZijnMinstensTweeSpelers.tekst()),
            QuizPhase::Result => Err(Tekst::WachtEvenVolgendeSpel.tekst()),
            _ => Err(Tekst::SpelAlBegonnen.tekst()),
        }
    }

    pub fn phase(&self) -> QuizPhase {
        self.phase
    }

    /// Terug naar het begin, met dezelfde vragen.
    fn reset(&mut self) {
        *self = Self::with_bank(self.bank);
    }

    /// Eén tick. `present` zijn de avatars in de plek, in volgorde van
    /// binnenkomst, met het vak waar ze staan. `random` geeft een
    /// willekeurig getal, voor welke vraag er komt en in welke volgorde de
    /// antwoorden staan.
    pub fn tick(
        &mut self,
        present: &[(AvatarId, Option<u8>)],
        mut random: impl FnMut() -> u16,
    ) -> Tick {
        let mut out = Tick::default();
        if matches!(self.phase, QuizPhase::Question | QuizPhase::Reveal) {
            // Wie wegging, doet niet meer mee; wie binnenkwam, doet mee.
            self.scores
                .retain(|s| present.iter().any(|(avatar, _)| *avatar == s.avatar));
            for &(avatar, _) in present {
                if !self.scores.iter().any(|s| s.avatar == avatar) {
                    self.scores.push(QuizScore { avatar, score: 0 });
                }
            }
            if self.scores.is_empty() {
                self.reset();
                out.state = true;
                return out;
            }
        }
        match self.phase {
            QuizPhase::Waiting => {}
            QuizPhase::Countdown => {
                if present.len() < MIN_PLAYERS {
                    self.reset();
                    out.state = true;
                    return out;
                }
                self.ticks_left = self.ticks_left.saturating_sub(1);
                if self.ticks_left == 0 {
                    self.scores = present
                        .iter()
                        .map(|&(avatar, _)| QuizScore { avatar, score: 0 })
                        .collect();
                    self.started_with = self.scores.len();
                    self.ask(&mut random);
                    out.state = true;
                } else {
                    out.state = self.ticks_left.is_multiple_of(STATE_EVERY);
                }
            }
            QuizPhase::Question => {
                self.ticks_left = self.ticks_left.saturating_sub(1);
                if self.ticks_left == 0 {
                    let goed = self.vraag.as_ref().map(|v| v.goed);
                    self.right = present
                        .iter()
                        .filter(|(_, vak)| vak.is_some() && *vak == goed)
                        .map(|&(avatar, _)| avatar)
                        .collect();
                    for score in &mut self.scores {
                        if self.right.contains(&score.avatar) {
                            score.score = score.score.saturating_add(1);
                        }
                    }
                    self.phase = QuizPhase::Reveal;
                    self.ticks_left = REVEAL_TICKS;
                    out.state = true;
                } else {
                    out.state = self.ticks_left.is_multiple_of(STATE_EVERY);
                }
            }
            QuizPhase::Reveal => {
                self.ticks_left = self.ticks_left.saturating_sub(1);
                if self.ticks_left == 0 {
                    if self.number >= QUESTIONS || self.used.len() >= self.bank.len() {
                        self.finish(&mut out);
                    } else {
                        self.ask(&mut random);
                    }
                    out.state = true;
                }
            }
            QuizPhase::Result => {
                self.ticks_left = self.ticks_left.saturating_sub(1);
                if self.ticks_left == 0 {
                    self.reset();
                    out.state = true;
                }
            }
        }
        out
    }

    /// De volgende vraag: een die dit spel nog niet kwam, met de
    /// antwoorden door elkaar.
    fn ask(&mut self, random: &mut impl FnMut() -> u16) {
        let open: Vec<usize> = (0..self.bank.len())
            .filter(|i| !self.used.contains(i))
            .collect();
        let Some(&pick) = open.get(usize::from(random()) % open.len().max(1)) else {
            self.vraag = None;
            return;
        };
        self.used.push(pick);
        let vraag = self.bank[pick];
        // Het goede antwoord staat eerst; husselen (Fisher-Yates) en
        // onthouden waar het terechtkwam.
        let mut order: [usize; ANSWERS] = std::array::from_fn(|i| i);
        for i in (1..ANSWERS).rev() {
            let j = usize::from(random()) % (i + 1);
            order.swap(i, j);
        }
        let goed = order.iter().position(|&i| i == 0).unwrap_or(0);
        self.vraag = Some(Gesteld {
            vraag: vraag.vraag.to_owned(),
            antwoorden: order
                .iter()
                .map(|&i| vraag.antwoorden[i].to_owned())
                .collect(),
            goed: u8::try_from(goed).unwrap_or(0),
        });
        self.number = self.number.saturating_add(1);
        self.right.clear();
        self.phase = QuizPhase::Question;
        self.ticks_left = QUESTION_TICKS;
    }

    /// Het spel is uit: wie de meeste goed had, wint.
    fn finish(&mut self, out: &mut Tick) {
        let best = self.scores.iter().map(|s| s.score).max().unwrap_or(0);
        self.winners = if best > 0 {
            self.scores
                .iter()
                .filter(|s| s.score == best)
                .map(|s| s.avatar)
                .collect()
        } else {
            Vec::new()
        };
        if self.started_with >= MIN_PLAYERS {
            out.winners.clone_from(&self.winners);
        }
        self.phase = QuizPhase::Result;
        self.ticks_left = RESULT_TICKS;
        self.vraag = None;
        self.right.clear();
    }

    /// Het spel zoals de spelers het zien. Het goede antwoord blijft
    /// geheim tot de tijd om is.
    pub fn state(&self) -> QuizState {
        let mut scores = self.scores.clone();
        scores.sort_by_key(|s| std::cmp::Reverse(s.score));
        let vraag = self.vraag.as_ref();
        QuizState {
            phase: self.phase,
            ticks_left: self.ticks_left,
            number: self.number,
            total: if self.phase == QuizPhase::Waiting {
                0
            } else {
                QUESTIONS
            },
            question: vraag.map(|v| v.vraag.clone()).unwrap_or_default(),
            answers: vraag.map(|v| v.antwoorden.clone()).unwrap_or_default(),
            correct: vraag
                .filter(|_| self.phase == QuizPhase::Reveal)
                .map(|v| v.goed),
            right: self.right.clone(),
            scores,
            winners: self.winners.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run_to(quiz: &mut Quiz, phase: QuizPhase, present: &[(AvatarId, Option<u8>)]) {
        for _ in 0..200 {
            if quiz.phase() == phase {
                return;
            }
            quiz.tick(present, || 0);
        }
        panic!("never reached {phase:?}");
    }

    /// Laat iedereen staan waar `vak` zegt, tot de vraag voorbij is.
    fn answer(quiz: &mut Quiz, present: &[(AvatarId, Option<u8>)]) -> Tick {
        let mut last = Tick::default();
        while quiz.phase() == QuizPhase::Question {
            last = quiz.tick(present, || 0);
        }
        last
    }

    #[test]
    fn a_whole_game() {
        let (a, b) = (AvatarId(1), AvatarId(2));
        let mut quiz = Quiz::default();
        assert!(quiz.start(1).is_err(), "twee spelers nodig");
        assert!(quiz.start(2).is_ok());
        assert!(quiz.start(2).is_err(), "al begonnen");
        run_to(&mut quiz, QuizPhase::Question, &[(a, None), (b, None)]);

        let mut winners = Vec::new();
        for number in 1..=QUESTIONS {
            let state = quiz.state();
            assert_eq!(state.number, number);
            assert_eq!(state.answers.len(), ANSWERS);
            assert!(state.question.ends_with('?'));
            assert_eq!(state.correct, None, "het antwoord blijft geheim");
            // De vraag komt uit de bank, met het goede antwoord ergens.
            let vraag = VRAGEN
                .iter()
                .find(|v| v.vraag == state.question)
                .expect("uit de bank");
            let goed = state
                .answers
                .iter()
                .position(|a| a == vraag.antwoorden[0])
                .and_then(|i| u8::try_from(i).ok())
                .expect("goede antwoord staat erbij");
            // A weet het altijd, B staat steeds in het vak ernaast.
            let fout = (goed + 1) % 3;
            let tick = answer(&mut quiz, &[(a, Some(goed)), (b, Some(fout))]);
            assert!(tick.state);
            let state = quiz.state();
            assert_eq!(state.phase, QuizPhase::Reveal);
            assert_eq!(state.correct, Some(goed));
            assert_eq!(state.right, vec![a]);
            assert_eq!(state.score_of(a), Some(number));
            assert_eq!(state.score_of(b), Some(0));
            // Naar de volgende vraag, of de uitslag.
            for _ in 0..REVEAL_TICKS {
                let tick = quiz.tick(&[(a, None), (b, None)], || 0);
                winners.extend(tick.winners);
            }
        }
        assert_eq!(quiz.phase(), QuizPhase::Result);
        assert_eq!(winners, vec![a]);
        assert_eq!(quiz.state().winners, vec![a]);
        assert_eq!(quiz.state().scores[0].avatar, a, "hoogste eerst");
        run_to(&mut quiz, QuizPhase::Waiting, &[(a, None), (b, None)]);
        assert_eq!(quiz.state(), QuizState::default());
    }

    #[test]
    fn no_question_twice_in_a_game() {
        let present = [(AvatarId(1), None), (AvatarId(2), None)];
        let mut quiz = Quiz::default();
        quiz.start(2).expect("start");
        let mut seen = Vec::new();
        while quiz.phase() != QuizPhase::Result {
            if quiz.phase() == QuizPhase::Question {
                let question = quiz.state().question;
                if seen.last() != Some(&question) {
                    assert!(!seen.contains(&question), "{question} twee keer");
                    seen.push(question);
                }
            }
            quiz.tick(&present, || 0);
        }
        assert_eq!(seen.len(), usize::from(QUESTIONS));
    }

    #[test]
    fn nobody_right_means_no_winner_and_a_tie_means_two() {
        let (a, b) = (AvatarId(1), AvatarId(2));
        let mut quiz = Quiz::default();
        quiz.start(2).expect("start");
        let mut winners = Vec::new();
        while quiz.phase() != QuizPhase::Result {
            winners.extend(quiz.tick(&[(a, None), (b, None)], || 0).winners);
        }
        assert!(winners.is_empty());
        assert!(quiz.state().winners.is_empty());

        // Allebei in hetzelfde vak: steeds hetzelfde, dus gelijkspel.
        run_to(&mut quiz, QuizPhase::Waiting, &[(a, None), (b, None)]);
        quiz.start(2).expect("start");
        run_to(&mut quiz, QuizPhase::Question, &[(a, None), (b, None)]);
        let mut winners = Vec::new();
        while quiz.phase() != QuizPhase::Result {
            let goed = quiz.vraag.as_ref().map(|v| v.goed);
            winners.extend(quiz.tick(&[(a, goed), (b, goed)], || 0).winners);
        }
        assert_eq!(winners, vec![a, b]);
    }

    #[test]
    fn newcomers_join_and_leavers_drop_out() {
        let (a, b, c) = (AvatarId(1), AvatarId(2), AvatarId(3));
        let mut quiz = Quiz::default();
        quiz.start(2).expect("start");
        run_to(&mut quiz, QuizPhase::Question, &[(a, None), (b, None)]);
        quiz.tick(&[(a, None), (c, None)], || 0);
        let avatars: Vec<AvatarId> = quiz.state().scores.iter().map(|s| s.avatar).collect();
        assert_eq!(avatars, vec![a, c]);
        // Iedereen weg: terug naar het begin.
        let tick = quiz.tick(&[], || 0);
        assert!(tick.state);
        assert_eq!(quiz.phase(), QuizPhase::Waiting);
    }

    #[test]
    fn the_countdown_stops_when_players_leave() {
        let mut quiz = Quiz::default();
        quiz.start(2).expect("start");
        let tick = quiz.tick(&[(AvatarId(1), None)], || 0);
        assert!(tick.state);
        assert_eq!(quiz.phase(), QuizPhase::Waiting);
    }
}

//! De Quiz in de plek van de Quiz: wie in welk vak staat, de stand voor
//! iedereen en Knopen voor de winnaars. Het spel zelf staat in
//! [`crate::quiz`].

use pixelplein_protocol::quiz::{REWARD, REWARDS_PER_DAY, vak};
use pixelplein_protocol::{AvatarId, ErrorCode, ServerMsg};
use pixelplein_tekst::{Tekst, tekst};

use super::RoomActor;

impl RoomActor {
    /// De stand voor iemand die binnenkomt.
    pub(super) fn quiz_on_join(&mut self, id: AvatarId) {
        if let Some(quiz) = &self.quiz {
            let game = quiz.state();
            self.send_to(id, ServerMsg::Quiz { game });
        }
    }

    /// Iemand drukte op start.
    pub(super) fn start_quiz(&mut self, avatar: AvatarId) {
        let players = self.members.len();
        let Some(quiz) = self.quiz.as_mut() else {
            self.send_error(
                avatar,
                ErrorCode::CannotUse,
                Tekst::HierGeenSpel.tekst().to_owned(),
            );
            return;
        };
        match quiz.start(players) {
            Ok(()) => {
                let game = quiz.state();
                self.broadcast(&ServerMsg::Quiz { game });
            }
            Err(why) => self.send_error(avatar, ErrorCode::CannotUse, why.to_owned()),
        }
    }

    /// Eén tick van de Quiz.
    pub(super) async fn play_quiz(&mut self) {
        let Some(quiz) = self.quiz.as_mut() else {
            return;
        };
        let present: Vec<(AvatarId, Option<u8>)> = self
            .members
            .keys()
            .map(|&id| (id, self.room.avatar(id).and_then(|a| vak(a.pos()))))
            .collect();
        let tick = quiz.tick(&present, random);
        if tick.state {
            let game = quiz.state();
            self.broadcast(&ServerMsg::Quiz { game });
        }
        for avatar in tick.winners {
            self.reward_quiz(avatar).await;
        }
    }

    /// Knopen voor een winnaar, een paar keer per dag.
    async fn reward_quiz(&mut self, avatar: AvatarId) {
        let Some(user) = self.members.get(&avatar).map(|m| m.user.id) else {
            return;
        };
        let day = crate::knopen::today();
        match self
            .db
            .reward(user, REWARD, "quiz", day, REWARDS_PER_DAY)
            .await
        {
            Ok(Some(knopen)) => self.send_to(avatar, ServerMsg::Wallet { knopen, bonus: 0 }),
            Ok(None) => self.send_to(
                avatar,
                ServerMsg::Notice {
                    text: tekst!(QuizGenoegVandaag, most = REWARDS_PER_DAY),
                },
            ),
            Err(err) => tracing::error!(%err, %user, "beloning mislukt"),
        }
    }
}

/// Een willekeurig getal.
fn random() -> u16 {
    let mut bytes = [0u8; 2];
    if getrandom::fill(&mut bytes).is_err() {
        return 0;
    }
    u16::from_le_bytes(bytes)
}

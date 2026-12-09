//! Feature flags in een sessie: wat uit staat weigeren, de client vertellen
//! wat aan staat, en `/flag` voor beheerders.

use pixelplein_protocol::{ClientMsg, ErrorCode, Flag, FlagStand, ServerMsg};
use pixelplein_tekst::{Tekst, tekst};

use super::{Reply, Session, internal};

/// De flag die `msg` nodig heeft, als dat er een is.
///
/// Wat opruimt of beschermt (een ruil stoppen, wissen, melden, een ster
/// weghalen, uit de rij gaan) blijft altijd kunnen, ook als de functie uit
/// staat.
pub(super) fn flag_voor(msg: &ClientMsg) -> Option<Flag> {
    Some(match msg {
        ClientMsg::Buy { .. } => Flag::Markt,
        ClientMsg::RuilAsk { .. }
        | ClientMsg::RuilAnswer { accept: true, .. }
        | ClientMsg::RuilOffer { .. }
        | ClientMsg::RuilAgree => Flag::Ruilen,
        ClientMsg::SendPrivate { .. } => Flag::PriveChat,
        ClientMsg::Gastenboek | ClientMsg::WriteGastenboek { .. } => Flag::Gastenboek,
        ClientMsg::Draw { .. } => Flag::Whiteboard,
        ClientMsg::KleurvlakStart => Flag::Kleurvlak,
        ClientMsg::StoelendansStart => Flag::Stoelendans,
        ClientMsg::QuizStart => Flag::Quiz,
        ClientMsg::DiveQueue { join: true } | ClientMsg::Dive { .. } => Flag::Zwembad,
        ClientMsg::ListDagopdrachten => Flag::Dagopdrachten,
        ClientMsg::ListSpaarpad => Flag::Spaarpad,
        ClientMsg::CreateRoom { .. } => Flag::PlekMaken,
        ClientMsg::SaveLayout { .. } => Flag::PlattegrondTekenen,
        ClientMsg::GeefPluim { .. } => Flag::Pluimen,
<<<<<<< HEAD
        ClientMsg::BotBewaar { .. } => Flag::Bots,
=======
        ClientMsg::KoopPatroon { .. } => Flag::Patronen,
>>>>>>> origin/main
        ClientMsg::SetFavorite { favorite: true, .. } => Flag::Favorieten,
        ClientMsg::BuyDier { .. }
        | ClientMsg::ListDieren
        | ClientMsg::TakeDier { id: Some(_) }
        | ClientMsg::CommandDier { .. }
        | ClientMsg::StrokeDier { .. }
        | ClientMsg::FeedDier { .. }
        | ClientMsg::ZetDier { .. } => Flag::Huisdieren,
        _ => return None,
    })
}

/// De weigering voor een functie die uit staat.
pub(super) fn staat_uit(flag: Flag) -> Reply {
    Reply::error(
        ErrorCode::FeatureOff,
        tekst!(FunctieStaatUit, functie = flag.naam()),
    )
}

impl Session {
    /// Of `flag` aan staat voor ons.
    pub(super) fn flag_aan(&self, flag: Flag) -> bool {
        self.state.flags.aan(flag, self.is_admin())
    }

    /// [`ServerMsg::Flags`] als de flags voor ons anders staan dan we de
    /// client het laatst vertelden.
    pub(super) fn flags_bericht(&mut self) -> Option<ServerMsg> {
        self.user.as_ref()?;
        let actief = self.state.flags.standen().actief(self.is_admin());
        if self.flags_gestuurd.as_ref() == Some(&actief) {
            return None;
        }
        let aan = actief.keys();
        self.flags_gestuurd = Some(actief);
        Some(ServerMsg::Flags { aan })
    }

    /// Antwoord op [`ClientMsg::Flag`]: alleen voor beheerders.
    pub(super) async fn zet_flag(&mut self, flag: &str, stand: Option<FlagStand>) -> Reply {
        if !self.is_admin() {
            return Reply::error(
                ErrorCode::NoRights,
                Tekst::AlleenBeheerdersKunnen.tekst().to_owned(),
            );
        }
        let Some(stand) = stand.filter(|_| !flag.trim().is_empty()) else {
            return Reply::send(ServerMsg::Notice {
                text: self.flag_lijst(),
            });
        };
        let Some(flag) = Flag::uit_key(flag) else {
            return Reply::error(
                ErrorCode::BadMessage,
                Tekst::FlagOnbekend.tekst().to_owned(),
            );
        };
        let door = self.user.as_ref().map(|u| u.info.clone());
        if let Err(err) = self
            .state
            .flags
            .zet(&self.state.db, flag, stand, door.as_ref())
            .await
        {
            tracing::error!(%err, "flag zetten mislukt");
            return internal();
        }
        Reply::send(ServerMsg::Notice {
            text: tekst!(
                FlagGezet,
                functie = flag.naam(),
                flag = flag.key(),
                stand = stand.key()
            ),
        })
    }

    /// Alle flags met hun stand, op één regel.
    fn flag_lijst(&self) -> String {
        let standen = self.state.flags.standen();
        let lijst = Flag::ALLE
            .into_iter()
            .map(|f| format!("{} {}", f.key(), standen.stand(f).key()))
            .collect::<Vec<_>>()
            .join(", ");
        tekst!(FlagLijst, lijst)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pixelplein_protocol::{RoomId, UserId};

    #[test]
    fn opruimen_kan_altijd() {
        assert_eq!(flag_voor(&ClientMsg::RuilStop), None);
        assert_eq!(
            flag_voor(&ClientMsg::RuilAnswer {
                user: UserId(1),
                accept: false
            }),
            None
        );
        assert_eq!(flag_voor(&ClientMsg::WipeGastenboek { id: 1 }), None);
        assert_eq!(flag_voor(&ClientMsg::DiveQueue { join: false }), None);
        assert_eq!(
            flag_voor(&ClientMsg::SetFavorite {
                room_id: RoomId(1),
                favorite: false
            }),
            None
        );
        assert_eq!(flag_voor(&ClientMsg::Gastenboek), Some(Flag::Gastenboek));
    }
}

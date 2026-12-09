//! What a session does for the visitekaartje: looks one up, writes the
//! player's own zin, and gives someone a pluim.

use std::time::Instant;

use pixelplein_protocol::dagopdracht::OpdrachtKind;
use pixelplein_protocol::kaartje::{MAX_ZIN_CHARS, PLUIMEN_PER_DAG, clean_zin};
use pixelplein_protocol::{ErrorCode, ServerMsg, UserId};
use pixelplein_tekst::{Tekst, tekst};

use super::{Reply, Session, internal, needs_account, too_fast};
use crate::knopen::today;
use crate::pluim::Gegeven;

fn unknown() -> Reply {
    Reply::error(
        ErrorCode::UnknownPlayer,
        Tekst::GeenVisitekaartje.tekst().to_owned(),
    )
}

impl Session {
    pub(super) async fn kaartje(&mut self, user: UserId) -> Reply {
        if !self.list_limit.allow(Instant::now()) {
            return too_fast();
        }
        let mut reply = self.look_up(user).await;
        let gevonden = matches!(reply.msgs.first(), Some(ServerMsg::Kaartje { .. }));
        if gevonden && self.account() != Some(user) {
            let opdracht = self.opdracht(OpdrachtKind::Kaartje).await;
            reply.msgs.extend(opdracht.msgs);
        }
        reply
    }

    async fn look_up(&self, user: UserId) -> Reply {
        match self.state.db.kaartje(user).await {
            Ok(Some(mut kaartje)) => {
                let viewer = self.account().filter(|&me| me != user);
                match self.state.db.pluim_stand(user, viewer, today()).await {
                    Ok(stand) => {
                        kaartje.pluimen = stand.totaal;
                        kaartje.pluim_gegeven = stand.gegeven;
                        kaartje.pluimen_over = stand.over;
                    }
                    // Zonder pluimen is het kaartje er nog steeds.
                    Err(err) => tracing::error!(%err, "pluimen opzoeken mislukt"),
                }
                Reply::send(ServerMsg::Kaartje { kaartje })
            }
            Ok(None) => unknown(),
            Err(err) => {
                tracing::error!(%err, "visitekaartje opzoeken mislukt");
                internal()
            }
        }
    }

    /// Geeft `user` een pluim: alleen met een account, niet aan jezelf,
    /// alleen aan iemand in dezelfde plek en niet als een van beiden de
    /// ander blokkeerde.
    pub(super) async fn geef_pluim(&mut self, user: UserId) -> Reply {
        let Some((me, my_name)) = self.account_name() else {
            return needs_account();
        };
        if me == user {
            return Reply::error(
                ErrorCode::BadTarget,
                Tekst::PluimNietAanJezelf.tekst().to_owned(),
            );
        }
        if !self.room_users.values().any(|&u| u == user) {
            return Reply::error(
                ErrorCode::BadTarget,
                Tekst::PluimAlleenInPlek.tekst().to_owned(),
            );
        }
        if !self.slow_limit.allow(Instant::now()) {
            return too_fast();
        }
        if self.blocked.contains(&user) || self.blocked_by(user).await {
            return Reply::error(ErrorCode::BadTarget, Tekst::PluimKanNiet.tekst().to_owned());
        }
        match self.state.db.kaartje(user).await {
            Ok(Some(_)) => {}
            Ok(None) => return unknown(),
            Err(err) => {
                tracing::error!(%err, "visitekaartje opzoeken mislukt");
                return internal();
            }
        }
        match self.state.db.geef_pluim(me, user, today()).await {
            Ok(Gegeven::Ja { knopen }) => {
                tracing::info!(%me, %user, "pluim gegeven");
                if let Some(saldo) = knopen {
                    self.state.presence.send(
                        user,
                        ServerMsg::Wallet {
                            knopen: saldo,
                            bonus: 0,
                        },
                    );
                }
                self.state.presence.send(
                    user,
                    ServerMsg::PluimGekregen {
                        name: my_name,
                        knopen: if knopen.is_some() {
                            pixelplein_protocol::kaartje::PLUIM_KNOPEN
                        } else {
                            0
                        },
                    },
                );
                self.look_up(user).await
            }
            Ok(Gegeven::AlGegeven) => Reply::error(
                ErrorCode::RateLimited,
                Tekst::PluimAlGegeven.tekst().to_owned(),
            ),
            Ok(Gegeven::OpVoorVandaag) => Reply::error(
                ErrorCode::RateLimited,
                tekst!(PluimenOpVandaag, max = PLUIMEN_PER_DAG),
            ),
            Err(err) => {
                tracing::error!(%err, "pluim geven mislukt");
                internal()
            }
        }
    }

    pub(super) async fn set_zin(&mut self, zin: &str) -> Reply {
        let Some((me, _)) = self.account_name() else {
            return needs_account();
        };
        let Some(zin) = clean_zin(zin) else {
            return Reply::error(
                ErrorCode::BadSettings,
                tekst!(ZinHoogstensTekens, max = MAX_ZIN_CHARS),
            );
        };
        if !self.list_limit.allow(Instant::now()) {
            return too_fast();
        }
        let zin = self.state.filter.censor(&zin);
        if let Err(err) = self.state.db.set_zin(me, &zin).await {
            tracing::error!(%err, "zin opslaan mislukt");
            return internal();
        }
        self.look_up(me).await
    }
}

//! What a session does for the visitekaartje: looks one up, and writes
//! the player's own zin.

use std::time::Instant;

use pixelplein_protocol::dagopdracht::OpdrachtKind;
use pixelplein_protocol::kaartje::{MAX_ZIN_CHARS, clean_zin};
use pixelplein_protocol::{ErrorCode, ServerMsg, UserId};
use pixelplein_tekst::{Tekst, tekst};

use super::{Reply, Session, internal, needs_account, too_fast};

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
            Ok(Some(kaartje)) => Reply::send(ServerMsg::Kaartje { kaartje }),
            Ok(None) => unknown(),
            Err(err) => {
                tracing::error!(%err, "visitekaartje opzoeken mislukt");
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

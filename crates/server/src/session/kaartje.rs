//! What a session does for the visitekaartje: looks one up, and writes
//! the player's own zin.

use std::time::Instant;

use pixelplein_protocol::kaartje::{MAX_ZIN_CHARS, clean_zin};
use pixelplein_protocol::{ErrorCode, ServerMsg, UserId};

use super::{Reply, Session, internal, needs_account, too_fast};
use crate::GUEST_ID_BASE;

fn unknown() -> Reply {
    Reply::error(
        ErrorCode::UnknownPlayer,
        "Van deze speler is geen visitekaartje.".to_owned(),
    )
}

impl Session {
    pub(super) async fn kaartje(&mut self, user: UserId) -> Reply {
        if !self.list_limit.allow(Instant::now()) {
            return too_fast();
        }
        self.look_up(user).await
    }

    async fn look_up(&self, user: UserId) -> Reply {
        if user.0 >= GUEST_ID_BASE {
            return unknown();
        }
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
                format!("Je zin is hoogstens {MAX_ZIN_CHARS} tekens lang."),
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

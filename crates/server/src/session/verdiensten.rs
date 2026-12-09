//! Wat een sessie doet voor het venster Wat je verdiende: het overzicht
//! uit het logboek van Knopen sturen.

use std::time::Instant;

use pixelplein_protocol::ServerMsg;

use super::{Reply, Session, internal, needs_account, too_fast};
use crate::knopen::today;

impl Session {
    /// Antwoord op [`ClientMsg::ListVerdiensten`](pixelplein_protocol::ClientMsg).
    pub(super) async fn list_verdiensten(&mut self) -> Reply {
        let Some(user) = self.account() else {
            return needs_account();
        };
        if !self.list_limit.allow(Instant::now()) {
            return too_fast();
        }
        match self.state.db.verdiensten(user, today()).await {
            Ok(o) => Reply::send(ServerMsg::Verdiensten {
                bronnen: o.bronnen,
                uitgegeven: o.uitgegeven,
                recent: o.recent,
            }),
            Err(err) => {
                tracing::error!(%err, "verdiensten opzoeken mislukt");
                internal()
            }
        }
    }
}

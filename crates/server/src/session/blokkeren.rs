//! Wat een sessie doet voor blokkeren: een speler blokkeren en weer
//! deblokkeren, en onderweg weglaten wat een geblokkeerde speler zegt of
//! vraagt. De geblokkeerde merkt daar niets van: wat die stuurt, komt
//! gewoon niet aan.

use std::time::Instant;

use pixelplein_protocol::blokkeren::MAX_BLOCKED;
use pixelplein_protocol::{ErrorCode, ServerMsg, UserId};
use pixelplein_tekst::{Tekst, tekst};

use super::{Reply, Session, internal, needs_account, too_fast};
use crate::blokkeren::Blocking;

impl Session {
    pub(super) async fn block(&mut self, other: UserId) -> Reply {
        let Some((me, my_name)) = self.account_name() else {
            return needs_account();
        };
        if !self.list_limit.allow(Instant::now()) {
            return too_fast();
        }
        if other == me {
            return Reply::error(
                ErrorCode::BadTarget,
                Tekst::KuntJezelfNietBlokkeren.tekst().to_owned(),
            );
        }
        let name = match self.state.db.name_of(other).await {
            Ok(Some(name)) => name,
            Ok(None) => {
                return Reply::error(
                    ErrorCode::UnknownPlayer,
                    Tekst::GeenVisitekaartje.tekst().to_owned(),
                );
            }
            Err(err) => {
                tracing::error!(%err, "naam opzoeken mislukt");
                return internal();
            }
        };
        let were_buren = match self.state.db.block(me, other).await {
            Ok(Blocking::Done { were_buren }) => were_buren,
            Ok(Blocking::TooMany) => {
                return Reply::error(
                    ErrorCode::BadTarget,
                    tekst!(AlSpelersGeblokkeerd, max = MAX_BLOCKED),
                );
            }
            Err(err) => {
                tracing::error!(%err, "blokkeren mislukt");
                return internal();
            }
        };
        self.blocked.insert(other);
        let mut reply = Reply::none();
        if were_buren || self.buren.remove(&other) {
            self.state
                .presence
                .send(other, ServerMsg::BuurRemoved { user: me });
            reply.msgs.push(ServerMsg::BuurRemoved { user: other });
        }
        self.stop_ruil_with(me, &my_name, other).await;
        reply.msgs.push(self.block_list().await);
        reply.msgs.push(ServerMsg::Notice {
            text: tekst!(JeHebtGeblokkeerd, name),
        });
        reply
    }

    pub(super) async fn unblock(&mut self, other: UserId) -> Reply {
        let Some(me) = self.account() else {
            return needs_account();
        };
        if !self.list_limit.allow(Instant::now()) {
            return too_fast();
        }
        if let Err(err) = self.state.db.unblock(me, other).await {
            tracing::error!(%err, "deblokkeren mislukt");
            return internal();
        }
        self.blocked.remove(&other);
        Reply::send(self.block_list().await)
    }

    /// De lijst van wie we hebben geblokkeerd, zoals de database hem kent.
    pub(super) async fn block_list(&self) -> ServerMsg {
        let players = match self.account() {
            Some(me) => match self.state.db.blocked(me).await {
                Ok(players) => players,
                Err(err) => {
                    tracing::error!(%err, "blokkades opzoeken mislukt");
                    Vec::new()
                }
            },
            None => Vec::new(),
        };
        ServerMsg::BlockList { players }
    }

    /// Haalt de blokkades op bij het inloggen.
    pub(super) async fn load_blocked(&mut self) -> ServerMsg {
        let msg = self.block_list().await;
        if let ServerMsg::BlockList { players } = &msg {
            self.blocked = players.iter().map(|p| p.user).collect();
        }
        msg
    }

    /// Stopt een ruil (of een vraag om te ruilen) tussen ons en `other`.
    async fn stop_ruil_with(&self, me: UserId, my_name: &str, other: UserId) {
        let mut book = self.state.ruilen.lock().await;
        book.take_ask(me, other);
        book.take_ask(other, me);
        let together = book
            .of(me)
            .is_some_and(|ruil| ruil.users[1 - ruil.side(me)] == other);
        if together {
            book.close(me);
            self.state.presence.send(
                other,
                ServerMsg::RuilClosed {
                    reason: tekst!(StopteRuil, name = my_name),
                },
            );
            self.state.presence.send(
                me,
                ServerMsg::RuilClosed {
                    reason: Tekst::JeStopteRuil.tekst().to_owned(),
                },
            );
        }
    }

    /// Of `other` ons heeft geblokkeerd. Bij een fout in de database: nee,
    /// zodat spelen gewoon doorgaat.
    pub(super) async fn blocked_by(&self, other: UserId) -> bool {
        let Some(me) = self.account() else {
            return false;
        };
        match self.state.db.has_blocked(other, me).await {
            Ok(blocked) => blocked,
            Err(err) => {
                tracing::error!(%err, "blokkade opzoeken mislukt");
                false
            }
        }
    }

    /// Onthoudt welke avatar in de plek bij welk account hoort, om de
    /// chat van geblokkeerde spelers te herkennen.
    pub(super) fn track_avatars(&mut self, msg: &ServerMsg) {
        match msg {
            ServerMsg::RoomSnapshot { avatars, .. } => {
                self.room_users = avatars.iter().map(|a| (a.id, a.user)).collect();
            }
            ServerMsg::AvatarJoined { avatar } => {
                self.room_users.insert(avatar.id, avatar.user);
            }
            ServerMsg::AvatarLeft { id } => {
                self.room_users.remove(id);
            }
            _ => {}
        }
    }

    /// Of we `msg` weglaten omdat het van iemand komt die we blokkeerden.
    pub(super) fn hides(&self, msg: &ServerMsg) -> bool {
        if self.blocked.is_empty() {
            return false;
        }
        let from = match msg {
            ServerMsg::ChatMessage { from, .. } => self.room_users.get(from).copied(),
            ServerMsg::PrivateMsg { msg } => Some(msg.from),
            ServerMsg::BuurRequested { request } => Some(request.user),
            ServerMsg::RuilAsked { user, .. }
            | ServerMsg::Doorbell { user, .. }
            | ServerMsg::Invited { user, .. } => Some(*user),
            _ => None,
        };
        from.is_some_and(|user| self.blocked.contains(&user))
    }
}

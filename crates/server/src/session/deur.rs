//! What a session does at the door: throwing your own Plek away, ringing
//! the bell at a locked door and answering it from inside.

use std::time::Instant;

use pixelplein_protocol::{ErrorCode, RoomId, ServerMsg, UserId};
use tokio::sync::{mpsc, oneshot};

use super::{Reply, Session, needs_account, not_in_room, room_error_text, too_fast};
use crate::plein::{Entry as Door, builtin_room};
use crate::room::{RoomCmd, RoomGone, RoomHandle};
use pixelplein_tekst::{Tekst, tekst};

/// Answers to one ring: there is only ever one.
const BELL_CAPACITY: usize = 2;

/// The bell we rang, while we wait at the door.
pub(super) struct Ringing {
    pub(super) handle: RoomHandle,
    pub(super) answers: mpsc::Receiver<ServerMsg>,
}

impl Session {
    pub(super) async fn delete_room(&mut self, room_id: RoomId) -> Reply {
        let Some(me) = self.account() else {
            return needs_account();
        };
        if !self.slow_limit.allow(Instant::now()) {
            return too_fast();
        }
        let admin = self.user.as_ref().is_some_and(|u| u.admin);
        match crate::opruimen::delete_room(&self.state, me, admin, room_id).await {
            Ok(name) => Reply::send(ServerMsg::RoomDeleted { room_id, name }),
            Err(refused) => Reply::error(refused.code, refused.message),
        }
    }

    pub(super) async fn ring_bell(&mut self, room_id: RoomId) -> Reply {
        let Some(user) = self.user.as_ref().map(|u| u.info.clone()) else {
            return Reply::none();
        };
        if !self.slow_limit.allow(Instant::now()) {
            return too_fast();
        }
        if self.room.as_ref().is_some_and(|r| r.handle.id() == room_id) {
            return Reply::error(ErrorCode::BadTarget, Tekst::BentAlBinnen.tekst().to_owned());
        }
        let Some(handle) = self.state.registry.running_handle(room_id) else {
            // Nobody inside: nobody to open. But say so only if it exists.
            let exists = builtin_room(room_id).is_some()
                || self.state.db.room(room_id).await.is_ok_and(|r| r.is_some());
            if !exists {
                return Reply::error(
                    ErrorCode::RoomNotFound,
                    room_error_text(ErrorCode::RoomNotFound),
                );
            }
            return nobody_home();
        };
        match handle.entry(user.id) {
            Door::Free => return self.join_room(room_id, None).await,
            Door::Banned => {
                return Reply::error(
                    ErrorCode::Banned,
                    Tekst::EigenaarHeeftDezePlek.tekst().to_owned(),
                );
            }
            Door::Password(_) => {
                return Reply::error(
                    ErrorCode::PasswordNeeded,
                    Tekst::AanbellenNietBijWachtwoord.tekst().to_owned(),
                );
            }
            Door::Private => {
                return Reply::error(
                    ErrorCode::RoomPrivate,
                    Tekst::PriveAanbellenKanNiet.tekst().to_owned(),
                );
            }
            Door::Locked => {}
        }
        self.stop_ringing().await;
        let (answer, answers) = mpsc::channel(BELL_CAPACITY);
        let (reply, name) = oneshot::channel();
        let sent = handle
            .send(RoomCmd::Ring {
                user,
                answer,
                reply,
            })
            .await;
        let name = match sent {
            Ok(()) => name.await.map_err(|_| RoomGone),
            Err(RoomGone) => Err(RoomGone),
        };
        match name {
            Ok(Ok(name)) => {
                self.ringing = Some(Ringing { handle, answers });
                Reply::send(ServerMsg::Notice {
                    text: tekst!(BeltEvenWachtenTot, name),
                })
            }
            Ok(Err(_)) | Err(RoomGone) => nobody_home(),
        }
    }

    /// The answer to our bell came: in we go if the door opened.
    pub(super) async fn bell_answered(&mut self, msg: ServerMsg) -> Reply {
        self.ringing = None;
        let ServerMsg::BellAnswer { room_id, open } = msg else {
            return Reply::send(msg);
        };
        if !open {
            return Reply::send(msg);
        }
        let mut reply = Reply::send(msg);
        let entered = self.join_room(room_id, None).await;
        reply.msgs.extend(entered.msgs);
        reply.close = entered.close;
        reply
    }

    /// The Plek we rang at stopped while we waited: the door stays shut.
    pub(super) fn bell_gone(&mut self) -> Reply {
        match self.ringing.take() {
            Some(ringing) => Reply::send(ServerMsg::BellAnswer {
                room_id: ringing.handle.id(),
                open: false,
            }),
            None => Reply::none(),
        }
    }

    pub(super) async fn answer_bell(&mut self, user: UserId, open: bool) -> Reply {
        if self.room.is_none() {
            return not_in_room();
        }
        if !self.build_limit.allow(Instant::now()) {
            return too_fast();
        }
        self.send_to_room(|avatar| RoomCmd::AnswerBell { avatar, user, open })
            .await
    }

    /// Stops waiting at the door we rang at, if any.
    pub(super) async fn stop_ringing(&mut self) {
        let (Some(ringing), Some(user)) = (self.ringing.take(), self.user.as_ref()) else {
            return;
        };
        let _ = ringing
            .handle
            .send(RoomCmd::StopRinging { user: user.info.id })
            .await;
    }
}

fn nobody_home() -> Reply {
    Reply::error(
        ErrorCode::NoAnswer,
        Tekst::NiemandBinnenDeurOpendoen.tekst().to_owned(),
    )
}

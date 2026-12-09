//! The door of a Plek: ringing the bell at a locked door, and closing a
//! Plek that was thrown away (or whose owner left Pixelplein).

use pixelplein_protocol::{AvatarId, ErrorCode, ServerMsg, UserId, UserInfo};
use tokio::sync::mpsc;

use super::RoomActor;
use pixelplein_tekst::Tekst;

/// Players who may wait at the door at the same time.
pub const MAX_BELLS: usize = 10;

/// Someone who rang and waits for an answer.
#[derive(Debug)]
pub(super) struct Bell {
    name: String,
    /// Where their answer goes: straight to their session.
    answer: mpsc::Sender<ServerMsg>,
}

impl RoomActor {
    /// Members who may open the door: who may build here.
    fn door_keepers(&self) -> Vec<AvatarId> {
        let access = self.access();
        self.members
            .iter()
            .filter(|(_, m)| access.may_build(m.user.id))
            .map(|(&id, _)| id)
            .collect()
    }

    /// `user` rings the bell. Answers with the name of the Plek, or why
    /// nobody will hear it.
    pub(super) fn ring(
        &mut self,
        user: UserInfo,
        answer: mpsc::Sender<ServerMsg>,
    ) -> Result<String, ErrorCode> {
        let keepers = self.door_keepers();
        if keepers.is_empty() {
            return Err(ErrorCode::NoAnswer);
        }
        if self.bells.len() >= MAX_BELLS && !self.bells.contains_key(&user.id) {
            return Err(ErrorCode::NoAnswer);
        }
        let msg = ServerMsg::Doorbell {
            user: user.id,
            name: user.name.clone(),
        };
        self.bells.insert(
            user.id,
            Bell {
                name: user.name,
                answer,
            },
        );
        for keeper in keepers {
            self.send_to(keeper, msg.clone());
        }
        Ok(self.info.name.clone())
    }

    /// A member answers the bell of `user`.
    pub(super) fn answer_bell(&mut self, avatar: AvatarId, user: UserId, open: bool) {
        let Some(member) = self.members.get(&avatar) else {
            return;
        };
        if !self.access().may_build(member.user.id) {
            self.send_error(
                avatar,
                ErrorCode::NoRights,
                Tekst::AlleenWieHierBouwen.tekst().to_owned(),
            );
            return;
        }
        let Some(bell) = self.bells.remove(&user) else {
            // Someone else was quicker, or they stopped waiting.
            self.send_to(avatar, ServerMsg::DoorbellDone { user });
            return;
        };
        if open {
            self.change_access(|access| {
                access.admitted.insert(user);
            });
        }
        let _ = bell.answer.try_send(ServerMsg::BellAnswer {
            room_id: self.info.id,
            open,
        });
        for keeper in self.door_keepers() {
            self.send_to(keeper, ServerMsg::DoorbellDone { user });
        }
        tracing::debug!(room_id = %self.info.id, %user, name = bell.name, open, "aangebeld");
    }

    /// `user` stopped waiting at the door.
    pub(super) fn stop_ringing(&mut self, user: UserId) {
        if self.bells.remove(&user).is_some() {
            for keeper in self.door_keepers() {
                self.send_to(keeper, ServerMsg::DoorbellDone { user });
            }
        }
    }

    /// Who comes in may open the door: tell them who is waiting. Who came
    /// in after ringing, or with an invitation, used up the open door.
    pub(super) fn bells_on_join(&mut self, avatar: AvatarId, user: UserId) {
        self.change_access(|access| {
            access.admitted.remove(&user);
            access.invited.remove(&user);
        });
        self.stop_ringing(user);
        if !self.door_keepers().contains(&avatar) {
            return;
        }
        let waiting: Vec<ServerMsg> = self
            .bells
            .iter()
            .map(|(&user, bell)| ServerMsg::Doorbell {
                user,
                name: bell.name.clone(),
            })
            .collect();
        for msg in waiting {
            self.send_to(avatar, msg);
        }
    }

    /// When nobody is left who can open, the door stays shut for everyone
    /// waiting.
    pub(super) fn check_bells(&mut self) {
        if self.bells.is_empty() || !self.door_keepers().is_empty() {
            return;
        }
        self.refuse_bells();
    }

    fn refuse_bells(&mut self) {
        let room_id = self.info.id;
        for (_, bell) in std::mem::take(&mut self.bells) {
            let _ = bell.answer.try_send(ServerMsg::BellAnswer {
                room_id,
                open: false,
            });
        }
    }

    /// The Plek is gone: everyone goes to Het Plein and the actor stops.
    pub(super) fn close(&mut self, why: &str) {
        self.refuse_bells();
        let everyone: Vec<AvatarId> = self.members.keys().copied().collect();
        for avatar in everyone {
            self.kick(avatar, why.to_owned());
        }
        self.closing = true;
    }

    /// Spul that no longer exists (its owner left Pixelplein) leaves the
    /// Plek.
    pub(super) fn remove_items(&mut self, ids: &[u64]) {
        let mut removed = false;
        for &id in ids {
            if self.room.remove_item(id).is_err() {
                continue;
            }
            self.items.remove(&id);
            self.rolling.remove(&id);
            self.boards.remove(&id);
            for member in self.members.values_mut() {
                if member.pending_use == Some(id) {
                    member.pending_use = None;
                }
            }
            self.broadcast(&ServerMsg::ItemRemoved {
                id: pixelplein_protocol::ItemId(id),
            });
            removed = true;
        }
        if removed {
            self.update_seated();
        }
    }
}

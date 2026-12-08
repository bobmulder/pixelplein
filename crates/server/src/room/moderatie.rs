//! Moderation inside a Plek (milestone M15): muting, sending away and
//! banning visitors, and reports with the last lines of chat.

use std::time::Duration;

use pixelplein_protocol::moderatie::{MUTE_MINUTES, REPORT_CHAT_LINES};
use pixelplein_protocol::{
    AvatarId, ChatMode, ErrorCode, ModAction, PLEIN_ID, ReportReason, ServerMsg, UserId,
};
use tokio::time::Instant;

use super::{RoomActor, RoomEvent};
use crate::moderatie::NewReport;
use pixelplein_tekst::{Tekst, tekst};

/// How long a mute lasts.
const MUTE: Duration = Duration::from_secs(MUTE_MINUTES * 60);

impl RoomActor {
    /// Minutes left of a mute on `user`, if any.
    pub(super) fn muted_minutes(&self, user: UserId) -> Option<u64> {
        let left = self
            .muted
            .get(&user)?
            .saturating_duration_since(Instant::now());
        (!left.is_zero()).then(|| left.as_secs().div_ceil(60).max(1))
    }

    /// Keeps a line of chat for reports.
    pub(super) fn remember_chat(&mut self, from: AvatarId, text: &str, mode: ChatMode) {
        let Some(name) = self.members.get(&from).map(|m| m.user.name.clone()) else {
            return;
        };
        let line = match mode {
            ChatMode::Say => format!("{name}: {text}"),
            ChatMode::Shout => tekst!(Roept, name, text),
            ChatMode::Whisper { target } => {
                let to = self
                    .members
                    .get(&target)
                    .map_or("?", |m| m.user.name.as_str());
                tekst!(FluistertTegen, name, to, text)
            }
        };
        if self.chat_log.len() >= REPORT_CHAT_LINES {
            self.chat_log.pop_front();
        }
        self.chat_log.push_back(line);
    }

    /// Names of the players banned from this Plek.
    pub(super) fn ban_names(&self) -> Vec<String> {
        self.access().banned.into_values().collect()
    }

    fn notice(&mut self, id: AvatarId, text: String) {
        self.send_to(id, ServerMsg::Notice { text });
    }

    /// Takes a visitor out of the Plek and sends them to Het Plein.
    pub(super) fn kick(&mut self, target: AvatarId, why: String) {
        let Some(out) = self.members.get(&target).map(|m| m.out.clone()) else {
            return;
        };
        let _ = out.try_send(RoomEvent::Msg(ServerMsg::Notice { text: why }));
        self.leave(target);
        let _ = out.try_send(RoomEvent::MoveTo {
            room: PLEIN_ID,
            arrive: None,
        });
    }

    pub(super) async fn moderate(
        &mut self,
        avatar: AvatarId,
        target: AvatarId,
        action: ModAction,
        admin: bool,
    ) {
        if !self.members.contains_key(&avatar) {
            return;
        }
        if !admin && !self.owner_of(avatar) {
            self.send_error(
                avatar,
                ErrorCode::NotModerator,
                Tekst::AlleenEigenaarOfBeheerder.tekst().to_owned(),
            );
            return;
        }
        let Some(user) = self.members.get(&target).map(|m| m.user.clone()) else {
            self.send_error(
                avatar,
                ErrorCode::BadTarget,
                Tekst::SpelerMeerDezePlek.tekst().to_owned(),
            );
            return;
        };
        if target == avatar {
            self.send_error(
                avatar,
                ErrorCode::BadTarget,
                Tekst::JezelfDoen.tekst().to_owned(),
            );
            return;
        }
        if self.access().is_owner(user.id) {
            self.send_error(
                avatar,
                ErrorCode::BadTarget,
                Tekst::EigenaarPlekHierNiets.tekst().to_owned(),
            );
            return;
        }
        let name = user.name.clone();
        match action {
            ModAction::Mute => {
                self.muted.insert(user.id, Instant::now() + MUTE);
                self.notice(target, tekst!(JeBentGedemptMinuten, MUTE_MINUTES));
                self.notice(avatar, tekst!(GedemptMinuten, name, MUTE_MINUTES));
            }
            ModAction::Unmute => {
                self.muted.remove(&user.id);
                self.notice(target, Tekst::WeerPratenDezePlek.tekst().to_owned());
                self.notice(avatar, tekst!(WeerPraten, name));
            }
            ModAction::Kick => {
                if self.info.id == PLEIN_ID {
                    self.send_error(
                        avatar,
                        ErrorCode::CannotUse,
                        Tekst::PleinNiemandWegsturenDemp.tekst().to_owned(),
                    );
                    return;
                }
                self.kick(target, tekst!(BentWeggestuurd, room = self.info.name));
                self.notice(avatar, tekst!(Weggestuurd, name));
            }
            ModAction::Ban => self.ban(avatar, target, user.id, name, user.guest).await,
        }
        tracing::info!(room_id = %self.info.id, by = %avatar, target = %user.id, ?action, "moderatie");
    }

    async fn ban(
        &mut self,
        avatar: AvatarId,
        target: AvatarId,
        user: UserId,
        name: String,
        guest: bool,
    ) {
        let Some(db) = self.store.clone() else {
            self.send_error(
                avatar,
                ErrorCode::CannotUse,
                Tekst::PlekkenPixelpleinNiemandVerbannen.tekst().to_owned(),
            );
            return;
        };
        // A guest has no account to remember: the ban lasts while the
        // Plek runs, and a guest who comes back under another name is a
        // new guest.
        if !guest {
            match db.ban_from_room(self.info.id, user).await {
                Ok(true) => {}
                Ok(false) => {
                    self.send_error(
                        avatar,
                        ErrorCode::BadSettings,
                        Tekst::ZijnAlVeelSpelers.tekst().to_owned(),
                    );
                    return;
                }
                Err(err) => {
                    tracing::error!(room_id = %self.info.id, %err, "ban opslaan mislukt");
                    self.send_error(
                        avatar,
                        ErrorCode::Internal,
                        Tekst::BanKonBewaardWorden.tekst().to_owned(),
                    );
                    return;
                }
            }
        }
        self.change_access(|access| {
            access.banned.insert(user, name.clone());
        });
        self.kick(target, tekst!(BentVerbannen, room = self.info.name));
        self.notice(avatar, tekst!(IsVerbannenUitPlek, name));
        self.send_bans();
    }

    /// Tells the owner, if here, who is banned.
    fn send_bans(&mut self) {
        let owners: Vec<AvatarId> = self
            .members
            .keys()
            .copied()
            .filter(|&id| self.owner_of(id))
            .collect();
        for id in owners {
            let names = self.ban_names();
            self.send_to(id, ServerMsg::RoomBans { names });
        }
    }

    pub(super) async fn lift_ban(&mut self, avatar: AvatarId, user: UserId) {
        if !self.owner_of(avatar) {
            self.send_error(
                avatar,
                ErrorCode::NotModerator,
                Tekst::AlleenEigenaarHeftBan.tekst().to_owned(),
            );
            return;
        }
        if let Some(db) = self.store.clone()
            && let Err(err) = db.lift_room_ban(self.info.id, user).await
        {
            tracing::error!(room_id = %self.info.id, %err, "ban opheffen mislukt");
            self.send_error(
                avatar,
                ErrorCode::Internal,
                Tekst::BanKonOpgehevenWorden.tekst().to_owned(),
            );
            return;
        }
        let mut lifted = None;
        self.change_access(|access| lifted = access.banned.remove(&user));
        if let Some(name) = lifted {
            self.notice(avatar, tekst!(WeerBinnenkomen, name));
        }
        self.send_bans();
    }

    pub(super) async fn report(
        &mut self,
        avatar: AvatarId,
        target: AvatarId,
        reason: ReportReason,
    ) {
        let Some(reporter) = self.members.get(&avatar).map(|m| m.user.clone()) else {
            return;
        };
        let Some(reported) = self.members.get(&target).map(|m| m.user.clone()) else {
            self.send_error(
                avatar,
                ErrorCode::BadTarget,
                Tekst::SpelerMeerDezePlek.tekst().to_owned(),
            );
            return;
        };
        if target == avatar {
            self.send_error(
                avatar,
                ErrorCode::BadTarget,
                Tekst::JezelfMelden.tekst().to_owned(),
            );
            return;
        }
        let report = NewReport {
            reporter: reporter.id,
            reporter_name: reporter.name,
            target: reported.id,
            target_name: reported.name.clone(),
            target_guest: reported.guest,
            room: self.info.id,
            room_name: self.info.name.clone(),
            reason,
            chat: self.chat_log.iter().cloned().collect(),
        };
        match self.db.store_report(&report).await {
            Ok(id) => {
                tracing::info!(room_id = %self.info.id, report = id, target = %reported.id, "melding");
                self.notice(
                    avatar,
                    tekst!(BedanktMeldingOverBeheerders, name = reported.name),
                );
            }
            Err(err) => {
                tracing::error!(%err, "melding opslaan mislukt");
                self.send_error(
                    avatar,
                    ErrorCode::Internal,
                    Tekst::MeldingKonBewaardWorden.tekst().to_owned(),
                );
            }
        }
    }

    /// Closes the connection of `user` if they are here; a beheerder
    /// banned them. Returns their name and whether they are a guest.
    pub(super) fn send_away(&mut self, user: UserId) -> Option<(String, bool)> {
        let (&id, member) = self.members.iter().find(|(_, m)| m.user.id == user)?;
        let found = (member.user.name.clone(), member.user.guest);
        let out = member.out.clone();
        let _ = out.try_send(RoomEvent::Msg(ServerMsg::Error {
            code: ErrorCode::BannedEverywhere,
            message: Tekst::BeheerderHeeftVerbannenPixelplein.tekst().to_owned(),
        }));
        self.leave(id);
        Some(found)
    }
}

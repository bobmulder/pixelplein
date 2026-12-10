//! Moderation inside a Plek (milestone M15): muting, sending away and
//! banning visitors, and reports with the last lines of chat.

use std::time::Duration;

use pixelplein_protocol::moderatie::{MUTE_MINUTES, REPORT_CHAT_LINES};
use pixelplein_protocol::{
    AvatarId, ChatMode, ErrorCode, ModAction, PLEIN_ID, ReportReason, ServerMsg, UserId, UserInfo,
};
use tokio::time::Instant;

use super::{RoomActor, RoomEvent};
use crate::automod::{Mute, Reason, Strike};
use crate::moderatie::{LogEntry, NewReport};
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
        let Some(name) = self
            .members
            .get(&from)
            .map(|m| m.user.name.clone())
            .or_else(|| self.bots.get(&from).map(|b| b.getoonde_naam()))
        else {
            return;
        };
        let line = match mode {
            ChatMode::Say => format!("{name}: {text}"),
            ChatMode::Shout => tekst!(Roept, name, text),
            ChatMode::Think => tekst!(Denkt, name, text),
            ChatMode::Announce => tekst!(Omroep, name, text),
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

    /// Bewaart een chatregel voor de beheerders (zie [`crate::inzicht`]),
    /// zonder de plek op te houden.
    pub(super) fn keep_chat(
        &mut self,
        from: AvatarId,
        text: &str,
        raw: Option<String>,
        mode: ChatMode,
    ) {
        let Some(member) = self.members.get(&from) else {
            return;
        };
        let target = match mode {
            ChatMode::Whisper { target } => self
                .members
                .get(&target)
                .map(|m| (m.user.id, m.user.name.clone())),
            _ => None,
        };
        let line = crate::inzicht::NewChatLine {
            room: self.info.id,
            room_name: self.info.name.clone(),
            user: member.user.id,
            user_name: member.user.name.clone(),
            mode: crate::inzicht::mode_key(mode),
            target,
            text: text.to_owned(),
            raw,
        };
        crate::inzicht::count_chat();
        let db = self.db.clone();
        tokio::spawn(async move {
            if let Err(err) = db.log_chat(&line).await {
                tracing::warn!(%err, "chatregel bewaren mislukt");
            }
        });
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
        let access = self.access();
        let by_owner = self.owner_of(avatar);
        let moderator = self
            .members
            .get(&avatar)
            .is_some_and(|m| self.may_moderate(&access, m.user.id));
        if !admin && !moderator {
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
        if access.is_owner(user.id) {
            self.send_error(
                avatar,
                ErrorCode::BadTarget,
                Tekst::EigenaarPlekHierNiets.tekst().to_owned(),
            );
            return;
        }
        // A builder who moderates leaves the other builders alone.
        if !admin && !by_owner && access.rights.contains_key(&user.id) {
            self.send_error(
                avatar,
                ErrorCode::BadTarget,
                Tekst::BouwerNietModereren.tekst().to_owned(),
            );
            return;
        }
        let name = user.name.clone();
        let by = self.members.get(&avatar).map(|m| m.user.clone());
        let (logged, minutes) = match action {
            ModAction::Mute => ("demp", Some(MUTE_MINUTES)),
            ModAction::Unmute => ("ontdemp", None),
            ModAction::Kick => ("wegsturen", None),
            ModAction::Ban => ("ban", None),
        };
        self.db
            .log_moderation(&LogEntry {
                target: Some(user.id),
                target_name: name.clone(),
                action: logged,
                reason: "",
                minutes,
                room_name: self.info.name.clone(),
                by: by.map(|b| (b.id, b.name)),
            })
            .await;
        match action {
            ModAction::Mute => {
                self.muted.insert(user.id, Instant::now() + MUTE);
                self.notice(target, tekst!(JeBentGedemptMinuten, MUTE_MINUTES));
                self.notice(avatar, tekst!(GedemptMinuten, name, MUTE_MINUTES));
            }
            ModAction::Unmute => {
                self.muted.remove(&user.id);
                if admin {
                    // A beheerder can lift an automatic mute as well.
                    self.automod.unmute(user.id);
                }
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
            ModAction::Ban => self.ban(avatar, target, user.id, name).await,
        }
        tracing::info!(room_id = %self.info.id, by = %avatar, target = %user.id, ?action, "moderatie");
    }

    async fn ban(&mut self, avatar: AvatarId, target: AvatarId, user: UserId, name: String) {
        let Some(db) = self.store.clone() else {
            self.send_error(
                avatar,
                ErrorCode::CannotUse,
                Tekst::PlekkenPixelpleinNiemandVerbannen.tekst().to_owned(),
            );
            return;
        };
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
        if let Some(item) = self.bots.get(&target).map(|b| b.item) {
            self.report_bot(avatar, reporter, item, reason).await;
            return;
        }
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
            target_guest: false,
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
                let strike = Strike::Report { by: reporter.id };
                if let Some(mute) =
                    self.automod
                        .strike(reported.id, strike, std::time::Instant::now())
                {
                    self.auto_muted(target, mute).await;
                }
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

    /// Een melding over een bot: die komt bij wie zijn zinnen gaf (of de
    /// eigenaar van de laadpaal), met de naam en zinnen van de bot erbij,
    /// en telt mee voor het automatisch dempen van die speler.
    async fn report_bot(
        &mut self,
        avatar: AvatarId,
        reporter: UserInfo,
        item: u64,
        reason: ReportReason,
    ) {
        let gever = match self.db.bot_gever(item).await {
            Ok(gever) => gever,
            Err(err) => {
                tracing::error!(%err, "botgever opzoeken mislukt");
                None
            }
        };
        let Some((gever, gever_naam)) = gever else {
            self.send_error(
                avatar,
                ErrorCode::BadTarget,
                Tekst::BotNietTeMelden.tekst().to_owned(),
            );
            return;
        };
        if gever == reporter.id {
            self.send_error(
                avatar,
                ErrorCode::BadTarget,
                Tekst::JezelfMelden.tekst().to_owned(),
            );
            return;
        }
        let mut chat = Vec::new();
        if let Some(bot) = self.bots.values().find(|b| b.item == item) {
            chat.push(tekst!(
                BotMeldingRegel,
                bot = bot.inst.naam,
                name = gever_naam,
                zinnen = bot
                    .inst
                    .zinnen
                    .iter()
                    .cloned()
                    .chain(
                        bot.inst
                            .antwoorden
                            .iter()
                            .map(|a| format!("{} → {}", a.woord, a.antwoord))
                    )
                    .chain(bot.inst.regels.iter().flat_map(|r| {
                        r.dan.iter().filter_map(|d| match d {
                            pixelplein_protocol::BotDoe::Zeg { zin } => Some(zin.clone()),
                            _ => None,
                        })
                    }))
                    .collect::<Vec<_>>()
                    .join(" | ")
            ));
        }
        chat.extend(self.chat_log.iter().cloned());
        let report = NewReport {
            reporter: reporter.id,
            reporter_name: reporter.name,
            target: gever,
            target_name: gever_naam.clone(),
            target_guest: false,
            room: self.info.id,
            room_name: self.info.name.clone(),
            reason,
            chat,
        };
        match self.db.store_report(&report).await {
            Ok(id) => {
                tracing::info!(room_id = %self.info.id, report = id, target = %gever, item, "melding over bot");
                self.notice(
                    avatar,
                    tekst!(BedanktMeldingOverBeheerders, name = gever_naam),
                );
                let strike = Strike::Report { by: reporter.id };
                if let Some(mute) = self
                    .automod
                    .strike(gever, strike, std::time::Instant::now())
                    && let Some(target) = self
                        .members
                        .iter()
                        .find(|(_, m)| m.user.id == gever)
                        .map(|(&a, _)| a)
                {
                    self.auto_muted(target, mute).await;
                }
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

    /// The server muted the player of `target` by itself: tell them, keep
    /// a report with the chat for the beheerders, and write it in the log.
    pub(super) async fn auto_muted(&mut self, target: AvatarId, mute: Mute) {
        let Some(user) = self.members.get(&target).map(|m| m.user.clone()) else {
            return;
        };
        let minutes = mute.minutes();
        let (text, reason) = match mute.reason {
            Reason::Filter => (
                tekst!(AutomatischGedemptFilter, minutes),
                ReportReason::Language,
            ),
            Reason::Spam => (tekst!(AutomatischGedemptSpam, minutes), ReportReason::Spam),
            Reason::Reports => (
                tekst!(AutomatischGedemptMeldingen, minutes),
                ReportReason::Other,
            ),
        };
        tracing::info!(room_id = %self.info.id, target = %user.id, reason = mute.reason.key(), minutes, "automatisch gedempt");
        let report = NewReport {
            reporter: UserId(0),
            reporter_name: Tekst::PixelpleinAutomatisch.tekst().to_owned(),
            target: user.id,
            target_name: user.name.clone(),
            target_guest: false,
            room: self.info.id,
            room_name: self.info.name.clone(),
            reason,
            chat: self.chat_log.iter().cloned().collect(),
        };
        if let Err(err) = self.db.store_report(&report).await {
            tracing::error!(%err, "automatische melding opslaan mislukt");
        }
        self.db
            .log_moderation(&LogEntry {
                target: Some(user.id),
                target_name: user.name,
                action: "demp",
                reason: mute.reason.key(),
                minutes: Some(minutes),
                room_name: self.info.name.clone(),
                by: None,
            })
            .await;
        // Last, so whoever hears it can find it in the log already.
        self.notice(target, text);
    }

    /// Closes the connection of `user` if they are here; a beheerder
    /// banned them. Returns their name.
    pub(super) fn send_away(&mut self, user: UserId) -> Option<String> {
        let (&id, member) = self.members.iter().find(|(_, m)| m.user.id == user)?;
        let found = member.user.name.clone();
        let out = member.out.clone();
        let _ = out.try_send(RoomEvent::Msg(ServerMsg::Error {
            code: ErrorCode::BannedEverywhere,
            message: Tekst::BeheerderHeeftVerbannenPixelplein.tekst().to_owned(),
        }));
        self.leave(id);
        Some(found)
    }
}

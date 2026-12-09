//! What a session does for moderation (milestone M15): passes the owner's
//! and beheerders' actions and reports on to the Plek, and handles global
//! bans and the list of reports for beheerders.

use std::time::Instant;

use pixelplein_protocol::moderatie::MAX_BAN_DAYS;
use pixelplein_protocol::{
    AvatarId, ErrorCode, ModAction, ReportReason, RoomId, ServerMsg, UserId,
};
use tokio::sync::oneshot;

use super::{Reply, Session, internal, needs_account, not_in_room, too_fast};
use crate::automod::Strike;
use crate::db::unix_now;
use crate::moderatie::{LogEntry, NewReport};
use crate::room::RoomCmd;
use pixelplein_tekst::{Tekst, tekst};

const DAY: i64 = 24 * 60 * 60;

/// Lines of a private conversation that go with a report about it.
const CHAT_LINES_IN_REPORT: usize = 20;

fn not_admin() -> Reply {
    Reply::error(
        ErrorCode::NotModerator,
        Tekst::AlleenBeheerdersKunnen.tekst().to_owned(),
    )
}

impl Session {
    pub(super) fn is_admin(&self) -> bool {
        self.user.as_ref().is_some_and(|u| u.admin)
    }

    pub(super) async fn moderate(&mut self, target: AvatarId, action: ModAction) -> Reply {
        if self.room.is_none() {
            return not_in_room();
        }
        if !self.build_limit.allow(Instant::now()) {
            return too_fast();
        }
        let admin = self.is_admin();
        self.send_to_room(|avatar| RoomCmd::Moderate {
            avatar,
            target,
            action,
            admin,
        })
        .await
    }

    pub(super) async fn lift_ban(&mut self, name: &str) -> Reply {
        if self.room.is_none() {
            return not_in_room();
        }
        if !self.list_limit.allow(Instant::now()) {
            return too_fast();
        }
        let user = match self.state.db.user_by_name(name.trim()).await {
            Ok(Some((user, _))) => user,
            Ok(None) => {
                return Reply::error(
                    ErrorCode::UnknownPlayer,
                    tekst!(GeenSpelerAccountHeet, name = name.trim()),
                );
            }
            Err(err) => {
                tracing::error!(%err, "speler opzoeken mislukt");
                return internal();
            }
        };
        self.send_to_room(|avatar| RoomCmd::LiftBan { avatar, user })
            .await
    }

    pub(super) async fn report(&mut self, target: AvatarId, reason: ReportReason) -> Reply {
        if self.room.is_none() {
            return not_in_room();
        }
        if !self.report_limit.allow(Instant::now()) {
            return Reply::error(
                ErrorCode::RateLimited,
                Tekst::HebtNetAlPaar.tekst().to_owned(),
            );
        }
        self.send_to_room(|avatar| RoomCmd::Report {
            avatar,
            target,
            reason,
        })
        .await
    }

    /// Reports the conversation with `with`; its last messages go along.
    pub(super) async fn report_chat(&mut self, with: UserId, reason: ReportReason) -> Reply {
        let Some((me, my_name)) = self.account_name() else {
            return needs_account();
        };
        if with == me {
            return Reply::error(ErrorCode::BadTarget, Tekst::JezelfMelden.tekst().to_owned());
        }
        if !self.report_limit.allow(Instant::now()) {
            return Reply::error(
                ErrorCode::RateLimited,
                Tekst::HebtNetAlPaar.tekst().to_owned(),
            );
        }
        let found = async {
            let name = self
                .state
                .db
                .chats(me)
                .await?
                .into_iter()
                .find(|c| c.with == with)
                .map(|c| c.name);
            let (messages, _) = self.state.db.chat_history(me, with, None).await?;
            Ok::<_, crate::db::DbError>((name, messages))
        }
        .await;
        let (target_name, messages) = match found {
            Ok((Some(name), messages)) => (name, messages),
            Ok((None, _)) => {
                return Reply::error(
                    ErrorCode::BadTarget,
                    Tekst::GeenGesprekOmTeMelden.tekst().to_owned(),
                );
            }
            Err(err) => {
                tracing::error!(%err, "gesprek lezen mislukt");
                return internal();
            }
        };
        let chat = messages
            .iter()
            .rev()
            .take(CHAT_LINES_IN_REPORT)
            .rev()
            .map(|m| {
                let who = if m.from == me { &my_name } else { &target_name };
                format!("{who}: {}", m.text)
            })
            .collect();
        let report = NewReport {
            reporter: me,
            reporter_name: my_name,
            target: with,
            target_name: target_name.clone(),
            target_guest: false,
            room: RoomId(0),
            room_name: Tekst::Privechat.tekst().to_owned(),
            reason,
            chat,
        };
        match self.state.db.store_report(&report).await {
            Ok(id) => {
                tracing::info!(report = id, target = %with, "melding over privéchat");
                self.report_strike(
                    me,
                    with,
                    target_name.clone(),
                    Tekst::Privechat.tekst().to_owned(),
                )
                .await;
                Reply::send(ServerMsg::Notice {
                    text: tekst!(BedanktMeldingOverBeheerders, name = target_name),
                })
            }
            Err(err) => {
                tracing::error!(%err, "melding opslaan mislukt");
                Reply::error(
                    ErrorCode::Internal,
                    Tekst::MeldingKonBewaardWorden.tekst().to_owned(),
                )
            }
        }
    }

    /// A report about a private chat (or a boodschap in a gastenboek)
    /// counts towards the automatic mute, like one in a Plek. The mute
    /// holds wherever they are; it is logged and they hear it at once if
    /// they are online.
    pub(super) async fn report_strike(
        &self,
        me: UserId,
        with: UserId,
        name: String,
        room_name: String,
    ) {
        let strike = Strike::Report { by: me };
        let Some(mute) =
            self.state
                .registry
                .automod()
                .strike(with, strike, std::time::Instant::now())
        else {
            return;
        };
        let minutes = mute.minutes();
        tracing::info!(target = %with, minutes, "automatisch gedempt na meldingen buiten een plek");
        self.state
            .db
            .log_moderation(&LogEntry {
                target: Some(with),
                target_name: name,
                action: "demp",
                reason: mute.reason.key(),
                minutes: Some(minutes),
                room_name,
                by: None,
            })
            .await;
        self.state.presence.send(
            with,
            ServerMsg::Notice {
                text: tekst!(AutomatischGedemptMeldingen, minutes),
            },
        );
    }

    pub(super) async fn global_ban(&mut self, user: UserId, days: u16) -> Reply {
        if !self.is_admin() {
            return not_admin();
        }
        if days > MAX_BAN_DAYS {
            return Reply::error(
                ErrorCode::BadSettings,
                tekst!(BanDuurtHoogstensDagen, MAX_BAN_DAYS),
            );
        }
        if !self.build_limit.allow(Instant::now()) {
            return too_fast();
        }
        if self.user.as_ref().is_some_and(|u| u.info.id == user) {
            return Reply::error(
                ErrorCode::BadTarget,
                Tekst::JezelfVerbannen.tekst().to_owned(),
            );
        }
        let until = (days > 0).then(|| unix_now().saturating_add(i64::from(days) * DAY));
        let name = match self.state.db.ban_account(user, until).await {
            Ok(Some(found)) => found,
            Ok(None) => {
                return Reply::error(
                    ErrorCode::UnknownPlayer,
                    Tekst::SpelerBestaat.tekst().to_owned(),
                );
            }
            Err(err) => {
                tracing::error!(%err, "ban opslaan mislukt");
                return internal();
            }
        };
        if until.is_some() {
            self.state.presence.send(
                user,
                ServerMsg::Error {
                    code: ErrorCode::BannedEverywhere,
                    message: Tekst::BeheerderHeeftVerbannenPixelplein.tekst().to_owned(),
                },
            );
            // Out of the Plek we are in too, if they are here.
            if let Some(handle) = self.room.as_ref().map(|r| r.handle.clone()) {
                let (reply, answer) = oneshot::channel();
                if handle.send(RoomCmd::SendAway { user, reply }).await.is_ok() {
                    let _ = answer.await;
                }
            }
        }
        let by = self.user.as_ref().map(|u| u.info.id).unwrap_or_default();
        tracing::info!(%by, target = %user, days, "ban overal");
        self.state
            .db
            .log_moderation(&LogEntry {
                target: Some(user),
                target_name: name.clone(),
                action: if days > 0 {
                    "ban_overal"
                } else {
                    "ban_opgeheven"
                },
                reason: "",
                minutes: (days > 0).then(|| u64::from(days) * 24 * 60),
                room_name: String::new(),
                by: self.account_name(),
            })
            .await;
        let text = if days > 0 {
            tekst!(VerbannenPixelpleinDagen, name, days)
        } else {
            tekst!(BanOpgeheven, name)
        };
        Reply::send(ServerMsg::Notice { text })
    }

    pub(super) async fn list_reports(&mut self) -> Reply {
        if !self.is_admin() {
            return not_admin();
        }
        if !self.list_limit.allow(Instant::now()) {
            return too_fast();
        }
        self.reports().await
    }

    pub(super) async fn handle_report(&mut self, id: u64) -> Reply {
        if !self.is_admin() {
            return not_admin();
        }
        if !self.list_limit.allow(Instant::now()) {
            return too_fast();
        }
        let by = self.user.as_ref().map(|u| u.info.id).unwrap_or_default();
        match self.state.db.handle_report(id, by).await {
            Ok(true) => {
                self.state
                    .db
                    .log_moderation(&LogEntry {
                        action: "melding_afgehandeld",
                        target_name: format!("#{id}"),
                        by: self.account_name(),
                        ..LogEntry::default()
                    })
                    .await;
            }
            Ok(false) => {}
            Err(err) => {
                tracing::error!(%err, "melding afhandelen mislukt");
                return internal();
            }
        }
        self.reports().await
    }

    async fn reports(&self) -> Reply {
        match self.state.db.open_reports().await {
            Ok(reports) => Reply::send(ServerMsg::Reports { reports }),
            Err(err) => {
                tracing::error!(%err, "meldingen lezen mislukt");
                internal()
            }
        }
    }
}

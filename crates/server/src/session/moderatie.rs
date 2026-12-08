//! What a session does for moderation (milestone M15): passes the owner's
//! and beheerders' actions and reports on to the Plek, and handles global
//! bans and the list of reports for beheerders.

use std::time::Instant;

use pixelplein_protocol::moderatie::MAX_BAN_DAYS;
use pixelplein_protocol::{AvatarId, ErrorCode, ModAction, ReportReason, ServerMsg, UserId};
use tokio::sync::oneshot;

use super::{Reply, Session, internal, not_in_room, too_fast};
use crate::GUEST_ID_BASE;
use crate::db::unix_now;
use crate::room::RoomCmd;

const DAY: i64 = 24 * 60 * 60;

fn not_admin() -> Reply {
    Reply::error(
        ErrorCode::NotModerator,
        "Alleen beheerders kunnen dat.".to_owned(),
    )
}

impl Session {
    fn is_admin(&self) -> bool {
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
                    format!(
                        "Er is geen speler met een account die {} heet.",
                        name.trim()
                    ),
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
                "Je hebt net al een paar meldingen gedaan. Wacht even.".to_owned(),
            );
        }
        self.send_to_room(|avatar| RoomCmd::Report {
            avatar,
            target,
            reason,
        })
        .await
    }

    pub(super) async fn global_ban(&mut self, user: UserId, days: u16) -> Reply {
        if !self.is_admin() {
            return not_admin();
        }
        if days > MAX_BAN_DAYS {
            return Reply::error(
                ErrorCode::BadSettings,
                format!("Een ban duurt hoogstens {MAX_BAN_DAYS} dagen."),
            );
        }
        if !self.build_limit.allow(Instant::now()) {
            return too_fast();
        }
        if self.user.as_ref().is_some_and(|u| u.info.id == user) {
            return Reply::error(
                ErrorCode::BadTarget,
                "Jezelf verbannen kan niet.".to_owned(),
            );
        }
        let until = (days > 0).then(|| unix_now().saturating_add(i64::from(days) * DAY));
        let guest = user.0 >= GUEST_ID_BASE;
        let mut name = None;
        if !guest {
            match self.state.db.ban_account(user, until).await {
                Ok(Some(found)) => name = Some(found),
                Ok(None) => {
                    return Reply::error(
                        ErrorCode::UnknownPlayer,
                        "Die speler bestaat niet.".to_owned(),
                    );
                }
                Err(err) => {
                    tracing::error!(%err, "ban opslaan mislukt");
                    return internal();
                }
            }
            if until.is_some() {
                self.state.presence.send(
                    user,
                    ServerMsg::Error {
                        code: ErrorCode::BannedEverywhere,
                        message: "Een beheerder heeft je verbannen uit Pixelplein.".to_owned(),
                    },
                );
            }
        }
        if let Some(until) = until
            && let Some(handle) = self.room.as_ref().map(|r| r.handle.clone())
        {
            let (reply, answer) = oneshot::channel();
            if handle.send(RoomCmd::SendAway { user, reply }).await.is_ok()
                && let Ok(Some((found, was_guest))) = answer.await
            {
                if was_guest {
                    self.state.ban_guest_name(&found, until);
                }
                name.get_or_insert(found);
            }
        }
        let Some(name) = name else {
            return Reply::error(
                ErrorCode::BadTarget,
                "Die gast is niet meer in deze plek.".to_owned(),
            );
        };
        let by = self.user.as_ref().map(|u| u.info.id).unwrap_or_default();
        tracing::info!(%by, target = %user, days, "ban overal");
        let text = if days > 0 {
            format!("{name} is verbannen uit Pixelplein voor {days} dagen.")
        } else {
            format!("De ban van {name} is opgeheven.")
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
        if let Err(err) = self.state.db.handle_report(id, by).await {
            tracing::error!(%err, "melding afhandelen mislukt");
            return internal();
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

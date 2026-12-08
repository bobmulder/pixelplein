//! What the database keeps for moderation (milestone M15): beheerders,
//! global bans, bans from a Plek and reports.

use std::collections::BTreeMap;

use pixelplein_protocol::moderatie::{MAX_LISTED_REPORTS, MAX_ROOM_BANS};
use pixelplein_protocol::{Report, ReportReason, RoomId, UserId};

use crate::db::{ADMIN_ROLE, Db, DbError, PLAYER_ROLE, unix_now, user_db_id, user_id};

/// A report about to be stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewReport {
    pub reporter: UserId,
    pub reporter_name: String,
    pub target: UserId,
    pub target_name: String,
    pub target_guest: bool,
    pub room: RoomId,
    pub room_name: String,
    pub reason: ReportReason,
    /// The last lines of chat, oldest first.
    pub chat: Vec<String>,
}

fn reason_key(reason: ReportReason) -> &'static str {
    match reason {
        ReportReason::Language => "language",
        ReportReason::Bullying => "bullying",
        ReportReason::Spam => "spam",
        ReportReason::Other => "other",
    }
}

fn reason_from_key(key: &str) -> ReportReason {
    ReportReason::ALL
        .into_iter()
        .find(|r| reason_key(*r) == key)
        .unwrap_or(ReportReason::Other)
}

fn room_db_id(room: RoomId) -> i64 {
    i64::try_from(room.0).unwrap_or(-1)
}

impl Db {
    /// Makes the account called `name` a beheerder, or a player again.
    /// Returns its id, or `None` if there is no such account.
    pub async fn set_admin(&self, name: &str, admin: bool) -> Result<Option<UserId>, DbError> {
        let role = if admin { ADMIN_ROLE } else { PLAYER_ROLE };
        let row: Option<(i64,)> =
            sqlx::query_as("UPDATE users SET role = ? WHERE name = ? RETURNING id")
                .bind(role)
                .bind(name)
                .fetch_optional(&self.pool)
                .await?;
        Ok(row.map(|(id,)| user_id(id)))
    }

    /// Whether the account is a beheerder.
    pub async fn is_admin(&self, user: UserId) -> Result<bool, DbError> {
        let row: Option<(String,)> = sqlx::query_as("SELECT role FROM users WHERE id = ?")
            .bind(user_db_id(user))
            .fetch_optional(&self.pool)
            .await?;
        Ok(row.is_some_and(|(role,)| role == ADMIN_ROLE))
    }

    /// Bans the account from Pixelplein until `until` (unix seconds) and
    /// ends all its sessions; `None` lifts the ban. Returns the account's
    /// name, or `None` if there is no such account.
    pub async fn ban_account(
        &self,
        user: UserId,
        until: Option<i64>,
    ) -> Result<Option<String>, DbError> {
        let mut tx = self.write().await?;
        let row: Option<(String,)> =
            sqlx::query_as("UPDATE users SET banned_until = ? WHERE id = ? RETURNING name")
                .bind(until)
                .bind(user_db_id(user))
                .fetch_optional(&mut *tx)
                .await?;
        if row.is_some() && until.is_some() {
            sqlx::query("DELETE FROM sessions WHERE user_id = ?")
                .bind(user_db_id(user))
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(row.map(|(name,)| name))
    }

    /// Until when the account is banned from Pixelplein, if it is now.
    pub async fn banned_until(&self, user: UserId) -> Result<Option<i64>, DbError> {
        let row: Option<(Option<i64>,)> =
            sqlx::query_as("SELECT banned_until FROM users WHERE id = ?")
                .bind(user_db_id(user))
                .fetch_optional(&self.pool)
                .await?;
        let now = unix_now();
        Ok(row.and_then(|(until,)| until).filter(|until| *until > now))
    }

    /// The players banned from a Plek, with their names.
    pub async fn room_bans(&self, room: RoomId) -> Result<BTreeMap<UserId, String>, DbError> {
        let rows: Vec<(i64, String)> = sqlx::query_as(
            "SELECT users.id, users.name FROM room_bans \
             JOIN users ON users.id = room_bans.user_id WHERE room_bans.room_id = ?",
        )
        .bind(room_db_id(room))
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|(id, name)| (user_id(id), name))
            .collect())
    }

    /// Keeps the account out of the Plek. Returns `false` if the Plek
    /// has as many bans as allowed.
    pub async fn ban_from_room(&self, room: RoomId, user: UserId) -> Result<bool, DbError> {
        let mut tx = self.write().await?;
        let (count,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM room_bans WHERE room_id = ?")
            .bind(room_db_id(room))
            .fetch_one(&mut *tx)
            .await?;
        if usize::try_from(count).unwrap_or(usize::MAX) >= MAX_ROOM_BANS {
            return Ok(false);
        }
        sqlx::query(
            "INSERT OR IGNORE INTO room_bans (room_id, user_id, created_at) VALUES (?, ?, ?)",
        )
        .bind(room_db_id(room))
        .bind(user_db_id(user))
        .bind(unix_now())
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(true)
    }

    /// Lets the account into the Plek again.
    pub async fn lift_room_ban(&self, room: RoomId, user: UserId) -> Result<(), DbError> {
        sqlx::query("DELETE FROM room_bans WHERE room_id = ? AND user_id = ?")
            .bind(room_db_id(room))
            .bind(user_db_id(user))
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Keeps a report for the beheerders and returns its id.
    pub async fn store_report(&self, report: &NewReport) -> Result<u64, DbError> {
        let (id,): (i64,) = sqlx::query_as(
            "INSERT INTO reports (reporter_id, reporter_name, target_id, target_name, \
             target_guest, room_id, room_name, reason, chat, created_at) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?) RETURNING id",
        )
        .bind(user_db_id(report.reporter))
        .bind(&report.reporter_name)
        .bind(user_db_id(report.target))
        .bind(&report.target_name)
        .bind(report.target_guest)
        .bind(room_db_id(report.room))
        .bind(&report.room_name)
        .bind(reason_key(report.reason))
        .bind(report.chat.join("\n"))
        .bind(unix_now())
        .fetch_one(&self.pool)
        .await?;
        Ok(u64::try_from(id).unwrap_or(0))
    }

    /// The newest reports nobody handled yet.
    pub async fn open_reports(&self) -> Result<Vec<Report>, DbError> {
        #[allow(clippy::type_complexity)]
        let rows: Vec<(i64, String, i64, String, bool, String, String, String, i64)> =
            sqlx::query_as(
                "SELECT id, reporter_name, target_id, target_name, target_guest, room_name, \
                 reason, chat, created_at FROM reports WHERE handled_at IS NULL \
                 ORDER BY id DESC LIMIT ?",
            )
            .bind(i64::try_from(MAX_LISTED_REPORTS).unwrap_or(i64::MAX))
            .fetch_all(&self.pool)
            .await?;
        Ok(rows
            .into_iter()
            .map(
                |(id, reporter, target_id, target, target_guest, room, reason, chat, at)| Report {
                    id: u64::try_from(id).unwrap_or(0),
                    reporter,
                    target,
                    target_user: user_id(target_id),
                    target_guest,
                    room,
                    reason: reason_from_key(&reason),
                    chat: chat
                        .lines()
                        .filter(|l| !l.is_empty())
                        .map(str::to_owned)
                        .collect(),
                    at,
                },
            )
            .collect())
    }

    /// Marks a report as handled by beheerder `by`. Returns `false` if
    /// there was no open report with that id.
    pub async fn handle_report(&self, id: u64, by: UserId) -> Result<bool, DbError> {
        let done = sqlx::query(
            "UPDATE reports SET handled_by = ?, handled_at = ? \
             WHERE id = ? AND handled_at IS NULL",
        )
        .bind(user_db_id(by))
        .bind(unix_now())
        .bind(i64::try_from(id).unwrap_or(-1))
        .execute(&self.pool)
        .await?;
        Ok(done.rows_affected() == 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn bans_end_sessions_and_logins() {
        let db = Db::memory().await.expect("db");
        let session = db
            .register("Pestkop", "pestkop@example.nl", "geheimpje")
            .await
            .expect("register");
        let id = session.account.id;
        assert_eq!(db.banned_until(id).await.expect("read"), None);

        let until = unix_now() + 3600;
        assert_eq!(
            db.ban_account(id, Some(until))
                .await
                .expect("ban")
                .as_deref(),
            Some("Pestkop")
        );
        assert_eq!(db.banned_until(id).await.expect("read"), Some(until));
        assert_eq!(
            db.account_for_token(&session.token).await.expect("token"),
            None
        );
        assert!(matches!(
            db.login("Pestkop", "geheimpje").await,
            Err(DbError::Refused(
                pixelplein_protocol::auth::AuthErrorCode::Banned
            ))
        ));

        db.ban_account(id, None).await.expect("lift");
        assert!(db.login("Pestkop", "geheimpje").await.is_ok());
        assert_eq!(
            db.ban_account(UserId(999), None).await.expect("nobody"),
            None
        );
    }

    #[tokio::test]
    async fn beheerders_are_named_in_the_database() {
        let db = Db::memory().await.expect("db");
        let session = db
            .register("Beheer", "beheer@example.nl", "geheimpje")
            .await
            .expect("register");
        assert!(!session.account.admin);
        let id = db.set_admin("beheer", true).await.expect("role");
        assert_eq!(id, Some(session.account.id));
        assert!(db.is_admin(session.account.id).await.expect("read"));
        let again = db.login("Beheer", "geheimpje").await.expect("login");
        assert!(again.account.admin);
        let account = db
            .account_for_token(&again.token)
            .await
            .expect("token")
            .expect("account");
        assert!(account.admin);
        assert_eq!(db.set_admin("Niemand", true).await.expect("role"), None);
    }

    #[tokio::test]
    async fn reports_are_kept_until_handled() {
        let db = Db::memory().await.expect("db");
        let report = NewReport {
            reporter: UserId(1),
            reporter_name: "Mira".into(),
            target: UserId(1 << 40),
            target_name: "Gast1234".into(),
            target_guest: true,
            room: RoomId(1),
            room_name: "Het Plein".into(),
            reason: ReportReason::Spam,
            chat: vec!["Gast1234: koop nu".into(), "Mira: stop".into()],
        };
        let id = db.store_report(&report).await.expect("store");
        let open = db.open_reports().await.expect("list");
        assert_eq!(open.len(), 1);
        assert_eq!(open[0].id, id);
        assert_eq!(open[0].reason, ReportReason::Spam);
        assert!(open[0].target_guest);
        assert_eq!(open[0].chat, report.chat);
        assert!(db.handle_report(id, UserId(1)).await.expect("handle"));
        assert!(!db.handle_report(id, UserId(1)).await.expect("twice"));
        assert!(db.open_reports().await.expect("list").is_empty());
    }
}

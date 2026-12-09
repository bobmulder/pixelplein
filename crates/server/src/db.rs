//! The database (design 3.8): SQLite through `sqlx`, with the migrations in
//! `crates/server/migrations`. From M8 it holds accounts, their sessions
//! and how their avatars look.
//!
//! Passwords are hashed with Argon2id. Hashing is slow on purpose, so it
//! runs on the blocking thread pool and never holds up a Plek.

use std::str::FromStr;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use argon2::Argon2;
use argon2::password_hash::phc::PasswordHash;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use pixelplein_protocol::auth::{
    AuthErrorCode, normalize_email, valid_email, valid_name, valid_password,
};
use pixelplein_protocol::{Appearance, ItemId, RoomId, RugzakItem, UserId, UserInfo};

use crate::store::room_id;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use sqlx::{Error as SqlError, SqlitePool};

/// Database address when `PIXELPLEIN_DB` is not set: a file next to where
/// the server runs, created if missing.
pub const DEFAULT_DB: &str = "sqlite://pixelplein.db";

/// Environment variable that overrides the database address.
pub const DB_ENV: &str = "PIXELPLEIN_DB";

/// How long a session token stays valid.
pub const TOKEN_LIFETIME: Duration = Duration::from_secs(30 * 24 * 60 * 60);

/// Seconds since the Unix epoch.
pub fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

/// `users.role` of a beheerder; everyone else is a `speler`.
pub const ADMIN_ROLE: &str = "beheerder";

/// `users.role` of everyone who is not a beheerder.
pub const PLAYER_ROLE: &str = "speler";

/// A registered player.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    pub id: UserId,
    pub name: String,
    /// Saved look, if the player ever chose one.
    pub appearance: Option<Appearance>,
    /// A beheerder: may moderate everywhere and ban accounts (from M15).
    pub admin: bool,
}

impl Account {
    pub fn info(&self) -> UserInfo {
        UserInfo {
            id: self.id,
            name: self.name.clone(),
        }
    }
}

/// A new session for an account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSession {
    pub token: String,
    pub expires_at: i64,
    pub account: Account,
}

/// What went with a deleted account, so the running Plekken and the
/// players online can follow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeletedAccount {
    pub id: UserId,
    /// Its Plekken, which are gone.
    pub rooms: Vec<RoomId>,
    /// Its spul that stood in Plekken of others, which is gone too.
    pub elsewhere: Vec<(RoomId, u64)>,
    /// Spul of others from its Plekken, back in their rugzak.
    pub returned: Vec<(UserId, RugzakItem)>,
    /// Its Buren.
    pub buren: Vec<UserId>,
}

/// Why an account operation failed.
#[derive(Debug)]
pub enum DbError {
    /// The player did something wrong; tell them.
    Refused(AuthErrorCode),
    /// The database or hashing failed.
    Internal(String),
}

impl From<SqlError> for DbError {
    fn from(err: SqlError) -> Self {
        Self::Internal(err.to_string())
    }
}

impl std::fmt::Display for DbError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Refused(code) => write!(f, "refused: {code:?}"),
            Self::Internal(err) => write!(f, "database: {err}"),
        }
    }
}

impl std::error::Error for DbError {}

/// A pool of connections to the database. Cheap to clone.
#[derive(Debug, Clone)]
pub struct Db {
    pub(crate) pool: SqlitePool,
    token_lifetime: Duration,
}

impl Db {
    /// Opens (and creates if needed) the database at `url` and brings its
    /// tables up to date.
    pub async fn open(url: &str) -> Result<Self, DbError> {
        let options = SqliteConnectOptions::from_str(url)?
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .foreign_keys(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(4)
            .connect_with(options)
            .await?;
        Self::migrated(pool).await
    }

    /// A fresh database in memory, for tests.
    pub async fn memory() -> Result<Self, DbError> {
        let options = SqliteConnectOptions::from_str("sqlite::memory:")?.foreign_keys(true);
        // Every connection to `:memory:` is its own database: keep one.
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .idle_timeout(None)
            .max_lifetime(None)
            .connect_with(options)
            .await?;
        Self::migrated(pool).await
    }

    async fn migrated(pool: SqlitePool) -> Result<Self, DbError> {
        sqlx::migrate!("./migrations")
            .run(&pool)
            .await
            .map_err(|e| DbError::Internal(e.to_string()))?;
        Ok(Self {
            pool,
            token_lifetime: TOKEN_LIFETIME,
        })
    }

    /// The same database with tokens that live `lifetime`; for tests.
    pub fn with_token_lifetime(mut self, lifetime: Duration) -> Self {
        self.token_lifetime = lifetime;
        self
    }

    /// Creates an account with an e-mailadres and logs it in. The caller
    /// has checked that the player confirmed being old enough
    /// ([`Registration::age_confirmed`](pixelplein_protocol::auth::Registration));
    /// the moment is stored.
    pub async fn register(
        &self,
        name: &str,
        email: &str,
        password: &str,
    ) -> Result<NewSession, DbError> {
        self.register_met(name, email, password, true).await
    }

    /// Als [`Db::register`]; met `startplek` krijgt het account meteen een
    /// ingerichte eerste plek (de flag [`Flag::Startplek`](pixelplein_protocol::Flag::Startplek)).
    pub async fn register_met(
        &self,
        name: &str,
        email: &str,
        password: &str,
        startplek: bool,
    ) -> Result<NewSession, DbError> {
        if !valid_name(name) {
            return Err(DbError::Refused(AuthErrorCode::BadName));
        }
        let email = normalize_email(email);
        if !valid_email(&email) {
            return Err(DbError::Refused(AuthErrorCode::BadEmail));
        }
        if !valid_password(password) {
            return Err(DbError::Refused(AuthErrorCode::BadPassword));
        }
        if self.name_taken(name).await? {
            return Err(DbError::Refused(AuthErrorCode::NameTaken));
        }
        if self.email_taken(&email).await? {
            return Err(DbError::Refused(AuthErrorCode::EmailTaken));
        }
        let hash = hash_password(password.to_owned()).await?;
        let inserted = sqlx::query(
            "INSERT INTO users (name, email, password_hash, created_at, age_confirmed_at) \
             VALUES (?, ?, ?, ?, ?) RETURNING id",
        )
        .bind(name)
        .bind(&email)
        .bind(&hash)
        .bind(unix_now())
        .bind(unix_now())
        .fetch_one(&self.pool)
        .await;
        let id: i64 = match inserted {
            Ok(row) => sqlx::Row::try_get(&row, 0)?,
            // Someone took the name or address between the check and the
            // insert.
            Err(SqlError::Database(e)) if e.is_unique_violation() => {
                return Err(DbError::Refused(taken(e.message())));
            }
            Err(e) => return Err(e.into()),
        };
        let account = Account {
            id: user_id(id),
            name: name.to_owned(),
            appearance: None,
            admin: false,
        };
        self.give_start(account.id).await?;
        if startplek {
            self.give_start_room(account.id, name).await?;
        }
        self.log_event(
            crate::inzicht::EVENT_REGISTREREN,
            Some(account.id),
            None,
            "",
        )
        .await;
        self.new_session(account).await
    }

    /// Checks a name (or e-mailadres, when `login` has an `@`) and
    /// password and starts a session.
    pub async fn login(&self, login: &str, password: &str) -> Result<NewSession, DbError> {
        const BY_NAME: &str = "SELECT id, name, password_hash, appearance_json, role, \
            banned_until FROM users WHERE name = ?";
        const BY_EMAIL: &str = "SELECT id, name, password_hash, appearance_json, role, \
            banned_until FROM users WHERE email = ?";
        let (query, key) = if login.contains('@') {
            (BY_EMAIL, normalize_email(login))
        } else {
            (BY_NAME, login.to_owned())
        };
        #[allow(clippy::type_complexity)]
        let row: Option<(i64, String, String, Option<String>, String, Option<i64>)> =
            sqlx::query_as(query)
                .bind(key)
                .fetch_optional(&self.pool)
                .await?;
        let Some((id, name, hash, look, role, banned_until)) = row else {
            // Take as long as a real check, so names cannot be probed.
            let _ = hash_password(password.to_owned()).await;
            return Err(DbError::Refused(AuthErrorCode::WrongPassword));
        };
        if !verify_password(password.to_owned(), hash).await? {
            return Err(DbError::Refused(AuthErrorCode::WrongPassword));
        }
        if banned_until.is_some_and(|until| until > unix_now()) {
            return Err(DbError::Refused(AuthErrorCode::Banned));
        }
        let account = Account {
            id: user_id(id),
            name,
            appearance: parse_look(look.as_deref()),
            admin: role == ADMIN_ROLE,
        };
        self.log_event(crate::inzicht::EVENT_INLOGGEN, Some(account.id), None, "")
            .await;
        self.new_session(account).await
    }

    async fn new_session(&self, account: Account) -> Result<NewSession, DbError> {
        let token = new_token()?;
        let lifetime = i64::try_from(self.token_lifetime.as_secs()).unwrap_or(i64::MAX);
        let expires_at = unix_now().saturating_add(lifetime);
        sqlx::query("INSERT INTO sessions (token, user_id, expires_at) VALUES (?, ?, ?)")
            .bind(&token)
            .bind(user_db_id(account.id))
            .bind(expires_at)
            .execute(&self.pool)
            .await?;
        Ok(NewSession {
            token,
            expires_at,
            account,
        })
    }

    /// The account of a valid, unexpired token.
    pub async fn account_for_token(&self, token: &str) -> Result<Option<Account>, DbError> {
        let now = unix_now();
        let row: Option<(i64, String, Option<String>, String)> = sqlx::query_as(
            "SELECT users.id, users.name, users.appearance_json, users.role \
             FROM sessions JOIN users ON users.id = sessions.user_id \
             WHERE sessions.token = ? AND sessions.expires_at > ? \
             AND (users.banned_until IS NULL OR users.banned_until <= ?)",
        )
        .bind(token)
        .bind(now)
        .bind(now)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|(id, name, look, role)| Account {
            id: user_id(id),
            name,
            appearance: parse_look(look.as_deref()),
            admin: role == ADMIN_ROLE,
        }))
    }

    /// The account of a valid token with its e-mailadres and whether that
    /// was confirmed.
    pub async fn account_details(
        &self,
        token: &str,
    ) -> Result<(Account, Option<String>, bool), DbError> {
        let Some(account) = self.account_for_token(token).await? else {
            return Err(DbError::Refused(AuthErrorCode::NotLoggedIn));
        };
        let (email, verified): (Option<String>, Option<i64>) =
            sqlx::query_as("SELECT email, email_verified_at FROM users WHERE id = ?")
                .bind(user_db_id(account.id))
                .fetch_one(&self.pool)
                .await?;
        Ok((account, email, verified.is_some()))
    }

    /// Gives the account of `token` a new e-mailadres, after checking its
    /// password. The new address is not confirmed yet.
    pub async fn change_email(
        &self,
        token: &str,
        password: &str,
        email: &str,
    ) -> Result<UserId, DbError> {
        let (id, hash) = self.token_owner(token).await?;
        if !verify_password(password.to_owned(), hash).await? {
            return Err(DbError::Refused(AuthErrorCode::WrongPassword));
        }
        let email = normalize_email(email);
        if !valid_email(&email) {
            return Err(DbError::Refused(AuthErrorCode::BadEmail));
        }
        let mine: Option<(i64,)> = sqlx::query_as("SELECT id FROM users WHERE email = ?")
            .bind(&email)
            .fetch_optional(&self.pool)
            .await?;
        match mine {
            Some((owner,)) if owner == id => return Ok(user_id(id)),
            Some(_) => return Err(DbError::Refused(AuthErrorCode::EmailTaken)),
            None => {}
        }
        let mut tx = self.write().await?;
        let changed =
            sqlx::query("UPDATE users SET email = ?, email_verified_at = NULL WHERE id = ?")
                .bind(&email)
                .bind(id)
                .execute(&mut *tx)
                .await;
        match changed {
            Ok(_) => {}
            Err(SqlError::Database(e)) if e.is_unique_violation() => {
                return Err(DbError::Refused(AuthErrorCode::EmailTaken));
            }
            Err(e) => return Err(e.into()),
        }
        // Links mailed to the old address no longer count.
        sqlx::query("DELETE FROM email_tokens WHERE user_id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(user_id(id))
    }

    /// Ends a session. Unknown tokens are ignored.
    pub async fn logout(&self, token: &str) -> Result<(), DbError> {
        sqlx::query("DELETE FROM sessions WHERE token = ?")
            .bind(token)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// The id and password hash behind a valid, unexpired token.
    async fn token_owner(&self, token: &str) -> Result<(i64, String), DbError> {
        let row: Option<(i64, String)> = sqlx::query_as(
            "SELECT users.id, users.password_hash \
             FROM sessions JOIN users ON users.id = sessions.user_id \
             WHERE sessions.token = ? AND sessions.expires_at > ?",
        )
        .bind(token)
        .bind(unix_now())
        .fetch_optional(&self.pool)
        .await?;
        row.ok_or(DbError::Refused(AuthErrorCode::NotLoggedIn))
    }

    /// Gives the account of `token` a new password, after checking the old
    /// one. Every other session of the account ends; `token` stays valid.
    pub async fn change_password(
        &self,
        token: &str,
        old_password: &str,
        new_password: &str,
    ) -> Result<UserId, DbError> {
        let (id, hash) = self.token_owner(token).await?;
        if !verify_password(old_password.to_owned(), hash).await? {
            return Err(DbError::Refused(AuthErrorCode::WrongPassword));
        }
        if !valid_password(new_password) {
            return Err(DbError::Refused(AuthErrorCode::BadPassword));
        }
        let hash = hash_password(new_password.to_owned()).await?;
        let mut tx = self.write().await?;
        sqlx::query("UPDATE users SET password_hash = ? WHERE id = ?")
            .bind(&hash)
            .bind(id)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM sessions WHERE user_id = ? AND token != ?")
            .bind(id)
            .bind(token)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(user_id(id))
    }

    /// Deletes the account of `token` for good, after checking its
    /// password: its Plekken, all its spul (in its rugzak and in other
    /// Plekken), its sessions, Buren, requests, messages and Knopen. Spul
    /// of others in its Plekken goes back into their rugzak. Reports by or
    /// about the player stay for the beheerders, with the name as it was.
    pub async fn delete_account(
        &self,
        token: &str,
        password: &str,
    ) -> Result<DeletedAccount, DbError> {
        let (id, hash) = self.token_owner(token).await?;
        if !verify_password(password.to_owned(), hash).await? {
            return Err(DbError::Refused(AuthErrorCode::WrongPassword));
        }
        let user = user_id(id);
        let buren = self
            .buren(user)
            .await?
            .into_iter()
            .map(|(b, _)| b)
            .collect();
        let mut tx = self.write().await?;
        let rooms: Vec<(i64,)> = sqlx::query_as("SELECT id FROM rooms WHERE owner_id = ?")
            .bind(id)
            .fetch_all(&mut *tx)
            .await?;
        // Our spul standing in Plekken of others.
        let elsewhere: Vec<(i64, i64)> = sqlx::query_as(
            "SELECT items.room_id, items.id FROM items JOIN rooms ON rooms.id = items.room_id \
             WHERE items.owner_id = ? AND rooms.owner_id != ? ORDER BY items.id",
        )
        .bind(id)
        .bind(id)
        .fetch_all(&mut *tx)
        .await?;
        // Spul of others standing in our Plekken.
        let returned: Vec<(i64, String, i64)> = sqlx::query_as(
            "SELECT items.id, items.def_key, items.owner_id FROM items \
             JOIN rooms ON rooms.id = items.room_id \
             WHERE rooms.owner_id = ? AND items.owner_id IS NOT NULL AND items.owner_id != ? \
             ORDER BY items.id",
        )
        .bind(id)
        .bind(id)
        .fetch_all(&mut *tx)
        .await?;
        for (item, _, _) in &returned {
            sqlx::query("UPDATE items SET room_id = NULL WHERE id = ?")
                .bind(item)
                .execute(&mut *tx)
                .await?;
        }
        sqlx::query("DELETE FROM items WHERE owner_id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        // The rest follows through the foreign keys: Plekken with what is
        // left in them, rights, bans, sessions, Buren, messages, Knopen.
        sqlx::query("DELETE FROM users WHERE id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(DeletedAccount {
            id: user,
            rooms: rooms.into_iter().map(|(r,)| room_id(r)).collect(),
            elsewhere: elsewhere
                .into_iter()
                .map(|(room, item)| (room_id(room), u64::try_from(item).unwrap_or(0)))
                .collect(),
            returned: returned
                .into_iter()
                .map(|(item, def, owner)| {
                    (
                        user_id(owner),
                        RugzakItem {
                            id: ItemId(u64::try_from(item).unwrap_or(0)),
                            def,
                        },
                    )
                })
                .collect(),
            buren,
        })
    }

    /// Removes expired sessions; returns how many.
    pub async fn forget_expired(&self) -> Result<u64, DbError> {
        let done = sqlx::query("DELETE FROM sessions WHERE expires_at <= ?")
            .bind(unix_now())
            .execute(&self.pool)
            .await?;
        Ok(done.rows_affected())
    }

    /// Whether an account has this name, ignoring case.
    pub async fn name_taken(&self, name: &str) -> Result<bool, DbError> {
        let row: Option<(i64,)> = sqlx::query_as("SELECT id FROM users WHERE name = ?")
            .bind(name)
            .fetch_optional(&self.pool)
            .await?;
        Ok(row.is_some())
    }

    /// Whether an account has this e-mailadres, ignoring case.
    pub async fn email_taken(&self, email: &str) -> Result<bool, DbError> {
        let row: Option<(i64,)> = sqlx::query_as("SELECT id FROM users WHERE email = ?")
            .bind(normalize_email(email))
            .fetch_optional(&self.pool)
            .await?;
        Ok(row.is_some())
    }

    /// Saves how an account's avatar looks.
    pub async fn save_appearance(&self, id: UserId, look: &Appearance) -> Result<(), DbError> {
        let json = serde_json::to_string(look).map_err(|e| DbError::Internal(e.to_string()))?;
        sqlx::query("UPDATE users SET appearance_json = ? WHERE id = ?")
            .bind(json)
            .bind(user_db_id(id))
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Closes the pool; waits for running queries.
    pub async fn close(&self) {
        self.pool.close().await;
    }
}

/// Which unique rule an insert into `users` broke, from SQLite's message
/// (`UNIQUE constraint failed: users.email`).
fn taken(message: &str) -> AuthErrorCode {
    if message.contains("email") {
        AuthErrorCode::EmailTaken
    } else {
        AuthErrorCode::NameTaken
    }
}

pub(crate) fn user_id(id: i64) -> UserId {
    UserId(u64::try_from(id).unwrap_or(0))
}

pub(crate) fn user_db_id(id: UserId) -> i64 {
    i64::try_from(id.0).unwrap_or(-1)
}

fn parse_look(json: Option<&str>) -> Option<Appearance> {
    serde_json::from_str::<Appearance>(json?)
        .ok()
        .filter(Appearance::is_valid)
}

/// 32 random bytes as 64 hex digits.
fn new_token() -> Result<String, DbError> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| DbError::Internal(e.to_string()))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// Password hashes computed at once. Each Argon2 hash takes about 19 MiB
/// and a core for a moment; without a bound, a flood of logins starts
/// hundreds at once and the server runs out of memory.
fn hashing() -> &'static tokio::sync::Semaphore {
    static HASHING: std::sync::OnceLock<tokio::sync::Semaphore> = std::sync::OnceLock::new();
    HASHING.get_or_init(|| tokio::sync::Semaphore::new(hashing_permits()))
}

/// How many hashes may run at once: one per core, at least two.
pub fn hashing_permits() -> usize {
    std::thread::available_parallelism().map_or(2, |n| n.get().max(2))
}

/// Runs `work` on a blocking thread once a hashing permit is free.
async fn with_hashing<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, DbError> + Send + 'static,
) -> Result<T, DbError> {
    let _permit = hashing()
        .acquire()
        .await
        .map_err(|e| DbError::Internal(e.to_string()))?;
    #[cfg(test)]
    let _busy = tests::Busy::start();
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|e| DbError::Internal(e.to_string()))?
}

pub(crate) async fn hash_password(password: String) -> Result<String, DbError> {
    with_hashing(move || {
        Argon2::default()
            .hash_password(password.as_bytes())
            .map(|h| h.to_string())
            .map_err(|e| DbError::Internal(e.to_string()))
    })
    .await
}

pub(crate) async fn verify_password(password: String, hash: String) -> Result<bool, DbError> {
    with_hashing(move || {
        let parsed = PasswordHash::new(&hash).map_err(|e| DbError::Internal(e.to_string()))?;
        Ok(Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static BUSY: AtomicUsize = AtomicUsize::new(0);
    static PEAK: AtomicUsize = AtomicUsize::new(0);

    /// Counts hashes running, while it lives.
    pub(super) struct Busy;

    impl Busy {
        pub(super) fn start() -> Self {
            let now = BUSY.fetch_add(1, Ordering::SeqCst) + 1;
            PEAK.fetch_max(now, Ordering::SeqCst);
            Self
        }
    }

    impl Drop for Busy {
        fn drop(&mut self) {
            BUSY.fetch_sub(1, Ordering::SeqCst);
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_flood_of_logins_hashes_a_few_at_a_time() {
        let db = db().await;
        let tries: Vec<_> = (0..hashing_permits() * 4)
            .map(|i| {
                let db = db.clone();
                tokio::spawn(async move { db.login(&format!("niemand{i}"), "geheimpje").await })
            })
            .collect();
        for attempt in tries {
            assert!(attempt.await.expect("task").is_err());
        }
        assert!(PEAK.load(Ordering::SeqCst) <= hashing_permits());
    }

    async fn db() -> Db {
        Db::memory().await.expect("database")
    }

    fn refused(result: Result<NewSession, DbError>) -> AuthErrorCode {
        match result {
            Err(DbError::Refused(code)) => code,
            other => panic!("expected a refusal, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn register_then_log_in() {
        let db = db().await;
        let first = db
            .register("Tegelfan", "tegelfan@example.nl", "geheimpje")
            .await
            .expect("registered");
        assert_eq!(first.token.len(), 64);
        assert_eq!(first.account.name, "Tegelfan");
        let again = db.login("tegelfan", "geheimpje").await.expect("logged in");
        assert_eq!(again.account.id, first.account.id);
        assert_eq!(again.account.name, "Tegelfan", "the name as registered");
        assert_ne!(again.token, first.token);
        let found = db.account_for_token(&again.token).await.expect("query");
        assert_eq!(found.map(|a| a.id), Some(first.account.id));
    }

    #[tokio::test]
    async fn bad_registrations_are_refused() {
        let db = db().await;
        db.register("Tegelfan", "tegelfan@example.nl", "geheimpje")
            .await
            .expect("registered");
        assert_eq!(
            refused(
                db.register("TEGELFAN", "tegelfan@example.nl", "anderwachtwoord")
                    .await
            ),
            AuthErrorCode::NameTaken
        );
        assert_eq!(
            refused(db.register("x", "x@example.nl", "geheimpje").await),
            AuthErrorCode::BadName
        );
        assert_eq!(
            refused(db.register("Kortje", "kortje@example.nl", "kort").await),
            AuthErrorCode::BadPassword
        );
    }

    #[tokio::test]
    async fn wrong_passwords_and_unknown_names_are_refused() {
        let db = db().await;
        db.register("Tegelfan", "tegelfan@example.nl", "geheimpje")
            .await
            .expect("registered");
        assert_eq!(
            refused(db.login("Tegelfan", "geheimpjE").await),
            AuthErrorCode::WrongPassword
        );
        assert_eq!(
            refused(db.login("Niemand", "geheimpje").await),
            AuthErrorCode::WrongPassword
        );
    }

    #[tokio::test]
    async fn tokens_expire_and_log_out() {
        let db = db().await.with_token_lifetime(Duration::ZERO);
        let session = db
            .register("Tegelfan", "tegelfan@example.nl", "geheimpje")
            .await
            .expect("registered");
        assert_eq!(
            db.account_for_token(&session.token).await.expect("query"),
            None
        );
        assert_eq!(db.forget_expired().await.expect("cleanup"), 1);

        let db = db.with_token_lifetime(TOKEN_LIFETIME);
        let session = db.login("Tegelfan", "geheimpje").await.expect("logged in");
        assert!(
            db.account_for_token(&session.token)
                .await
                .expect("query")
                .is_some()
        );
        db.logout(&session.token).await.expect("logout");
        assert_eq!(
            db.account_for_token(&session.token).await.expect("query"),
            None
        );
        assert_eq!(db.account_for_token("onzin").await.expect("query"), None);
    }

    #[tokio::test]
    async fn appearance_is_saved() {
        let db = db().await;
        let session = db
            .register("Tegelfan", "tegelfan@example.nl", "geheimpje")
            .await
            .expect("registered");
        assert_eq!(session.account.appearance, None);
        let look = Appearance::from_seed(7);
        db.save_appearance(session.account.id, &look)
            .await
            .expect("saved");
        let found = db.account_for_token(&session.token).await.expect("query");
        assert_eq!(found.and_then(|a| a.appearance), Some(look));
    }

    #[tokio::test]
    async fn a_new_password_ends_the_other_sessions() {
        let db = db().await;
        let first = db
            .register("Tegelfan", "tegelfan@example.nl", "geheimpje")
            .await
            .expect("registered");
        let second = db.login("Tegelfan", "geheimpje").await.expect("logged in");
        let refusal = |r: Result<UserId, DbError>| match r {
            Err(DbError::Refused(code)) => code,
            other => panic!("expected a refusal, got {other:?}"),
        };
        assert_eq!(
            refusal(
                db.change_password(&first.token, "fout-fout", "nieuwwachtwoord")
                    .await
            ),
            AuthErrorCode::WrongPassword
        );
        assert_eq!(
            refusal(db.change_password(&first.token, "geheimpje", "kort").await),
            AuthErrorCode::BadPassword
        );
        assert_eq!(
            refusal(
                db.change_password("onzin", "geheimpje", "nieuwwachtwoord")
                    .await
            ),
            AuthErrorCode::NotLoggedIn
        );
        let id = db
            .change_password(&first.token, "geheimpje", "nieuwwachtwoord")
            .await
            .expect("changed");
        assert_eq!(id, first.account.id);
        assert!(
            db.account_for_token(&first.token)
                .await
                .expect("query")
                .is_some()
        );
        assert_eq!(
            db.account_for_token(&second.token).await.expect("query"),
            None
        );
        assert_eq!(
            refused(db.login("Tegelfan", "geheimpje").await),
            AuthErrorCode::WrongPassword
        );
        assert!(db.login("Tegelfan", "nieuwwachtwoord").await.is_ok());
    }

    #[tokio::test]
    async fn a_deleted_account_takes_its_things_along() {
        use pixelplein_protocol::TilePos;

        let db = db().await;
        let me = db
            .register("Vertrekker", "vertrekker@example.nl", "geheimpje")
            .await
            .expect("me");
        let friend = db
            .register("Blijver", "blijver@example.nl", "geheimpje")
            .await
            .expect("friend");
        let (me_id, friend_id) = (me.account.id, friend.account.id);
        let start = db.rooms_of(me_id, 10).await.expect("rooms")[0].id;
        let friend_start = db.rooms_of(friend_id, 10).await.expect("rooms")[0].id;
        let mine = db
            .create_room(me_id, "Weg", "kamertje", 25)
            .await
            .expect("room");
        let theirs = db
            .create_room(friend_id, "Blijft", "kamertje", 25)
            .await
            .expect("room");
        let in_mine = db
            .insert_item(mine.id, Some(friend_id), "plant", TilePos::new(2, 2), 0, 0)
            .await
            .expect("item");
        let in_theirs = db
            .insert_item(theirs.id, Some(me_id), "tafel", TilePos::new(2, 2), 0, 0)
            .await
            .expect("item");
        db.insert_item(mine.id, Some(me_id), "lamp", TilePos::new(1, 1), 0, 0)
            .await
            .expect("item");
        db.give_rights(theirs.id, me_id).await.expect("rights");
        db.ask_buur(me_id, friend_id).await.expect("ask");
        db.ask_buur(friend_id, me_id).await.expect("answer");

        match db.delete_account(&me.token, "verkeerd!").await {
            Err(DbError::Refused(AuthErrorCode::WrongPassword)) => {}
            other => panic!("expected a refusal, got {other:?}"),
        }
        let gone = db
            .delete_account(&me.token, "geheimpje")
            .await
            .expect("deleted");
        assert_eq!(gone.id, me_id);
        assert_eq!(gone.rooms, [start, mine.id]);
        assert_eq!(gone.elsewhere, [(theirs.id, in_theirs)]);
        assert_eq!(gone.returned.len(), 1);
        assert_eq!(gone.returned[0].0, friend_id);
        assert_eq!(gone.returned[0].1.id.0, in_mine);
        assert_eq!(gone.buren, [friend_id]);

        assert_eq!(db.account_for_token(&me.token).await.expect("query"), None);
        assert!(!db.name_taken("Vertrekker").await.expect("query"));
        assert!(db.room(mine.id).await.expect("room").is_none());
        let rugzak: Vec<u64> = db
            .rugzak(friend_id)
            .await
            .expect("rugzak")
            .iter()
            .map(|i| i.id.0)
            .collect();
        assert_eq!(rugzak, [in_mine]);
        let left = db.load_room(theirs.id).await.expect("load").expect("room");
        assert!(left.items.is_empty() && left.rights.is_empty());
        assert!(db.buren(friend_id).await.expect("buren").is_empty());
        let (count,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM items WHERE room_id IS NOT ?")
            .bind(crate::store::room_db_id(friend_start))
            .fetch_one(&db.pool)
            .await
            .expect("count");
        assert_eq!(
            count, 1,
            "only the plant of the friend is left, besides their own first Plek"
        );
        // The name is free again.
        assert!(
            db.register("Vertrekker", "vertrekker@example.nl", "geheimpje")
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn accounts_survive_a_restart() {
        let path = std::env::temp_dir().join(format!("pixelplein-test-{}.db", std::process::id()));
        let url = format!("sqlite://{}", path.display());
        let token = {
            let db = Db::open(&url).await.expect("open");
            let session = db
                .register("Blijvertje", "blijvertje@example.nl", "geheimpje")
                .await
                .expect("registered");
            db.close().await;
            session.token
        };
        let db = Db::open(&url).await.expect("open again");
        assert!(db.login("Blijvertje", "geheimpje").await.is_ok());
        assert!(db.account_for_token(&token).await.expect("query").is_some());
        db.close().await;
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
        }
    }

    #[tokio::test]
    async fn e_mail_is_needed_unique_and_logs_in() {
        let db = db().await;
        let first = db
            .register("Tegelfan", "  Tegel@Example.NL ", "geheimpje")
            .await
            .expect("registered");
        let (_, email, verified) = db.account_details(&first.token).await.expect("details");
        assert_eq!(
            email.as_deref(),
            Some("tegel@example.nl"),
            "stored in lower case"
        );
        assert!(!verified, "nobody confirmed it yet");
        assert_eq!(
            refused(db.register("Ander", "TEGEL@example.nl", "geheimpje").await),
            AuthErrorCode::EmailTaken
        );
        assert_eq!(
            refused(db.register("Ander", "geen-adres", "geheimpje").await),
            AuthErrorCode::BadEmail
        );
        // Logging in takes the name or the address, in any case.
        let by_mail = db
            .login("TEGEL@example.nl", "geheimpje")
            .await
            .expect("login");
        assert_eq!(by_mail.account.id, first.account.id);
        assert_eq!(
            refused(db.login("tegel@example.nl", "verkeerd!").await),
            AuthErrorCode::WrongPassword
        );
        assert_eq!(
            refused(db.login("niemand@example.nl", "geheimpje").await),
            AuthErrorCode::WrongPassword
        );
    }

    #[tokio::test]
    async fn old_accounts_set_their_e_mail_later() {
        let db = db().await;
        let old = db
            .register("Oudgediende", "oud@example.nl", "geheimpje")
            .await
            .expect("registered");
        let other = db
            .register("Buurman", "buurman@example.nl", "geheimpje")
            .await
            .expect("registered");
        // As it was before e-mail was asked.
        sqlx::query("UPDATE users SET email = NULL WHERE id = ?")
            .bind(user_db_id(old.account.id))
            .execute(&db.pool)
            .await
            .expect("forget");
        let (_, email, _) = db.account_details(&old.token).await.expect("details");
        assert_eq!(email, None);
        let change = |password: &'static str, email: &'static str| {
            let db = db.clone();
            let token = old.token.clone();
            async move { db.change_email(&token, password, email).await }
        };
        assert!(matches!(
            change("verkeerd!", "nieuw@example.nl").await,
            Err(DbError::Refused(AuthErrorCode::WrongPassword))
        ));
        assert!(matches!(
            change("geheimpje", "BUURMAN@example.nl").await,
            Err(DbError::Refused(AuthErrorCode::EmailTaken))
        ));
        assert!(matches!(
            change("geheimpje", "nergens").await,
            Err(DbError::Refused(AuthErrorCode::BadEmail))
        ));
        change("geheimpje", "Nieuw@Example.nl").await.expect("set");
        let (_, email, _) = db.account_details(&old.token).await.expect("details");
        assert_eq!(email.as_deref(), Some("nieuw@example.nl"));
        assert!(db.login("nieuw@example.nl", "geheimpje").await.is_ok());
        // Setting the same address again is fine.
        change("geheimpje", "nieuw@example.nl").await.expect("same");
        assert!(matches!(
            db.account_details("onzin").await,
            Err(DbError::Refused(AuthErrorCode::NotLoggedIn))
        ));
        drop(other);
    }
}

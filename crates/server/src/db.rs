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
use pixelplein_protocol::auth::{AuthErrorCode, valid_name, valid_password};
use pixelplein_protocol::{Appearance, UserId, UserInfo};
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
            guest: false,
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

    /// Creates an account and logs it in.
    pub async fn register(&self, name: &str, password: &str) -> Result<NewSession, DbError> {
        if !valid_name(name) {
            return Err(DbError::Refused(AuthErrorCode::BadName));
        }
        if !valid_password(password) {
            return Err(DbError::Refused(AuthErrorCode::BadPassword));
        }
        if self.name_taken(name).await? {
            return Err(DbError::Refused(AuthErrorCode::NameTaken));
        }
        let hash = hash_password(password.to_owned()).await?;
        let inserted = sqlx::query(
            "INSERT INTO users (name, password_hash, created_at) VALUES (?, ?, ?) RETURNING id",
        )
        .bind(name)
        .bind(&hash)
        .bind(unix_now())
        .fetch_one(&self.pool)
        .await;
        let id: i64 = match inserted {
            Ok(row) => sqlx::Row::try_get(&row, 0)?,
            // Someone took the name between the check and the insert.
            Err(SqlError::Database(e)) if e.is_unique_violation() => {
                return Err(DbError::Refused(AuthErrorCode::NameTaken));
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
        self.new_session(account).await
    }

    /// Checks a name and password and starts a session.
    pub async fn login(&self, name: &str, password: &str) -> Result<NewSession, DbError> {
        #[allow(clippy::type_complexity)]
        let row: Option<(i64, String, String, Option<String>, String, Option<i64>)> =
            sqlx::query_as(
                "SELECT id, name, password_hash, appearance_json, role, banned_until \
                 FROM users WHERE name = ?",
            )
            .bind(name)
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

    /// Ends a session. Unknown tokens are ignored.
    pub async fn logout(&self, token: &str) -> Result<(), DbError> {
        sqlx::query("DELETE FROM sessions WHERE token = ?")
            .bind(token)
            .execute(&self.pool)
            .await?;
        Ok(())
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

pub(crate) async fn hash_password(password: String) -> Result<String, DbError> {
    tokio::task::spawn_blocking(move || {
        Argon2::default()
            .hash_password(password.as_bytes())
            .map(|h| h.to_string())
            .map_err(|e| DbError::Internal(e.to_string()))
    })
    .await
    .map_err(|e| DbError::Internal(e.to_string()))?
}

pub(crate) async fn verify_password(password: String, hash: String) -> Result<bool, DbError> {
    tokio::task::spawn_blocking(move || {
        let parsed = PasswordHash::new(&hash).map_err(|e| DbError::Internal(e.to_string()))?;
        Ok(Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok())
    })
    .await
    .map_err(|e| DbError::Internal(e.to_string()))?
}

#[cfg(test)]
mod tests {
    use super::*;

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
            .register("Tegelfan", "geheimpje")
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
        db.register("Tegelfan", "geheimpje")
            .await
            .expect("registered");
        assert_eq!(
            refused(db.register("TEGELFAN", "anderwachtwoord").await),
            AuthErrorCode::NameTaken
        );
        assert_eq!(
            refused(db.register("x", "geheimpje").await),
            AuthErrorCode::BadName
        );
        assert_eq!(
            refused(db.register("Kortje", "kort").await),
            AuthErrorCode::BadPassword
        );
    }

    #[tokio::test]
    async fn wrong_passwords_and_unknown_names_are_refused() {
        let db = db().await;
        db.register("Tegelfan", "geheimpje")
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
            .register("Tegelfan", "geheimpje")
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
            .register("Tegelfan", "geheimpje")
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
    async fn accounts_survive_a_restart() {
        let path = std::env::temp_dir().join(format!("pixelplein-test-{}.db", std::process::id()));
        let url = format!("sqlite://{}", path.display());
        let token = {
            let db = Db::open(&url).await.expect("open");
            let session = db
                .register("Blijvertje", "geheimpje")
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
}

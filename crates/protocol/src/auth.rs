//! Accounts over HTTP (design M8). Registering and logging in are plain
//! JSON requests next to the WebSocket, so a password never travels over
//! the game connection. Both answer a session token, which the client then
//! sends in [`ClientMsg::Hello`](crate::ClientMsg::Hello).
//!
//! | Path | Body | Answer |
//! |---|---|---|
//! | `POST /api/register` | [`Credentials`] | [`LoggedIn`] or [`AuthError`] |
//! | `POST /api/login` | [`Credentials`] | [`LoggedIn`] or [`AuthError`] |
//! | `POST /api/logout` | [`Logout`] | empty |
//! | `POST /api/password` | [`ChangePassword`] | empty, or [`AuthError`] |
//! | `POST /api/account/delete` | [`DeleteAccount`] | empty, or [`AuthError`] |
//!
//! Changing the password ends every other session of the account. Deleting
//! an account removes it with its Plekken, its spul, its Buren and its
//! messages; spul of others in its Plekken goes back to their rugzak.

use serde::{Deserialize, Serialize};

use crate::types::UserInfo;

pub const REGISTER_PATH: &str = "/api/register";
pub const LOGIN_PATH: &str = "/api/login";
pub const LOGOUT_PATH: &str = "/api/logout";
pub const PASSWORD_PATH: &str = "/api/password";
pub const DELETE_ACCOUNT_PATH: &str = "/api/account/delete";

/// Shortest password, in characters.
pub const MIN_PASSWORD_CHARS: usize = 8;
/// Longest password, in characters.
pub const MAX_PASSWORD_CHARS: usize = 128;

/// Shortest player name, in characters.
pub const MIN_NAME_CHARS: usize = 3;
/// Longest player name, in characters.
pub const MAX_NAME_CHARS: usize = 16;

/// Whether `name` follows the naming rules for players and guests: 3 to 16
/// characters from `A-Z a-z 0-9 _ -`.
pub fn valid_name(name: &str) -> bool {
    let len = name.chars().count();
    (MIN_NAME_CHARS..=MAX_NAME_CHARS).contains(&len)
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// Whether `password` is long enough and not too long.
pub fn valid_password(password: &str) -> bool {
    (MIN_PASSWORD_CHARS..=MAX_PASSWORD_CHARS).contains(&password.chars().count())
}

/// A name and password, to register or log in with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Credentials {
    pub name: String,
    pub password: String,
}

/// Answer to a successful register or login.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoggedIn {
    /// Send this in `Hello`. Valid until `expires_at`.
    pub token: String,
    /// Seconds since the Unix epoch.
    pub expires_at: i64,
    pub user: UserInfo,
}

/// Ends a session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Logout {
    pub token: String,
}

/// A new password for the account of `token`. The old one is asked again,
/// so a forgotten open tab cannot be used to take over an account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangePassword {
    pub token: String,
    pub old_password: String,
    pub new_password: String,
}

/// Deletes the account of `token` for good, after checking its password.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeleteAccount {
    pub token: String,
    pub password: String,
}

/// Why registering or logging in failed. `message` is shown to the player.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthError {
    pub code: AuthErrorCode,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthErrorCode {
    /// The name breaks the naming rules.
    BadName,
    /// Someone has that name already.
    NameTaken,
    /// The password is too short or too long.
    BadPassword,
    /// No account with that name and password.
    WrongPassword,
    /// Too many tries in a short time.
    RateLimited,
    /// A beheerder banned this account.
    Banned,
    /// The session token is unknown or has expired.
    NotLoggedIn,
    /// Something went wrong on the server.
    Internal,
}

impl AuthError {
    pub fn new(code: AuthErrorCode) -> Self {
        let message = match code {
            AuthErrorCode::BadName => format!(
                "Een naam heeft {MIN_NAME_CHARS} tot {MAX_NAME_CHARS} letters, cijfers, - of _."
            ),
            AuthErrorCode::NameTaken => "Die naam is al bezet.".to_owned(),
            AuthErrorCode::BadPassword => format!(
                "Een wachtwoord heeft {MIN_PASSWORD_CHARS} tot {MAX_PASSWORD_CHARS} tekens."
            ),
            AuthErrorCode::WrongPassword => "Naam of wachtwoord klopt niet.".to_owned(),
            AuthErrorCode::RateLimited => "Te veel pogingen. Wacht even.".to_owned(),
            AuthErrorCode::Banned => "Dit account is verbannen door een beheerder.".to_owned(),
            AuthErrorCode::NotLoggedIn => "Je bent niet meer ingelogd. Log opnieuw in.".to_owned(),
            AuthErrorCode::Internal => "Er ging iets mis op de server.".to_owned(),
        };
        Self { code, message }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_passwords_follow_the_rules() {
        assert!(valid_name("Tegelfan_7"));
        assert!(!valid_name("ab"));
        assert!(!valid_name("met spatie"));
        assert!(!valid_name("zeventienletters_"));
        assert!(!valid_name("Ëlla"));
        assert!(valid_password("geheimpje"));
        assert!(!valid_password("kort"));
        assert!(!valid_password(&"x".repeat(MAX_PASSWORD_CHARS + 1)));
    }

    #[test]
    fn errors_have_dutch_messages() {
        for code in [
            AuthErrorCode::BadName,
            AuthErrorCode::NameTaken,
            AuthErrorCode::BadPassword,
            AuthErrorCode::WrongPassword,
            AuthErrorCode::RateLimited,
            AuthErrorCode::Banned,
            AuthErrorCode::NotLoggedIn,
            AuthErrorCode::Internal,
        ] {
            let err = AuthError::new(code);
            assert!(!err.message.is_empty() && err.message.is_ascii());
        }
        let json = serde_json::to_string(&AuthError::new(AuthErrorCode::NameTaken)).expect("json");
        assert!(json.contains("\"name_taken\""), "{json}");
    }
}

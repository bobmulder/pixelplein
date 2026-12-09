//! Accounts over HTTP (design M8). Registering and logging in are plain
//! JSON requests next to the WebSocket, so a password never travels over
//! the game connection. Both answer a session token, which the client then
//! sends in [`ClientMsg::Hello`](crate::ClientMsg::Hello).
//!
//! | Path | Body | Answer |
//! |---|---|---|
//! | `POST /api/register` | [`Registration`] | [`LoggedIn`] or [`AuthError`] |
//! | `POST /api/login` | [`Credentials`] | [`LoggedIn`] or [`AuthError`] |
//! | `POST /api/logout` | [`Logout`] | empty |
//! | `POST /api/account` | [`AccountQuery`] | [`AccountDetails`] or [`AuthError`] |
//! | `POST /api/email` | [`ChangeEmail`] | empty, or [`AuthError`] |
//! | `POST /api/password` | [`ChangePassword`] | empty, or [`AuthError`] |
//! | `POST /api/account/delete` | [`DeleteAccount`] | empty, or [`AuthError`] |
//!
//! Only players with an account come in: there are no guests. A new account
//! needs a name, an e-mailadres, a password and the player's word that they
//! are [`MIN_AGE`] or older; logging in takes the name or the e-mailadres. Accounts from before e-mail was asked have none yet and
//! set it with [`ChangeEmail`]; the client asks for it after logging in.
//!
//! Changing the password ends every other session of the account. Deleting
//! an account removes it with its Plekken, its spul, its Buren and its
//! messages; spul of others in its Plekken goes back to their rugzak.

use serde::{Deserialize, Serialize};

use crate::types::UserInfo;
use pixelplein_tekst::{Tekst, tekst};

pub const REGISTER_PATH: &str = "/api/register";
pub const LOGIN_PATH: &str = "/api/login";
pub const LOGOUT_PATH: &str = "/api/logout";
pub const ACCOUNT_PATH: &str = "/api/account";
pub const EMAIL_PATH: &str = "/api/email";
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

/// Youngest age at which a player may make an account. Pixelplein is for
/// young people from 16.
pub const MIN_AGE: u8 = 16;

/// Longest e-mailadres, in characters (RFC 5321).
pub const MAX_EMAIL_CHARS: usize = 254;

/// Whether `name` follows the naming rules for players: 3 to 16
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

/// An e-mailadres as it is stored and compared: without spaces around it
/// and in lower case.
pub fn normalize_email(email: &str) -> String {
    email.trim().to_lowercase()
}

/// Whether `email` looks like an e-mailadres: one `@` with something
/// before it and a domain with a dot after it, no spaces or control
/// characters, and at most [`MAX_EMAIL_CHARS`] characters. Whether the
/// address really exists only a mail to it can tell.
pub fn valid_email(email: &str) -> bool {
    if email.chars().count() > MAX_EMAIL_CHARS
        || email
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || matches!(c, '<' | '>' | ',' | ';'))
    {
        return false;
    }
    let Some((local, domain)) = email.split_once('@') else {
        return false;
    };
    let labels_ok = domain
        .split('.')
        .all(|label| !label.is_empty() && !label.starts_with('-') && !label.ends_with('-'));
    !local.is_empty()
        && local.chars().count() <= 64
        && !domain.contains('@')
        && domain.contains('.')
        && labels_ok
}

/// A name, e-mailadres and password, to make a new account with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Registration {
    pub name: String,
    pub email: String,
    pub password: String,
    /// The player says they are [`MIN_AGE`] or older. Without it no
    /// account is made.
    #[serde(default)]
    pub age_confirmed: bool,
}

/// A name or e-mailadres and a password, to log in with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Credentials {
    /// The player's name, or their e-mailadres (it has an `@`).
    #[serde(alias = "name")]
    pub login: String,
    pub password: String,
}

/// Asks what the server knows about the account of `token`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountQuery {
    pub token: String,
}

/// The account of a token, as its owner may see it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountDetails {
    pub user: UserInfo,
    /// `None` for an account from before e-mail was asked.
    pub email: Option<String>,
    /// Whether the address was confirmed by a mail. Always `false` until
    /// Pixelplein sends mail.
    #[serde(default)]
    pub email_verified: bool,
}

/// A new e-mailadres for the account of `token`, after checking its
/// password.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangeEmail {
    pub token: String,
    pub password: String,
    pub email: String,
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
    /// That is not an e-mailadres.
    BadEmail,
    /// Another account has that e-mailadres already.
    EmailTaken,
    /// The player did not confirm being [`MIN_AGE`] or older.
    TooYoung,
    /// No account with that name (or e-mailadres) and password.
    WrongPassword,
    /// Too many tries in a short time.
    RateLimited,
    /// A beheerder banned this account.
    Banned,
    /// The session token is unknown or has expired.
    NotLoggedIn,
    /// Something went wrong on the server.
    Internal,
    /// Alleen beheerders mogen dat.
    NotAdmin,
    /// Nieuwe accounts maken staat uit (zie [`Flag::Registreren`](crate::Flag::Registreren)).
    Closed,
}

impl AuthError {
    pub fn new(code: AuthErrorCode) -> Self {
        let message = match code {
            AuthErrorCode::BadName => tekst!(NaamHeeftTotLetters, MIN_NAME_CHARS, MAX_NAME_CHARS),
            AuthErrorCode::NameTaken => Tekst::NaamAlBezet.tekst().to_owned(),
            AuthErrorCode::BadPassword => tekst!(
                WachtwoordHeeftTotTekens,
                MIN_PASSWORD_CHARS,
                MAX_PASSWORD_CHARS
            ),
            AuthErrorCode::BadEmail => Tekst::GeenGeldigEmailadres.tekst().to_owned(),
            AuthErrorCode::EmailTaken => Tekst::EmailadresAlInGebruik.tekst().to_owned(),
            AuthErrorCode::TooYoung => tekst!(VoorSpelersVanAf, MIN_AGE),
            AuthErrorCode::WrongPassword => Tekst::NaamWachtwoordKlopt.tekst().to_owned(),
            AuthErrorCode::RateLimited => Tekst::VeelPogingenWachtEven.tekst().to_owned(),
            AuthErrorCode::Banned => Tekst::DitAccountVerbannenDoor.tekst().to_owned(),
            AuthErrorCode::NotLoggedIn => Tekst::BentMeerIngelogdLog.tekst().to_owned(),
            AuthErrorCode::Internal => Tekst::GingIetsMisServer.tekst().to_owned(),
            AuthErrorCode::NotAdmin => Tekst::AlleenBeheerdersKunnen.tekst().to_owned(),
            AuthErrorCode::Closed => {
                tekst!(FunctieStaatUit, functie = crate::Flag::Registreren.naam())
            }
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
    fn e_mail_addresses_are_checked_loosely() {
        for ok in [
            "mira@example.nl",
            "a.b+plein@sub.domein.org",
            "bot_1@bots.invalid",
        ] {
            assert!(valid_email(ok), "{ok}");
        }
        for bad in [
            "",
            "mira",
            "mira@",
            "@example.nl",
            "mira@localhost",
            "mi ra@example.nl",
            "mira@@example.nl",
            "mira@example..nl",
            "mira@-x.nl",
            "<mira@example.nl>",
        ] {
            assert!(!valid_email(bad), "{bad}");
        }
        let long = format!("{}@example.nl", "x".repeat(MAX_EMAIL_CHARS));
        assert!(!valid_email(&long));
        assert_eq!(normalize_email("  Mira@Example.NL "), "mira@example.nl");
    }

    #[test]
    fn logins_still_read_the_old_field_name() {
        let old: Credentials =
            serde_json::from_str(r#"{"name":"Mira","password":"geheimpje"}"#).expect("json");
        assert_eq!(old.login, "Mira");
    }

    #[test]
    fn errors_have_dutch_messages() {
        for code in [
            AuthErrorCode::BadName,
            AuthErrorCode::NameTaken,
            AuthErrorCode::BadPassword,
            AuthErrorCode::BadEmail,
            AuthErrorCode::EmailTaken,
            AuthErrorCode::TooYoung,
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

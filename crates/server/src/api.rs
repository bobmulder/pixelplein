//! The account endpoints (see [`pixelplein_protocol::auth`]): JSON in,
//! JSON out. A refusal answers `400`, a wrong password or an unknown token
//! `401`, too many tries `429`, each with an [`AuthError`] the client can
//! show. Changing the password and deleting the account answer `204` when
//! they worked.

use std::time::Instant;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use pixelplein_protocol::auth::{
    AccountDetails, AccountQuery, AuthError, AuthErrorCode, ChangeEmail, ChangePassword,
    Credentials, DeleteAccount, LoggedIn, Logout, Registration, normalize_email, valid_email,
    valid_name, valid_password,
};

use pixelplein_protocol::flags::{FlagsQuery, ZetFlag};
use pixelplein_protocol::{Flag, UserInfo};

use crate::AppState;
use crate::db::{DbError, NewSession};
use crate::ip::ClientIp;

fn status(code: AuthErrorCode) -> StatusCode {
    match code {
        AuthErrorCode::WrongPassword | AuthErrorCode::NotLoggedIn => StatusCode::UNAUTHORIZED,
        AuthErrorCode::RateLimited => StatusCode::TOO_MANY_REQUESTS,
        AuthErrorCode::Banned | AuthErrorCode::NotAdmin | AuthErrorCode::Closed => {
            StatusCode::FORBIDDEN
        }
        AuthErrorCode::Internal => StatusCode::INTERNAL_SERVER_ERROR,
        AuthErrorCode::NameTaken | AuthErrorCode::EmailTaken => StatusCode::CONFLICT,
        AuthErrorCode::BadName
        | AuthErrorCode::BadPassword
        | AuthErrorCode::BadEmail
        | AuthErrorCode::TooYoung => StatusCode::BAD_REQUEST,
    }
}

fn refuse(code: AuthErrorCode) -> Response {
    (status(code), Json(AuthError::new(code))).into_response()
}

fn failed(err: DbError) -> Response {
    match err {
        DbError::Refused(code) => refuse(code),
        DbError::Internal(err) => {
            tracing::error!(%err, "accountfout");
            refuse(AuthErrorCode::Internal)
        }
    }
}

fn answer(result: Result<NewSession, DbError>) -> Response {
    match result {
        Ok(session) => Json(LoggedIn {
            token: session.token,
            expires_at: session.expires_at,
            user: session.account.info(),
        })
        .into_response(),
        Err(err) => failed(err),
    }
}

/// Longest key remembered for a name or token: more says nothing new.
const MAX_KEY_CHARS: usize = 64;

/// Whether another try from `ip` is allowed now, whatever it is for.
fn allow_ip(state: &AppState, ip: ClientIp) -> bool {
    ip.0.is_none_or(|ip| state.auth_ip_limits.allow(&ip, Instant::now()))
}

/// Whether another try for `name` (or e-mailadres), from `ip`, is allowed
/// now.
fn allow(state: &AppState, ip: ClientIp, name: &str) -> bool {
    if !allow_ip(state, ip) {
        return false;
    }
    let key: String = name.chars().take(MAX_KEY_CHARS).collect();
    state
        .auth_limits
        .allow(&key.to_ascii_lowercase(), Instant::now())
}

pub async fn register(
    State(state): State<AppState>,
    ip: ClientIp,
    Json(body): Json<Registration>,
) -> Response {
    if !allow(&state, ip, &body.name) {
        return refuse(AuthErrorCode::RateLimited);
    }
    if !body.age_confirmed {
        return refuse(AuthErrorCode::TooYoung);
    }
    if !state.flags.aan(Flag::Registreren, false) {
        return refuse(AuthErrorCode::Closed);
    }
    if state.filter.catches_name(&body.name) {
        return refuse(AuthErrorCode::BadName);
    }
    // A typo in the form does not use up a new account.
    if !valid_name(&body.name) {
        return refuse(AuthErrorCode::BadName);
    }
    if !valid_email(&normalize_email(&body.email)) {
        return refuse(AuthErrorCode::BadEmail);
    }
    if !valid_password(&body.password) {
        return refuse(AuthErrorCode::BadPassword);
    }
    let allowed_here =
        ip.0.is_none_or(|ip| state.register_ip_limits.allow(&ip, Instant::now()));
    if !allowed_here {
        return refuse(AuthErrorCode::RateLimited);
    }
    let allowed = state
        .register_limit
        .lock()
        .is_ok_and(|mut limit| limit.allow(Instant::now()));
    if !allowed {
        tracing::warn!("te veel nieuwe accounts tegelijk");
        return refuse(AuthErrorCode::RateLimited);
    }
    let result = state
        .db
        .register_met(
            &body.name,
            &body.email,
            &body.password,
            state.flags.aan(Flag::Startplek, false),
        )
        .await;
    if result.is_ok() {
        tracing::info!(name = %body.name, "account gemaakt");
    }
    answer(result)
}

pub async fn login(
    State(state): State<AppState>,
    ip: ClientIp,
    Json(body): Json<Credentials>,
) -> Response {
    let login = body.login.trim();
    let key = if login.contains('@') {
        normalize_email(login)
    } else {
        login.to_owned()
    };
    if !allow(&state, ip, &key) {
        return refuse(AuthErrorCode::RateLimited);
    }
    answer(state.db.login(login, &body.password).await)
}

pub async fn account(State(state): State<AppState>, Json(body): Json<AccountQuery>) -> Response {
    match state.db.account_details(&body.token).await {
        Ok((account, email, email_verified)) => Json(AccountDetails {
            user: account.info(),
            email,
            email_verified,
        })
        .into_response(),
        Err(err) => failed(err),
    }
}

pub async fn change_email(
    State(state): State<AppState>,
    ip: ClientIp,
    Json(body): Json<ChangeEmail>,
) -> Response {
    if !allow_token(&state, ip, &body.token) {
        return refuse(AuthErrorCode::RateLimited);
    }
    match state
        .db
        .change_email(&body.token, &body.password, &body.email)
        .await
    {
        Ok(user) => {
            tracing::info!(%user, "e-mailadres gewijzigd");
            StatusCode::NO_CONTENT.into_response()
        }
        Err(err) => failed(err),
    }
}

pub async fn logout(State(state): State<AppState>, Json(body): Json<Logout>) -> StatusCode {
    match state.db.logout(&body.token).await {
        Ok(()) => StatusCode::NO_CONTENT,
        Err(err) => {
            tracing::error!(%err, "uitloggen mislukt");
            StatusCode::INTERNAL_SERVER_ERROR
        }
    }
}

/// Tries per session token, for the endpoints that ask a password again.
fn allow_token(state: &AppState, ip: ClientIp, token: &str) -> bool {
    let key: String = token.chars().take(MAX_KEY_CHARS).collect();
    allow(state, ip, &format!("token:{key}"))
}

pub async fn change_password(
    State(state): State<AppState>,
    ip: ClientIp,
    Json(body): Json<ChangePassword>,
) -> Response {
    if !allow_token(&state, ip, &body.token) {
        return refuse(AuthErrorCode::RateLimited);
    }
    match state
        .db
        .change_password(&body.token, &body.old_password, &body.new_password)
        .await
    {
        Ok(user) => {
            tracing::info!(%user, "wachtwoord gewijzigd");
            StatusCode::NO_CONTENT.into_response()
        }
        Err(err) => failed(err),
    }
}

pub async fn delete_account(
    State(state): State<AppState>,
    ip: ClientIp,
    Json(body): Json<DeleteAccount>,
) -> Response {
    if !allow_token(&state, ip, &body.token) {
        return refuse(AuthErrorCode::RateLimited);
    }
    match state.db.delete_account(&body.token, &body.password).await {
        Ok(gone) => {
            crate::opruimen::account_deleted(&state, gone).await;
            StatusCode::NO_CONTENT.into_response()
        }
        Err(err) => failed(err),
    }
}

/// De beheerder achter `token`, of het antwoord dat het niet mag.
async fn beheerder(state: &AppState, ip: ClientIp, token: &str) -> Result<UserInfo, Response> {
    if !allow_ip(state, ip) {
        return Err(refuse(AuthErrorCode::RateLimited));
    }
    match state.db.account_for_token(token).await {
        Ok(Some(account)) if account.admin => Ok(account.info()),
        Ok(Some(_)) => Err(refuse(AuthErrorCode::NotAdmin)),
        Ok(None) => Err(refuse(AuthErrorCode::NotLoggedIn)),
        Err(err) => Err(failed(err)),
    }
}

/// Alle feature flags met hun stand, voor het beheerpaneel.
pub async fn flags(
    State(state): State<AppState>,
    ip: ClientIp,
    Json(body): Json<FlagsQuery>,
) -> Response {
    if let Err(refused) = beheerder(&state, ip, &body.token).await {
        return refused;
    }
    Json(state.flags.standen().lijst()).into_response()
}

/// Zet een feature flag; het antwoord is de nieuwe lijst.
pub async fn zet_flag(
    State(state): State<AppState>,
    ip: ClientIp,
    Json(body): Json<ZetFlag>,
) -> Response {
    let door = match beheerder(&state, ip, &body.token).await {
        Ok(door) => door,
        Err(refused) => return refused,
    };
    let Some(flag) = Flag::uit_key(&body.flag) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if let Err(err) = state
        .flags
        .zet(&state.db, flag, body.stand, Some(&door))
        .await
    {
        return failed(err);
    }
    Json(state.flags.standen().lijst()).into_response()
}

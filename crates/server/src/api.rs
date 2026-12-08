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
    Credentials, DeleteAccount, LoggedIn, Logout, Registration, normalize_email,
};

use crate::AppState;
use crate::db::{DbError, NewSession};
use crate::limits::{AUTH_LIMIT, AUTH_WINDOW, RateLimit};

/// Names whose tries are remembered, before the oldest are forgotten.
const MAX_REMEMBERED_NAMES: usize = 10_000;

fn status(code: AuthErrorCode) -> StatusCode {
    match code {
        AuthErrorCode::WrongPassword | AuthErrorCode::NotLoggedIn => StatusCode::UNAUTHORIZED,
        AuthErrorCode::RateLimited => StatusCode::TOO_MANY_REQUESTS,
        AuthErrorCode::Banned => StatusCode::FORBIDDEN,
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

/// Whether another try for `name` is allowed now.
fn allow(state: &AppState, name: &str) -> bool {
    if state.auth_limits.len() > MAX_REMEMBERED_NAMES {
        state.auth_limits.clear();
    }
    state
        .auth_limits
        .entry(name.to_ascii_lowercase())
        .or_insert_with(|| RateLimit::new(AUTH_LIMIT, AUTH_WINDOW))
        .allow(Instant::now())
}

pub async fn register(State(state): State<AppState>, Json(body): Json<Registration>) -> Response {
    if !allow(&state, &body.name) || !allow(&state, &normalize_email(&body.email)) {
        return refuse(AuthErrorCode::RateLimited);
    }
    if !body.age_confirmed {
        return refuse(AuthErrorCode::TooYoung);
    }
    if state.filter.catches_name(&body.name) {
        return refuse(AuthErrorCode::BadName);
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
        .register(&body.name, &body.email, &body.password)
        .await;
    if result.is_ok() {
        tracing::info!(name = %body.name, "account gemaakt");
    }
    answer(result)
}

pub async fn login(State(state): State<AppState>, Json(body): Json<Credentials>) -> Response {
    let login = body.login.trim();
    let key = if login.contains('@') {
        normalize_email(login)
    } else {
        login.to_owned()
    };
    if !allow(&state, &key) {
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
    Json(body): Json<ChangeEmail>,
) -> Response {
    if !allow_token(&state, &body.token) {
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
fn allow_token(state: &AppState, token: &str) -> bool {
    let key: String = token.chars().take(64).collect();
    allow(state, &format!("token:{key}"))
}

pub async fn change_password(
    State(state): State<AppState>,
    Json(body): Json<ChangePassword>,
) -> Response {
    if !allow_token(&state, &body.token) {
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
    Json(body): Json<DeleteAccount>,
) -> Response {
    if !allow_token(&state, &body.token) {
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

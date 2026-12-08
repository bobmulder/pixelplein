//! The account endpoints (see [`pixelplein_protocol::auth`]): JSON in,
//! JSON out. A refusal answers `400`, a wrong password `401`, too many
//! tries `429`, each with an [`AuthError`] the client can show.

use std::time::Instant;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use pixelplein_protocol::auth::{AuthError, AuthErrorCode, Credentials, LoggedIn, Logout};

use crate::AppState;
use crate::db::{DbError, NewSession};
use crate::limits::{AUTH_LIMIT, AUTH_WINDOW, RateLimit};

/// Names whose tries are remembered, before the oldest are forgotten.
const MAX_REMEMBERED_NAMES: usize = 10_000;

fn status(code: AuthErrorCode) -> StatusCode {
    match code {
        AuthErrorCode::WrongPassword => StatusCode::UNAUTHORIZED,
        AuthErrorCode::RateLimited => StatusCode::TOO_MANY_REQUESTS,
        AuthErrorCode::Banned => StatusCode::FORBIDDEN,
        AuthErrorCode::Internal => StatusCode::INTERNAL_SERVER_ERROR,
        AuthErrorCode::NameTaken => StatusCode::CONFLICT,
        AuthErrorCode::BadName | AuthErrorCode::BadPassword => StatusCode::BAD_REQUEST,
    }
}

fn refuse(code: AuthErrorCode) -> Response {
    (status(code), Json(AuthError::new(code))).into_response()
}

fn answer(result: Result<NewSession, DbError>) -> Response {
    match result {
        Ok(session) => Json(LoggedIn {
            token: session.token,
            expires_at: session.expires_at,
            user: session.account.info(),
        })
        .into_response(),
        Err(DbError::Refused(code)) => refuse(code),
        Err(DbError::Internal(err)) => {
            tracing::error!(%err, "accountfout");
            refuse(AuthErrorCode::Internal)
        }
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

pub async fn register(State(state): State<AppState>, Json(body): Json<Credentials>) -> Response {
    if !allow(&state, &body.name) {
        return refuse(AuthErrorCode::RateLimited);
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
    let result = state.db.register(&body.name, &body.password).await;
    if result.is_ok() {
        tracing::info!(name = %body.name, "account gemaakt");
    }
    answer(result)
}

pub async fn login(State(state): State<AppState>, Json(body): Json<Credentials>) -> Response {
    if !allow(&state, &body.name) {
        return refuse(AuthErrorCode::RateLimited);
    }
    answer(state.db.login(&body.name, &body.password).await)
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

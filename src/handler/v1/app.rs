//! Tokens for the iOS app: trading a sign-in code for one
//! (see `crate::admin::app`), and revoking the token a request is made with.

use crate::{
    admin::{
        app,
        token::{self, ApiCaller},
    },
    config::state::AppState,
    database::{
        self,
        api_token::{self, NewToken},
    },
    error::{AppError, JsonError},
    pages::admin::account::offered_scopes,
};
use axum::{Json, extract::State, http::StatusCode};
use chrono::{DateTime, TimeDelta, Utc};
use serde::{Deserialize, Serialize};
use validator::Validate;

/// How long an app token lasts; the app signs in again after.
const TOKEN_DAYS: i64 = 90;

/// A sign-in code, the verifier of its challenge, and the device's name for
/// the token's label on the account page.
#[derive(Debug, Deserialize, Validate)]
pub struct Exchange {
    pub code: String,
    pub verifier: String,
    #[validate(length(max = 60, message = "device must be at most 60 characters"))]
    pub device: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct AppToken {
    pub token: String,
    pub expires_at: DateTime<Utc>,
}

/// `POST /api/v1/app/token` with `{code, verifier, device?}` (no token): an
/// API token for the user who allowed the app, scoped to every section their
/// role may give a token. 400 for a used, expired or unknown code or a
/// verifier that does not match.
pub async fn exchange(
    State(state): State<AppState>,
    Json(exchange): Json<Exchange>,
) -> Result<(StatusCode, Json<AppToken>), JsonError> {
    exchange.validate()?;
    let refused = || AppError::bad_request("the sign-in code is invalid or expired");
    let user_id = app::redeem(&state, &exchange.code, &exchange.verifier)
        .await?
        .ok_or_else(refused)?;
    let db = state.db().await?;
    let user = database::admin::get_user(db, user_id)
        .await?
        .filter(|user| !user.is_disabled())
        .ok_or_else(refused)?;

    let label = match exchange.device.as_deref().map(str::trim) {
        Some(device) if !device.is_empty() => format!("iOS app ({device})"),
        _ => "iOS app".to_owned(),
    };
    let scopes: Vec<_> = offered_scopes(user.role).collect();
    let generated = token::generate();
    let expires_at = Utc::now() + TimeDelta::days(TOKEN_DAYS);
    let new = NewToken {
        user_id: user.id,
        label: &label,
        hash: &generated.hash,
        scopes: &scopes,
        expires_at: Some(expires_at),
    };
    api_token::create(db, &new).await?;
    let token = AppToken {
        token: generated.token,
        expires_at,
    };
    Ok((StatusCode::CREATED, Json(token)))
}

/// `DELETE /api/v1/token`: revokes the token this request is made with
/// (signing out).
pub async fn revoke_own(
    State(state): State<AppState>,
    caller: ApiCaller,
) -> Result<StatusCode, JsonError> {
    api_token::revoke(state.db().await?, caller.user.id, caller.token_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

//! `/admin/setup?token=...`: registers the first owner and their passkey.
//! Open only while `ADMIN_SETUP_TOKEN` is set, matches, and no admin user
//! exists; after the first owner is created it is closed for good.

use super::{Finish, NewAccount, label_or_default, message, signed_in};
use crate::{
    admin::{
        passkey::{self, NewPasskey, Purpose, Started},
        session,
    },
    config::{ENV, state::AppState},
    database,
    error::{AppError, HtmlError, JsonError},
    util::{html, security::secure_eq},
};
use askama::Template;
use axum::{
    Json,
    extract::{Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use uuid::Uuid;
use validator::Validate;
use webauthn_rs::prelude::{CreationChallengeResponse, RegisterPublicKeyCredential};

#[derive(Template)]
#[template(path = "admin/setup.html")]
pub struct Tmpl {
    pub token: String,
}

#[derive(Deserialize)]
pub struct Token {
    #[serde(default)]
    token: String,
}

/// The setup start request: the token and the owner's details.
#[derive(Deserialize)]
pub struct Start {
    #[serde(default)]
    token: String,
    #[serde(flatten)]
    account: NewAccount,
}

/// Whether setup is open for `token` (compared in constant time).
async fn is_open(state: &AppState, token: &str) -> Result<bool, AppError> {
    let Some(expected) = ENV.admin_setup_token.as_deref() else {
        return Ok(false);
    };
    if !secure_eq(token.as_bytes(), expected.as_bytes()) {
        return Ok(false);
    }
    Ok(!database::admin::any_user(state.db().await?).await?)
}

/// `GET /admin/setup?token=...`; a 404 page unless setup is open.
pub async fn page(
    State(state): State<AppState>,
    Query(Token { token }): Query<Token>,
) -> Result<Response, HtmlError> {
    if !is_open(&state, &token).await? {
        return Ok(closed());
    }
    Ok(html::render(Tmpl { token })?.into_response())
}

fn closed() -> Response {
    message::render(
        StatusCode::NOT_FOUND,
        "Setup is closed",
        "This link is invalid, or the admin area has already been set up.",
    )
}

/// `POST /admin/setup/start`: the options for `navigator.credentials.create`.
pub async fn start(
    State(state): State<AppState>,
    Json(body): Json<Start>,
) -> Result<Json<Started<CreationChallengeResponse>>, JsonError> {
    if !is_open(&state, &body.token).await? {
        return Err(AppError::not_found("setup is closed").into());
    }
    body.account.validate()?;

    let new = NewPasskey {
        purpose: Purpose::Setup,
        user_id: Uuid::new_v4(),
        display_name: &body.account.display_name,
        label: label_or_default(&body.account.label),
    };
    Ok(Json(passkey::start_registration(&state, new, &[]).await?))
}

/// `POST /admin/setup/finish`: creates the owner (unless one appeared in the
/// meantime) and signs them in.
pub async fn finish(
    State(state): State<AppState>,
    Json(body): Json<Finish<RegisterPublicKeyCredential>>,
) -> Result<Response, JsonError> {
    let (pending, passkey) =
        passkey::finish_registration(&state, &body.ceremony, &body.credential).await?;
    if pending.purpose != Purpose::Setup {
        return Err(AppError::bad_request("this is not a setup attempt").into());
    }

    let db = state.db().await?;
    let created = database::admin::create_first_owner(
        db,
        pending.user_id,
        &pending.display_name,
        &passkey,
        &pending.label,
    )
    .await?;
    if !created {
        return Err(AppError::conflict("the admin area has already been set up").into());
    }

    let user = database::admin::get_user(db, pending.user_id)
        .await?
        .ok_or_else(|| AppError::Other(anyhow::anyhow!("the new owner was not found")))?;
    let cookie = session::start(&state, &user).await?;
    Ok(signed_in(cookie, "/admin"))
}

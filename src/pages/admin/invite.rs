//! `/admin/invite/{token}`: a co-writer opens the owner's one-time invite and
//! registers an account and its first passkey with the invite's role.

use super::{Finish, NewAccount, label_or_default, message, signed_in};
use crate::{
    admin::{
        invite::{self, Invite},
        passkey::{self, NewPasskey, Purpose, Started},
        session,
    },
    config::state::AppState,
    database,
    error::{AppError, HtmlError, JsonError},
    util::html,
};
use askama::Template;
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use uuid::Uuid;
use validator::Validate;
use webauthn_rs::prelude::{CreationChallengeResponse, RegisterPublicKeyCredential};

#[derive(Template)]
#[template(path = "admin/invite.html")]
pub struct Tmpl {
    /// Base path of the invite's passkey endpoints.
    pub action: String,
    pub invite: Invite,
}

fn unknown() -> AppError {
    AppError::not_found("this invite is invalid, used or expired")
}

/// `GET /admin/invite/{token}`; a 404 page unless the invite is usable.
pub async fn page(
    State(state): State<AppState>,
    Path(token): Path<String>,
) -> Result<Response, HtmlError> {
    let Some(invite) = invite::peek(&state, &token).await? else {
        return Ok(message::render(
            StatusCode::NOT_FOUND,
            "Invite not found",
            "This invite is invalid, has already been used, or has expired. Ask for a new one.",
        ));
    };
    let action = format!("/admin/invite/{token}");
    Ok(html::render(Tmpl { action, invite })?.into_response())
}

/// `POST /admin/invite/{token}/start`: the options for `navigator.credentials.create`.
pub async fn start(
    State(state): State<AppState>,
    Path(token): Path<String>,
    Json(account): Json<NewAccount>,
) -> Result<Json<Started<CreationChallengeResponse>>, JsonError> {
    invite::peek(&state, &token).await?.ok_or_else(unknown)?;
    account.validate()?;

    let new = NewPasskey {
        purpose: Purpose::Invite(token),
        user_id: Uuid::new_v4(),
        display_name: &account.display_name,
        label: label_or_default(&account.label),
    };
    Ok(Json(passkey::start_registration(&state, new, &[]).await?))
}

/// `POST /admin/invite/{token}/finish`: uses up the invite, creates the user
/// with its role and signs them in.
pub async fn finish(
    State(state): State<AppState>,
    Path(token): Path<String>,
    Json(body): Json<Finish<RegisterPublicKeyCredential>>,
) -> Result<Response, JsonError> {
    let (pending, passkey) =
        passkey::finish_registration(&state, &body.ceremony, &body.credential).await?;
    if pending.purpose != Purpose::Invite(token.clone()) {
        return Err(AppError::bad_request("this registration is not for this invite").into());
    }
    let invite = invite::take(&state, &token).await?.ok_or_else(unknown)?;

    let db = state.db().await?;
    database::admin::create_user(
        db,
        pending.user_id,
        &pending.display_name,
        invite.role,
        &passkey,
        &pending.label,
    )
    .await?;
    let user = database::admin::get_user(db, pending.user_id)
        .await?
        .ok_or_else(|| AppError::Other(anyhow::anyhow!("the new user was not found")))?;
    let cookie = session::start(&state, &user).await?;
    Ok(signed_in(cookie, "/admin"))
}

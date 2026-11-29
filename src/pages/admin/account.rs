//! `/admin/account`: the signed-in user's passkeys. They can add more, rename
//! them, and remove any but the last one.

use super::{Finish, PasskeyLabel, Shell, Tab, label_or_default};
use crate::{
    admin::{
        passkey::{self, NewPasskey, Purpose, Started},
        session::AdminSession,
    },
    config::state::AppState,
    database::{self, admin::Removal},
    error::{AppError, HtmlError, JsonError},
    model::admin::PasskeySummary,
};
use askama::Template;
use axum::{
    Form, Json,
    extract::{Path, State},
    http::StatusCode,
    response::{Html, IntoResponse, Redirect, Response},
};
use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use validator::Validate;
use webauthn_rs::prelude::{CreationChallengeResponse, RegisterPublicKeyCredential};

const PAGE: &str = "/admin/account";

#[derive(Template)]
#[template(path = "admin/account.html")]
pub struct Tmpl {
    pub shell: Shell,
    pub passkeys: Vec<PasskeySummary>,
    pub error: Option<&'static str>,
}

impl Tmpl {
    /// The latest sign-in with any of the user's passkeys.
    pub fn last_sign_in(&self) -> Option<DateTime<Utc>> {
        self.passkeys.iter().filter_map(|p| p.last_used_at).max()
    }
}

/// Renders the page, with `error` (and its `status`) when an action failed.
async fn render(
    state: &AppState,
    session: &AdminSession,
    status: StatusCode,
    error: Option<&'static str>,
) -> Result<Response, HtmlError> {
    let passkeys = database::admin::list_passkeys(state.db().await?, session.user.id).await?;
    let html = Tmpl {
        shell: Shell::new(session, Tab::Account),
        passkeys,
        error,
    }
    .render()?;
    Ok((status, Html(html)).into_response())
}

/// `GET /admin/account`
pub async fn page(
    State(state): State<AppState>,
    session: AdminSession,
) -> Result<Response, HtmlError> {
    render(&state, &session, StatusCode::OK, None).await
}

/// `POST /admin/account/passkeys/start`: the options for
/// `navigator.credentials.create`, excluding the user's current passkeys.
pub async fn start(
    State(state): State<AppState>,
    session: AdminSession,
    Json(body): Json<PasskeyLabel>,
) -> Result<Json<Started<CreationChallengeResponse>>, JsonError> {
    body.validate()?;
    let existing = database::admin::credentials(state.db().await?, session.user.id).await?;
    let new = NewPasskey {
        purpose: Purpose::AddPasskey,
        user_id: session.user.id,
        display_name: &session.user.display_name,
        label: label_or_default(&body.label),
    };
    Ok(Json(
        passkey::start_registration(&state, new, &existing).await?,
    ))
}

/// `POST /admin/account/passkeys/finish`: stores the new passkey.
pub async fn finish(
    State(state): State<AppState>,
    session: AdminSession,
    Json(body): Json<Finish<RegisterPublicKeyCredential>>,
) -> Result<Json<Value>, JsonError> {
    let (pending, passkey) =
        passkey::finish_registration(&state, &body.ceremony, &body.credential).await?;
    if pending.purpose != Purpose::AddPasskey || pending.user_id != session.user.id {
        return Err(AppError::bad_request("this registration is not for your account").into());
    }
    database::admin::add_passkey(state.db().await?, session.user.id, &passkey, &pending.label)
        .await?;
    Ok(Json(json!({ "redirect": PAGE })))
}

/// `POST /admin/account/passkeys/{id}/rename`
pub async fn rename(
    State(state): State<AppState>,
    session: AdminSession,
    Path(id): Path<i32>,
    Form(form): Form<PasskeyLabel>,
) -> Result<Response, HtmlError> {
    if form.validate().is_err() {
        let error = Some("Keep the passkey name under 100 characters.");
        return render(&state, &session, StatusCode::BAD_REQUEST, error).await;
    }
    let label = label_or_default(&form.label);
    if !database::admin::rename_passkey(state.db().await?, session.user.id, id, label).await? {
        return Err(AppError::not_found("no such passkey").into());
    }
    Ok(Redirect::to(PAGE).into_response())
}

/// `POST /admin/account/passkeys/{id}/delete`; refused for the last passkey.
pub async fn remove(
    State(state): State<AppState>,
    session: AdminSession,
    Path(id): Path<i32>,
) -> Result<Response, HtmlError> {
    match database::admin::remove_passkey(state.db().await?, session.user.id, id).await? {
        Removal::Removed => Ok(Redirect::to(PAGE).into_response()),
        Removal::NotFound => Err(AppError::not_found("no such passkey").into()),
        Removal::LastPasskey => {
            let error = Some("You cannot remove your only passkey. Add another one first.");
            render(&state, &session, StatusCode::CONFLICT, error).await
        }
    }
}

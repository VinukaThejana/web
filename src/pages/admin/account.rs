//! `/admin/account`: the signed-in user's passkeys and API tokens. They can
//! add passkeys, rename them, and remove any but the last one; and create
//! tokens (shown once) and revoke them.

use super::{Finish, PasskeyLabel, Shell, Tab, label_or_default, trimmed};
use crate::{
    admin::{
        passkey::{self, NewPasskey, Purpose, Started},
        session::AdminSession,
        token,
    },
    config::state::AppState,
    database::{
        self,
        admin::Removal,
        api_token::{self, NewToken},
    },
    error::{AppError, HtmlError, JsonError},
    model::admin::{ApiTokenSummary, PasskeySummary, Role, Section},
};
use askama::Template;
use axum::{
    Form, Json,
    extract::{Path, State},
    http::StatusCode,
    response::{Html, IntoResponse, Redirect, Response},
};
use chrono::{DateTime, TimeDelta, Utc};
use serde::Deserialize;
use serde_json::{Value, json};
use validator::Validate;
use webauthn_rs::prelude::{CreationChallengeResponse, RegisterPublicKeyCredential};

const PAGE: &str = "/admin/account";

#[derive(Template)]
#[template(path = "admin/account.html")]
pub struct Tmpl {
    pub shell: Shell,
    pub passkeys: Vec<PasskeySummary>,
    pub tokens: Vec<ApiTokenSummary>,
    /// The sections the user may scope a new token to.
    pub scopes: Vec<Section>,
    pub outcome: Outcome,
}

/// What the page reports after an action.
#[derive(Debug, Default)]
pub struct Outcome {
    /// A passkey action failed.
    pub error: Option<&'static str>,
    /// Creating a token failed.
    pub token_error: Option<&'static str>,
    /// A token was just created: the only time it is shown.
    pub created: Option<String>,
}

impl Outcome {
    fn error(error: &'static str) -> Self {
        Self {
            error: Some(error),
            ..Self::default()
        }
    }

    fn token_error(error: &'static str) -> Self {
        Self {
            token_error: Some(error),
            ..Self::default()
        }
    }
}

impl Tmpl {
    /// The latest sign-in with any of the user's passkeys.
    pub fn last_sign_in(&self) -> Option<DateTime<Utc>> {
        self.passkeys.iter().filter_map(|p| p.last_used_at).max()
    }
}

/// Renders the page with `status` and what the last action had to report.
async fn render(
    state: &AppState,
    session: &AdminSession,
    status: StatusCode,
    outcome: Outcome,
) -> Result<Response, HtmlError> {
    let db = state.db().await?;
    let passkeys = database::admin::list_passkeys(db, session.user.id).await?;
    let tokens = api_token::list(db, session.user.id).await?;
    let html = Tmpl {
        shell: Shell::new(session, Tab::Account),
        passkeys,
        tokens,
        scopes: offered_scopes(session.user.role).collect(),
        outcome,
    }
    .render()?;
    Ok((status, Html(html)).into_response())
}

/// `GET /admin/account`
pub async fn page(
    State(state): State<AppState>,
    session: AdminSession,
) -> Result<Response, HtmlError> {
    render(&state, &session, StatusCode::OK, Outcome::default()).await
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
        let outcome = Outcome::error("Keep the passkey name under 100 characters.");
        return render(&state, &session, StatusCode::BAD_REQUEST, outcome).await;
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
            let outcome =
                Outcome::error("You cannot remove your only passkey. Add another one first.");
            render(&state, &session, StatusCode::CONFLICT, outcome).await
        }
    }
}

/// The sections a token of a `role` user may be scoped to.
pub(crate) fn offered_scopes(role: Role) -> impl Iterator<Item = Section> {
    Section::token_scopes().filter(move |&s| role.can(s))
}

/// How long a new token lasts.
#[derive(Debug, Clone, Copy, Deserialize)]
pub enum Lifetime {
    #[serde(rename = "30d")]
    Month,
    #[serde(rename = "90d")]
    Quarter,
    #[serde(rename = "1y")]
    Year,
    #[serde(rename = "never")]
    Never,
}

impl Lifetime {
    /// When a token created at `now` expires; `None` for never.
    fn expires_at(self, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
        let days = match self {
            Self::Month => 30,
            Self::Quarter => 90,
            Self::Year => 365,
            Self::Never => return None,
        };
        Some(now + TimeDelta::days(days))
    }
}

/// The new-token form. `scopes` repeats, once per checked section, hence
/// `axum_extra`'s `Form`.
#[derive(Debug, Deserialize, Validate)]
pub struct NewTokenForm {
    #[serde(default, deserialize_with = "trimmed")]
    #[validate(length(max = 100, message = "keep the token name under 100 characters"))]
    pub label: String,
    #[serde(default)]
    pub scopes: Vec<String>,
    pub lifetime: Lifetime,
}

impl NewTokenForm {
    /// The chosen sections, in [`Section::ALL`] order; `None` if any of them
    /// is not one `role` may scope a token to.
    fn sections(&self, role: Role) -> Option<Vec<Section>> {
        let chosen = self
            .scopes
            .iter()
            .map(|name| Section::from_name(name).filter(|&s| offered_scopes(role).any(|o| o == s)))
            .collect::<Option<Vec<_>>>()?;
        Some(
            offered_scopes(role)
                .filter(|s| chosen.contains(s))
                .collect(),
        )
    }
}

/// `POST /admin/account/tokens`: creates a token and shows it, once.
pub async fn create_token(
    State(state): State<AppState>,
    session: AdminSession,
    axum_extra::extract::Form(form): axum_extra::extract::Form<NewTokenForm>,
) -> Result<Response, HtmlError> {
    let refuse = |message| {
        render(
            &state,
            &session,
            StatusCode::BAD_REQUEST,
            Outcome::token_error(message),
        )
    };
    if form.validate().is_err() {
        return refuse("Keep the token name under 100 characters.").await;
    }
    let scopes = match form.sections(session.user.role) {
        Some(scopes) if !scopes.is_empty() => scopes,
        Some(_) => return refuse("Choose at least one section for the token.").await,
        None => return refuse("Choose only sections your role can use.").await,
    };

    let generated = token::generate();
    let label = if form.label.is_empty() {
        "API token"
    } else {
        &form.label
    };
    let new = NewToken {
        user_id: session.user.id,
        label,
        hash: &generated.hash,
        scopes: &scopes,
        expires_at: form.lifetime.expires_at(Utc::now()),
    };
    api_token::create(state.db().await?, &new).await?;

    let outcome = Outcome {
        created: Some(generated.token),
        ..Outcome::default()
    };
    render(&state, &session, StatusCode::CREATED, outcome).await
}

/// `POST /admin/account/tokens/{id}/revoke`: the token stops working at once.
pub async fn revoke_token(
    State(state): State<AppState>,
    session: AdminSession,
    Path(id): Path<i32>,
) -> Result<Response, HtmlError> {
    if !api_token::revoke(state.db().await?, session.user.id, id).await? {
        return Err(AppError::not_found("no such token").into());
    }
    Ok(Redirect::to(PAGE).into_response())
}

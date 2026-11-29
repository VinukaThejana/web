//! `/admin/users` (owners): the admin users, disabling and re-enabling them,
//! and one-time invites for new ones.

use super::{Shell, Tab};
use crate::{
    admin::{
        invite::{self, Pending},
        session::{self, OwnerSession},
    },
    config::{ENV, state::AppState},
    database,
    error::{AppError, HtmlError},
    model::admin::{AdminUser, Role},
};
use askama::Template;
use axum::{
    Form,
    extract::{Path, State},
    http::StatusCode,
    response::{Html, IntoResponse, Redirect, Response},
};
use serde::Deserialize;
use uuid::Uuid;

const PAGE: &str = "/admin/users";

#[derive(Template)]
#[template(path = "admin/users.html")]
pub struct Tmpl {
    pub shell: Shell,
    pub me: Uuid,
    pub users: Vec<AdminUser>,
    pub invites: Vec<Pending>,
    /// Invite links are `{origin}/admin/invite/{token}`.
    pub origin: String,
    pub error: Option<&'static str>,
}

impl Tmpl {
    /// How many users have `role`.
    pub fn with_role(&self, role: Role) -> usize {
        self.users.iter().filter(|u| u.role == role).count()
    }

    /// How many users are disabled.
    pub fn disabled(&self) -> usize {
        self.users.iter().filter(|u| u.is_disabled()).count()
    }
}

/// Renders the page, with `error` (and its `status`) when an action failed.
async fn render(
    state: &AppState,
    owner: &OwnerSession,
    status: StatusCode,
    error: Option<&'static str>,
) -> Result<Response, HtmlError> {
    let users = database::admin::list_users(state.db().await?).await?;
    let invites = invite::pending(state).await?;
    let origin = ENV
        .origin()
        .map(|url| url.origin().ascii_serialization())
        .unwrap_or_default();
    let html = Tmpl {
        shell: Shell::new(&owner.0, Tab::People),
        me: owner.0.user.id,
        users,
        invites,
        origin,
        error,
    }
    .render()?;
    Ok((status, Html(html)).into_response())
}

/// `GET /admin/users`
pub async fn page(
    State(state): State<AppState>,
    owner: OwnerSession,
) -> Result<Response, HtmlError> {
    render(&state, &owner, StatusCode::OK, None).await
}

#[derive(Deserialize)]
pub struct NewInvite {
    role: Role,
}

/// `POST /admin/users/invites`: creates an invite, listed on the page.
pub async fn create_invite(
    State(state): State<AppState>,
    _owner: OwnerSession,
    Form(form): Form<NewInvite>,
) -> Result<Redirect, HtmlError> {
    invite::create(&state, form.role).await?;
    Ok(Redirect::to(PAGE))
}

/// `POST /admin/users/invites/{token}/revoke`
pub async fn revoke_invite(
    State(state): State<AppState>,
    _owner: OwnerSession,
    Path(token): Path<String>,
) -> Result<Redirect, HtmlError> {
    invite::revoke(&state, &token).await?;
    Ok(Redirect::to(PAGE))
}

/// `POST /admin/users/{id}/disable`: disables the user and ends their
/// sessions. Owners cannot disable themselves, so one always remains.
pub async fn disable(
    State(state): State<AppState>,
    owner: OwnerSession,
    Path(id): Path<Uuid>,
) -> Result<Response, HtmlError> {
    if id == owner.0.user.id {
        let error = Some("You cannot disable your own account.");
        return render(&state, &owner, StatusCode::BAD_REQUEST, error).await;
    }
    set_disabled(&state, id, true).await?;
    session::end_all(&state, id).await?;
    Ok(Redirect::to(PAGE).into_response())
}

/// `POST /admin/users/{id}/enable`
pub async fn enable(
    State(state): State<AppState>,
    _owner: OwnerSession,
    Path(id): Path<Uuid>,
) -> Result<Redirect, HtmlError> {
    set_disabled(&state, id, false).await?;
    Ok(Redirect::to(PAGE))
}

async fn set_disabled(state: &AppState, id: Uuid, disabled: bool) -> Result<(), AppError> {
    if database::admin::set_disabled(state.db().await?, id, disabled).await? {
        Ok(())
    } else {
        Err(AppError::not_found("no such user"))
    }
}

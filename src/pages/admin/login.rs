//! `/admin/login`: one-tap sign-in with a discoverable passkey, and logout.

use super::{Finish, signed_in};
use crate::{
    admin::{
        passkey::{self, Started},
        session::{self, AdminSession, LOGIN_PATH, REMOVAL_COOKIE, safe_next},
    },
    config::state::AppState,
    error::{HtmlError, JsonError},
    util::html,
};
use askama::Template;
use axum::{
    Json,
    extract::{Query, State},
    http::header,
    response::{IntoResponse, Redirect, Response},
};
use serde::Deserialize;
use webauthn_rs::prelude::{PublicKeyCredential, RequestChallengeResponse};

/// Where to go after signing in when no (valid) `next` was given.
const HOME: &str = "/admin";

#[derive(Template)]
#[template(path = "admin/login.html")]
pub struct Tmpl {
    pub next: String,
}

/// `?next=` (on the page) or `{"next": ...}` (in the start request).
#[derive(Deserialize)]
pub struct Next {
    next: Option<String>,
}

impl Next {
    fn local(self) -> Option<String> {
        self.next.filter(|next| safe_next(next).is_some())
    }
}

/// `GET /admin/login?next=/admin/users`
pub async fn page(Query(next): Query<Next>) -> Result<impl IntoResponse, HtmlError> {
    html::render(Tmpl {
        next: next.local().unwrap_or_else(|| HOME.to_owned()),
    })
}

/// `POST /admin/login/start`: the options for `navigator.credentials.get`.
pub async fn start(
    State(state): State<AppState>,
    Json(next): Json<Next>,
) -> Result<Json<Started<RequestChallengeResponse>>, JsonError> {
    Ok(Json(passkey::start_login(&state, next.local()).await?))
}

/// `POST /admin/login/finish`: verifies the passkey and starts a session.
pub async fn finish(
    State(state): State<AppState>,
    Json(body): Json<Finish<PublicKeyCredential>>,
) -> Result<Response, JsonError> {
    let (user, next) = passkey::finish_login(&state, &body.ceremony, &body.credential).await?;
    let cookie = session::start(&state, &user).await?;
    Ok(signed_in(cookie, next.as_deref().unwrap_or(HOME)))
}

/// `POST /admin/logout`: ends the session and clears its cookie.
pub async fn logout(
    State(state): State<AppState>,
    session: AdminSession,
) -> Result<Response, HtmlError> {
    session::end(&state, &session).await?;
    Ok((
        [(header::SET_COOKIE, REMOVAL_COOKIE)],
        Redirect::to(LOGIN_PATH),
    )
        .into_response())
}

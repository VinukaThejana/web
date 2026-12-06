//! `/admin/app/authorize`: where the iOS app signs in (see `crate::admin::app`).
//! Signed-out visitors go through the passkey login first, which brings them
//! back here; the page then asks the user to allow the app, and allowing it
//! redirects to the app with a one-time code.

use super::{Shell, Tab};
use crate::{
    admin::{app, session::AdminSession},
    config::state::AppState,
    error::{AppError, HtmlError},
    util::html,
};
use askama::Template;
use axum::{
    Form,
    extract::{Query, State},
    response::{IntoResponse, Redirect},
};
use serde::Deserialize;

/// What the app sends, on the page's address and again in its form.
#[derive(Debug, Deserialize)]
pub struct Request {
    /// The PKCE S256 challenge of the app's verifier.
    pub challenge: String,
    /// The app's random value, handed back with the code so the app knows
    /// the answer is to its own request.
    pub state: String,
}

impl Request {
    /// 400 unless both values have the shape the app makes them in.
    fn check(&self) -> Result<(), AppError> {
        if app::is_challenge(&self.challenge) && app::is_challenge(&self.state) {
            Ok(())
        } else {
            Err(AppError::bad_request(
                "this sign-in link is malformed: start again from the app",
            ))
        }
    }
}

#[derive(Template)]
#[template(path = "admin/app-authorize.html")]
pub struct Tmpl {
    pub shell: Shell,
    pub request: Request,
}

/// `GET /admin/app/authorize?challenge=&state=`: asks to allow the app.
pub async fn page(
    session: AdminSession,
    Query(request): Query<Request>,
) -> Result<impl IntoResponse, HtmlError> {
    request.check()?;
    html::render(Tmpl {
        shell: Shell::new(&session, Tab::Account),
        request,
    })
}

/// `POST /admin/app/authorize`: issues a code for the signed-in user and
/// sends it to the app (303 to [`app::CALLBACK`]).
pub async fn allow(
    State(state): State<AppState>,
    session: AdminSession,
    Form(request): Form<Request>,
) -> Result<Redirect, HtmlError> {
    request.check()?;
    let code = app::issue_code(&state, session.user.id, &request.challenge).await?;
    // Both values are base64url, so they need no escaping in the query.
    Ok(Redirect::to(&format!(
        "{}?code={code}&state={}",
        app::CALLBACK,
        request.state
    )))
}

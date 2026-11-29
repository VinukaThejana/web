//! `/admin/secrets`: creates one-time secret links. The page encrypts in the
//! browser (`public/assets/js/secret.js`) and posts only ciphertext to
//! `POST /api/secrets` (`handler::secret`); see `crate::secret`.

use super::{Shell, Tab};
use crate::{admin::session::SecretsSession, error::HtmlError, util::html};
use askama::Template;
use axum::response::Html;

#[derive(Template)]
#[template(path = "admin/secrets.html")]
pub struct Tmpl {
    pub shell: Shell,
}

/// `GET /admin/secrets`
pub async fn page(SecretsSession(session): SecretsSession) -> Result<Html<String>, HtmlError> {
    html::render(Tmpl {
        shell: Shell::new(&session, Tab::Secrets),
    })
}

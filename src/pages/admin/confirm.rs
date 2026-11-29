//! The confirm step before deleting something (a post, a link, a project, an
//! experience entry, a file): a page that shows the record, explains what goes
//! and posts to the delete route.

use super::Shell;
use crate::error::HtmlError;
use askama::Template;
use axum::response::{Html, IntoResponse, Response};

/// The record about to be deleted, as the confirm panel shows it.
pub struct Subject {
    /// The kind's roundel mark: P post, L link, # project (project lists number
    /// their roundels by position instead), E experience entry, F file.
    pub mark: &'static str,
    /// Its title, key or path.
    pub name: String,
    /// A second line: the slug, the target, the company.
    pub detail: String,
    /// Show `name` and `detail` in the code face (keys, slugs, URLs, paths).
    pub mono: bool,
    /// A post's state; `None` for other kinds.
    pub published: Option<bool>,
}

#[derive(Template)]
#[template(path = "admin/confirm.html")]
pub struct Tmpl {
    pub shell: Shell,
    pub title: &'static str,
    pub subject: Subject,
    pub message: String,
    /// Where the confirm form posts.
    pub action: String,
    /// Sent as the form field `key` when the route needs it (asset keys
    /// contain `/`, so they are not in the path).
    pub key: Option<String>,
    /// Where "Cancel" goes.
    pub cancel: String,
}

/// Renders the confirm page.
pub fn render(tmpl: Tmpl) -> Result<Response, HtmlError> {
    Ok(Html(tmpl.render()?).into_response())
}

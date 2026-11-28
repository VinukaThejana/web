//! A short standalone admin page for outcomes that have no page of their own:
//! refused access, unknown invites, a closed setup.

use crate::error::render_or_fallback;
use askama::Template;
use axum::{
    http::StatusCode,
    response::{Html, IntoResponse, Response},
};

#[derive(Template)]
#[template(path = "admin/message.html")]
pub struct Tmpl<'a> {
    pub title: &'a str,
    pub message: &'a str,
}

/// The message page with `status`.
pub fn render(status: StatusCode, title: &str, message: &str) -> Response {
    (status, Html(render_or_fallback(&Tmpl { title, message }))).into_response()
}

/// 403 for a signed-in user whose role may not open the page.
pub fn forbidden() -> Response {
    render(
        StatusCode::FORBIDDEN,
        "Not allowed",
        "Your role does not have access to this page.",
    )
}

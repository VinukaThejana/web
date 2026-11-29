use crate::error::render_or_fallback;
use askama::Template;
use axum::{
    http::StatusCode,
    response::{Html, IntoResponse},
};

#[derive(Debug, Template, Default)]
#[template(path = "status/404.html")]
pub struct Tmpl {}

/// The fallback for unknown routes: the 404 page with status 404.
pub async fn render() -> impl IntoResponse {
    (
        StatusCode::NOT_FOUND,
        Html(render_or_fallback(&Tmpl::default())),
    )
}

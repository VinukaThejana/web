use crate::error::HtmlError;
use askama::Template;
use axum::response::Html;

/// Renders an Askama template into an HTML response.
pub fn render<T: Template>(template: T) -> Result<Html<String>, HtmlError> {
    Ok(Html(template.render()?))
}

use crate::{error::HtmlError, util::html};
use askama::Template;
use axum::response::Html;

#[derive(Debug, Default, Template)]
#[template(path = "posts/delete.html")]
pub struct Tmpl {
    pub active: &'static str,
}

pub async fn render() -> Result<Html<String>, HtmlError> {
    html::render(Tmpl::default())
}

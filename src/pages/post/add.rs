use crate::{error::HtmlError, util::html};
use askama::Template;
use axum::response::Html;

#[derive(Debug, Default, Template)]
#[template(path = "posts/add.html")]
pub struct Tmpl {}

pub async fn render() -> Result<Html<String>, HtmlError> {
    html::render(Tmpl::default())
}

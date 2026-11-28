use crate::{error::HtmlError, util::html};
use askama::Template;
use axum::response::Html;

#[derive(Debug, Template)]
#[template(path = "upload/cdn.html")]
pub struct Tmpl {
    pub active: &'static str,
}

impl Default for Tmpl {
    fn default() -> Self {
        Self { active: "cdn" }
    }
}

pub async fn render() -> Result<Html<String>, HtmlError> {
    html::render(Tmpl::default())
}

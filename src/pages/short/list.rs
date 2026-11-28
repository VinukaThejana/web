use crate::{config::state::AppState, database, error::HtmlError, model::short::Link, util::html};
use askama::Template;
use axum::{extract::State, response::IntoResponse};

#[derive(Default, Template)]
#[template(path = "short/list.html")]
pub struct Tmpl {
    pub active: &'static str,
    pub links: Vec<Link>,
}
impl Tmpl {
    pub fn new(links: Vec<Link>) -> Self {
        Self {
            active: "list",
            links,
        }
    }
}

pub async fn render(State(state): State<AppState>) -> Result<impl IntoResponse, HtmlError> {
    let links = database::short::list(state.db().await?, "")
        .await?
        .into_iter()
        .map(Link::from)
        .collect();

    html::render(Tmpl::new(links))
}

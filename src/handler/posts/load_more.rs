use crate::{config::state::AppState, database, error::HtmlError, model::post::Post, util::html};
use askama::Template;
use axum::{Form, extract::State, response::IntoResponse};
use serde::{Deserialize, Serialize};
use std::num::NonZeroU64;

#[derive(Default, Debug, Template)]
#[template(path = "components/article/load-more.html")]
pub struct LoadMore {
    pub posts: Vec<Post>,
    pub next_page: u64,
    pub has_more: bool,
}

#[derive(Serialize, Deserialize)]
pub struct Payload {
    pub page: u64,
}

/// Home page "load more" fragment: page `page` (1-based) of the posts after
/// the ones the home page shows, newest first. Page 0 falls back to page 1.
pub async fn run(
    State(state): State<AppState>,
    Form(payload): Form<Payload>,
) -> Result<impl IntoResponse, HtmlError> {
    let page = NonZeroU64::new(payload.page).unwrap_or(NonZeroU64::MIN);

    let rows = async { database::post::get_by_page(state.db().await?, page, true).await };
    let (posts, has_more) = match rows.await {
        Ok(page) => (page.posts, page.has_more),
        Err(e) => {
            log::error!("load more failed: {}", e);
            (Vec::new(), false)
        }
    };

    html::render(LoadMore {
        posts: posts.into_iter().map(Post::from).collect(),
        next_page: page.get().saturating_add(1),
        has_more,
    })
}

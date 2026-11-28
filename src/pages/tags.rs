use crate::{
    cache,
    config::state::AppState,
    database,
    error::{AppError, HtmlError},
    model::post::Post,
    util::{html, verify},
};
use askama::Template;
use axum::{
    extract::{Path, State},
    response::IntoResponse,
};

#[derive(Debug, Default, Template)]
#[template(path = "tags.html")]
pub struct Tmpl {
    /// Lowercase.
    pub tag: String,
    pub posts: Vec<Post>,
}

/// `GET /tags/{tag}`: every post tagged `tag` (whole tag, any case), newest
/// first. An invalid tag or one without posts is a 404 and is not cached.
pub async fn render(
    Path(tag): Path<String>,
    State(state): State<AppState>,
) -> Result<impl IntoResponse, HtmlError> {
    if verify::tag(&tag).is_err() {
        return Err(AppError::not_found(format!("invalid tag {:?}", tag)).into());
    }
    let tag = tag.to_lowercase();

    let posts: Vec<Post> = cache::fetch(&state, &cache::post::tag(&tag), || async {
        let rows = database::post::get_by_tag(state.db().await?, &tag).await?;
        if rows.is_empty() {
            return Err(AppError::not_found(format!("no posts tagged {:?}", tag)));
        }
        Ok(rows.into_iter().map(Post::from).collect())
    })
    .await?;

    html::render(Tmpl { tag, posts })
}

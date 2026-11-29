use crate::{
    cache,
    config::state::AppState,
    database,
    error::HtmlError,
    model::post::Post,
    util::{POST_LIMIT, SOCIALS, cache_control, html, icon},
};
use askama::Template;
use axum::{
    extract::State,
    response::{IntoResponse, Response},
};

pub struct Social<'a> {
    pub name: &'a str,
    pub url: &'a str,
    pub icon: &'a icon::Icon,
}

impl Social<'static> {
    /// `key` must exist in [`SOCIALS`].
    fn new(name: &'static str, key: &str, icon: &'static icon::Icon) -> Self {
        Self {
            name,
            url: SOCIALS.get(key).unwrap(),
            icon,
        }
    }
}

#[derive(Template)]
#[template(path = "index.html")]
pub struct Tmpl {
    pub socials: Vec<Social<'static>>,
    pub posts: Vec<Post>,
    pub has_more: bool,
}

impl Tmpl {
    /// `posts` are the newest posts, up to [`POST_LIMIT`] `+ 1`: the page shows
    /// [`POST_LIMIT`] of them, and an extra one means "See more" has something to load.
    pub fn new(mut posts: Vec<Post>) -> Self {
        let has_more = posts.len() > POST_LIMIT;
        posts.truncate(POST_LIMIT);
        Self {
            socials: vec![
                Social::new("GitHub", "git", &icon::GITHUB),
                Social::new("LinkedIn", "in", &icon::LINKEDIN),
                Social::new("X", "x", &icon::X_TWITTER),
                Social::new("Threads", "threads", &icon::THREADS),
                Social::new("Facebook", "fb", &icon::FACEBOOK),
                Social::new("Instagram", "ig", &icon::INSTAGRAM),
                Social::new("Substack", "substack", &icon::SUBSTACK),
            ],
            has_more,
            posts,
        }
    }
}

/// `GET /`. A database failure degrades to an empty post list, which is kept
/// out of Redis and the edge cache.
pub async fn render(State(state): State<AppState>) -> Result<Response, HtmlError> {
    let posts = cache::fetch(&state, cache::post::HOME, || async {
        let rows = database::post::get(state.db().await?).await?;
        Ok(rows.into_iter().map(Post::from).collect())
    })
    .await
    .inspect_err(|e| log::error!("home page rendered without posts: {:#}", e));

    let degraded = posts.is_err();
    let mut response = html::render(Tmpl::new(posts.unwrap_or_default()))?.into_response();
    if degraded {
        cache_control::set_no_store(&mut response);
    }
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn posts(n: usize) -> Vec<Post> {
        std::iter::repeat_with(Post::default).take(n).collect()
    }

    /// "See more" only shows when the query returned more than a page.
    #[test]
    fn see_more_needs_an_extra_post() {
        let exact = Tmpl::new(posts(POST_LIMIT));
        assert!(!exact.has_more);
        assert_eq!(exact.posts.len(), POST_LIMIT);

        let more = Tmpl::new(posts(POST_LIMIT + 1));
        assert!(more.has_more);
        assert_eq!(more.posts.len(), POST_LIMIT);
    }
}

use crate::{
    cache,
    config::state::AppState,
    database,
    error::AppError,
    model::post::{FeedPost, SitemapPost},
    util::POST_LIMIT,
};

/// Cache entry name for a single post.
pub fn slug(slug: &str) -> String {
    format!("post:{}", slug)
}

/// Cache entry name for the latest posts shown on the home page
/// ([`POST_LIMIT`] `+ 1` of them, see [`database::post::get`]).
pub const HOME: &str = "home_posts";

/// Cache entry name for the total number of posts.
pub const TOTAL: &str = "blog:sum";

/// Cache entry name for one page of `/blog/{page}`.
pub fn page(page: u64) -> String {
    format!("blog:{}", page)
}

/// Cache entry name for the post list used by the sitemap.
pub const SITEMAP: &str = "blog:sitemap";

/// Cache entry name for the posts in the Atom feed.
pub const FEED: &str = "blog:feed";

/// Number of posts in the Atom feed.
pub const FEED_LIMIT: i64 = 20;

/// Cache entry name for the posts tagged `tag` (lowercase).
pub fn tag(tag: &str) -> String {
    format!("tag:{}", tag)
}

/// Total number of posts.
pub async fn total_posts(state: &AppState) -> Result<u64, AppError> {
    cache::fetch(state, TOTAL, || async {
        Ok(database::post::get_total_posts(state.db().await?).await?)
    })
    .await
}

/// Number of `/blog/{page}` pages, derived from [`total_posts`].
pub async fn total_pages(state: &AppState) -> Result<u64, AppError> {
    Ok(total_posts(state).await?.div_ceil(POST_LIMIT as u64))
}

/// Every post's slug, tags and last change, newest first.
pub async fn sitemap(state: &AppState) -> Result<Vec<SitemapPost>, AppError> {
    cache::fetch(state, SITEMAP, || async {
        Ok(database::post::get_sitemap(state.db().await?).await?)
    })
    .await
}

/// The latest [`FEED_LIMIT`] posts, newest first.
pub async fn feed(state: &AppState) -> Result<Vec<FeedPost>, AppError> {
    cache::fetch(state, FEED, || async {
        Ok(database::post::get_feed(state.db().await?, FEED_LIMIT).await?)
    })
    .await
}

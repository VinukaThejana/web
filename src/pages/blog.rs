use crate::{
    cache,
    config::state::AppState,
    database,
    error::{AppError, HtmlError},
    model::post::Post,
    util::html,
};
use askama::Template;
use axum::{
    extract::{Path, State, rejection::PathRejection},
    response::{IntoResponse, Redirect},
};
use std::num::{NonZeroU32, NonZeroU64};

#[derive(Debug, Default, Template)]
#[template(path = "blog-static.html")]
pub struct Tmpl {
    pub page: u64,
    pub total_pages: u64,
    pub posts: Vec<Post>,
}

/// `GET /blog/{page}`, newest posts first. A page that is not a positive
/// integer, is past the last page, or is empty is a 404; none is cached.
pub async fn paginated(
    State(state): State<AppState>,
    page: Result<Path<NonZeroU32>, PathRejection>,
) -> Result<impl IntoResponse, HtmlError> {
    let Ok(Path(page)) = page else {
        return Err(AppError::not_found("blog page is not a positive integer").into());
    };
    let page = NonZeroU64::from(page);

    let total_pages = cache::post::total_pages(&state).await?;
    let not_found = || AppError::not_found(format!("No posts found for page {}", page));
    if page.get() > total_pages {
        return Err(not_found().into());
    }

    let posts: Vec<Post> = cache::fetch(&state, &cache::post::page(page.get()), || async {
        let rows = database::post::get_by_page(state.db().await?, page, false).await?;
        if rows.posts.is_empty() {
            return Err(not_found());
        }
        Ok(rows.posts.into_iter().map(Post::from).collect())
    })
    .await?;

    html::render(Tmpl {
        page: page.get(),
        total_pages,
        posts,
    })
}

/// `GET /blog` and `/blog/`: permanently redirect to the first page.
pub async fn first_page() -> Redirect {
    Redirect::permanent("/blog/1")
}

#[cfg(test)]
mod tests {
    use askama::Template;

    #[derive(Template)]
    #[template(path = "components/pagination.html")]
    struct Pagination {
        path: &'static str,
        page: u64,
        total_pages: u64,
    }

    /// Every link in the pagination bar, for each page of a blog with more
    /// than 7 pages (the truncated layout), is `/blog/{n}` with `n` in range.
    #[test]
    fn truncated_pagination_links_are_valid() {
        let total_pages = 10;
        for page in 1..=total_pages {
            let html = Pagination {
                path: "/blog",
                page,
                total_pages,
            }
            .render()
            .unwrap();

            let hrefs: Vec<&str> = html
                .split("href=\"")
                .skip(1)
                .map(|rest| &rest[..rest.find('"').unwrap()])
                .collect();
            assert!(!hrefs.is_empty());
            for href in hrefs {
                let n: u64 = href
                    .strip_prefix("/blog/")
                    .and_then(|n| n.parse().ok())
                    .unwrap_or_else(|| panic!("page {page}: bad link {href}"));
                assert!((1..=total_pages).contains(&n), "page {page}: {href}");
            }
        }
    }
}

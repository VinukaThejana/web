use axum::Router;
use axum::extract::Path;
use axum::http::Uri;
use axum::middleware;
use axum::response::Redirect;
use axum::routing::{MethodRouter, get, post};

use crate::admin::csrf;
use crate::config::state::AppState;
use crate::handler::{feed, sitemap};
use crate::pages::{about, blog, chat, index, key, post, resume, secret, tags};
use crate::util::cache_control;

/// Every page route: the [`public`] ones merged with the uncached rest.
pub fn routes() -> Router<AppState> {
    public().merge(private())
}

/// Pages anyone may cache, edge included (see [`cache_control::PUBLIC`]).
/// Only add routes whose response is the same for every visitor and that
/// change only through the content writes that purge the cache. Each one
/// except `/` also redirects its trailing-slash form (see [`with_tsr`]).
fn public() -> Router<AppState> {
    let router = Router::new()
        .route("/", get(index::render))
        .route("/blog", get(blog::first_page))
        .route("/blog/", get(blog::first_page));
    [
        ("/about", get(about::render)),
        ("/blog/{page}", get(blog::paginated)),
        ("/posts/{slug}", get(post::view::render)),
        ("/tags/{tag}", get(tags::render)),
        ("/sitemap.xml", get(sitemap::render)),
        ("/feed.xml", get(feed::render)),
    ]
    .into_iter()
    .fold(router, |router, (path, handler)| {
        with_tsr(router, path, handler)
    })
    .layer(middleware::map_response(cache_control::public))
}

/// Adds `path` (which must not end in `/`) and a `GET {path}/` route that
/// permanently redirects to it, so `/about/` and `/blog/2/` reach the
/// canonical URL instead of a 404.
fn with_tsr(
    router: Router<AppState>,
    path: &str,
    handler: MethodRouter<AppState>,
) -> Router<AppState> {
    router
        .route(path, handler)
        .route(&format!("{path}/"), get(strip_trailing_slash))
}

/// Redirects to the request path minus its trailing `/`, keeping the query.
/// The `Location` is relative, so it never names another host.
async fn strip_trailing_slash(uri: Uri) -> Redirect {
    let path = uri.path().strip_suffix('/').unwrap_or(uri.path());
    match uri.query() {
        Some(query) => Redirect::permanent(&format!("{path}?{query}")),
        None => Redirect::permanent(path),
    }
}

/// Short-link redirects (they count views), the resume download (fetched
/// live), the chat guest and secret pages, and the old admin pages'
/// addresses. These keep the global `no-store` default.
fn private() -> Router<AppState> {
    Router::new()
        .route("/{key}", get(key::render))
        .route("/get-resume", get(resume::render))
        .merge(shared())
        .merge(retired_admin_pages())
}

/// Pages reached through a link someone shared: a chat guest link (and the
/// guest's ticket request) and a one-time secret. Never cached anywhere,
/// and the guest ticket refuses cross-site requests like the admin.
fn shared() -> Router<AppState> {
    Router::new()
        .route("/chat/{room}/join/{token}", get(chat::join))
        .route("/chat/{room}/join/{token}/ticket", post(chat::guest_ticket))
        .route("/s/{id}", get(secret::reveal))
        .layer(middleware::from_fn(csrf::reject_cross_site))
}

/// The pre-`/admin` admin pages, permanently redirected (308) to their
/// replacements. `/admin` then asks signed-out visitors to sign in.
fn retired_admin_pages() -> Router<AppState> {
    const MOVED: [(&str, &str); 11] = [
        ("/posts/add", "/admin/posts/new"),
        ("/posts/del", "/admin/posts"),
        ("/upload", "/admin/assets"),
        ("/upload/storage", "/admin/assets"),
        ("/upload/cdn", "/admin/assets"),
        ("/upload/list", "/admin/assets"),
        ("/upload/delete", "/admin/assets"),
        ("/short", "/admin/links"),
        ("/short/add", "/admin/links"),
        ("/short/del", "/admin/links"),
        ("/short/list", "/admin/links"),
    ];
    MOVED
        .into_iter()
        .fold(Router::new(), |router, (from, to)| {
            router.route(from, get(move || async move { Redirect::permanent(to) }))
        })
        .route("/posts/{slug}/edit", get(old_post_editor))
}

/// `/posts/{slug}/edit` goes to the admin post list searched for the slug.
/// Nothing is looked up, so the redirect says nothing about whether the post,
/// or a draft with that slug, exists.
async fn old_post_editor(Path(slug): Path<String>) -> Redirect {
    Redirect::permanent(&format!("/admin/posts?q={}", urlencoding::encode(&slug)))
}

use crate::admin::csrf;
use crate::config::state::AppState;
use crate::handler::v1::{about, analytics, app, assets, links, posts};
use crate::handler::{health, me, metadata, secret, short, upload, v1};
use crate::pages::chat;
use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::middleware;
use axum::routing::{delete, get, post};

/// Request body cap for saving a post: 100000 characters of content are up
/// to 400 KB of UTF-8, more once escaped in JSON.
const POST_BODY_LIMIT: usize = 1024 * 1024;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/health", get(health))
        .route("/me", get(me::run))
        .nest(
            "/upload",
            Router::new()
                .route("/storage", post(upload::presigned::run))
                .route("/cdn", post(upload::cdn::run)),
        )
        .nest(
            "/short",
            Router::new().route("/add", post(short::add_api::run)),
        )
        .nest(
            "/metadata",
            Router::new().route("/social", post(metadata::social::run)),
        )
        .nest("/v1", token_api())
        .merge(secrets())
}

/// The API-token API (`crate::handler::v1`), for scripts, agents and the
/// iOS app. A bearer token is never sent by a browser on its own, so unlike
/// the session-backed routes it needs no cross-site check; bodies are capped
/// as for the secrets API, posts at [`POST_BODY_LIMIT`].
///
/// Two routes take no token: trading an app sign-in code for one, and a
/// guest's chat ticket (the guest link's token is the credential, and no
/// cookie is involved, so the page route's cross-site check has nothing to
/// protect here).
fn token_api() -> Router<AppState> {
    let posts = Router::new()
        .route("/posts", get(posts::list).post(posts::create))
        .route("/posts/preview", post(posts::preview))
        .route(
            "/posts/{id}",
            get(posts::get).put(posts::update).delete(posts::delete),
        )
        .layer(DefaultBodyLimit::max(POST_BODY_LIMIT));

    Router::new()
        .route("/app/token", post(app::exchange))
        .route("/token", delete(app::revoke_own))
        .route("/links", get(links::list).post(v1::create_link))
        .route(
            "/links/{key}",
            get(links::get).patch(links::update).delete(links::delete),
        )
        .route("/assets", get(assets::list).delete(assets::delete))
        .route("/assets/presign", post(v1::presign_upload))
        .route("/assets/cdn", post(assets::copy_to_cdn))
        .route(
            "/projects",
            get(about::list_projects).post(about::create_project),
        )
        .route(
            "/projects/{id}",
            get(about::project)
                .put(about::update_project)
                .delete(about::delete_project),
        )
        .route(
            "/experience",
            get(about::list_experience).post(about::create_experience),
        )
        .route(
            "/experience/{id}",
            get(about::experience)
                .put(about::update_experience)
                .delete(about::delete_experience),
        )
        .route("/cache/purge", post(v1::purge_cache))
        .route("/analytics", get(analytics::report))
        .route("/secrets", post(v1::create_secret))
        .route("/chat/{room}/ticket", post(v1::chat_ticket))
        .route("/chat/{room}/guests", post(v1::create_guest))
        .route("/chat/{room}/guests/{token}", delete(v1::revoke_guest))
        .route("/chat/{room}/join/{token}/ticket", post(chat::guest_ticket))
        .layer(DefaultBodyLimit::max(crate::secret::BODY_LIMIT))
        .merge(posts)
}

/// The secrets API, called only by our own pages: cross-site requests are
/// refused like the admin's, and bodies are capped.
fn secrets() -> Router<AppState> {
    Router::new()
        .route("/secrets", post(secret::create))
        .route("/secrets/{id}/open", post(secret::open))
        .layer(DefaultBodyLimit::max(crate::secret::BODY_LIMIT))
        .layer(middleware::from_fn(csrf::reject_cross_site))
}

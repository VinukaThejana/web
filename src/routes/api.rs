use crate::admin::csrf;
use crate::config::state::AppState;
use crate::handler::{health, me, metadata, secret, short, upload, v1};
use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::middleware;
use axum::routing::{get, post};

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

/// The API-token API (`crate::handler::v1`), for scripts and agents. A
/// bearer token is never sent by a browser on its own, so unlike the
/// session-backed routes it needs no cross-site check; bodies are capped as
/// for the secrets API.
fn token_api() -> Router<AppState> {
    Router::new()
        .route("/links", post(v1::create_link))
        .route("/assets/presign", post(v1::presign_upload))
        .route("/secrets", post(v1::create_secret))
        .route("/chat/{room}/guests", post(v1::create_guest))
        .layer(DefaultBodyLimit::max(crate::secret::BODY_LIMIT))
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

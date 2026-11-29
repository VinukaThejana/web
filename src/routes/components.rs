use crate::config::state::AppState;
use crate::handler::{contact, newsletter, posts};
use axum::Router;
use axum::routing::post;

/// The htmx fragments the public pages request: newsletter sign-up, the home
/// page's "See more" posts and the contact form.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/newsletter/subscribe", post(newsletter::subscribe::run))
        .route("/posts/home/load-more", post(posts::load_more::run))
        .route("/contact/send", post(contact::send_msg::run))
}

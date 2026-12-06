//! The `/admin` routes. Sign-in, setup and invites (with their passkey
//! endpoints) are open; every other route sits behind one
//! [`session::require_session`] layer, so a new route is protected by default.
//! All of them refuse cross-site writes ([`csrf::reject_cross_site`]) and keep
//! the global `no-store` default.

use crate::admin::{csrf, session};
use crate::config::state::AppState;
use crate::pages::admin::{
    account, app, assets, chat, dashboard, experience, invite, links, login, posts, projects,
    secrets, setup, users,
};
use axum::Router;
use axum::middleware;
use axum::routing::{get, post};

pub fn routes(state: AppState) -> Router<AppState> {
    let open = Router::new()
        .route("/login", get(login::page))
        .route("/login/start", post(login::start))
        .route("/login/finish", post(login::finish))
        .route("/setup", get(setup::page))
        .route("/setup/start", post(setup::start))
        .route("/setup/finish", post(setup::finish))
        .route("/invite/{token}", get(invite::page))
        .route("/invite/{token}/start", post(invite::start))
        .route("/invite/{token}/finish", post(invite::finish));

    let protected = Router::new()
        .route("/", get(dashboard::page))
        .route("/cache/purge", post(dashboard::purge))
        .route("/logout", post(login::logout))
        .route("/users", get(users::page))
        .route("/users/invites", post(users::create_invite))
        .route("/users/invites/{token}/revoke", post(users::revoke_invite))
        .route("/users/{id}/disable", post(users::disable))
        .route("/users/{id}/enable", post(users::enable))
        .route("/account", get(account::page))
        .route("/account/passkeys/start", post(account::start))
        .route("/account/passkeys/finish", post(account::finish))
        .route("/account/passkeys/{id}/rename", post(account::rename))
        .route("/account/passkeys/{id}/delete", post(account::remove))
        .route("/account/tokens", post(account::create_token))
        .route("/account/tokens/{id}/revoke", post(account::revoke_token))
        .route("/app/authorize", get(app::page).post(app::allow))
        .route("/posts", get(posts::list).post(posts::create))
        .route("/posts/new", get(posts::new))
        .route("/posts/preview", post(posts::preview))
        .route("/posts/{id}", get(posts::edit).post(posts::update))
        .route("/posts/{id}/preview", get(posts::page_preview))
        .route(
            "/posts/{id}/delete",
            get(posts::confirm_delete).post(posts::delete),
        )
        .route("/links", get(links::list).post(links::create))
        .route("/links/{key}", get(links::edit).post(links::update))
        .route(
            "/links/{key}/delete",
            get(links::confirm_delete).post(links::delete),
        )
        .route("/projects", get(projects::list).post(projects::create))
        .route("/projects/new", get(projects::new))
        .route("/projects/{id}", get(projects::edit).post(projects::update))
        .route(
            "/projects/{id}/delete",
            get(projects::confirm_delete).post(projects::delete),
        )
        .route(
            "/experience",
            get(experience::list).post(experience::create),
        )
        .route("/experience/new", get(experience::new))
        .route(
            "/experience/{id}",
            get(experience::edit).post(experience::update),
        )
        .route(
            "/experience/{id}/delete",
            get(experience::confirm_delete).post(experience::delete),
        )
        .route("/assets", get(assets::page))
        .route("/assets/presign", post(assets::presign))
        .route("/assets/cdn", post(assets::copy_to_cdn))
        .route(
            "/assets/delete",
            get(assets::confirm_delete).post(assets::delete),
        )
        .route("/chat", get(chat::lobby))
        .route("/chat/{room}", get(chat::room))
        .route("/chat/{room}/ticket", post(chat::ticket))
        .route("/chat/{room}/guests", post(chat::create_guest))
        .route(
            "/chat/{room}/guests/{token}/revoke",
            post(chat::revoke_guest),
        )
        .route("/secrets", get(secrets::page))
        .route_layer(middleware::from_fn_with_state(
            state,
            session::require_session,
        ));

    open.merge(protected)
        .layer(middleware::from_fn(csrf::reject_cross_site))
}

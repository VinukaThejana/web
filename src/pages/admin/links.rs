//! `/admin/links` (owners): short links (`/{key}` redirects). Listing and
//! searching them, creating, changing a link's target and deleting.
//!
//! Redirects read the target from Postgres on every visit (307 under the
//! global `no-store`, nothing cached in Redis), so a change applies at once.

use super::{Shell, Tab, confirm, shown_status};
use crate::{
    admin::session::OwnerSession,
    config::{ENV, state::AppState},
    database::{self, admin::Stats},
    error::{AppError, HtmlError, ResultExt},
    model::short::ShortModel,
    util::verify,
};
use askama::Template;
use axum::{
    Form,
    extract::{Path, Query, State},
    http::StatusCode,
    response::{Html, IntoResponse, Redirect, Response},
};
use serde::Deserialize;
use validator::Validate;

const LIST: &str = "/admin/links";

/// The site's public origin, which short URLs start with.
fn origin() -> String {
    ENV.origin()
        .map(|url| url.origin().ascii_serialization())
        .unwrap_or_default()
}

/// A new link. The rules match `POST /api/short/add`.
#[derive(Debug, Default, Deserialize, Validate)]
pub struct NewLink {
    #[validate(custom(function = "verify::slug"))]
    pub key: String,
    #[validate(
        url(message = "long_url must be a valid URL (e.g. https://example.com)"),
        length(max = 255, message = "long_url must be at most 255 characters")
    )]
    pub long_url: String,
    #[validate(length(
        min = 1,
        max = 160,
        message = "description must be between 1 and 160 characters"
    ))]
    pub description: String,
}

/// A link's new target.
#[derive(Debug, Deserialize, Validate)]
pub struct Target {
    #[validate(
        url(message = "long_url must be a valid URL (e.g. https://example.com)"),
        length(max = 255, message = "long_url must be at most 255 characters")
    )]
    pub long_url: String,
}

#[derive(Template)]
#[template(path = "admin/links.html")]
pub struct ListTmpl {
    pub shell: Shell,
    /// All-time counts for the band (links, views).
    pub stats: Stats,
    pub links: Vec<ShortModel>,
    pub search: String,
    /// Short URLs are `{origin}/{key}`.
    pub origin: String,
    /// The create form's values, kept when creating failed.
    pub new: NewLink,
    pub error: Option<String>,
}

#[derive(Deserialize)]
pub struct ListQuery {
    #[serde(default)]
    q: String,
}

/// Renders the list for `search`, with `error` (and its `status`) when
/// creating `new` failed.
async fn render_list(
    state: &AppState,
    owner: &OwnerSession,
    search: &str,
    new: NewLink,
    status: StatusCode,
    error: Option<String>,
) -> Result<Response, HtmlError> {
    let db = state.db().await?;
    let links = database::short::list(db, search).await?;
    let stats = database::admin::stats(db).await?;
    let html = ListTmpl {
        shell: Shell::new(&owner.0, Tab::Links),
        stats,
        links,
        search: search.to_owned(),
        origin: origin(),
        new,
        error,
    }
    .render()?;
    Ok((status, Html(html)).into_response())
}

/// `GET /admin/links?q=`: the newest links matching the search, and the create form.
pub async fn list(
    State(state): State<AppState>,
    owner: OwnerSession,
    Query(query): Query<ListQuery>,
) -> Result<Response, HtmlError> {
    let search = query.q.trim();
    render_list(
        &state,
        &owner,
        search,
        NewLink::default(),
        StatusCode::OK,
        None,
    )
    .await
}

/// `POST /admin/links`: creates a link.
pub async fn create(
    State(state): State<AppState>,
    owner: OwnerSession,
    Form(new): Form<NewLink>,
) -> Result<Response, HtmlError> {
    let created = match new.validate() {
        Ok(()) => {
            database::short::add(state.db().await?, &new.long_url, &new.key, &new.description)
                .await
                .conflict_msg("key is already in use")
        }
        Err(e) => Err(e.into()),
    };
    match created {
        Ok(()) => Ok(Redirect::to(LIST).into_response()),
        Err(e) => match shown_status(&e) {
            Some(status) => render_list(&state, &owner, "", new, status, Some(e.to_string())).await,
            None => Err(e.into()),
        },
    }
}

#[derive(Template)]
#[template(path = "admin/link.html")]
pub struct EditTmpl {
    pub shell: Shell,
    pub link: ShortModel,
    pub origin: String,
    pub notice: Option<&'static str>,
    pub error: Option<String>,
}

#[derive(Deserialize)]
pub struct EditQuery {
    #[serde(default)]
    saved: bool,
}

/// Renders the edit page of link `key`, with `error` (and its `status`) when
/// saving failed; the target field then keeps `target`.
async fn render_edit(
    state: &AppState,
    owner: &OwnerSession,
    key: &str,
    target: Option<String>,
    status: StatusCode,
    notice: Option<&'static str>,
    error: Option<String>,
) -> Result<Response, HtmlError> {
    let mut link = database::short::get(state.db().await?, key)
        .await
        .not_found_msg("no such link")?;
    if let Some(target) = target {
        link.long_url = target;
    }
    let html = EditTmpl {
        shell: Shell::new(&owner.0, Tab::Links),
        link,
        origin: origin(),
        notice,
        error,
    }
    .render()?;
    Ok((status, Html(html)).into_response())
}

/// `GET /admin/links/{key}?saved=`: the link's details and its target.
pub async fn edit(
    State(state): State<AppState>,
    owner: OwnerSession,
    Path(key): Path<String>,
    Query(query): Query<EditQuery>,
) -> Result<Response, HtmlError> {
    let notice = query
        .saved
        .then_some("Saved. The short URL redirects to the new target now.");
    render_edit(&state, &owner, &key, None, StatusCode::OK, notice, None).await
}

/// `POST /admin/links/{key}`: points the link at a new target.
pub async fn update(
    State(state): State<AppState>,
    owner: OwnerSession,
    Path(key): Path<String>,
    Form(target): Form<Target>,
) -> Result<Response, HtmlError> {
    if let Err(e) = target.validate() {
        let error = Some(AppError::from(e).to_string());
        let status = StatusCode::UNPROCESSABLE_ENTITY;
        return render_edit(
            &state,
            &owner,
            &key,
            Some(target.long_url),
            status,
            None,
            error,
        )
        .await;
    }
    if !database::short::update_target(state.db().await?, &key, &target.long_url).await? {
        return Err(AppError::not_found("no such link").into());
    }
    let key = urlencoding::encode(&key);
    Ok(Redirect::to(&format!("{LIST}/{key}?saved=true")).into_response())
}

/// `GET /admin/links/{key}/delete`: asks to confirm deleting the link.
pub async fn confirm_delete(
    State(state): State<AppState>,
    owner: OwnerSession,
    Path(key): Path<String>,
) -> Result<Response, HtmlError> {
    let link = database::short::get(state.db().await?, &key)
        .await
        .not_found_msg("no such link")?;
    confirm::render(confirm::Tmpl {
        shell: Shell::new(&owner.0, Tab::Links),
        title: "Delete link",
        subject: confirm::Subject {
            mark: "L",
            name: format!("/{}", link.key),
            detail: link.long_url.clone(),
            mono: true,
            published: None,
        },
        message: format!(
            "Delete /{} (to {}, {} views)? The short URL will stop working.",
            link.key, link.long_url, link.views
        ),
        action: format!("{LIST}/{}/delete", urlencoding::encode(&key)),
        key: None,
        cancel: format!("{LIST}/{}", urlencoding::encode(&key)),
    })
}

/// `POST /admin/links/{key}/delete`
pub async fn delete(
    State(state): State<AppState>,
    _owner: OwnerSession,
    Path(key): Path<String>,
) -> Result<Redirect, HtmlError> {
    if !database::short::delete(state.db().await?, &key).await? {
        return Err(AppError::not_found("no such link").into());
    }
    Ok(Redirect::to(LIST))
}

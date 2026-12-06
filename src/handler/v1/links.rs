//! `/api/v1/links` (links): listing, reading, retargeting and deleting short
//! links. Creating one is [`super::create_link`].

use crate::{
    admin::token::{Authorized, scope},
    config::state::AppState,
    database,
    error::{AppError, JsonError, ResultExt},
    model::short::ShortModel,
};
use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use validator::Validate;

/// A short link: `/{key}` redirects to `url`.
#[derive(Debug, Serialize)]
pub struct Link {
    pub key: String,
    pub url: String,
    pub description: String,
    pub views: i32,
    pub created_at: DateTime<Utc>,
}

impl From<ShortModel> for Link {
    fn from(link: ShortModel) -> Self {
        Self {
            key: link.key,
            url: link.long_url,
            description: link.description,
            views: link.views,
            // Stored without a zone, written by Postgres' `now()` in UTC.
            created_at: link.created_at.and_utc(),
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct ListQuery {
    #[serde(default)]
    q: String,
}

/// `GET /api/v1/links?q=`: the newest 1000 links whose key, target or
/// description contains `q`, newest first.
pub async fn list(
    State(state): State<AppState>,
    _caller: Authorized<scope::Links>,
    Query(query): Query<ListQuery>,
) -> Result<Json<Vec<Link>>, JsonError> {
    let links = database::short::list(state.db().await?, query.q.trim()).await?;
    Ok(Json(links.into_iter().map(Link::from).collect()))
}

async fn get_link(state: &AppState, key: &str) -> Result<Link, AppError> {
    let link = database::short::get(state.db().await?, key)
        .await
        .not_found_msg("no such link")?;
    Ok(link.into())
}

/// `GET /api/v1/links/{key}`
pub async fn get(
    State(state): State<AppState>,
    _caller: Authorized<scope::Links>,
    Path(key): Path<String>,
) -> Result<Json<Link>, JsonError> {
    Ok(Json(get_link(&state, &key).await?))
}

/// A link's new target. The rules match [`super::NewLink`]'s `url`.
#[derive(Debug, Deserialize, Validate)]
pub struct Target {
    #[validate(
        url(message = "url must be a valid URL (e.g. https://example.com)"),
        length(max = 255, message = "url must be at most 255 characters")
    )]
    pub url: String,
}

/// `PATCH /api/v1/links/{key}` with `{url}`: points the link at a new
/// target, which redirects use at once.
pub async fn update(
    State(state): State<AppState>,
    _caller: Authorized<scope::Links>,
    Path(key): Path<String>,
    Json(target): Json<Target>,
) -> Result<Json<Link>, JsonError> {
    target.validate()?;
    if !database::short::update_target(state.db().await?, &key, &target.url).await? {
        return Err(AppError::not_found("no such link").into());
    }
    Ok(Json(get_link(&state, &key).await?))
}

/// `DELETE /api/v1/links/{key}`
pub async fn delete(
    State(state): State<AppState>,
    _caller: Authorized<scope::Links>,
    Path(key): Path<String>,
) -> Result<StatusCode, JsonError> {
    if !database::short::delete(state.db().await?, &key).await? {
        return Err(AppError::not_found("no such link").into());
    }
    Ok(StatusCode::NO_CONTENT)
}

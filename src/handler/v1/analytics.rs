//! `GET /api/v1/analytics` (analytics): the site's visitor analytics from
//! Cloudflare Web Analytics; see [`crate::analytics`].

use crate::{
    admin::token::{Authorized, scope},
    analytics::{self, Filters, Range, Report},
    config::state::AppState,
    error::JsonError,
};
use axum::{
    Json,
    extract::{Query, State},
};
use serde::Deserialize;

/// `?range=24h|7d|30d|90d` (default `7d`), and any of `path`, `country`,
/// `referrer`, `device`, `browser` and `os` to narrow the report to one value
/// of that breakdown.
#[derive(Debug, Deserialize)]
pub struct Params {
    #[serde(default)]
    range: Range,
    #[serde(flatten)]
    filters: Filters,
}

/// `GET /api/v1/analytics` (analytics): the report for the range and
/// filters; 503 when Cloudflare isn't configured or refuses the query.
pub async fn report(
    State(state): State<AppState>,
    _caller: Authorized<scope::Analytics>,
    Query(params): Query<Params>,
) -> Result<Json<Report>, JsonError> {
    Ok(Json(
        analytics::report(&state, params.range, params.filters).await?,
    ))
}

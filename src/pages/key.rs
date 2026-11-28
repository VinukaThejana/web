use crate::{
    config::state::AppState,
    database,
    error::{AppError, HtmlError},
    util::SOCIALS,
};
use axum::{
    extract::{Path, State},
    http::{HeaderValue, header},
    response::{IntoResponse, Redirect, Response},
};

/// `Cache-Control` for the built-in [`SOCIALS`] redirects. They only change
/// with a deploy, so a day of caching is safe, and the limit means a changed
/// target still reaches browsers within a day.
const SOCIAL_CACHE_CONTROL: &str = "public, max-age=86400";

/// `GET /{key}`: redirects to a social profile from [`SOCIALS`] (308, cached
/// for a day) or else to a database short link (307 under the global
/// `no-store`, so every visit reaches the server, is counted, and follows the
/// link's current target).
pub async fn render(
    State(state): State<AppState>,
    Path(key): Path<String>,
) -> Result<Response, HtmlError> {
    if key.is_empty() {
        Err(AppError::not_found(format!("{} : page not found", key)))?;
    }

    // Social redirects take priority over database short links.
    if let Some(url) = SOCIALS.get(key.to_lowercase().trim()) {
        let mut response = Redirect::permanent(url).into_response();
        response.headers_mut().insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static(SOCIAL_CACHE_CONTROL),
        );
        return Ok(response);
    }

    let db = state.db().await?;
    let short = database::short::get(db, &key).await?;

    database::short::increase_views(db, &key)
        .await
        .unwrap_or_else(|e| {
            log::error!("failed to increase views for key({key}) : {}", e);
        });

    Ok(Redirect::temporary(&short.long_url).into_response())
}

//! `Cache-Control` policy. Every response is `no-store` unless it comes from
//! a route under [`public`] and succeeded (or is a permanent redirect there),
//! or its handler set its own policy, so admin pages, HTMX fragments,
//! database short links and error pages are never cached by browsers or Cloudflare.
//! Locally served `/assets` files get their own policy, see [`assets`].

use axum::{
    extract::Request,
    http::{HeaderValue, StatusCode, header},
    middleware::Next,
    response::Response,
};

/// Default for every response that does not opt in to [`PUBLIC`].
pub const NO_STORE: &str = "no-store";

/// Public pages: browsers revalidate after a minute, Cloudflare keeps them for
/// a day and is purged when content changes.
pub const PUBLIC: &str = "public, max-age=60, s-maxage=86400, stale-while-revalidate=60";

/// Local `/assets` responses requested with a `v` query parameter: templates
/// add `?v=ASSET_VERSION`, so the content behind such a URL never changes.
pub const ASSET_IMMUTABLE: &str = "public, max-age=31536000, immutable";

/// Local `/assets` responses requested without `v`: cached briefly.
pub const ASSET_UNVERSIONED: &str = "public, max-age=300";

/// Middleware for the local `/assets` file server (on Lambda the CDN serves
/// assets): successful and `304` responses get [`ASSET_IMMUTABLE`] when the
/// URL is versioned, else [`ASSET_UNVERSIONED`].
pub async fn assets(request: Request, next: Next) -> Response {
    let policy = if is_versioned(request.uri().query()) {
        ASSET_IMMUTABLE
    } else {
        ASSET_UNVERSIONED
    };
    let mut response = next.run(request).await;
    if response.status().is_success() || response.status() == StatusCode::NOT_MODIFIED {
        response
            .headers_mut()
            .insert(header::CACHE_CONTROL, HeaderValue::from_static(policy));
    }
    response
}

/// Whether the query string has a non-empty `v` parameter.
fn is_versioned(query: Option<&str>) -> bool {
    query.is_some_and(|query| {
        query
            .split('&')
            .any(|pair| pair.strip_prefix("v=").is_some_and(|v| !v.is_empty()))
    })
}

/// `map_response` middleware for the public page routes: marks `200 OK`
/// responses and permanent (`308`) redirects [`PUBLIC`] unless the handler
/// already set a policy (see [`set_no_store`]); anything else is left to the
/// [`NO_STORE`] default.
pub async fn public(mut response: Response) -> Response {
    if matches!(
        response.status(),
        StatusCode::OK | StatusCode::PERMANENT_REDIRECT
    ) {
        response
            .headers_mut()
            .entry(header::CACHE_CONTROL)
            .or_insert(HeaderValue::from_static(PUBLIC));
    }
    response
}

/// Keeps a public page out of every cache, e.g. one rendered without its data
/// because the database failed.
pub fn set_no_store(response: &mut Response) {
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static(NO_STORE));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_non_empty_v_parameter_versions_an_asset() {
        assert!(is_versioned(Some("v=1a2b3c")));
        assert!(is_versioned(Some("x=1&v=31")));
        for query in [
            None,
            Some(""),
            Some("v="),
            Some("v"),
            Some("vv=1"),
            Some("x=v=1"),
        ] {
            assert!(!is_versioned(query), "{query:?}");
        }
    }
}

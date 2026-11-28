//! Cross-site request forgery check for the admin area. The session cookie is
//! `SameSite=Strict` already; this also refuses state-changing requests that
//! the browser says came from another site (including our own subdomains,
//! which `SameSite` treats as the same site).

use crate::config::ENV;
use axum::{
    extract::Request,
    http::{HeaderMap, Method, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use std::sync::LazyLock;

/// The site's origin as browsers send it in `Origin`, e.g. `https://vinuka.dev`.
static ORIGIN: LazyLock<Option<String>> =
    LazyLock::new(|| ENV.origin().map(|url| url.origin().ascii_serialization()));

/// Middleware for every `/admin` route: answers 403 to a request that is not
/// `GET`/`HEAD`/`OPTIONS` unless it is same-origin (see [`is_same_origin`]).
pub async fn reject_cross_site(request: Request, next: Next) -> Response {
    let safe = matches!(
        *request.method(),
        Method::GET | Method::HEAD | Method::OPTIONS
    );
    if safe
        || ORIGIN
            .as_deref()
            .is_some_and(|o| is_same_origin(request.headers(), o))
    {
        next.run(request).await
    } else {
        (StatusCode::FORBIDDEN, "cross-site request refused").into_response()
    }
}

/// Browsers send `Sec-Fetch-Site`, which pages cannot forge: it must be
/// `same-origin`. Without it (older browsers), `Origin` must be `origin`. A
/// request with neither is refused.
fn is_same_origin(headers: &HeaderMap, origin: &str) -> bool {
    match headers.get("sec-fetch-site") {
        Some(site) => site == "same-origin",
        None => headers
            .get(header::ORIGIN)
            .is_some_and(|value| value == origin),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(pairs: &[(&'static str, &'static str)]) -> HeaderMap {
        pairs
            .iter()
            .map(|(name, value)| (name.parse().unwrap(), value.parse().unwrap()))
            .collect()
    }

    #[test]
    fn only_same_origin_requests_pass() {
        let origin = "https://vinuka.dev";
        let same = [
            headers(&[("sec-fetch-site", "same-origin")]),
            headers(&[("origin", "https://vinuka.dev")]),
        ];
        for h in &same {
            assert!(is_same_origin(h, origin), "{h:?}");
        }

        let cross = [
            headers(&[]),
            headers(&[("sec-fetch-site", "same-site")]),
            headers(&[("sec-fetch-site", "cross-site")]),
            // The browser's verdict wins over a matching `Origin`.
            headers(&[
                ("sec-fetch-site", "cross-site"),
                ("origin", "https://vinuka.dev"),
            ]),
            headers(&[("origin", "https://blob.vinuka.dev")]),
            headers(&[("origin", "null")]),
        ];
        for h in &cross {
            assert!(!is_same_origin(h, origin), "{h:?}");
        }
    }
}

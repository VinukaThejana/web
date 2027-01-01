//! Request-level protections: the origin lock, constant-time secret comparison
//! and the Content Security Policy.

use crate::config::ENV;
use axum::{
    extract::Request,
    http::{HeaderMap, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

/// Header Cloudflare adds (via a Transform Rule) to every request it forwards.
const ORIGIN_SECRET_HEADER: &str = "x-origin-secret";

/// Sent as `Content-Security-Policy-Report-Only` for now. Templates have no
/// inline scripts or `on*=` handlers left (JSON-LD data blocks are not
/// scripts), so `script-src` allows no inline code; check the browser's
/// reports on the live site (Cloudflare features can inject scripts) before
/// enforcing it. `style-src 'unsafe-inline'` stays because KaTeX and htmx add
/// inline styles; `cdn.jsdelivr.net` serves KaTeX and its fonts.
/// `connect-src 'self'` also covers the chat's same-origin WebSocket
/// (`wss://` on an `https://` page, `ws://` on `http://`): CSP Level 3 lets
/// `'self'` match the WebSocket scheme of the page's own host.
/// `form-action vkadmin:` lets the app sign-in page (`pages::admin::app`)
/// redirect its form to the iOS app's callback.
pub const CONTENT_SECURITY_POLICY: &str = concat!(
    "default-src 'self'; ",
    "script-src 'self' 'wasm-unsafe-eval' https://challenges.cloudflare.com https://cdn.jsdelivr.net https://static.cloudflareinsights.com; ",
    "style-src 'self' 'unsafe-inline' https://cdn.jsdelivr.net; ",
    "font-src 'self' https://cdn.jsdelivr.net; ",
    "img-src 'self' data: https://res.cloudinary.com https://blob.vinuka.dev; ",
    "connect-src 'self' https://cloudflareinsights.com https://*.r2.cloudflarestorage.com; ",
    "frame-src https://challenges.cloudflare.com; ",
    "object-src 'none'; ",
    "base-uri 'self'; ",
    "form-action 'self' vkadmin:; ",
    "frame-ancestors 'none'",
);

/// Enforced (`Content-Security-Policy`) on the two chat room pages, which hold
/// a device's chat keys: only this site's own scripts and wasm run there, and
/// nothing is sent anywhere else. It guards against injected and third-party
/// scripts, not against this server, which serves the client itself.
pub const CHAT_CONTENT_SECURITY_POLICY: &str = concat!(
    "default-src 'self'; ",
    "script-src 'self' 'wasm-unsafe-eval'; ",
    "style-src 'self' 'unsafe-inline'; ",
    "img-src 'self' data:; ",
    "connect-src 'self'; ",
    "object-src 'none'; ",
    "base-uri 'none'; ",
    "form-action 'self'; ",
    "frame-ancestors 'none'",
);

/// Compares two secrets in constant time. Both sides are hashed first so the
/// comparison does not leak the secret's length either.
pub fn secure_eq(a: &[u8], b: &[u8]) -> bool {
    Sha256::digest(a)[..].ct_eq(&Sha256::digest(b)[..]).into()
}

/// Middleware: when `ORIGIN_SECRET` is set, answers 403 to requests that did
/// not come through Cloudflare (no matching `x-origin-secret` header).
pub async fn require_origin_secret(request: Request, next: Next) -> Response {
    match &ENV.origin_secret {
        Some(secret) if !has_origin_secret(request.headers(), secret) => {
            StatusCode::FORBIDDEN.into_response()
        }
        _ => next.run(request).await,
    }
}

fn has_origin_secret(headers: &HeaderMap, secret: &str) -> bool {
    headers
        .get(ORIGIN_SECRET_HEADER)
        .is_some_and(|value| secure_eq(value.as_bytes(), secret.as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origin_secret_must_match_exactly() {
        let mut headers = HeaderMap::new();
        assert!(!has_origin_secret(&headers, "s3cret"));

        headers.insert(ORIGIN_SECRET_HEADER, "s3cre".parse().unwrap());
        assert!(!has_origin_secret(&headers, "s3cret"));

        headers.insert(ORIGIN_SECRET_HEADER, "s3cret".parse().unwrap());
        assert!(has_origin_secret(&headers, "s3cret"));
    }
}

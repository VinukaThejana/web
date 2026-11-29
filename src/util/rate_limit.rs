use crate::{
    config::ENV,
    error::render_or_fallback,
    pages::status::{ratelimit, servererror},
    util::client_ip::signed_client_ip,
};
use axum::{
    extract::ConnectInfo,
    http::{HeaderMap, Request, StatusCode},
    response::{Html, IntoResponse, Response},
};
use governor::middleware::NoOpMiddleware;
use lambda_http::request::RequestContext;
use std::{
    net::{IpAddr, SocketAddr},
    sync::Arc,
};
use tower_governor::{
    GovernorError,
    governor::{GovernorConfig, GovernorConfigBuilder},
    key_extractor::KeyExtractor,
};

/// Per-IP rate limit: 2 requests/second sustained, bursts of up to 100.
pub fn config() -> Arc<GovernorConfig<ClientIpKeyExtractor, NoOpMiddleware>> {
    Arc::new(
        GovernorConfigBuilder::default()
            .per_second(2)
            .burst_size(100)
            .key_extractor(ClientIpKeyExtractor)
            .error_handler(on_error)
            .finish()
            .unwrap(),
    )
}

/// Keys requests by the visitor's IP, in this order:
///
/// 1. `x-client-ip` signed by our Cloudflare Worker (see
///    [`signed_client_ip`]). Behind the Worker, `cf-connecting-ip` is
///    Cloudflare's egress address, which would put every visitor in one bucket.
/// 2. `cf-connecting-ip`, which Cloudflare always overwrites.
/// 3. The peer address (local runs, direct Lambda calls).
///
/// `x-forwarded-for` is deliberately ignored because clients control it.
#[derive(Debug, Clone, Copy)]
pub struct ClientIpKeyExtractor;

impl KeyExtractor for ClientIpKeyExtractor {
    type Key = IpAddr;

    fn name(&self) -> &'static str {
        "client-ip"
    }

    fn extract<T>(&self, req: &Request<T>) -> Result<Self::Key, GovernorError> {
        client_key(req, &ENV.client_ip_hmac_key).ok_or(GovernorError::UnableToExtractKey)
    }

    fn key_name(&self, key: &Self::Key) -> Option<String> {
        Some(key.to_string())
    }
}

fn client_key<T>(req: &Request<T>, hmac_key: &str) -> Option<IpAddr> {
    signed_client_ip(req.headers(), hmac_key)
        .and_then(|ip| ip.trim().parse().ok())
        .or_else(|| cf_connecting_ip(req.headers()))
        .or_else(|| peer_ip(req))
}

fn cf_connecting_ip(headers: &HeaderMap) -> Option<IpAddr> {
    headers
        .get("cf-connecting-ip")?
        .to_str()
        .ok()?
        .trim()
        .parse()
        .ok()
}

/// The socket peer locally, or the source IP Lambda reports for a function URL.
fn peer_ip<T>(req: &Request<T>) -> Option<IpAddr> {
    if let Some(ConnectInfo(addr)) = req.extensions().get::<ConnectInfo<SocketAddr>>() {
        return Some(addr.ip());
    }
    match req.extensions().get::<RequestContext>()? {
        RequestContext::ApiGatewayV2(ctx) => ctx.http.source_ip.as_deref()?.parse().ok(),
        _ => None,
    }
}

/// Answers a limited request with the 429 page (plus governor's `retry-after`
/// headers) and any other limiter failure with the 500 page.
fn on_error(err: GovernorError) -> Response {
    let GovernorError::TooManyRequests { wait_time, headers } = err else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Html(render_or_fallback(&servererror::Tmpl::default())),
        )
            .into_response();
    };

    (
        StatusCode::TOO_MANY_REQUESTS,
        headers.unwrap_or_default(),
        Html(render_or_fallback(&ratelimit::Tmpl::new(wait_time))),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use hmac::{Hmac, KeyInit, Mac};

    const KEY: &str = "test-hmac-key";

    fn ip(s: &str) -> IpAddr {
        s.parse().unwrap()
    }

    fn sign(ip: &str, key: &str) -> String {
        let mut mac = Hmac::<sha2::Sha256>::new_from_slice(key.as_bytes()).unwrap();
        mac.update(ip.as_bytes());
        hex::encode(mac.finalize().into_bytes())
    }

    fn request(headers: &[(&str, &str)], peer: Option<&str>) -> Request<()> {
        let mut builder = Request::builder();
        for (name, value) in headers {
            builder = builder.header(*name, *value);
        }
        let mut req = builder.body(()).unwrap();
        if let Some(peer) = peer {
            req.extensions_mut()
                .insert(ConnectInfo(peer.parse::<SocketAddr>().unwrap()));
        }
        req
    }

    #[test]
    fn uses_cf_connecting_ip_and_ignores_forwarded_for() {
        let req = request(
            &[
                ("cf-connecting-ip", "203.0.113.7"),
                ("x-forwarded-for", "198.51.100.1"),
            ],
            Some("10.0.0.1:443"),
        );
        assert_eq!(client_key(&req, KEY), Some(ip("203.0.113.7")));
    }

    #[test]
    fn falls_back_to_peer_address() {
        let req = request(&[("x-forwarded-for", "198.51.100.1")], Some("10.0.0.1:443"));
        assert_eq!(client_key(&req, KEY), Some(ip("10.0.0.1")));

        let req = request(&[("cf-connecting-ip", "not-an-ip")], None);
        assert_eq!(client_key(&req, KEY), None);
    }

    #[test]
    fn prefers_worker_signed_ip_over_cf_connecting_ip() {
        // Behind the Worker, cf-connecting-ip is Cloudflare's egress address.
        let sig = sign("203.0.113.7", KEY);
        let headers = [
            ("x-client-ip", "203.0.113.7"),
            ("x-client-ip-signature", sig.as_str()),
            ("cf-connecting-ip", "2a06:98c0:3600::103"),
        ];
        let req = request(&headers, None);
        assert_eq!(client_key(&req, KEY), Some(ip("203.0.113.7")));

        // A forged signature is ignored.
        let forged = sign("203.0.113.7", "wrong-key");
        let headers = [
            ("x-client-ip", "203.0.113.7"),
            ("x-client-ip-signature", forged.as_str()),
            ("cf-connecting-ip", "198.51.100.9"),
        ];
        let req = request(&headers, None);
        assert_eq!(client_key(&req, KEY), Some(ip("198.51.100.9")));
    }
}

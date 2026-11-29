use crate::config::ENV;
use axum::{
    extract::{ConnectInfo, FromRequestParts},
    http::{HeaderMap, request::Parts},
};
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use std::{convert::Infallible, net::SocketAddr};

/// The caller's IP address, resolved in this order:
///
/// 1. `x-client-ip`, if `x-client-ip-signature` is a valid HMAC-SHA256 of it
///    keyed with `CLIENT_IP_HMAC_KEY` (set by our own proxy);
/// 2. `cf-connecting-ip`;
/// 3. the first entry of `x-forwarded-for`;
/// 4. the socket peer address;
/// 5. `127.0.0.1`.
pub struct ClientIp(pub String);

impl<S> FromRequestParts<S> for ClientIp
where
    S: Send + Sync,
{
    type Rejection = Infallible;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        let headers = &parts.headers;

        if let Some(ip) = signed_client_ip(headers, &ENV.client_ip_hmac_key) {
            return Ok(ClientIp(ip.to_string()));
        }

        let ip = header_str(headers, "cf-connecting-ip")
            .or_else(|| {
                header_str(headers, "x-forwarded-for")
                    .and_then(|s| s.split(',').next())
                    .map(str::trim)
            })
            .map(str::to_string)
            .or_else(|| {
                parts
                    .extensions
                    .get::<ConnectInfo<SocketAddr>>()
                    .map(|ConnectInfo(addr)| addr.ip().to_string())
            })
            .unwrap_or_else(|| "127.0.0.1".to_string());

        Ok(ClientIp(ip))
    }
}

/// `x-client-ip`, if `x-client-ip-signature` is a valid HMAC-SHA256 of it keyed
/// with `key`. Our Cloudflare Worker sets both; behind it, `cf-connecting-ip`
/// on the request is Cloudflare's own egress address, not the visitor's.
pub(crate) fn signed_client_ip<'a>(headers: &'a HeaderMap, key: &str) -> Option<&'a str> {
    let ip = header_str(headers, "x-client-ip")?;
    let sig = header_str(headers, "x-client-ip-signature")?;
    if verify_ip_signature(ip, sig, key) {
        return Some(ip);
    }
    log::warn!("invalid IP signature for ip: {}", ip);
    None
}

fn header_str<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name).and_then(|v| v.to_str().ok())
}

fn verify_ip_signature(ip: &str, signature: &str, secret: &str) -> bool {
    let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(secret.as_bytes()) else {
        return false;
    };
    mac.update(ip.as_bytes());

    let Ok(signed_bytes) = hex::decode(signature) else {
        return false;
    };

    mac.verify_slice(&signed_bytes).is_ok()
}

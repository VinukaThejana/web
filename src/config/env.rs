use crate::error::AppError;
use dotenvy::dotenv;
use serde::{Deserialize, Deserializer};
use std::sync::{Arc, LazyLock};
use url::Url;
use validator::Validate;

/// Process configuration, read from the environment (and `.env` when present)
/// by matching upper-cased field names, e.g. `DB_URL` -> `db_url`.
#[derive(Debug, Validate, Deserialize)]
pub struct Env {
    #[validate(custom(function = "envmode::verify"))]
    pub environment: Arc<str>,

    #[validate(length(min = 1, message = "must not be empty"))]
    pub db_url: Arc<str>,

    #[validate(length(min = 1, message = "must not be empty"))]
    pub db_schema: Arc<str>,

    #[validate(length(min = 1, message = "must not be empty"))]
    pub redis_url: Arc<str>,

    #[validate(length(min = 1, message = "must not be empty"))]
    pub redis_schema: Arc<str>,

    #[validate(length(min = 1, message = "must not be empty"))]
    pub resend_api_key: Arc<str>,

    #[validate(length(min = 1, message = "must not be empty"))]
    pub domain: Arc<str>,

    #[validate(length(min = 1, message = "must not be empty"))]
    pub resend_audience_id: Arc<str>,

    #[validate(length(min = 1, message = "must not be empty"))]
    pub turnstile_site_key: Arc<str>,

    /// Only used to verify Turnstile tokens.
    #[validate(length(min = 1, message = "must not be empty"))]
    pub turnstile_site_secret: Arc<str>,

    /// Bearer token for the token-protected API endpoints.
    #[validate(length(min = 1, message = "must not be empty"))]
    pub api_token: Arc<str>,

    /// HMAC key for the `x-client-ip-signature` header set by our own proxy.
    #[validate(length(min = 1, message = "must not be empty"))]
    pub client_ip_hmac_key: Arc<str>,

    /// When set, every request must carry it in `x-origin-secret` (injected by Cloudflare).
    #[serde(default, deserialize_with = "non_empty")]
    pub origin_secret: Option<Arc<str>>,

    /// Zone whose Cloudflare cache is purged with `cloudflare_api_token`;
    /// purging is skipped unless both are set.
    #[serde(default, deserialize_with = "non_empty")]
    pub cloudflare_zone_id: Option<Arc<str>>,

    /// A Cloudflare API token with *Cache Purge* on the zone and *Account
    /// Analytics: Read* on the account, for purging and for `crate::analytics`.
    #[serde(default, deserialize_with = "non_empty")]
    pub cloudflare_api_token: Option<Arc<str>>,

    /// The account and Web Analytics site tag `crate::analytics` reports on;
    /// `GET /api/v1/analytics` answers 503 without them.
    #[serde(default, deserialize_with = "non_empty")]
    pub cloudflare_account_id: Option<Arc<str>>,

    #[serde(default, deserialize_with = "non_empty")]
    pub cloudflare_analytics_site_tag: Option<Arc<str>>,

    #[validate(length(min = 1, message = "must not be empty"))]
    pub cloudflare_access_key_id: Arc<str>,

    #[validate(length(min = 1, message = "must not be empty"))]
    pub cloudflare_access_key_secret: Arc<str>,

    #[validate(length(min = 1, message = "must not be empty"))]
    pub cloudflare_endpoint: Arc<str>,

    #[validate(length(min = 1, message = "must not be empty"))]
    pub cloudflare_bucket_name: Arc<str>,

    /// Cloudinary credentials; `POST /api/upload/cdn` answers 503 without all three.
    #[serde(default, deserialize_with = "non_empty")]
    pub cloudinary_cloud_name: Option<Arc<str>>,

    #[serde(default, deserialize_with = "non_empty")]
    pub cloudinary_api_key: Option<Arc<str>>,

    #[serde(default, deserialize_with = "non_empty")]
    pub cloudinary_api_secret: Option<Arc<str>>,

    /// `POST /api/metadata/social` answers 503 without it.
    #[serde(default, deserialize_with = "non_empty")]
    pub gemini_api_key: Option<Arc<str>>,

    /// Map links are described without reverse geocoding when unset.
    #[serde(default, deserialize_with = "non_empty")]
    pub gcloud_geocoding_api_key: Option<Arc<str>>,

    /// The site's public origin for passkeys (the WebAuthn RP ID is its host)
    /// and the admin cross-site check, e.g. `http://localhost:18080` for local
    /// development. Defaults to `DOMAIN` (`https://` is prepended when it has
    /// no scheme); see [`Env::origin`].
    #[serde(default, deserialize_with = "non_empty")]
    pub public_origin: Option<Arc<str>>,

    /// One-time token for `/admin/setup?token=...`, which registers the first
    /// admin owner while there are no admin users. Unset = setup disabled.
    #[serde(default, deserialize_with = "non_empty")]
    pub admin_setup_token: Option<Arc<str>>,

    /// HMAC-SHA256 key for chat tickets (see `crate::chat::ticket`); the
    /// Cloudflare Worker that relays chat holds the same value. Unset = chat
    /// is disabled: ticket requests answer 503 and the chat pages say so.
    #[serde(default, deserialize_with = "non_empty")]
    pub chat_ticket_key: Option<Arc<str>>,

    /// Serve `public/` from the app on Lambda too (`SERVE_STATIC=true`). Off in
    /// production, where Cloudflare serves static files; PR previews turn it on
    /// because nothing sits in front of their function URL.
    #[serde(default)]
    pub serve_static: bool,

    /// Local bind port (default 8080); unused on Lambda.
    #[serde(default = "default_port")]
    #[validate(range(min = 1, message = "must be a valid port"))]
    pub port: u16,
}

fn default_port() -> u16 {
    8080
}

/// Reads an optional variable, treating an empty value as unset.
fn non_empty<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Arc<str>>, D::Error> {
    let value = Option::<Arc<str>>::deserialize(deserializer)?;
    Ok(value.filter(|v| !v.is_empty()))
}

/// `scheme://host[:port]` of `value` (a URL, or a bare host that gets
/// `https://`); `None` unless it is an http(s) URL with a host.
fn origin_of(value: &str) -> Option<Url> {
    let value = value.trim().trim_end_matches('/');
    let url = if value.contains("://") {
        Url::parse(value)
    } else {
        Url::parse(&format!("https://{value}"))
    }
    .ok()?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        return None;
    }
    Url::parse(&url.origin().ascii_serialization()).ok()
}

impl Default for Env {
    fn default() -> Self {
        Self::new()
    }
}

impl Env {
    /// Loads and validates the configuration, exiting the process if it is invalid.
    pub fn new() -> Self {
        let _ = dotenv();

        let env: Self = envy::from_env().unwrap_or_else(|e| {
            log::error!("{}, exiting ... ", e);
            std::process::exit(1);
        });

        env.validate().unwrap_or_else(|e| {
            log::error!("validation errors -> {}", AppError::Validation(e));
            log::warn!(
                "update the environment to resolve the above errors and try again, exiting ... "
            );
            std::process::exit(1);
        });

        env
    }

    /// The public origin: `PUBLIC_ORIGIN` when set, else `DOMAIN`. `None`
    /// when that is not a usable http(s) origin.
    pub fn origin(&self) -> Option<Url> {
        origin_of(self.public_origin.as_deref().unwrap_or(&self.domain))
    }
}

pub static ENV: LazyLock<Env> = LazyLock::new(Env::new);

#[cfg(test)]
mod tests {
    use super::origin_of;

    #[test]
    fn origins_keep_scheme_host_and_port_only() {
        let origin = |v| origin_of(v).map(|u| u.origin().ascii_serialization());
        assert_eq!(
            origin("https://vinuka.dev/").as_deref(),
            Some("https://vinuka.dev")
        );
        assert_eq!(origin("vinuka.dev").as_deref(), Some("https://vinuka.dev"));
        assert_eq!(
            origin("http://localhost:18080").as_deref(),
            Some("http://localhost:18080")
        );
        assert_eq!(origin("ftp://vinuka.dev"), None);
        assert_eq!(origin(""), None);
    }
}

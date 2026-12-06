//! The admin area's access control: passkey (WebAuthn) ceremonies, sessions,
//! invites, API tokens, signing in the iOS app and the cross-site request
//! check. Pages live in `pages::admin`, routes in `routes::admin`.
//!
//! Everything but API tokens (in Postgres) keeps its state in Redis and fails
//! closed: when Redis is unreachable the admin area answers 503, while public
//! pages keep working.

pub mod app;
pub mod csrf;
pub mod invite;
pub mod passkey;
pub mod session;
pub mod token;

use crate::error::AppError;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};

/// Length of a [`random_token`]: 32 bytes in unpadded base64url.
const TOKEN_LEN: usize = 43;

/// 32 random bytes from the OS generator, base64url-encoded without padding.
/// Used for session ids, invite tokens and ceremony ids.
///
/// # Panics
/// If the OS random number generator fails, which leaves nothing safe to do.
pub fn random_token() -> String {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).expect("OS random number generator failed");
    URL_SAFE_NO_PAD.encode(bytes)
}

/// Whether `value` has the shape of a [`random_token`], checked before it is
/// used in a Redis key.
pub fn is_token(value: &str) -> bool {
    value.len() == TOKEN_LEN
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// The error for a Redis failure in the admin area, which cannot work without it.
pub(crate) fn redis_unavailable(error: redis::RedisError) -> AppError {
    AppError::unavailable("the admin area is unavailable, try again later").with_source(error)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_distinct_and_recognised() {
        let (a, b) = (random_token(), random_token());
        assert_ne!(a, b);
        assert!(is_token(&a) && is_token(&b));

        assert!(!is_token(&a[1..]));
        assert!(!is_token(&format!("{}=", &a[1..])));
        assert!(!is_token(&format!("{}:", &a[1..])));
    }
}

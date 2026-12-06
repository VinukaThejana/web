//! Signing in the iOS app. A native app cannot run the passkey ceremony for
//! `vinuka.dev` without Apple's Associated Domains, so it signs in through
//! the browser instead, as OAuth's native-app flow with PKCE does
//! (RFC 7636, RFC 8252):
//!
//! 1. The app makes a random `verifier` and opens
//!    `/admin/app/authorize?challenge={base64url(SHA-256(verifier))}&state=…`
//!    in an `ASWebAuthenticationSession`. The person signs in with their
//!    passkey as usual and allows the app (`pages::admin::app`).
//! 2. That issues a [code](issue_code) bound to the user and the challenge,
//!    and redirects to [`CALLBACK`]`?code=…&state=…`, which only the app's
//!    session receives.
//! 3. The app trades the code and its verifier for an API token
//!    (`POST /api/v1/app/token`, see [`redeem`]). A code works once, for
//!    [`CODE_TTL_SECS`], and only with the verifier, so a code caught on the
//!    way is useless.
//!
//! Codes live in Redis at `{REDIS_SCHEMA}:app-code:{code}`.

use super::{is_token, random_token, redis_unavailable};
use crate::{
    cache::bounded,
    config::{ENV, state::AppState},
    error::AppError,
    util::security::secure_eq,
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use redis::RedisResult;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

/// Where codes are sent: the iOS app's URL scheme. Fixed here, never taken
/// from the request, so the page cannot be made to send a code elsewhere.
pub const CALLBACK: &str = "vkadmin://auth";

/// How long a code can be redeemed: 60 seconds.
pub const CODE_TTL_SECS: u64 = 60;

/// What a code stands for: who allowed the app, and the challenge its
/// verifier must match.
#[derive(Serialize, Deserialize)]
struct Grant {
    user_id: Uuid,
    challenge: String,
}

fn code_key(code: &str) -> String {
    format!("{}:app-code:{}", ENV.redis_schema, code)
}

/// Whether `challenge` has the shape of a PKCE S256 challenge: a SHA-256 in
/// unpadded base64url, which is also the shape of a [`random_token`]. The
/// app's `state` must have it too.
pub fn is_challenge(challenge: &str) -> bool {
    is_token(challenge)
}

/// Whether `verifier` is a valid PKCE verifier (43 to 128 unreserved
/// characters) whose S256 challenge is `challenge`.
fn verifies(verifier: &str, challenge: &str) -> bool {
    let well_formed = (43..=128).contains(&verifier.len())
        && verifier
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~'));
    let expected = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    well_formed && secure_eq(expected.as_bytes(), challenge.as_bytes())
}

/// Issues a code that [`redeem`] trades for a token of `user_id`, given the
/// verifier of `challenge` (which must pass [`is_challenge`]).
pub async fn issue_code(
    state: &AppState,
    user_id: Uuid,
    challenge: &str,
) -> Result<String, AppError> {
    let code = random_token();
    let grant = serde_json::to_string(&Grant {
        user_id,
        challenge: challenge.to_owned(),
    })
    .map_err(anyhow::Error::from)?;
    let mut conn = state.redis().await.map_err(redis_unavailable)?;
    let saved: RedisResult<()> = bounded(
        redis::cmd("SET")
            .arg(code_key(&code))
            .arg(grant)
            .arg("EX")
            .arg(CODE_TTL_SECS)
            .query_async(&mut conn),
    )
    .await;
    saved.map_err(redis_unavailable)?;
    Ok(code)
}

/// The user who allowed the app, if `code` is live and `verifier` matches
/// its challenge. The code is used up either way, so it cannot be guessed at.
pub async fn redeem(
    state: &AppState,
    code: &str,
    verifier: &str,
) -> Result<Option<Uuid>, AppError> {
    if !is_token(code) {
        return Ok(None);
    }
    let mut conn = state.redis().await.map_err(redis_unavailable)?;
    let grant: Option<String> = bounded(
        redis::cmd("GETDEL")
            .arg(code_key(code))
            .query_async(&mut conn),
    )
    .await
    .map_err(redis_unavailable)?;
    Ok(grant
        .and_then(|g| serde_json::from_str::<Grant>(&g).ok())
        .filter(|grant| verifies(verifier, &grant.challenge))
        .map(|grant| grant.user_id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verifiers_match_their_s256_challenge() {
        // RFC 7636, appendix B.
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        let challenge = "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM";
        assert!(is_challenge(challenge));
        assert!(verifies(verifier, challenge));

        assert!(!verifies(&verifier[1..], challenge), "too short");
        assert!(
            !verifies(&format!("{verifier}x"), challenge),
            "other verifier"
        );
        assert!(
            !verifies(&format!("{}+", &verifier[1..]), challenge),
            "bad character"
        );
        assert!(!verifies(verifier, &challenge[1..]));
        assert!(!is_challenge("not a challenge"));
    }
}

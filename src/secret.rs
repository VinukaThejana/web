//! One-time secret links, envshare style. The browser encrypts the secret
//! (AES-256-GCM, with a random key or one derived from the key and a
//! passphrase) and sends only `{ct, iv, salt}`; the key travels in the link's
//! fragment (`/s/{id}#k=…`), which browsers never send, so the server cannot
//! decrypt what it stores.
//!
//! A secret is a Redis hash at `{REDIS_SCHEMA}:secret:{id}` with fields `ct`,
//! `iv`, `salt` (empty without a passphrase), `reads` (opens left) and
//! `expires_at` (unix seconds), expiring with the key's TTL. [`open`]
//! returns it and uses up one read atomically, deleting it at the last one;
//! [`peek`] reads its metadata without using a read.

use crate::{
    cache::bounded,
    config::{ENV, state::AppState},
    error::AppError,
};
use base64::{
    Engine,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
};
use chrono::Utc;
use redis::{RedisResult, Script};
use serde::{Deserialize, Serialize};
use std::{ops::RangeInclusive, sync::LazyLock};

/// A secret id: 16 random bytes as unpadded base64url.
pub const ID_LEN: usize = 22;

/// Allowed lifetimes: one hour to seven days.
pub const TTL_SECS: RangeInclusive<u64> = 3600..=7 * 24 * 3600;

/// Allowed read limits.
pub const READS: RangeInclusive<u8> = 1..=10;

/// Largest ciphertext (GCM tag included) in bytes: 64 KiB. Secrets are text.
pub const MAX_CT_BYTES: usize = 64 * 1024;

/// Request body cap for `POST /api/secrets`: the base64 ciphertext plus room
/// for the other fields.
pub const BODY_LIMIT: usize = 96 * 1024;

/// AES-GCM IV and tag sizes, and the PBKDF2 salt size, in bytes.
const IV_BYTES: usize = 12;
const TAG_BYTES: usize = 16;
const SALT_BYTES: usize = 16;

/// A new secret as the browser sends it. Binary fields are standard base64.
#[derive(Debug, Deserialize)]
pub struct NewSecret {
    pub ct: String,
    pub iv: String,
    pub salt: Option<String>,
    pub ttl_secs: u64,
    pub reads: u8,
}

impl NewSecret {
    /// Checks the sizes and limits; the server cannot check anything else.
    pub fn check(&self) -> Result<(), AppError> {
        let bad = AppError::bad_request;
        let ct = decoded_len(&self.ct).ok_or_else(|| bad("ct must be base64"))?;
        if !(TAG_BYTES + 1..=MAX_CT_BYTES).contains(&ct) {
            return Err(bad("the secret must be 1 byte to 64 KiB"));
        }
        if decoded_len(&self.iv) != Some(IV_BYTES) {
            return Err(bad("iv must be 12 bytes of base64"));
        }
        if let Some(salt) = &self.salt
            && decoded_len(salt) != Some(SALT_BYTES)
        {
            return Err(bad("salt must be 16 bytes of base64"));
        }
        if !TTL_SECS.contains(&self.ttl_secs) {
            return Err(bad("ttl_secs must be 3600 to 604800"));
        }
        if !READS.contains(&self.reads) {
            return Err(bad("reads must be 1 to 10"));
        }
        Ok(())
    }
}

fn decoded_len(value: &str) -> Option<usize> {
    STANDARD.decode(value).ok().map(|bytes| bytes.len())
}

/// A stored secret's public metadata, read without using a read.
#[derive(Debug, Clone, Copy)]
pub struct Meta {
    pub has_passphrase: bool,
    pub reads_left: u8,
    pub expires_at: i64,
}

/// An opened secret: what the browser needs to decrypt it, and what is left.
#[derive(Debug, Serialize)]
pub struct Opened {
    pub ct: String,
    pub iv: String,
    pub salt: Option<String>,
    pub reads_left: u8,
    pub expires_at: i64,
}

/// A new random secret id.
///
/// # Panics
/// If the OS random number generator fails.
pub fn new_id() -> String {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).expect("OS random number generator failed");
    URL_SAFE_NO_PAD.encode(bytes)
}

/// Whether `id` has the shape of a secret id; checked before any Redis call.
pub fn is_id(id: &str) -> bool {
    id.len() == ID_LEN
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn key(id: &str) -> String {
    format!("{}:secret:{}", ENV.redis_schema, id)
}

/// The error for a Redis failure: secrets cannot work without it.
fn unavailable(error: redis::RedisError) -> AppError {
    AppError::unavailable("secrets are unavailable, try again later").with_source(error)
}

/// Stores `secret` (already [checked](NewSecret::check)) under a new id and
/// returns the id and its expiry (unix seconds).
pub async fn create(state: &AppState, secret: &NewSecret) -> Result<(String, i64), AppError> {
    let id = new_id();
    let expires_at = Utc::now().timestamp() + secret.ttl_secs as i64;
    let mut conn = state.redis().await.map_err(unavailable)?;
    let saved: RedisResult<()> = bounded(
        redis::pipe()
            .atomic()
            .hset_multiple(
                key(&id),
                &[
                    ("ct", secret.ct.as_str()),
                    ("iv", secret.iv.as_str()),
                    ("salt", secret.salt.as_deref().unwrap_or_default()),
                    ("reads", &secret.reads.to_string()),
                    ("expires_at", &expires_at.to_string()),
                ],
            )
            .ignore()
            .expire(key(&id), secret.ttl_secs as i64)
            .ignore()
            .query_async(&mut conn),
    )
    .await;
    saved.map_err(unavailable)?;
    Ok((id, expires_at))
}

/// The metadata of secret `id`, or `None` once it is gone. Uses no read.
pub async fn peek(state: &AppState, id: &str) -> Result<Option<Meta>, AppError> {
    if !is_id(id) {
        return Ok(None);
    }
    let mut conn = state.redis().await.map_err(unavailable)?;
    let (salt, reads, expires_at): (Option<String>, Option<u8>, Option<i64>) = bounded(
        redis::cmd("HMGET")
            .arg(key(id))
            .arg(&["salt", "reads", "expires_at"])
            .query_async(&mut conn),
    )
    .await
    .map_err(unavailable)?;
    Ok(reads.zip(expires_at).map(|(reads_left, expires_at)| Meta {
        has_passphrase: salt.is_some_and(|s| !s.is_empty()),
        reads_left,
        expires_at,
    }))
}

/// Reads secret `KEYS[1]` and uses up one read, deleting it when none are
/// left, in one step so two opens can never both get the last read. Returns
/// `{ct, iv, salt, reads_left, expires_at}`, or nil when it is gone. Setting
/// a hash field keeps the key's TTL.
static OPEN: LazyLock<Script> = LazyLock::new(|| {
    Script::new(
        r"
        local v = redis.call('HMGET', KEYS[1], 'ct', 'iv', 'salt', 'reads', 'expires_at')
        if not v[1] then return false end
        local left = tonumber(v[4]) - 1
        if left <= 0 then
          redis.call('DEL', KEYS[1])
          left = 0
        else
          redis.call('HSET', KEYS[1], 'reads', left)
        end
        return {v[1], v[2], v[3], left, v[5]}
        ",
    )
});

/// Opens secret `id`, using up one read; `None` once it is gone.
pub async fn open(state: &AppState, id: &str) -> Result<Option<Opened>, AppError> {
    if !is_id(id) {
        return Ok(None);
    }
    let mut conn = state.redis().await.map_err(unavailable)?;
    let opened: Option<(String, String, String, u8, i64)> =
        bounded(OPEN.key(key(id)).invoke_async(&mut conn))
            .await
            .map_err(unavailable)?;
    Ok(opened.map(|(ct, iv, salt, reads_left, expires_at)| Opened {
        ct,
        iv,
        salt: (!salt.is_empty()).then_some(salt),
        reads_left,
        expires_at,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secret(ct_bytes: usize, ttl_secs: u64, reads: u8) -> NewSecret {
        NewSecret {
            ct: STANDARD.encode(vec![7u8; ct_bytes]),
            iv: STANDARD.encode([1u8; IV_BYTES]),
            salt: None,
            ttl_secs,
            reads,
        }
    }

    #[test]
    fn limits_hold_at_their_boundaries() {
        for ok in [secret(17, 3600, 1), secret(MAX_CT_BYTES, 604_800, 10)] {
            assert!(ok.check().is_ok(), "{ok:?}");
        }
        for bad in [
            secret(16, 3600, 1),
            secret(MAX_CT_BYTES + 1, 3600, 1),
            secret(32, 3599, 1),
            secret(32, 604_801, 1),
            secret(32, 3600, 0),
            secret(32, 3600, 11),
        ] {
            assert!(bad.check().is_err(), "{bad:?}");
        }
    }

    #[test]
    fn iv_and_salt_must_be_base64_of_the_right_size() {
        let mut s = secret(32, 3600, 1);
        s.salt = Some(STANDARD.encode([0u8; SALT_BYTES]));
        assert!(s.check().is_ok());

        s.salt = Some(STANDARD.encode([0u8; 15]));
        assert!(s.check().is_err());
        s.salt = None;
        s.iv = STANDARD.encode([0u8; 16]);
        assert!(s.check().is_err());
        s.iv = "not base64!".to_owned();
        assert!(s.check().is_err());
        let mut s = secret(32, 3600, 1);
        s.ct = URL_SAFE_NO_PAD.encode([0u8; 32]) + "-";
        assert!(s.check().is_err());
    }

    #[test]
    fn ids_are_22_base64url_characters() {
        let (a, b) = (new_id(), new_id());
        assert_ne!(a, b);
        assert!(is_id(&a) && is_id(&b));
        assert!(!is_id(&a[1..]));
        assert!(!is_id(&format!("{}:", &a[1..])));
        assert!(!is_id(&format!("{}/", &a[1..])));
    }
}

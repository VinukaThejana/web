//! One-time invites for co-writers. An owner creates one for a role; it is
//! stored at `{REDIS_SCHEMA}:invite:{token}` for [`TTL_SECS`] and taken with
//! `GETDEL` when used, so it works once. The set `{REDIS_SCHEMA}:invites`
//! indexes pending tokens for the users page; listing drops the tokens whose
//! invite has expired.

use super::{is_token, random_token, redis_unavailable};
use crate::{
    cache::bounded,
    config::{ENV, state::AppState},
    error::AppError,
    model::admin::Role,
};
use chrono::{DateTime, TimeDelta, Utc};
use redis::{RedisResult, aio::ConnectionManager};
use serde::{Deserialize, Serialize};

/// How long an invite stays usable: 48 hours.
pub const TTL_SECS: i64 = 48 * 60 * 60;

/// What an invite grants, and until when.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Invite {
    pub role: Role,
    pub expires_at: DateTime<Utc>,
}

impl Invite {
    /// An invite for `role` created at `now`.
    pub fn new(role: Role, now: DateTime<Utc>) -> Self {
        Self {
            role,
            expires_at: now + TimeDelta::seconds(TTL_SECS),
        }
    }

    /// Whether it can still be used at `now`. Redis expires the key at the
    /// same moment; this guards against a key that outlived its TTL.
    pub fn is_valid_at(&self, now: DateTime<Utc>) -> bool {
        now < self.expires_at
    }
}

/// A pending invite and its token, as listed on the users page.
#[derive(Debug, Clone)]
pub struct Pending {
    pub token: String,
    pub invite: Invite,
}

fn invite_key(token: &str) -> String {
    format!("{}:invite:{}", ENV.redis_schema, token)
}

fn index_key() -> String {
    format!("{}:invites", ENV.redis_schema)
}

async fn connect(state: &AppState) -> Result<ConnectionManager, AppError> {
    state.redis().await.map_err(redis_unavailable)
}

/// Creates an invite for `role` and returns its token.
pub async fn create(state: &AppState, role: Role) -> Result<String, AppError> {
    let token = random_token();
    let invite =
        serde_json::to_string(&Invite::new(role, Utc::now())).map_err(anyhow::Error::from)?;
    let mut conn = connect(state).await?;
    let created: RedisResult<()> = bounded(
        redis::pipe()
            .atomic()
            .set_ex(invite_key(&token), invite, TTL_SECS as u64)
            .ignore()
            .sadd(index_key(), &token)
            .ignore()
            .query_async(&mut conn),
    )
    .await;
    created.map_err(redis_unavailable)?;
    Ok(token)
}

/// The invite behind `token` if it is still usable, without using it up.
pub async fn peek(state: &AppState, token: &str) -> Result<Option<Invite>, AppError> {
    read(state, "GET", token).await
}

/// Uses up the invite behind `token`: returns it if it was still usable, and
/// it can never be used again either way.
pub async fn take(state: &AppState, token: &str) -> Result<Option<Invite>, AppError> {
    let invite = read(state, "GETDEL", token).await?;
    forget(state, &[token]).await;
    Ok(invite)
}

/// Revokes the invite behind `token`.
pub async fn revoke(state: &AppState, token: &str) -> Result<(), AppError> {
    if is_token(token) {
        let mut conn = connect(state).await?;
        let deleted: RedisResult<()> = bounded(
            redis::cmd("DEL")
                .arg(invite_key(token))
                .query_async(&mut conn),
        )
        .await;
        deleted.map_err(redis_unavailable)?;
        forget(state, &[token]).await;
    }
    Ok(())
}

/// Every usable invite, the one expiring last first.
pub async fn pending(state: &AppState) -> Result<Vec<Pending>, AppError> {
    let mut conn = connect(state).await?;
    let tokens: Vec<String> = bounded(
        redis::cmd("SMEMBERS")
            .arg(index_key())
            .query_async(&mut conn),
    )
    .await
    .map_err(redis_unavailable)?;
    if tokens.is_empty() {
        return Ok(Vec::new());
    }

    let keys: Vec<String> = tokens.iter().map(|t| invite_key(t)).collect();
    let values: Vec<Option<String>> = bounded(redis::cmd("MGET").arg(&keys).query_async(&mut conn))
        .await
        .map_err(redis_unavailable)?;

    let now = Utc::now();
    let mut pending = Vec::new();
    let mut gone = Vec::new();
    for (token, value) in tokens.iter().zip(values) {
        match value.and_then(|v| serde_json::from_str::<Invite>(&v).ok()) {
            Some(invite) if invite.is_valid_at(now) => pending.push(Pending {
                token: token.clone(),
                invite,
            }),
            _ => gone.push(token.as_str()),
        }
    }
    forget(state, &gone).await;

    pending.sort_by_key(|p| std::cmp::Reverse(p.invite.expires_at));
    Ok(pending)
}

/// Reads the invite behind `token` with `command` (`GET` or `GETDEL`),
/// returning it only while it is usable.
async fn read(state: &AppState, command: &str, token: &str) -> Result<Option<Invite>, AppError> {
    if !is_token(token) {
        return Ok(None);
    }
    let mut conn = connect(state).await?;
    let value: Option<String> = bounded(
        redis::cmd(command)
            .arg(invite_key(token))
            .query_async(&mut conn),
    )
    .await
    .map_err(redis_unavailable)?;

    Ok(value
        .and_then(|v| serde_json::from_str::<Invite>(&v).ok())
        .filter(|invite| invite.is_valid_at(Utc::now())))
}

/// Drops `tokens` from the index. Best effort: a leftover entry is only
/// listed until the next listing finds its invite gone.
async fn forget(state: &AppState, tokens: &[&str]) {
    if tokens.is_empty() {
        return;
    }
    let forgotten = async {
        let mut conn = state.redis().await?;
        bounded(
            redis::cmd("SREM")
                .arg(index_key())
                .arg(tokens)
                .query_async::<()>(&mut conn),
        )
        .await
    };
    if let Err(e) = forgotten.await {
        log::warn!("failed to drop used invites from {}: {:?}", index_key(), e);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invites_expire_after_48_hours() {
        let now = Utc::now();
        let invite = Invite::new(Role::Editor, now);
        assert!(invite.is_valid_at(now));
        assert!(invite.is_valid_at(now + TimeDelta::hours(47)));
        assert!(!invite.is_valid_at(now + TimeDelta::hours(48)));
        assert!(!invite.is_valid_at(now + TimeDelta::days(3)));
    }
}

//! Redis cache-aside helpers and key builders.
//!
//! The cache is an optimisation and fails open: a Redis error on a read is
//! logged and treated as a miss, and a failed write is logged and ignored, so
//! pages keep rendering from Postgres while Redis is down.
//!
//! Content entries (posts, projects, experiences) live under a generation
//! number stored at [`gen_key`]. Any content write bumps it with [`invalidate`],
//! so every reader moves to fresh keys and the old ones expire via [`TTL_SECS`].

pub mod experience;
pub mod post;
pub mod project;

use crate::{
    config::{
        ENV,
        state::{AppState, REDIS_TIMEOUT, redis_timeout},
    },
    error::AppError,
    util::{cloudflare, server_timing},
};
use redis::{RedisResult, Script, aio::ConnectionManager};
use serde::{Serialize, de::DeserializeOwned};
use std::{fmt::Display, sync::LazyLock};

/// Expiry applied to every cached entry that has one (30 days).
pub const TTL_SECS: i64 = 30 * 24 * 60 * 60;

/// Outcome of a cache operation; only used for logging.
pub enum Event {
    Hit,
    Miss,
    Set,
    Failed,
}

impl Display for Event {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Set => "cache set successfully",
            Self::Hit => "cache hit",
            Self::Miss => "cache miss",
            Self::Failed => "cache update failed",
        })
    }
}

impl Event {
    pub fn log(&self, key: &str) {
        match self {
            Self::Failed => log::error!("{}: {}", key, self),
            _ => log::info!("{}: {}", key, self),
        }
    }
}

/// Key holding the current content generation (a counter, never expires).
pub fn gen_key() -> String {
    format!("{}:gen", ENV.redis_schema)
}

/// Redis key of content entry `name` (e.g. `post:hello`) in `generation`.
fn content_key(schema: &str, generation: u64, name: &str) -> String {
    format!("{}:g{}:{}", schema, generation, name)
}

/// Runs one Redis call, failing it after [`REDIS_TIMEOUT`]. Its duration
/// counts as Redis time in the `Server-Timing` header.
pub(crate) async fn bounded<T>(call: impl Future<Output = RedisResult<T>>) -> RedisResult<T> {
    server_timing::redis(tokio::time::timeout(REDIS_TIMEOUT, call))
        .await
        .unwrap_or_else(|_| Err(redis_timeout()))
}

/// Reads the generation (`KEYS[1]`, `0` when unset) and that generation's
/// content entry in one round trip, returning `{generation, value or nil}`.
/// `ARGV[1]` is the schema and `ARGV[2]` the entry name; the key it builds
/// must match [`content_key`].
static READ: LazyLock<Script> = LazyLock::new(|| {
    Script::new(
        r"
        local generation = redis.call('GET', KEYS[1]) or '0'
        return {generation, redis.call('GET', ARGV[1] .. ':g' .. generation .. ':' .. ARGV[2])}
        ",
    )
});

/// Outcome of looking up a content entry.
enum Read<T> {
    Hit(T),
    /// Where to store the loaded value; `None` when Redis is unavailable.
    Miss(Option<Entry>),
}

/// One content entry, resolved to its key in the current generation.
struct Entry {
    conn: ConnectionManager,
    key: String,
}

impl Entry {
    /// Looks up entry `name` with one Redis command ([`READ`]). Redis errors and
    /// payloads that no longer deserialize count as a miss.
    async fn read<T: DeserializeOwned>(state: &AppState, name: &str) -> Read<T> {
        let read = async {
            let mut conn = state.redis().await?;
            let (generation, payload): (u64, Option<String>) = bounded(
                READ.key(gen_key())
                    .arg(&*ENV.redis_schema)
                    .arg(name)
                    .invoke_async(&mut conn),
            )
            .await?;
            RedisResult::Ok((conn, generation, payload))
        };
        let (conn, generation, payload) = match read.await {
            Ok(read) => read,
            Err(e) => {
                log::error!("{}: cache read failed, treating as a miss: {:?}", name, e);
                return Read::Miss(None);
            }
        };

        let key = content_key(&ENV.redis_schema, generation, name);
        match payload.map(|payload| serde_json::from_str(&payload)) {
            Some(Ok(value)) => {
                Event::Hit.log(&key);
                return Read::Hit(value);
            }
            Some(Err(e)) => log::warn!("{}: ignoring unreadable cache entry: {}", key, e),
            None => Event::Miss.log(&key),
        }
        Read::Miss(Some(Self { conn, key }))
    }

    /// Stores `value` as JSON with [`TTL_SECS`] expiry. Failures are logged, not returned.
    async fn set<T: Serialize>(&mut self, value: &T) {
        let payload = match serde_json::to_string(value) {
            Ok(payload) => payload,
            Err(e) => {
                log::error!("{}: failed to serialize: {}", self.key, e);
                return;
            }
        };
        let result = bounded(
            redis::cmd("SET")
                .arg(&self.key)
                .arg(payload)
                .arg("EX")
                .arg(TTL_SECS)
                .query_async(&mut self.conn),
        )
        .await;
        log_write(&self.key, result);
    }
}

/// Cache-aside read of content entry `name`: the cached value if there is one,
/// otherwise `load()`, which is cached only when it succeeds. Errors from
/// `load` (including "not found") are returned and never cached. A hit costs
/// one Redis round trip; `load` counts as Postgres time in `Server-Timing`.
pub async fn fetch<T, F>(
    state: &AppState,
    name: &str,
    load: impl FnOnce() -> F,
) -> Result<T, AppError>
where
    T: Serialize + DeserializeOwned,
    F: Future<Output = Result<T, AppError>>,
{
    let entry = match Entry::read(state, name).await {
        Read::Hit(value) => {
            server_timing::cache(server_timing::Cache::Hit);
            return Ok(value);
        }
        Read::Miss(entry) => entry,
    };
    server_timing::cache(server_timing::Cache::Miss);

    let value = server_timing::db(load()).await?;
    if let Some(mut entry) = entry {
        entry.set(&value).await;
    }
    Ok(value)
}

/// Makes all cached content stale after a post, project or experience write:
/// bumps the generation in Redis and purges the Cloudflare edge cache. Failures
/// are logged, never returned, so the write itself still succeeds.
pub async fn invalidate(state: &AppState) {
    let bumped = async {
        let mut conn = state.redis().await?;
        let generation: u64 =
            bounded(redis::cmd("INCR").arg(gen_key()).query_async(&mut conn)).await?;
        RedisResult::Ok(generation)
    };

    match bumped.await {
        Ok(generation) => log::info!("content cache generation is now {}", generation),
        Err(e) => log::error!(
            "CACHE INVALIDATION FAILED: could not bump {}, stale content may be served until it expires: {:?}",
            gen_key(),
            e
        ),
    }

    cloudflare::purge_everything(state.http()).await;
}

/// Logs the outcome of a cache write.
pub(crate) fn log_write(key: &str, result: RedisResult<()>) {
    match result {
        Ok(()) => Event::Set.log(key),
        Err(e) => {
            log::error!("{:?}", e);
            Event::Failed.log(key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::content_key;

    #[test]
    fn content_keys_change_with_the_generation() {
        assert_eq!(content_key("web", 0, "post:hello"), "web:g0:post:hello");
        assert_ne!(
            content_key("web", 1, "blog:2"),
            content_key("web", 2, "blog:2")
        );
    }
}

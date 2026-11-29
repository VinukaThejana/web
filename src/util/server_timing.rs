//! `Server-Timing` response header, for reading request timings in browser devtools.
//!
//! [`layer`] gives each request an accumulator in a task-local; [`db`] and
//! [`redis`] add the duration of the awaits they wrap, and [`cache`] records
//! whether `cache::fetch` was served from Redis. Outside a request (or in a
//! spawned task) the helpers still run their future but record nothing.
//! The header only carries durations and hit/miss, never request data.

use axum::{
    extract::Request,
    http::{HeaderName, HeaderValue},
    middleware::Next,
    response::Response,
};
use std::{
    cell::Cell,
    fmt::Write,
    time::{Duration, Instant},
};

const SERVER_TIMING: HeaderName = HeaderName::from_static("server-timing");

tokio::task_local! {
    static TIMINGS: Cell<Timings>;
}

/// Whether a `cache::fetch` was answered from Redis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cache {
    Hit,
    Miss,
}

/// Time one request spent waiting on Postgres and Redis, summed over calls
/// (so concurrent calls can add up to more than the wall time).
#[derive(Clone, Copy, Default)]
struct Timings {
    db: Duration,
    redis: Duration,
    /// `Miss` if any fetch in the request missed, else `Hit` if any hit.
    cache: Option<Cache>,
}

impl Timings {
    /// The header value: `total` always; `db`, `redis` and `cache` only when used.
    fn header(&self, total: Duration) -> String {
        let mut value = format!("total;dur={}", millis(total));
        for (name, spent) in [("db", self.db), ("redis", self.redis)] {
            if !spent.is_zero() {
                let _ = write!(value, ", {};dur={}", name, millis(spent));
            }
        }
        if let Some(cache) = self.cache {
            let desc = match cache {
                Cache::Hit => "hit",
                Cache::Miss => "miss",
            };
            let _ = write!(value, ", cache;desc={}", desc);
        }
        value
    }
}

/// Milliseconds with one decimal, as `Server-Timing` expects.
fn millis(duration: Duration) -> String {
    format!("{:.1}", duration.as_secs_f64() * 1000.0)
}

/// Updates the current request's timings, if there is one.
fn update(change: impl FnOnce(&mut Timings)) {
    let _ = TIMINGS.try_with(|cell| {
        let mut timings = cell.get();
        change(&mut timings);
        cell.set(timings);
    });
}

/// Awaits `work`, adding the time it took via `add`.
async fn timed<T>(work: impl Future<Output = T>, add: fn(&mut Timings, Duration)) -> T {
    let start = Instant::now();
    let output = work.await;
    let spent = start.elapsed();
    update(|timings| add(timings, spent));
    output
}

/// Awaits `work`, counting its duration as Postgres time.
pub async fn db<T>(work: impl Future<Output = T>) -> T {
    timed(work, |timings, spent| timings.db += spent).await
}

/// Awaits `work`, counting its duration as Redis time.
pub async fn redis<T>(work: impl Future<Output = T>) -> T {
    timed(work, |timings, spent| timings.redis += spent).await
}

/// Records a `cache::fetch` outcome; one miss makes the whole request a miss.
pub fn cache(outcome: Cache) {
    update(|timings| {
        if timings.cache != Some(Cache::Miss) {
            timings.cache = Some(outcome);
        }
    });
}

/// Middleware that times the request and sets `Server-Timing` on its response.
pub async fn layer(request: Request, next: Next) -> Response {
    let start = Instant::now();
    let (mut response, timings) = TIMINGS
        .scope(Cell::new(Timings::default()), async {
            let response = next.run(request).await;
            (response, TIMINGS.with(Cell::get))
        })
        .await;

    if let Ok(value) = HeaderValue::from_str(&timings.header(start.elapsed())) {
        response.headers_mut().insert(SERVER_TIMING, value);
    }
    response
}

#[cfg(test)]
mod tests {
    use super::{Cache, Timings};
    use std::time::Duration;

    #[test]
    fn header_lists_only_what_the_request_used() {
        let ms = Duration::from_millis;
        assert_eq!(Timings::default().header(ms(3)), "total;dur=3.0");

        let timings = Timings {
            db: ms(12),
            redis: Duration::from_micros(1500),
            cache: Some(Cache::Miss),
        };
        assert_eq!(
            timings.header(ms(20)),
            "total;dur=20.0, db;dur=12.0, redis;dur=1.5, cache;desc=miss"
        );
    }

    #[tokio::test]
    async fn one_miss_makes_the_request_a_miss() {
        let outcome = super::TIMINGS
            .scope(Default::default(), async {
                super::cache(Cache::Hit);
                super::cache(Cache::Miss);
                super::cache(Cache::Hit);
                super::TIMINGS.with(|cell| cell.get().cache)
            })
            .await;
        assert_eq!(outcome, Some(Cache::Miss));
    }
}

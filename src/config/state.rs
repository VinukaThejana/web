use super::{ENV, on_lambda};
use crate::util::server_timing;
use redis::aio::{ConnectionManager, ConnectionManagerConfig};
use reqwest::redirect::Policy;
use std::{str::FromStr, sync::Arc, time::Duration};
use tokio::sync::OnceCell;

/// Upper bound for connecting to Redis and for each Redis command. The cache
/// is optional, so a slow Redis must cost little.
pub const REDIS_TIMEOUT: Duration = Duration::from_secs(1);

/// Outbound HTTP bounds; the total stays under the 10s request timeout.
const HTTP_CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
const HTTP_TIMEOUT: Duration = Duration::from_secs(8);

/// How long a request waits for a Postgres connection before failing.
const DB_ACQUIRE_TIMEOUT: Duration = Duration::from_secs(3);

/// Shared clients, cheap to clone. Redis, Postgres and S3 connect lazily on
/// first use so a cold Lambda start only pays for what the request needs.
#[derive(Clone)]
pub struct AppState {
    rd: redis::Client,
    rd_conn: Arc<OnceCell<ConnectionManager>>,
    db: Arc<OnceCell<sqlx::PgPool>>,
    s3: Arc<OnceCell<aws_sdk_s3::Client>>,
    http: reqwest::Client,
    http_no_redirect: reqwest::Client,
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

impl AppState {
    pub fn new() -> Self {
        let rd = redis::Client::open(&*ENV.redis_url).unwrap_or_else(|e| {
            log::error!("failed to open redis client: {:?}", e);
            std::process::exit(1);
        });

        let http = http_client()
            .build()
            .expect("failed to build reqwest client");
        let http_no_redirect = http_client()
            .redirect(Policy::none())
            .build()
            .expect("failed to build no-redirect reqwest client");

        Self {
            rd,
            rd_conn: Arc::new(OnceCell::new()),
            db: Arc::new(OnceCell::new()),
            s3: Arc::new(OnceCell::new()),
            http,
            http_no_redirect,
        }
    }

    /// Uses `rd` for Redis instead of `REDIS_URL`, e.g. a test pointing at an
    /// unreachable server.
    pub fn with_redis(mut self, rd: redis::Client) -> Self {
        self.rd = rd;
        self.rd_conn = Arc::new(OnceCell::new());
        self
    }

    /// Uses `pool` instead of connecting to `DB_URL`, e.g. a test's database.
    pub fn with_db(mut self, pool: sqlx::PgPool) -> Self {
        self.db = Arc::new(OnceCell::new_with(Some(pool)));
        self
    }

    pub fn http(&self) -> &reqwest::Client {
        &self.http
    }

    /// Client that does not follow redirects; used to resolve share links by hand.
    pub fn http_no_redirect(&self) -> &reqwest::Client {
        &self.http_no_redirect
    }

    /// Shared connection that reconnects by itself after Redis drops it. A
    /// failed first connect is returned, not cached, so the next request
    /// retries; it gives up after [`REDIS_TIMEOUT`]. Counts as Redis time in
    /// `Server-Timing` (only the first call, which connects, takes any).
    pub async fn redis(&self) -> Result<ConnectionManager, redis::RedisError> {
        let config = ConnectionManagerConfig::new()
            .set_connection_timeout(REDIS_TIMEOUT)
            .set_response_timeout(REDIS_TIMEOUT)
            .set_number_of_retries(0);
        let connect = self
            .rd_conn
            .get_or_try_init(|| ConnectionManager::new_with_config(self.rd.clone(), config));

        match server_timing::redis(tokio::time::timeout(REDIS_TIMEOUT, connect)).await {
            Ok(conn) => Ok(conn?.clone()),
            Err(_) => Err(redis_timeout()),
        }
    }

    /// The Postgres pool. On Lambda (one request at a time per instance, frozen
    /// between invocations) a single connection with short lifetimes; elsewhere
    /// up to 5 connections with sqlx's default idle and lifetime limits. A
    /// failed connect is returned, not cached, so the next request retries.
    pub async fn db(&self) -> Result<&sqlx::PgPool, sqlx::Error> {
        self.db
            .get_or_try_init(|| async {
                let options = sqlx::postgres::PgConnectOptions::from_str(&ENV.db_url)?
                    .options([("search_path", ENV.db_schema.to_string())]);

                let pool = if on_lambda() {
                    sqlx::postgres::PgPoolOptions::new()
                        .max_connections(1)
                        .min_connections(1)
                        .idle_timeout(Duration::from_secs(5))
                        .max_lifetime(Duration::from_secs(8))
                } else {
                    sqlx::postgres::PgPoolOptions::new().max_connections(5)
                };

                pool.acquire_timeout(DB_ACQUIRE_TIMEOUT)
                    .connect_with(options)
                    .await
            })
            .await
    }

    /// S3 client pointed at Cloudflare R2.
    pub async fn s3(&self) -> &aws_sdk_s3::Client {
        self.s3
            .get_or_init(|| async {
                let config = aws_config::from_env()
                    .endpoint_url(&*ENV.cloudflare_endpoint)
                    .credentials_provider(aws_sdk_s3::config::Credentials::new(
                        &*ENV.cloudflare_access_key_id,
                        &*ENV.cloudflare_access_key_secret,
                        None,
                        None,
                        "R2",
                    ))
                    .region("auto")
                    .load()
                    .await;

                aws_sdk_s3::Client::new(&config)
            })
            .await
    }
}

/// Builder shared by both HTTP clients, so they get the same timeouts.
fn http_client() -> reqwest::ClientBuilder {
    reqwest::Client::builder()
        .connect_timeout(HTTP_CONNECT_TIMEOUT)
        .timeout(HTTP_TIMEOUT)
}

/// The error reported when a Redis call exceeds [`REDIS_TIMEOUT`].
pub fn redis_timeout() -> redis::RedisError {
    redis::RedisError::from((redis::ErrorKind::IoError, "redis call timed out"))
}

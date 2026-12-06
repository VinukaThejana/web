pub mod auth;
pub mod contact;
pub mod feed;
pub mod me;
pub mod metadata;
pub mod newsletter;
pub mod posts;
pub mod secret;
pub mod short;
pub mod sitemap;
pub mod upload;
pub mod v1;

use crate::config::state::AppState;
use axum::{
    Json,
    extract::State,
    http::{StatusCode, header},
    response::IntoResponse,
};
use serde_json::json;
use std::time::Duration;

/// Upper bound for each dependency check, so a health probe stays cheap.
const HEALTH_TIMEOUT: Duration = Duration::from_secs(2);

/// `GET /api/health`: runs `SELECT 1` on Postgres and `PING` on Redis
/// concurrently. 200 `{"status":"ok","db":"ok","redis":"ok"}` when both
/// answer within [`HEALTH_TIMEOUT`], else 503 with `"error"` for the failed one.
pub async fn health(State(state): State<AppState>) -> impl IntoResponse {
    let db = async {
        let pool = state.db().await.map_err(|e| e.to_string())?;
        sqlx::query("SELECT 1")
            .execute(pool)
            .await
            .map(drop)
            .map_err(|e| e.to_string())
    };
    let redis = async {
        let mut conn = state.redis().await.map_err(|e| e.to_string())?;
        redis::cmd("PING")
            .query_async::<String>(&mut conn)
            .await
            .map(drop)
            .map_err(|e| e.to_string())
    };
    let (db, redis) = tokio::join!(check("db", db), check("redis", redis));

    let status = if db && redis {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };
    let label = |ok: bool| if ok { "ok" } else { "error" };
    (
        status,
        [(header::CONTENT_TYPE, "application/json")],
        Json(json!({
            "status": label(db && redis),
            "db": label(db),
            "redis": label(redis),
        })),
    )
}

/// Runs one health check under [`HEALTH_TIMEOUT`], logging why it failed.
async fn check(name: &str, probe: impl Future<Output = Result<(), String>>) -> bool {
    match tokio::time::timeout(HEALTH_TIMEOUT, probe).await {
        Ok(Ok(())) => true,
        Ok(Err(e)) => {
            log::warn!("health: {} check failed: {}", name, e);
            false
        }
        Err(_) => {
            log::warn!("health: {} check timed out", name);
            false
        }
    }
}

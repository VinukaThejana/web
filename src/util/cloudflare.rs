//! Cloudflare edge cache purging.

use crate::config::ENV;
use serde_json::json;

const API_BASE: &str = "https://api.cloudflare.com/client/v4";

/// Purges everything Cloudflare has cached for the zone, so edited content is
/// served fresh. A no-op unless `CLOUDFLARE_ZONE_ID` and `CLOUDFLARE_PURGE_TOKEN`
/// are both set. Failures are logged, never returned.
pub async fn purge_everything(http: &reqwest::Client) {
    let (Some(zone), Some(token)) = (&ENV.cloudflare_zone_id, &ENV.cloudflare_purge_token) else {
        log::debug!("cloudflare purge skipped: zone id or purge token not set");
        return;
    };

    match purge(http, API_BASE, zone, token).await {
        Ok(()) => log::info!("cloudflare cache purged"),
        Err(e) => log::error!("cloudflare cache purge failed: {:?}", e),
    }
}

async fn purge(http: &reqwest::Client, base: &str, zone: &str, token: &str) -> reqwest::Result<()> {
    http.post(format!("{}/zones/{}/purge_cache", base, zone))
        .bearer_auth(token)
        .json(&json!({ "purge_everything": true }))
        .send()
        .await?
        .error_for_status()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::purge;
    use axum::{Router, http::HeaderMap, http::StatusCode, routing::post};
    use std::sync::{Arc, Mutex};

    /// Serves `status` on the purge endpoint and records the auth header and body.
    async fn mock(status: StatusCode) -> (String, Arc<Mutex<Option<(String, String)>>>) {
        let seen = Arc::new(Mutex::new(None));
        let recorder = seen.clone();
        let app = Router::new().route(
            "/zones/zone-1/purge_cache",
            post(move |headers: HeaderMap, body: String| async move {
                let auth = headers["authorization"].to_str().unwrap().to_owned();
                *recorder.lock().unwrap() = Some((auth, body));
                status
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        (base, seen)
    }

    #[tokio::test]
    async fn sends_a_purge_everything_request() {
        let (base, seen) = mock(StatusCode::OK).await;

        purge(&reqwest::Client::new(), &base, "zone-1", "secret")
            .await
            .unwrap();

        let (auth, body) = seen.lock().unwrap().clone().unwrap();
        assert_eq!(auth, "Bearer secret");
        assert_eq!(body, r#"{"purge_everything":true}"#);
    }

    #[tokio::test]
    async fn reports_an_api_error() {
        let (base, _) = mock(StatusCode::FORBIDDEN).await;

        assert!(
            purge(&reqwest::Client::new(), &base, "zone-1", "bad")
                .await
                .is_err()
        );
    }
}

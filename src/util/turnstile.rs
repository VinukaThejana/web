use crate::config::ENV;
use ulid::Ulid;

const SITEVERIFY_URL: &str = "https://challenges.cloudflare.com/turnstile/v0/siteverify";

/// Verifies a Cloudflare Turnstile `token` submitted from `ip`. Any transport or
/// verification failure is logged and reported as `false`.
pub async fn cloudflare_verify(client: &reqwest::Client, token: &str, ip: &str) -> bool {
    let idempotency_key = Ulid::new().to_string();

    let response = match client
        .post(SITEVERIFY_URL)
        .form(&[
            ("secret", &*ENV.turnstile_site_secret),
            ("response", token),
            ("remoteip", ip),
            ("idempotency_key", &idempotency_key),
        ])
        .send()
        .await
    {
        Ok(res) => res,
        Err(err) => {
            log::error!("cloudflare verification failed [ip: {}] : {:?}", ip, err);
            return false;
        }
    };

    let json: serde_json::Value = response.json().await.unwrap_or_default();
    let success = json
        .get("success")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    if !success {
        log::error!("cloudflare verification failed [ip: {}] : {:?}", ip, json);
        return false;
    }

    log::info!("cloudflare verification success [ip: {}]", ip);
    true
}

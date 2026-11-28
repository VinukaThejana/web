//! Minimal Resend API client (transactional email and audience contacts),
//! sent through the shared reqwest client.

use crate::config::ENV;
use reqwest::header::USER_AGENT;
use serde::Serialize;

const API_BASE: &str = "https://api.resend.com";
const CLIENT_NAME: &str = concat!(env!("CARGO_PKG_NAME"), "/", env!("CARGO_PKG_VERSION"));

/// Body of `POST /emails`.
#[derive(Debug, Serialize)]
pub struct Email<'a> {
    /// Sender, optionally with a display name: `Name <sender@domain>`.
    pub from: &'a str,
    pub to: &'a [&'a str],
    pub subject: &'a str,
    pub html: &'a str,
}

/// Body of `POST /audiences/{audience_id}/contacts`.
#[derive(Debug, Serialize)]
pub struct Contact<'a> {
    pub email: &'a str,
    pub unsubscribed: bool,
}

/// Sends `email`.
pub async fn send_email(http: &reqwest::Client, email: &Email<'_>) -> anyhow::Result<()> {
    post(http, API_BASE, &ENV.resend_api_key, "/emails", email).await
}

/// Adds `contact` to the audience `audience_id`.
pub async fn create_contact(
    http: &reqwest::Client,
    audience_id: &str,
    contact: &Contact<'_>,
) -> anyhow::Result<()> {
    let path = format!("/audiences/{}/contacts", audience_id);
    post(http, API_BASE, &ENV.resend_api_key, &path, contact).await
}

/// POSTs `body` as JSON. A non-2xx answer is an error carrying Resend's reply.
async fn post(
    http: &reqwest::Client,
    base: &str,
    api_key: &str,
    path: &str,
    body: &impl Serialize,
) -> anyhow::Result<()> {
    let response = http
        .post(format!("{}{}", base, path))
        .bearer_auth(api_key)
        .header(USER_AGENT, CLIENT_NAME)
        .json(body)
        .send()
        .await?;

    let status = response.status();
    if status.is_success() {
        return Ok(());
    }
    let reply = response.text().await.unwrap_or_default();
    anyhow::bail!("resend {} failed with {}: {}", path, status, reply)
}

#[cfg(test)]
mod tests {
    use super::{Contact, Email, post};
    use axum::{
        Router,
        http::{HeaderMap, StatusCode, Uri},
    };
    use std::sync::{Arc, Mutex};

    type Seen = Arc<Mutex<Option<(String, String, String)>>>;

    /// Answers every request with `status` and records its path, auth header and body.
    async fn mock(status: StatusCode) -> (String, Seen) {
        let seen: Seen = Arc::default();
        let recorder = seen.clone();
        let app = Router::new().fallback(
            move |uri: Uri, headers: HeaderMap, body: String| async move {
                let auth = headers["authorization"].to_str().unwrap().to_owned();
                *recorder.lock().unwrap() = Some((uri.path().to_owned(), auth, body));
                status
            },
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        (base, seen)
    }

    #[tokio::test]
    async fn sends_an_email_request() {
        let (base, seen) = mock(StatusCode::OK).await;
        let email = Email {
            from: "site <form@example.com>",
            to: &["me@example.com"],
            subject: "hi",
            html: "<p>hello</p>",
        };

        post(&reqwest::Client::new(), &base, "key", "/emails", &email)
            .await
            .unwrap();

        let (path, auth, body) = seen.lock().unwrap().clone().unwrap();
        assert_eq!(path, "/emails");
        assert_eq!(auth, "Bearer key");
        assert_eq!(
            body,
            r#"{"from":"site <form@example.com>","to":["me@example.com"],"subject":"hi","html":"<p>hello</p>"}"#
        );
    }

    #[tokio::test]
    async fn reports_an_api_error() {
        let (base, _) = mock(StatusCode::UNPROCESSABLE_ENTITY).await;
        let contact = Contact {
            email: "a@example.com",
            unsubscribed: false,
        };

        let path = "/audiences/aud-1/contacts";
        let result = post(&reqwest::Client::new(), &base, "key", path, &contact).await;

        assert!(result.is_err());
    }
}

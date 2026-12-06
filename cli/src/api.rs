//! The site's token API (`/api/me`, `/api/v1/*`), called with an API token
//! from `/admin/account`. Errors carry the server's `message`.

use anyhow::{Context, Result, bail};
use reqwest::{Method, RequestBuilder, Response, StatusCode, header};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::json;

/// The site at `origin`, called with `token`.
pub struct Api {
    http: reqwest::Client,
    pub origin: String,
    token: String,
}

/// Who a token acts as (`GET /api/me`).
#[derive(Debug, Deserialize)]
pub struct Me {
    pub name: String,
    pub role: String,
    pub sections: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct CreatedLink {
    pub path: String,
}

#[derive(Debug, Deserialize)]
pub struct Presigned {
    pub url: String,
    pub public_url: String,
}

/// A created secret or guest link: its site path, which the caller puts
/// after the origin and before the `#k=` fragment.
#[derive(Debug, Deserialize)]
pub struct Created {
    pub path: String,
}

/// A secret as `POST /api/v1/secrets` takes it.
#[derive(Debug, Serialize)]
pub struct NewSecret<'a> {
    #[serde(flatten)]
    pub sealed: &'a crate::crypto::Sealed,
    pub ttl_secs: u64,
    pub reads: u8,
}

impl Api {
    pub fn new(origin: &str, token: String) -> Result<Self> {
        let http = reqwest::Client::builder()
            .user_agent(concat!("vk/", env!("CARGO_PKG_VERSION")))
            .build()?;
        Ok(Self {
            http,
            origin: origin.trim_end_matches('/').to_owned(),
            token,
        })
    }

    fn request(&self, method: Method, path: &str) -> RequestBuilder {
        self.http
            .request(method, format!("{}{path}", self.origin))
            .bearer_auth(&self.token)
    }

    pub async fn me(&self) -> Result<Me> {
        read(self.request(Method::GET, "/api/me").send().await?).await
    }

    pub async fn create_link(
        &self,
        url: &str,
        key: Option<&str>,
        description: Option<&str>,
    ) -> Result<CreatedLink> {
        let body = json!({ "url": url, "key": key, "description": description });
        let request = self.request(Method::POST, "/api/v1/links").json(&body);
        read(request.send().await?).await
    }

    pub async fn presign(&self, path: &str, content_type: &str, length: u64) -> Result<Presigned> {
        let body = json!({ "path": path, "content_type": content_type, "content_length": length });
        let request = self
            .request(Method::POST, "/api/v1/assets/presign")
            .json(&body);
        read(request.send().await?).await
    }

    /// `PUT`s `bytes` to a presigned URL with the headers it was signed for.
    pub async fn upload(&self, url: &str, content_type: &str, bytes: Vec<u8>) -> Result<()> {
        let response = self
            .http
            .put(url)
            .header(header::CONTENT_TYPE, content_type)
            .header(header::IF_NONE_MATCH, "*")
            .body(bytes)
            .send()
            .await?;
        match response.status() {
            status if status.is_success() => Ok(()),
            StatusCode::PRECONDITION_FAILED => bail!("a file already exists at that path"),
            status => bail!("storage refused the upload ({status})"),
        }
    }

    pub async fn create_secret(&self, secret: &NewSecret<'_>) -> Result<Created> {
        let request = self.request(Method::POST, "/api/v1/secrets").json(secret);
        read(request.send().await?).await
    }

    pub async fn create_guest(&self, room: &str) -> Result<Created> {
        let path = format!("/api/v1/chat/{room}/guests");
        read(self.request(Method::POST, &path).send().await?).await
    }
}

/// The JSON body of a successful `response`, or an error with the server's
/// `message`.
async fn read<T: DeserializeOwned>(response: Response) -> Result<T> {
    let status = response.status();
    if status.is_success() {
        return response
            .json()
            .await
            .context("unexpected response from the site");
    }
    #[derive(Deserialize)]
    struct Failure {
        message: String,
    }
    let message = match response.json::<Failure>().await {
        Ok(failure) => failure.message,
        Err(_) => status.to_string(),
    };
    match status {
        StatusCode::UNAUTHORIZED => {
            bail!("{message} (run `vk login` with a token from /admin/account)")
        }
        StatusCode::FORBIDDEN => bail!("{message} (create a token with that section)"),
        _ => bail!("{message} ({status})"),
    }
}

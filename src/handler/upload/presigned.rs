use crate::{
    config::{ENV, state::AppState},
    error::{AppError, JsonError},
    handler::auth::{BearerToken, has_api_token},
    model::r2,
};
use aws_sdk_s3::presigning::PresigningConfig;
use axum::{Json, extract::State, response::IntoResponse};
use serde_json::json;
use std::time::Duration;
use validator::Validate;

/// How long a presigned upload URL stays valid.
const UPLOAD_URL_TTL: Duration = Duration::from_secs(5 * 60);

/// What a presigned upload URL is signed for.
pub struct Upload<'a> {
    /// The object key, already validated.
    pub key: &'a str,
    /// MIME type the upload must be sent with; signed when given and not empty.
    pub content_type: Option<&'a str>,
    /// Exact size in bytes the upload must have; signed when given.
    pub content_length: Option<i64>,
}

/// A presigned R2 `PUT` URL for `upload` into `bucket`, valid for five
/// minutes. It signs `If-None-Match: *`, so the upload cannot overwrite an
/// existing object (R2 answers 412), plus the content type and length when
/// given: the uploader must send exactly those headers. Presigning is local;
/// nothing is sent to R2.
///
/// Shared by `POST /api/upload/storage` and the admin uploader.
pub async fn presign(
    client: &aws_sdk_s3::Client,
    bucket: &str,
    upload: Upload<'_>,
) -> Result<String, AppError> {
    let presigned = client
        .put_object()
        .bucket(bucket)
        .key(upload.key)
        .if_none_match("*")
        .set_content_type(
            upload
                .content_type
                .filter(|t| !t.is_empty())
                .map(str::to_owned),
        )
        .set_content_length(upload.content_length)
        .presigned(
            PresigningConfig::expires_in(UPLOAD_URL_TTL).map_err(AppError::from_generic_error)?,
        )
        .await
        .map_err(AppError::from_generic_error)?;

    Ok(presigned.uri().to_string())
}

/// `POST /api/upload/storage` (API token): returns a five-minute presigned
/// R2 PUT URL (see [`presign`]).
pub async fn run(
    State(state): State<AppState>,
    authorization: BearerToken,
    Json(payload): Json<r2::Payload>,
) -> Result<impl IntoResponse, JsonError> {
    if !has_api_token(&authorization) {
        return Err(AppError::unauthorized("invalid API token").into());
    }
    payload.validate()?;

    let upload = Upload {
        key: &payload.path,
        content_type: payload.content_type.as_deref(),
        content_length: payload.content_length,
    };
    let url = presign(state.s3().await, &ENV.cloudflare_bucket_name, upload).await?;

    Ok(Json(json!({ "url": url })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use aws_sdk_s3::config::{BehaviorVersion, Credentials, Region};

    /// The signed URL carries the overwrite guard and the exact type and size,
    /// so R2 rejects an upload that differs.
    #[tokio::test]
    async fn presigned_urls_sign_the_overwrite_guard_type_and_size() {
        let config = aws_sdk_s3::Config::builder()
            .behavior_version(BehaviorVersion::latest())
            .region(Region::new("auto"))
            .endpoint_url("https://account.r2.cloudflarestorage.com")
            .credentials_provider(Credentials::new("id", "secret", None, None, "test"))
            .build();
        let client = aws_sdk_s3::Client::from_conf(config);

        let upload = Upload {
            key: "posts/cover.png",
            content_type: Some("image/png"),
            content_length: Some(1234),
        };
        let url = presign(&client, "bucket", upload).await.unwrap();
        let url = url::Url::parse(&url).unwrap();
        assert!(url.path().ends_with("/posts/cover.png"), "{url}");

        let query: std::collections::HashMap<_, _> = url.query_pairs().into_owned().collect();
        assert_eq!(query["X-Amz-Expires"], "300");
        assert_eq!(
            query["X-Amz-SignedHeaders"],
            "content-length;content-type;host;if-none-match"
        );
        assert!(query.contains_key("X-Amz-Signature"));

        // An empty content type is not signed.
        let upload = Upload {
            key: "a.bin",
            content_type: Some(""),
            content_length: None,
        };
        let url = presign(&client, "bucket", upload).await.unwrap();
        assert!(
            url.contains("X-Amz-SignedHeaders=host%3Bif-none-match"),
            "{url}"
        );
    }
}

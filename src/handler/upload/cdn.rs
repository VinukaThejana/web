use crate::{
    config::{ENV, state::AppState},
    error::{AppError, JsonError},
    handler::auth::{BearerToken, has_api_token},
    model::cdn,
    util::IMG_EXTENSIONS,
};
use axum::{Json, extract::State, response::IntoResponse};
use serde_json::json;
use sha1::{Digest, Sha1};
use std::time::{SystemTime, UNIX_EPOCH};
use validator::Validate;

/// Cloudinary's `(cloud name, API key, API secret)`, or `None` when any of
/// the optional `CLOUDINARY_*` variables is unset.
pub fn cloudinary() -> Option<(&'static str, &'static str, &'static str)> {
    Some((
        ENV.cloudinary_cloud_name.as_deref()?,
        ENV.cloudinary_api_key.as_deref()?,
        ENV.cloudinary_api_secret.as_deref()?,
    ))
}

/// The Cloudinary public id of the image at `path` (the path without its
/// extension); a bad request unless `path` ends in an image extension.
pub fn image_public_id(path: &str) -> Result<&str, AppError> {
    let lowercase_path = path.to_lowercase();
    if !IMG_EXTENSIONS
        .iter()
        .any(|ext| lowercase_path.ends_with(ext))
    {
        return Err(AppError::bad_request("only image files are allowed"));
    }
    Ok(path.rsplit_once('.').map_or(path, |(stem, _)| stem))
}

/// Has Cloudinary fetch the image at `url` and store it under `path`, and
/// returns its auto-format/quality delivery URL. 503 when Cloudinary is not
/// configured. Shared by `POST /api/upload/cdn` and the admin uploader.
pub async fn fetch_into_cloudinary(
    state: &AppState,
    path: &str,
    url: &str,
) -> Result<String, AppError> {
    let Some((cloud_name, api_key, api_secret)) = cloudinary() else {
        return Err(AppError::unavailable("cdn uploads are not configured"));
    };
    let public_id = image_public_id(path)?;

    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| AppError::Other(e.into()))?
        .as_secs()
        .to_string();

    // Cloudinary signs the alphabetically sorted params followed by the API secret.
    let signature = hex::encode(Sha1::digest(format!(
        "public_id={}&timestamp={}&use_filename=true{}",
        public_id, timestamp, api_secret
    )));

    let form = [
        ("file", url),
        ("timestamp", timestamp.as_str()),
        ("api_key", api_key),
        ("public_id", public_id),
        ("use_filename", "true"),
        ("signature", signature.as_str()),
    ];

    let response = state
        .http()
        .post(format!(
            "https://api.cloudinary.com/v1_1/{}/image/upload",
            cloud_name
        ))
        .form(&form)
        .send()
        .await?;

    if !response.status().is_success() {
        return Err(AppError::Other(anyhow::anyhow!(
            "failed to upload image to cloudinary"
        )));
    }

    Ok(format!(
        "https://res.cloudinary.com/{}/image/upload/f_auto,q_auto/v1/{}",
        cloud_name,
        path.strip_prefix('/').unwrap_or(path)
    ))
}

/// `POST /api/upload/cdn` (API token): see [`fetch_into_cloudinary`]; 503
/// when Cloudinary is not configured.
pub async fn run(
    State(state): State<AppState>,
    authorization: BearerToken,
    Json(payload): Json<cdn::Payload>,
) -> Result<impl IntoResponse, JsonError> {
    if !has_api_token(&authorization) {
        return Err(AppError::unauthorized("invalid API token").into());
    }
    if cloudinary().is_none() {
        return Err(AppError::unavailable("cdn uploads are not configured").into());
    }
    payload.validate()?;

    let url = fetch_into_cloudinary(&state, &payload.path, &payload.url).await?;
    Ok(Json(json!({ "url": url })))
}

#[cfg(test)]
mod tests {
    use super::image_public_id;

    #[test]
    fn only_images_get_a_public_id() {
        assert_eq!(
            image_public_id("posts/a.b/cover.PNG").unwrap(),
            "posts/a.b/cover"
        );
        assert!(image_public_id("notes.pdf").is_err());
        assert!(image_public_id("png").is_err());
    }
}

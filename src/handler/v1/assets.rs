//! `/api/v1/assets` (assets): the R2 bucket's objects, copying an uploaded
//! image to Cloudinary, and deleting (owners only, as in the admin).
//! Uploading is [`super::presign_upload`] and then a `PUT` to its URL.

use crate::{
    admin::token::{Authorized, scope},
    config::state::AppState,
    error::{AppError, JsonError},
    handler::upload::{
        cdn::{self, cloudinary},
        objects::{self, Listing, PUBLIC_BASE},
    },
    model::{admin::Role, aws_object::AwsObject, r2::validate_object_key},
};
use axum::{
    Json,
    extract::{Query, State},
    http::StatusCode,
};
use serde::{Deserialize, Serialize};
use validator::Validate;

/// Objects per page.
const PAGE_SIZE: i32 = 50;

/// An object in the bucket.
#[derive(Debug, Serialize)]
pub struct Asset {
    pub path: String,
    /// Where it is served publicly.
    pub url: String,
    /// Bytes.
    pub size: usize,
    /// RFC 3339, when R2 reports it.
    pub modified: Option<String>,
    pub is_image: bool,
}

impl From<AwsObject> for Asset {
    fn from(object: AwsObject) -> Self {
        let is_image = object.is_image();
        // `AwsObject` says "Unknown" when R2 gave no date.
        let modified = (object.modified != "Unknown").then_some(object.modified);
        Self {
            url: format!("{PUBLIC_BASE}/{}", object.path),
            path: object.path,
            size: object.size,
            modified,
            is_image,
        }
    }
}

/// One page of objects, and what the caller may do with them.
#[derive(Debug, Serialize)]
pub struct AssetPage {
    pub objects: Vec<Asset>,
    /// Pass as `after` for the next page; `None` on the last one.
    pub next: Option<String>,
    /// Cloudinary is configured, so `POST /api/v1/assets/cdn` works.
    pub cdn: bool,
    /// The caller is an owner, so `DELETE /api/v1/assets` works.
    pub can_delete: bool,
}

#[derive(Debug, Deserialize)]
pub struct PageQuery {
    /// List the objects whose keys sort after this one.
    #[serde(default)]
    after: String,
}

/// `GET /api/v1/assets?after=`: one page of objects in key order.
pub async fn list(
    State(state): State<AppState>,
    Authorized { caller, .. }: Authorized<scope::Assets>,
    Query(query): Query<PageQuery>,
) -> Result<Json<AssetPage>, JsonError> {
    let Listing { objects, has_next } = objects::list(&state, &query.after, PAGE_SIZE).await?;
    let next = objects
        .last()
        .filter(|_| has_next)
        .map(|last| last.path.clone());
    Ok(Json(AssetPage {
        objects: objects.into_iter().map(Asset::from).collect(),
        next,
        cdn: cloudinary().is_some(),
        can_delete: caller.user.role == Role::Owner,
    }))
}

/// An uploaded image to copy to Cloudinary.
#[derive(Debug, Deserialize, Validate)]
pub struct CdnRequest {
    #[validate(custom(function = "validate_object_key"))]
    pub path: String,
}

#[derive(Debug, Serialize)]
pub struct CdnUrl {
    pub url: String,
}

/// `POST /api/v1/assets/cdn` with `{path}`: has Cloudinary fetch the
/// uploaded image and answers its delivery URL. 503 when Cloudinary is not
/// configured, 400 for a file that is not an image.
pub async fn copy_to_cdn(
    State(state): State<AppState>,
    _caller: Authorized<scope::Assets>,
    Json(request): Json<CdnRequest>,
) -> Result<Json<CdnUrl>, JsonError> {
    request.validate()?;
    let source = format!("{PUBLIC_BASE}/{}", request.path);
    let url = cdn::fetch_into_cloudinary(&state, &request.path, &source).await?;
    Ok(Json(CdnUrl { url }))
}

#[derive(Debug, Deserialize)]
pub struct ObjectKey {
    #[serde(default)]
    key: String,
}

/// `DELETE /api/v1/assets?key=` (owners): deletes the object `key`. Keys are
/// not checked against `validate_object_key`: older objects predate it.
pub async fn delete(
    State(state): State<AppState>,
    Authorized { caller, .. }: Authorized<scope::Assets>,
    Query(object): Query<ObjectKey>,
) -> Result<StatusCode, JsonError> {
    if caller.user.role != Role::Owner {
        return Err(AppError::forbidden("only owners may delete files").into());
    }
    if object.key.is_empty() {
        return Err(AppError::bad_request("no object key given").into());
    }
    objects::delete(&state, &object.key).await?;
    Ok(StatusCode::NO_CONTENT)
}

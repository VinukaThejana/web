//! `/admin/assets` (owners and editors): uploading files to R2, optionally
//! on to Cloudinary, and the bucket's objects. Only owners may delete.
//!
//! Uploads go straight from the browser to R2 with a presigned URL
//! (`public/assets/js/admin/assets.js`): the page asks
//! `POST /admin/assets/presign` for one, `PUT`s the file, then, for the CDN,
//! asks `POST /admin/assets/cdn` to have Cloudinary fetch it.

use super::{Shell, Tab, confirm};
use crate::{
    admin::session::{AdminSession, OwnerSession},
    config::{ENV, state::AppState},
    error::{AppError, HtmlError, JsonError},
    handler::upload::{
        cdn::{self, cloudinary},
        objects::{self, Listing, PUBLIC_BASE},
        presigned::{self, Upload},
    },
    model::{admin::Role, aws_object::AwsObject, r2::validate_object_key},
};
use askama::Template;
use axum::{
    Form, Json,
    extract::{Query, State},
    response::{Html, IntoResponse, Redirect, Response},
};
use serde::{Deserialize, Serialize};
use validator::Validate;

const PAGE: &str = "/admin/assets";

/// Objects per page of the listing.
const PAGE_SIZE: i32 = 24;

#[derive(Template)]
#[template(path = "admin/assets.html")]
pub struct Tmpl {
    pub shell: Shell,
    /// Offer Cloudinary as a destination (all `CLOUDINARY_*` variables set).
    pub cdn: bool,
    pub can_delete: bool,
    pub public_base: &'static str,
    /// `None` when listing the bucket failed; the uploader still works.
    pub objects: Option<Vec<AwsObject>>,
    /// The next page's link, when there is one.
    pub next: Option<String>,
}

#[derive(Deserialize)]
pub struct PageQuery {
    /// List the objects whose keys sort after this one.
    #[serde(default)]
    after: String,
}

/// `GET /admin/assets?after=`: the uploader and one page of objects.
pub async fn page(
    State(state): State<AppState>,
    session: AdminSession,
    Query(query): Query<PageQuery>,
) -> Result<impl IntoResponse, HtmlError> {
    let (objects, next) = match objects::list(&state, &query.after, PAGE_SIZE).await {
        Ok(Listing { objects, has_next }) => {
            let next = objects
                .last()
                .filter(|_| has_next)
                .map(|last| format!("{PAGE}?after={}", urlencoding::encode(&last.path)));
            (Some(objects), next)
        }
        Err(e) => {
            log::error!("listing the bucket failed: {e:?}");
            (None, None)
        }
    };
    let html = Tmpl {
        shell: Shell::new(&session, Tab::Assets),
        cdn: cloudinary().is_some(),
        can_delete: session.user.role == Role::Owner,
        public_base: PUBLIC_BASE,
        objects,
        next,
    }
    .render()?;
    Ok(Html(html))
}

/// A request for a presigned upload URL.
#[derive(Debug, Deserialize, Validate)]
pub struct PresignRequest {
    #[validate(custom(function = "validate_object_key"))]
    pub path: String,
    /// MIME type the upload will be sent with.
    pub content_type: Option<String>,
    /// Exact size of the upload in bytes.
    #[validate(range(min = 0, message = "content length cannot be negative"))]
    pub content_length: Option<i64>,
    /// The file goes on to Cloudinary, so it must be an image and Cloudinary
    /// configured; checked before anything is uploaded.
    #[serde(default)]
    pub cdn: bool,
}

/// A presigned upload URL and where the object will be public.
#[derive(Debug, Serialize)]
pub struct Presigned {
    pub url: String,
    pub public_url: String,
}

/// `POST /admin/assets/presign` (JSON): a five-minute presigned R2 `PUT` URL
/// that cannot overwrite an existing object (see [`presigned::presign`]).
pub async fn presign(
    State(state): State<AppState>,
    _session: AdminSession,
    Json(request): Json<PresignRequest>,
) -> Result<Json<Presigned>, JsonError> {
    request.validate()?;
    if request.cdn {
        if cloudinary().is_none() {
            return Err(AppError::unavailable("cdn uploads are not configured").into());
        }
        cdn::image_public_id(&request.path)?;
    }
    let upload = Upload {
        key: &request.path,
        content_type: request.content_type.as_deref(),
        content_length: request.content_length,
    };
    let url = presigned::presign(state.s3().await, &ENV.cloudflare_bucket_name, upload).await?;
    Ok(Json(Presigned {
        url,
        public_url: format!("{PUBLIC_BASE}/{}", request.path),
    }))
}

/// A request to copy an uploaded image to Cloudinary.
#[derive(Debug, Deserialize, Validate)]
pub struct CdnRequest {
    #[validate(custom(function = "validate_object_key"))]
    pub path: String,
}

/// The image's Cloudinary delivery URL.
#[derive(Debug, Serialize)]
pub struct CdnUrl {
    pub url: String,
}

/// `POST /admin/assets/cdn` (JSON): has Cloudinary fetch the uploaded object
/// at `path` from the bucket's public URL. 503 when Cloudinary is not configured.
pub async fn copy_to_cdn(
    State(state): State<AppState>,
    _session: AdminSession,
    Json(request): Json<CdnRequest>,
) -> Result<Json<CdnUrl>, JsonError> {
    request.validate()?;
    let source = format!("{PUBLIC_BASE}/{}", request.path);
    let url = cdn::fetch_into_cloudinary(&state, &request.path, &source).await?;
    Ok(Json(CdnUrl { url }))
}

/// The object to delete.
#[derive(Debug, Deserialize)]
pub struct ObjectKey {
    key: String,
}

impl ObjectKey {
    /// The key, unless it is empty. Not checked against
    /// [`validate_object_key`]: older objects may predate that rule.
    fn get(&self) -> Result<&str, AppError> {
        if self.key.is_empty() {
            Err(AppError::bad_request("no object key given"))
        } else {
            Ok(&self.key)
        }
    }
}

/// `GET /admin/assets/delete?key=` (owners): asks to confirm deleting an object.
pub async fn confirm_delete(
    owner: OwnerSession,
    Query(object): Query<ObjectKey>,
) -> Result<Response, HtmlError> {
    let key = object.get()?;
    confirm::render(confirm::Tmpl {
        shell: Shell::new(&owner.0, Tab::Assets),
        title: "Delete file",
        subject: confirm::Subject {
            mark: "F",
            name: key.to_owned(),
            detail: format!("{PUBLIC_BASE}/{key}"),
            mono: true,
            published: None,
        },
        message: format!(
            "Delete {key} from storage? Pages that use {PUBLIC_BASE}/{key} will show a broken link."
        ),
        action: format!("{PAGE}/delete"),
        key: Some(key.to_owned()),
        cancel: PAGE.to_owned(),
    })
}

/// `POST /admin/assets/delete` (owners): deletes the object `key`.
pub async fn delete(
    State(state): State<AppState>,
    _owner: OwnerSession,
    Form(object): Form<ObjectKey>,
) -> Result<Redirect, HtmlError> {
    objects::delete(&state, object.get()?).await?;
    Ok(Redirect::to(PAGE))
}

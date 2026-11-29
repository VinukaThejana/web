//! Listing and deleting objects in the R2 bucket, for the admin assets page.

use crate::{
    config::{ENV, state::AppState},
    error::AppError,
    model::aws_object::AwsObject,
};

/// Where the bucket's objects are served publicly: `{PUBLIC_BASE}/{key}`.
pub const PUBLIC_BASE: &str = "https://blob.vinuka.dev";

/// One page of objects in key order, and whether more follow.
pub struct Listing {
    pub objects: Vec<AwsObject>,
    pub has_next: bool,
}

/// Up to `limit` objects whose keys sort after `start_after` (empty: from the start).
pub async fn list(state: &AppState, start_after: &str, limit: i32) -> Result<Listing, AppError> {
    let output = state
        .s3()
        .await
        .list_objects_v2()
        .bucket(&*ENV.cloudflare_bucket_name)
        .start_after(start_after)
        .max_keys(limit + 1)
        .send()
        .await
        .map_err(AppError::from_generic_error)?;

    let mut objects: Vec<AwsObject> = output.contents().iter().map(AwsObject::from).collect();
    let limit = usize::try_from(limit).unwrap_or_default();
    let has_next = objects.len() > limit;
    objects.truncate(limit);
    Ok(Listing { objects, has_next })
}

/// Deletes the object `key` (R2 succeeds whether or not it existed).
pub async fn delete(state: &AppState, key: &str) -> Result<(), AppError> {
    state
        .s3()
        .await
        .delete_object()
        .bucket(&*ENV.cloudflare_bucket_name)
        .key(key)
        .send()
        .await
        .map_err(AppError::from_generic_error)?;
    Ok(())
}

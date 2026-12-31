//! `/api/v1`: the JSON API that API tokens call (see `crate::admin::token`),
//! for scripts and agents. Each handler takes an [`Authorized`] for its
//! section, so a token without it gets 403.
//!
//! Secrets and chat stay end-to-end encrypted: like the browser, the client
//! encrypts the secret itself and keeps chat keys on the device, so only
//! ciphertext and room ids arrive here. Responses give site paths (`/s/…`,
//! `/docs`), which the client puts after the origin it called; keys go in
//! the fragment it adds.
//!
//! The iOS app uses every section through it: links, posts, assets,
//! projects and experience ([`links`], [`posts`], [`assets`], [`about`]),
//! the site's analytics ([`analytics`]), chat and the cache below, and signs
//! in with [`app`].

pub mod about;
pub mod analytics;
pub mod app;
pub mod assets;
pub mod links;
pub mod posts;

use crate::{
    admin::token::{Authorized, scope},
    cache,
    chat::{self, GUEST_TTL_SECS, Issued, Kind},
    config::{ENV, state::AppState},
    database,
    error::{AppError, ErrorKind, JsonError, ResultExt},
    handler::upload::{
        objects::PUBLIC_BASE,
        presigned::{self, Upload},
    },
    model::r2,
    pages::admin::chat::GuestLink,
    secret::{self, NewSecret},
    util::verify,
};
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use validator::Validate;

/// Characters of a generated link key, and its length: 36^7 keys, so a
/// clash with an existing link is rare and retried.
const KEY_CHARS: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";
const KEY_LEN: usize = 7;
const KEY_TRIES: usize = 3;

/// A new short link. Without `key` one is generated; without `description`
/// the target is used.
#[derive(Debug, Deserialize, Validate)]
pub struct NewLink {
    #[validate(
        url(message = "url must be a valid URL (e.g. https://example.com)"),
        length(max = 255, message = "url must be at most 255 characters")
    )]
    pub url: String,
    #[validate(custom(function = "verify::slug"))]
    pub key: Option<String>,
    #[validate(length(
        min = 1,
        max = 160,
        message = "description must be between 1 and 160 characters"
    ))]
    pub description: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct CreatedLink {
    pub key: String,
    /// `/{key}`.
    pub path: String,
}

/// A random [`KEY_LEN`]-character link key.
fn random_key() -> String {
    let mut bytes = [0u8; KEY_LEN];
    getrandom::fill(&mut bytes).expect("OS random number generator failed");
    // 256 is not a multiple of 36, so a few characters are slightly likelier;
    // keys only need to be unguessable enough not to collide.
    bytes
        .iter()
        .map(|b| char::from(KEY_CHARS[usize::from(*b) % KEY_CHARS.len()]))
        .collect()
}

/// Adds a link to `url` under a [`random_key`], trying another key when one
/// is taken, and returns the key.
async fn add_with_random_key(
    db: &sqlx::PgPool,
    url: &str,
    description: &str,
) -> Result<String, AppError> {
    for _ in 1..KEY_TRIES {
        let key = random_key();
        match database::short::add(db, url, &key, description).await {
            Ok(()) => return Ok(key),
            Err(e) => {
                let e = AppError::from(e);
                if e.kind() != Some(ErrorKind::Conflict) {
                    return Err(e);
                }
            }
        }
    }
    let key = random_key();
    database::short::add(db, url, &key, description).await?;
    Ok(key)
}

/// `POST /api/v1/links` (links): creates a short link; 409 when the given
/// `key` is taken.
pub async fn create_link(
    State(state): State<AppState>,
    _caller: Authorized<scope::Links>,
    Json(link): Json<NewLink>,
) -> Result<(StatusCode, Json<CreatedLink>), JsonError> {
    link.validate()?;
    let db = state.db().await?;
    let description = link.description.as_deref().unwrap_or(&link.url);
    let description: String = description.chars().take(160).collect();

    let key = match link.key {
        Some(key) => {
            database::short::add(db, &link.url, &key, &description)
                .await
                .conflict_msg("key is already in use")?;
            key
        }
        None => add_with_random_key(db, &link.url, &description).await?,
    };
    let path = format!("/{key}");
    Ok((StatusCode::CREATED, Json(CreatedLink { key, path })))
}

/// A presigned upload URL and where the object will be public.
#[derive(Debug, Serialize)]
pub struct PresignedUpload {
    pub url: String,
    pub public_url: String,
}

/// `POST /api/v1/assets/presign` (assets) with `{path, content_type,
/// content_length}`: a five-minute R2 `PUT` URL that cannot overwrite an
/// existing object; see [`presigned::presign`] for the headers it signs.
pub async fn presign_upload(
    State(state): State<AppState>,
    _caller: Authorized<scope::Assets>,
    Json(request): Json<r2::Payload>,
) -> Result<Json<PresignedUpload>, JsonError> {
    request.validate()?;
    let upload = Upload {
        key: &request.path,
        content_type: request.content_type.as_deref(),
        content_length: request.content_length,
    };
    let url = presigned::presign(state.s3().await, &ENV.cloudflare_bucket_name, upload).await?;
    Ok(Json(PresignedUpload {
        url,
        public_url: format!("{PUBLIC_BASE}/{}", request.path),
    }))
}

#[derive(Debug, Serialize)]
pub struct CreatedSecret {
    pub id: String,
    /// `/s/{id}`; the client adds `#k=` and the key.
    pub path: String,
    /// Unix seconds.
    pub expires_at: i64,
}

/// `POST /api/v1/secrets` (secrets) with the body `POST /api/secrets` takes
/// (`{ct, iv, salt, ttl_secs, reads}`): stores the ciphertext.
pub async fn create_secret(
    State(state): State<AppState>,
    _caller: Authorized<scope::Secrets>,
    Json(secret): Json<NewSecret>,
) -> Result<(StatusCode, Json<CreatedSecret>), JsonError> {
    secret.check()?;
    let (id, expires_at) = secret::create(&state, &secret).await?;
    let path = format!("/s/{id}");
    Ok((
        StatusCode::CREATED,
        Json(CreatedSecret {
            id,
            path,
            expires_at,
        }),
    ))
}

/// `POST /api/v1/chat/{room}/guests` (chat): a guest link to `room` for 12
/// hours, made in the token's user's name. The room id comes from the
/// client, which also holds the room key.
pub async fn create_guest(
    State(state): State<AppState>,
    Authorized { caller, .. }: Authorized<scope::Chat>,
    Path(room): Path<String>,
) -> Result<(StatusCode, Json<GuestLink>), JsonError> {
    chat::ticket_key()?;
    if !chat::is_room(&room) {
        return Err(AppError::not_found("no such room").into());
    }
    let token = chat::create_guest(&state, &room, caller.user.id).await?;
    let link = GuestLink {
        path: format!("/chat/{room}/join/{token}"),
        token,
        expires_at: Utc::now().timestamp() + GUEST_TTL_SECS as i64,
    };
    Ok((StatusCode::CREATED, Json(link)))
}

/// `POST /api/v1/chat/{room}/ticket` (chat): a member ticket to `room` in
/// the token's user's name, as `POST /admin/chat/{room}/ticket` gives.
pub async fn chat_ticket(
    Authorized { caller, .. }: Authorized<scope::Chat>,
    Path(room): Path<String>,
) -> Result<Json<Issued>, JsonError> {
    if !chat::is_room(&room) {
        return Err(AppError::not_found("no such room").into());
    }
    let name = chat::member_name(&caller.user.display_name);
    Ok(Json(chat::issue(
        &room,
        &name,
        Kind::Member,
        Utc::now().timestamp(),
    )?))
}

/// `DELETE /api/v1/chat/{room}/guests/{token}` (chat): nobody new can join
/// with the guest link; people already in the room stay until they leave.
pub async fn revoke_guest(
    State(state): State<AppState>,
    _caller: Authorized<scope::Chat>,
    Path((room, token)): Path<(String, String)>,
) -> Result<StatusCode, JsonError> {
    chat::revoke_guest(&state, &room, &token).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /api/v1/cache/purge` (cache): makes all cached content stale, as
/// the admin's "Purge cache" does.
pub async fn purge_cache(
    State(state): State<AppState>,
    _caller: Authorized<scope::Cache>,
) -> StatusCode {
    cache::invalidate(&state).await;
    StatusCode::NO_CONTENT
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_keys_are_valid_link_keys() {
        let key = random_key();
        assert_eq!(key.len(), KEY_LEN);
        assert!(verify::slug(&key).is_ok());
        assert_ne!(random_key(), key);
    }
}

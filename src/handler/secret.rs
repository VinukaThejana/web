//! The secrets API: `POST /api/secrets` (members create) and
//! `POST /api/secrets/{id}/open` (anyone with the link opens, using a read).
//! Both only ever see ciphertext; see `crate::secret`.

use crate::{
    admin::session::SecretsSession,
    config::state::AppState,
    error::{AppError, JsonError},
    secret::{self, NewSecret, Opened},
};
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use serde::Serialize;

/// A stored secret's id and expiry (unix seconds).
#[derive(Debug, Serialize)]
pub struct Created {
    pub id: String,
    pub expires_at: i64,
}

/// `POST /api/secrets` with JSON `{ct, iv, salt, ttl_secs, reads}` (needs a
/// session whose role may create secrets): stores the ciphertext and answers
/// 201 `{id, expires_at}`.
pub async fn create(
    State(state): State<AppState>,
    _session: SecretsSession,
    Json(secret): Json<NewSecret>,
) -> Result<(StatusCode, Json<Created>), JsonError> {
    secret.check()?;
    let (id, expires_at) = secret::create(&state, &secret).await?;
    Ok((StatusCode::CREATED, Json(Created { id, expires_at })))
}

/// `POST /api/secrets/{id}/open`: the ciphertext, using up one read (the
/// last one deletes it); 404 once it is gone.
pub async fn open(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<Opened>, JsonError> {
    secret::open(&state, &id)
        .await?
        .map(Json)
        .ok_or_else(|| AppError::not_found("this secret has expired or was already opened").into())
}

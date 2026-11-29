use crate::{
    config::{ENV, state::AppState},
    database,
    error::{AppError, JsonError, ResultExt},
    handler::auth::{BearerToken, has_api_token},
    model::short::AddShortAPI,
};
use axum::{Json, extract::State, response::IntoResponse};
use serde_json::json;
use validator::Validate;

/// `POST /api/short/add`: token-authenticated variant of the short link form.
pub async fn run(
    State(state): State<AppState>,
    authorization: BearerToken,
    Json(payload): Json<AddShortAPI>,
) -> Result<impl IntoResponse, JsonError> {
    if !has_api_token(&authorization) {
        return Err(AppError::unauthorized("password is not correct").into());
    }
    payload.validate()?;

    let key = payload.key.trim_matches('/');

    database::short::add(
        state.db().await?,
        &payload.long_url,
        key,
        &payload.description,
    )
    .await
    .conflict_msg("key is already in use")?;

    Ok(Json(json!({
        "status": "success",
        "message": "Short URL added successfully",
        "short_url": format!("{}/{}", &*ENV.domain, key),
    })))
}

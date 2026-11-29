//! Access check for the token-protected JSON API (`/api/upload/*`,
//! `/api/short/add`, `/api/metadata/social`), which our own scripts call.
//! Browsers use the `/admin` area instead.

use crate::{config::ENV, util::security::secure_eq};
use axum_extra::{
    TypedHeader,
    headers::{Authorization, authorization::Bearer},
};

/// Optional `Authorization: Bearer <token>` header.
pub type BearerToken = Option<TypedHeader<Authorization<Bearer>>>;

/// Whether the request carries `API_TOKEN` (compared in constant time).
pub fn has_api_token(authorization: &BearerToken) -> bool {
    matches!(
        authorization,
        Some(TypedHeader(auth)) if secure_eq(auth.token().as_bytes(), ENV.api_token.as_bytes())
    )
}

//! `GET /api/me`: who an API token acts as and what it may do, so a client
//! can check its token before using it.

use crate::{admin::token::ApiCaller, model::admin::Role};
use axum::Json;
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct Me {
    pub name: String,
    pub role: Role,
    /// The sections the token may use: its scopes that the role allows.
    pub sections: Vec<&'static str>,
}

/// `GET /api/me` (API token).
pub async fn run(caller: ApiCaller) -> Json<Me> {
    Json(Me {
        sections: caller.sections().map(|s| s.as_str()).collect(),
        name: caller.user.display_name,
        role: caller.user.role,
    })
}

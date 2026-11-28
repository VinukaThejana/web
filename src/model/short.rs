use crate::util::verify;
use serde::{Deserialize, Serialize};
use validator::Validate;

#[derive(sqlx::FromRow, Clone, Debug, Serialize, Deserialize)]
pub struct ShortModel {
    pub id: i32,
    pub long_url: String,
    pub key: String,
    pub description: String,
    pub views: i32,
    pub created_at: chrono::NaiveDateTime,
}

/// Body of `POST /api/short/add`. Unknown fields (e.g. a `password` older
/// scripts still send) are ignored.
#[derive(Default, Debug, Serialize, Deserialize, Validate)]
pub struct AddShortAPI {
    #[validate(
        url(message = "long_url must be a valid URL (e.g. https://example.com)"),
        length(max = 255, message = "long_url must be at most 255 characters")
    )]
    pub long_url: String,

    #[validate(custom(function = "verify::slug"))]
    pub key: String,

    #[validate(length(
        min = 1,
        max = 160,
        message = "description must be between 1 and 160 characters"
    ))]
    pub description: String,
}

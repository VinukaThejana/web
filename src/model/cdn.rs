use serde::{Deserialize, Serialize};
use validator::Validate;

/// Request to copy an image into Cloudinary (`POST /api/upload/cdn`).
/// Unknown fields, such as the `password` and `cf-turnstile-response` older
/// scripts still send, are ignored.
#[derive(Debug, Clone, Validate, Serialize, Deserialize)]
pub struct Payload {
    #[validate(length(min = 1, message = "path cannot be empty"))]
    pub path: String,

    #[validate(url(message = "url is not valid"))]
    pub url: String,
}

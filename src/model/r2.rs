use serde::{Deserialize, Serialize};
use validator::{Validate, ValidationError};

/// Request for a presigned R2 upload URL (`POST /api/upload/storage`).
/// Unknown fields, such as the `password` and `cf-turnstile-response` older
/// scripts still send, are ignored.
#[derive(Debug, Clone, Validate, Serialize, Deserialize)]
pub struct Payload {
    #[validate(custom(function = "validate_object_key"))]
    pub path: String,

    /// MIME type the upload must be sent with; signed into the URL when given.
    pub content_type: Option<String>,

    /// Exact size in bytes the upload must have; signed into the URL when given.
    #[validate(range(min = 0, message = "content length cannot be negative"))]
    pub content_length: Option<i64>,
}

/// Longest object key R2 accepts, in bytes.
const MAX_KEY_LEN: usize = 1024;

/// Object keys are relative paths of `[A-Za-z0-9._-]` segments separated by
/// single `/`s: no leading or trailing `/`, no empty, `.` or `..` segments.
/// Checked before presigning an upload.
pub fn validate_object_key(key: &str) -> Result<(), ValidationError> {
    let safe_chars = key
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'/'));
    let safe_segments = key
        .split('/')
        .all(|segment| !matches!(segment, "" | "." | ".."));

    if key.len() <= MAX_KEY_LEN && safe_chars && safe_segments {
        return Ok(());
    }
    Err(ValidationError::new("object_key").with_message(
        "path must be like folder/file.ext, using only letters, digits, '.', '_' and '-'".into(),
    ))
}

#[cfg(test)]
mod tests {
    use super::validate_object_key;

    #[test]
    fn object_keys_are_relative_and_safe() {
        for key in ["image.png", "vinuka.dev/posts/2025_01/cover-1.webp"] {
            assert!(validate_object_key(key).is_ok(), "{key}");
        }
        for key in [
            "",
            "/image.png",
            "folder/",
            "a//b.png",
            "../secret",
            "a/./b.png",
            "a/../b.png",
            "a b.png",
            "a\\b.png",
            "%2e%2e/b.png",
        ] {
            assert!(validate_object_key(key).is_err(), "{key}");
        }
    }
}

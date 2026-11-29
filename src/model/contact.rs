use serde::{Deserialize, Serialize};
use validator::Validate;

#[derive(Debug, Validate, Serialize, Deserialize)]
pub struct ContactUs {
    #[validate(email(message = "provide a valid email"))]
    pub email: String,

    #[validate(length(
        min = 1,
        max = 100,
        message = "name must be between 1 and 100 characters"
    ))]
    pub name: String,

    #[validate(length(
        min = 10,
        max = 1000,
        message = "message must be between 10 and 1000 characters"
    ))]
    pub message: String,

    #[validate(length(min = 1, message = "not valid"))]
    #[serde(rename = "cf-turnstile-response")]
    pub cf_turnstile_response: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(name: &str) -> ContactUs {
        ContactUs {
            email: "li@example.com".into(),
            name: name.into(),
            message: "Hello, this is a message.".into(),
            cf_turnstile_response: "token".into(),
        }
    }

    /// Short real names like "Li" are accepted; an empty or overlong name is not.
    #[test]
    fn name_length_bounds() {
        assert!(message("Li").validate().is_ok());
        assert!(message("").validate().is_err());
        assert!(message(&"a".repeat(101)).validate().is_err());
    }
}

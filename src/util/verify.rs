use std::borrow::Cow;
use validator::ValidationError;

pub fn slug(slug: &str) -> Result<(), ValidationError> {
    let checks = [
        (slug.len() < 2, "slug must be greater than 2 characters"),
        (slug.len() > 30, "slug must be less than 30 characters"),
        (
            !slug
                .chars()
                .all(|c| c.is_alphanumeric() || c == '-' || c == '_'),
            "slug must contain only alphanumeric characters, hyphens, or underscores",
        ),
    ];

    for (not_valid, message) in checks {
        if not_valid {
            return Err(ValidationError::new("slug").with_message(Cow::Borrowed(message)));
        }
    }

    Ok(())
}

pub fn key(key: &str) -> Result<(), ValidationError> {
    let checks = [
        (key.len() < 2, "key must be greater than 2 characters"),
        (key.len() > 30, "key must be less than 20 characters"),
        (
            !key.chars()
                .all(|c| c.is_alphanumeric() || c == '-' || c == '_'),
            "key must contain only alphanumeric characters, hyphens, or underscores",
        ),
    ];

    for (not_valid, message) in checks {
        if not_valid {
            return Err(ValidationError::new("key").with_message(Cow::Borrowed(message)));
        }
    }

    Ok(())
}

/// A post tag as it may appear in `/tags/{tag}`: 1 to 50 ASCII letters,
/// digits or `-_.+#`.
pub fn tag(tag: &str) -> Result<(), ValidationError> {
    let valid = (1..=50).contains(&tag.len())
        && tag
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.+#".contains(c));

    if valid {
        Ok(())
    } else {
        Err(ValidationError::new("tag").with_message(Cow::Borrowed(
            "tag must be 1 to 50 letters, digits or -_.+#",
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::{slug, tag};

    #[test]
    fn slug_accepts_url_safe_names_only() {
        assert!(slug("hello-world_2").is_ok());
        for bad in ["a", "../etc", "two words", "a%2Fb", &"x".repeat(31)] {
            assert!(slug(bad).is_err(), "{bad:?} should be rejected");
        }
    }

    #[test]
    fn tag_accepts_tag_names_only() {
        for good in ["rust", "system-design", "c++", "c#", "node.js"] {
            assert!(tag(good).is_ok(), "{good:?} should be accepted");
        }
        for bad in ["", "two words", "a/b", "a%2Fb", &"x".repeat(51)] {
            assert!(tag(bad).is_err(), "{bad:?} should be rejected");
        }
    }
}

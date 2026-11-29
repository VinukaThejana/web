//! JSON-LD structured data for the public pages. Templates print it with
//! `|safe` inside `<script type="application/ld+json">`, so every builder
//! returns [`script_json`] output.

use crate::util::{AUTHOR, SOCIALS, get_domain, iso8601};
use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use std::{collections::BTreeSet, sync::LazyLock};

/// Serializes `value` for a `<script>` element. Every `<` becomes `<`
/// (still valid JSON), so no string in it can close the element with
/// `</script>` or open an HTML comment.
pub fn script_json(value: &Value) -> String {
    value.to_string().replace('<', "\\u003c")
}

/// The site owner, with every social profile in [`SOCIALS`] as `sameAs`.
fn person(domain: &str) -> Value {
    let same_as: BTreeSet<&str> = SOCIALS.values().copied().collect();
    json!({
        "@type": "Person",
        "@id": format!("{domain}/#person"),
        "name": AUTHOR,
        "url": format!("{domain}/"),
        "jobTitle": "Software Engineer",
        "sameAs": same_as,
    })
}

static HOME: LazyLock<String> = LazyLock::new(|| {
    let domain = get_domain();
    script_json(&json!({
        "@context": "https://schema.org",
        "@graph": [
            {
                "@type": "WebSite",
                "@id": format!("{domain}/#website"),
                "url": format!("{domain}/"),
                "name": AUTHOR,
                "author": { "@id": format!("{domain}/#person") },
                "publisher": { "@id": format!("{domain}/#person") },
            },
            person(&domain),
        ],
    }))
});

static ABOUT: LazyLock<String> = LazyLock::new(|| {
    let domain = get_domain();
    script_json(&json!({
        "@context": "https://schema.org",
        "@type": "ProfilePage",
        "url": format!("{domain}/about"),
        "mainEntity": person(&domain),
    }))
});

/// `WebSite` and `Person` for the home page.
pub fn home() -> &'static str {
    &HOME
}

/// `ProfilePage` about the owner, for `/about`.
pub fn about() -> &'static str {
    &ABOUT
}

/// A post, described as a schema.org `BlogPosting`.
pub struct Article<'a> {
    /// Absolute URL of the post.
    pub url: &'a str,
    pub headline: &'a str,
    pub alternative_headline: &'a str,
    pub description: &'a str,
    /// Absolute image URL; may be empty.
    pub image: &'a str,
    /// Comma-separated tags.
    pub keywords: &'a str,
    pub published: DateTime<Utc>,
    pub modified: DateTime<Utc>,
    pub word_count: usize,
}

impl Article<'_> {
    /// The `BlogPosting` JSON-LD for a post on `domain` (no trailing slash),
    /// ready for `|safe` in a script element.
    pub fn json_ld(&self, domain: &str) -> String {
        let author = person(domain);
        let mut posting = json!({
            "@context": "https://schema.org",
            "@type": "BlogPosting",
            "headline": self.headline,
            "alternativeHeadline": self.alternative_headline,
            "description": self.description,
            "url": self.url,
            "mainEntityOfPage": { "@type": "WebPage", "@id": self.url },
            "author": author,
            "publisher": author,
            "datePublished": iso8601(&self.published),
            "dateModified": iso8601(&self.modified),
            "keywords": self.keywords,
            "wordCount": self.word_count,
        });
        if !self.image.is_empty() {
            posting["image"] = json!([self.image]);
        }
        script_json(&posting)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blog_posting_survives_a_script_element() {
        let hostile = "Don't </script><script>alert(1)</script> <!-- & \"quotes\"";
        let time = DateTime::from_timestamp(1_744_538_400, 0).unwrap();
        let html = Article {
            url: "https://example.com/posts/x",
            headline: hostile,
            alternative_headline: "x",
            description: hostile,
            image: "",
            keywords: "rust, axum",
            published: time,
            modified: time,
            word_count: 42,
        }
        .json_ld("https://example.com");

        assert!(!html.to_ascii_lowercase().contains("</script"));
        assert!(!html.contains("<!--"));

        let parsed: Value = serde_json::from_str(&html).unwrap();
        assert_eq!(parsed["headline"], hostile);
        assert_eq!(parsed["datePublished"], "2025-04-13T10:00:00Z");
        assert_eq!(parsed["wordCount"], 42);
        assert!(parsed["publisher"]["sameAs"].as_array().unwrap().len() > 1);
        assert!(parsed.get("image").is_none());
    }
}

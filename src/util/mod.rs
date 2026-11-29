pub mod cache_control;
pub mod client_ip;
pub mod cloudflare;
pub mod html;
pub mod icon;
pub mod llm;
pub mod metadata;
pub mod parser;
pub mod rate_limit;
pub mod resend;
pub mod security;
pub mod seo;
pub mod server_timing;
pub mod turnstile;
pub mod verify;

pub use client_ip::ClientIp;
pub use turnstile::cloudflare_verify;

use crate::config::ENV;
use chrono::{DateTime, Datelike, FixedOffset, SecondsFormat, Utc};
use phf::phf_map;

/// Short redirects (`/{key}`) to social profiles. These win over database short links.
pub static SOCIALS: phf::Map<&'static str, &'static str> = phf_map! {
    "github" => "https://github.com/VinukaThejana",
    "git" => "https://github.com/VinukaThejana",
    "substack" => "https://vinuka.substack.com/",
    "linkedin" => "https://www.linkedin.com/in/vinukakodituwakku/",
    "in" => "https://www.linkedin.com/in/vinukakodituwakku/",
    "twitter" => "https://twitter.com/VinukaThejana",
    "x" => "https://twitter.com/VinukaThejana",
    "instagram" => "https://www.instagram.com/vinukathejana/",
    "ig" => "https://www.instagram.com/vinukathejana/",
    "facebook" => "https://www.facebook.com/vinukakodituwakku",
    "fb" => "https://www.facebook.com/vinukakodituwakku",
    "threads" => "https://www.threads.com/@vinukathejana",
};

// Referenced from templates as `crate::util::AUTHOR*`.
pub const AUTHOR: &str = "Vinuka Kodituwakku";
pub const AUTHOR_EMAIL: &str = "vinuka.t@icloud.com";
pub const AUTHOR_GITHUB: &str = "https://github.com/VinukaThejana";
pub const AUTHOR_TWITTER: &str = "@VinukaThejana";

/// Short hash of everything under `public/assets` (computed by `build.rs`).
/// Templates append it to asset URLs as `?v=…`, which makes them safe to cache
/// as immutable: a changed asset gets a new URL.
pub const ASSET_VERSION: &str = env!("ASSET_VERSION");

/// Posts per page on the home page and `/blog/{page}`.
pub const POST_LIMIT: usize = 10;

pub const IMG_EXTENSIONS: [&str; 7] = [".png", ".jpg", ".jpeg", ".gif", ".bmp", ".webp", ".svg"];

/// Current time in Sri Lanka (UTC+05:30).
pub fn srilankan_time() -> DateTime<FixedOffset> {
    let sri_lanka_offset = FixedOffset::east_opt(5 * 3600 + 30 * 60).unwrap();
    Utc::now().with_timezone(&sri_lanka_offset)
}

/// Current year in Sri Lanka; used by the footer template.
pub fn get_year() -> i32 {
    srilankan_time().year()
}

pub fn escape_xml(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('\'', "&apos;")
        .replace('"', "&quot;")
}

/// `time` as ISO 8601 / RFC 3339 in UTC, e.g. `2025-04-13T10:00:00Z`, for
/// the sitemap, the Atom feed and JSON-LD.
pub fn iso8601(time: &DateTime<Utc>) -> String {
    time.to_rfc3339_opts(SecondsFormat::Secs, true)
}

/// The configured `DOMAIN` without a trailing slash.
pub fn get_domain() -> String {
    ENV.domain.trim_end_matches('/').to_string()
}

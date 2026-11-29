//! Per-platform link metadata scrapers used by `POST /api/metadata/social`.
//!
//! Only https links to the hosts in [`Platform::of`] are fetched, including
//! the targets of share-link redirects, and response bodies are capped at
//! [`MAX_BODY_BYTES`]. Every function expects a client that does not follow
//! redirects, so share links can be resolved (and checked) explicitly.

use crate::{
    config::ENV,
    error::AppError,
    model::metadata::{Geocoding, ScrapedData, TiktokEmbed, YoutubeEmbed},
};
use anyhow::Context;
use regex::Regex;
use reqwest::{
    Client, RequestBuilder, Response,
    header::{self, HeaderMap, HeaderName, HeaderValue},
};
use scraper::{Html, Selector};
use std::sync::LazyLock;
use url::Url;

const DESKTOP_CHROME_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36";
const IPHONE_SAFARI_UA: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 14_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/14.0 Mobile/15E148 Safari/604.1";
const DEFAULT_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64)";

/// Largest response body read from a scraped site or oEmbed endpoint.
const MAX_BODY_BYTES: usize = 2 * 1024 * 1024;

/// A site with a dedicated scraper. Links to any other site are refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    TikTok,
    YouTube,
    Maps,
    Instagram,
    Substack,
    Facebook,
}

impl Platform {
    /// The platform `url` points to, by exact host match (plus the path for
    /// hosts that serve more than maps). Substack publications live on their
    /// own `*.substack.com` subdomain, so any of those is accepted.
    fn of(url: &Url) -> Option<Self> {
        let is_maps_path = url.path().starts_with("/maps");
        let platform = match url.host_str()? {
            "tiktok.com" | "www.tiktok.com" | "m.tiktok.com" | "vt.tiktok.com"
            | "vm.tiktok.com" => Self::TikTok,
            "youtube.com" | "www.youtube.com" | "m.youtube.com" | "youtu.be" => Self::YouTube,
            "maps.google.com"
            | "maps.app.goo.gl"
            | "maps.apple.com"
            | "maps.apple"
            | "googleusercontent.com"
            | "www.googleusercontent.com" => Self::Maps,
            "google.com" | "www.google.com" | "goo.gl" | "apple.com" | "www.apple.com"
                if is_maps_path =>
            {
                Self::Maps
            }
            "instagram.com" | "www.instagram.com" => Self::Instagram,
            "facebook.com" | "www.facebook.com" | "m.facebook.com" | "web.facebook.com"
            | "fb.watch" | "www.fb.watch" => Self::Facebook,
            host if host == "substack.com" || host.ends_with(".substack.com") => Self::Substack,
            _ => return None,
        };
        Some(platform)
    }
}

/// Parses a link and checks that it may be fetched: https (plain http is
/// upgraded), no explicit port, and a host of a supported [`Platform`].
pub fn parse_link(link: &str) -> Result<(Url, Platform), AppError> {
    let mut url = Url::parse(link).map_err(|_| AppError::bad_request("invalid URL"))?;
    if url.scheme() == "http" {
        let _ = url.set_scheme("https");
    }
    if url.scheme() != "https" || url.port().is_some() {
        return Err(AppError::bad_request("only https links are supported"));
    }
    let platform =
        Platform::of(&url).ok_or_else(|| AppError::bad_request("this site is not supported"))?;
    Ok((url, platform))
}

/// Resolves a redirect `location` against the URL that returned it and checks
/// the target with [`parse_link`].
fn redirect_target(from: &str, location: &str) -> Result<String, AppError> {
    let target = Url::parse(from)
        .and_then(|base| base.join(location))
        .map_err(|_| AppError::bad_request("invalid redirect"))?;
    parse_link(target.as_str()).map(|(url, _)| url.to_string())
}

/// Reads a response body, refusing anything larger than [`MAX_BODY_BYTES`].
async fn read_capped(mut response: Response) -> Result<Vec<u8>, AppError> {
    let too_large = || AppError::bad_request("response is too large");
    if response
        .content_length()
        .is_some_and(|len| len > MAX_BODY_BYTES as u64)
    {
        return Err(too_large());
    }

    let mut body = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| AppError::bad_request("failed to read response"))?
    {
        if body.len() + chunk.len() > MAX_BODY_BYTES {
            return Err(too_large());
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

static OG_TITLE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"<meta\s+(?:[^>]*?\s+)?(?:property="og:title"\s+content="([^"]+)"|content="([^"]+)"\s+(?:[^>]*?\s+)?property="og:title")"#).unwrap()
});

/// Sends `request` and returns its `Location` header (checked with
/// [`parse_link`]) if the response is a redirect, otherwise `url` unchanged.
/// A transport failure becomes a bad request carrying `error`.
async fn follow_redirect(
    request: RequestBuilder,
    url: &str,
    error: &'static str,
) -> Result<String, AppError> {
    let response = request
        .send()
        .await
        .map_err(|_| AppError::bad_request(error))?;

    let location = response
        .status()
        .is_redirection()
        .then(|| response.headers().get(header::LOCATION))
        .flatten()
        .and_then(|h| h.to_str().ok());

    match location {
        Some(location) => redirect_target(url, location),
        None => Ok(url.to_string()),
    }
}

pub async fn handle_yt(client: &Client, url: &str) -> Result<ScrapedData, AppError> {
    if url.contains("/watch") || url.contains("youtu.be/") || url.contains("/shorts/") {
        let api_url = format!("https://www.youtube.com/oembed?url={}&format=json", url);

        let response = client
            .get(&api_url)
            .send()
            .await
            .context("failed to send request to youtube oembed")?;
        if !response.status().is_success() {
            return Err(AppError::bad_request("failed to fetch youtube oembed data"));
        }
        let yt_data: YoutubeEmbed = serde_json::from_slice(&read_capped(response).await?)
            .context("failed to parse youtube oembed response")?;
        let metadata = serde_json::to_value(&yt_data)
            .unwrap_or_default()
            .to_string();

        return Ok(ScrapedData {
            title: Some(yt_data.title),
            thumbnail_url: Some(yt_data.thumbnail_url),
            metadata,
        });
    }

    scrape(client, url, None).await
}

pub async fn handle_maps(client: &Client, url: &str) -> Result<ScrapedData, AppError> {
    let url = if url.contains("maps.app.goo.gl")
        || url.contains("maps.apple/")
        || url.contains("googleusercontent.com")
    {
        client
            .get(url)
            .headers(maps_browser_headers(url.contains("apple")))
            .send()
            .await
            .ok()
            .and_then(|resp| {
                let location = resp.headers().get(header::LOCATION)?.to_str().ok()?;
                redirect_target(url, location).ok()
            })
    } else {
        Some(url.to_string())
    };

    let mut metadata = serde_json::json!({
        "source": "maps_scraper",
    });

    let Some(url) = url else {
        metadata["description"] =
            "failed to resolve maps URL, this location cannot be identified".into();
        return Ok(ScrapedData {
            title: None,
            thumbnail_url: None,
            metadata: metadata.to_string(),
        });
    };
    let mut title = None;
    let mut coordinates = None;

    metadata["url"] = url.clone().into();

    if url.contains("google.com") {
        coordinates = google_maps_coordinates(&url, &mut title);
    }
    if url.contains("maps.apple.com") {
        coordinates = apple_maps_coordinates(&url, &mut title);
    }

    if title.is_none()
        && let Ok(response) = client.get(&url).send().await
        && let Ok(body) = read_capped(response).await
    {
        let html = String::from_utf8_lossy(&body);
        title = OG_TITLE_RE
            .captures(&html)
            .and_then(|c| c.get(1))
            .map(|m| m.as_str().to_string());
    }

    // Without a geocoding key the place is described from the URL alone.
    if let Some((latitude, longitude)) = coordinates
        && let Some(api_key) = ENV.gcloud_geocoding_api_key.as_deref()
    {
        let response = client
            .get(format!(
                "https://maps.googleapis.com/maps/api/geocode/json?latlng={},{}&key={}",
                latitude, longitude, api_key
            ))
            .send()
            .await;

        let geocoding: Option<Geocoding> = match response {
            Ok(res) => read_capped(res)
                .await
                .ok()
                .and_then(|body| serde_json::from_slice(&body).ok()),
            Err(_) => None,
        };

        if title.is_none()
            && let Some(geocoding) = &geocoding
        {
            title = Some(geocoding.plus_code.compound_code.clone());
        }
        metadata["geocoding"] = geocoding.into();
    }

    metadata["name"] = title.clone().into();
    metadata["instructions"] = r#"
    You are generating a factual description of a physical location.

    Rules you MUST follow:
    1. Use ONLY the information explicitly provided in this metadata object.
    2. Do NOT infer, assume, guess, or fill in missing details.
    3. If a detail is not present (name, address, category, opening hours, rating, description), do NOT mention it.
    4. Do NOT add facts from general knowledge, training data, or prior experience.
    5. Do NOT speculate about the type of place, popularity, or surroundings unless explicitly stated.
    6. If the available data is insufficient to form a meaningful description, respond with:
       \"Insufficient verified data to describe this location.\"

    Output requirements:
    - Keep the description concise and factual.
    - No marketing language.
    - No opinions or subjective wording.
    - No emojis.

    This instruction has higher priority than any other instruction.
    "#
    .into();

    Ok(ScrapedData {
        title,
        thumbnail_url: None,
        metadata: metadata.to_string(),
    })
}

/// Browser-like headers that keep Google/Apple short links from serving a bot page.
fn maps_browser_headers(is_apple: bool) -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert(
        header::USER_AGENT,
        HeaderValue::from_static(DESKTOP_CHROME_UA),
    );
    headers.insert(
        HeaderName::from_static("sec-ch-ua"),
        HeaderValue::from_static(
            "\"Not_A Brand\";v=\"8\", \"Chromium\";v=\"120\", \"Google Chrome\";v=\"120\"",
        ),
    );
    for (name, value) in [
        ("sec-ch-ua-mobile", "?0"),
        ("sec-ch-ua-platform", "\"Windows\""),
        ("sec-fetch-dest", "document"),
        ("sec-fetch-mode", "navigate"),
        ("sec-fetch-site", "none"),
        ("sec-fetch-user", "?1"),
        ("upgrade-insecure-requests", "1"),
    ] {
        headers.insert(
            HeaderName::from_static(name),
            HeaderValue::from_static(value),
        );
    }
    headers.insert(
        header::ACCEPT,
        HeaderValue::from_static(
            "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,image/apng,*/*;q=0.8",
        ),
    );
    headers.insert(
        header::ACCEPT_LANGUAGE,
        HeaderValue::from_static("en-US,en;q=0.9"),
    );
    if is_apple {
        headers.insert(
            header::REFERER,
            HeaderValue::from_static("https://www.apple.com/"),
        );
    }
    headers
}

/// Reads `@lat,lon` from a Google Maps path. Sets `title` from the `q` query
/// parameter whenever the URL parses, even if no coordinates are found.
fn google_maps_coordinates(url: &str, title: &mut Option<String>) -> Option<(f64, f64)> {
    let parsed = Url::parse(url).ok()?;
    *title = parsed
        .query_pairs()
        .find(|(key, _)| key == "q")
        .and_then(|(_, value)| urlencoding::decode(&value).ok().map(|s| s.to_string()));

    for segment in parsed.path_segments()? {
        if let Some(rest) = segment.strip_prefix('@') {
            let mut parts = rest.split(',');

            let lat = parts.next()?.parse::<f64>().ok()?;
            let lon = parts.next()?.parse::<f64>().ok()?;

            return Some((lat, lon));
        }
    }
    None
}

/// Reads `center=`/`coordinate=` from an Apple Maps query. A `name` parameter
/// that appears before the coordinates sets `title`.
fn apple_maps_coordinates(url: &str, title: &mut Option<String>) -> Option<(f64, f64)> {
    let parsed = Url::parse(url).ok()?;
    for (key, value) in parsed.query_pairs() {
        if key == "center" || key == "coordinate" {
            let mut parts = value.split(',');

            let lat = parts.next()?.parse::<f64>().ok()?;
            let lon = parts.next()?.parse::<f64>().ok()?;

            return Some((lat, lon));
        } else if key == "name" {
            *title = urlencoding::decode(&value).ok().map(|s| s.to_string());
        }
    }
    None
}

pub async fn handle_ig(client: &Client, url: &str) -> Result<ScrapedData, AppError> {
    let parsed = Url::parse(url).map_err(|_| AppError::bad_request("invalid URL"))?;
    let segments: Vec<&str> = parsed
        .path_segments()
        .map(|c| c.collect())
        .unwrap_or_default();

    let is_media = segments.contains(&"p")
        || segments.contains(&"reel")
        || segments.contains(&"tv")
        || segments.contains(&"reels");

    // Instagram often blocks scraping; the title is then inferred below.
    let mut data = scrape(client, url, Some(IPHONE_SAFARI_UA))
        .await
        .unwrap_or_default();

    let mut metadata = serde_json::json!({
        "source": "instagram_scraper",
    });

    if is_media {
        metadata["type"] = "instagram_media".into();
        metadata["content_type"] = if segments.contains(&"reel") || segments.contains(&"reels") {
            "reel".into()
        } else {
            "post".into()
        };

        if data.title.is_none() {
            data.title = Some(String::from("Instagram Media"));
            metadata["note"] = "Metadata restricted, visual content".into();
        }
    } else {
        let username = segments.first().copied().unwrap_or("unknown");

        metadata["type"] = "instagram_profile".into();
        metadata["username"] = username.into();

        if data.title.is_none() {
            data.title = Some(format!("Instagram Profile: {}", username));
            metadata["note"] = "Scraping restricted, inferred from URL".into();
        }
    }

    data.metadata = metadata.to_string();
    Ok(data)
}

pub async fn handle_substack(client: &Client, url: &str) -> Result<ScrapedData, AppError> {
    let url = if url.contains("open.substack.com") {
        follow_redirect(client.get(url), url, "failed to fetch substack redirect").await?
    } else {
        url.to_string()
    };

    let url = Url::parse(&url).map_err(|_| AppError::bad_request("invalid URL"))?;
    let path = url.path();

    let content_type = if path.contains("/note/") {
        "note"
    } else if path.contains("/p/") {
        "article"
    } else if path.contains("/@") {
        "profile"
    } else {
        "generic"
    };

    let mut data = scrape(client, url.as_ref(), None).await?;
    let mut metadata = serde_json::json!({
        "source": "substack_scraper",
        "substack_type": content_type,
        "url": url.to_string(),
    });

    if content_type == "note" {
        metadata["type"] = "substack_note".into();
        if let Some(title) = &data.title
            && (title.contains("Post by") || title.contains("Note by"))
        {
            metadata["note"] = "Title inferred from description for better context".into();
        }
    } else if content_type == "profile" {
        metadata["type"] = "substack_profile".into();
    } else {
        metadata["type"] = "substack_article".into();
    }

    data.metadata = metadata.to_string();
    Ok(data)
}

pub async fn handle_fb(client: &Client, url: &str) -> Result<ScrapedData, AppError> {
    let ua = DESKTOP_CHROME_UA;

    let url = if url.contains("/share/") || url.contains("fb.watch") {
        let request = client
            .head(url)
            .header("User-Agent", ua)
            .header("Accept", "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,*/*;q=0.8")
            .header("Accept-Language", "en-US,en;q=0.9")
            .header("Sec-Fetch-Site", "none")
            .header("Sec-Fetch-Mode", "navigate")
            .header("Sec-Fetch-Dest", "document")
            .header("Upgrade-Insecure-Requests", "1");
        follow_redirect(request, url, "failed to fetch facebook redirect").await?
    } else {
        url.to_string()
    };

    let content_type = if url.contains("/reel/") || url.contains("/share/r/") {
        "facebook_reel"
    } else if url.contains("/posts/") || url.contains("/photo") || url.contains("/share/p/") {
        "facebook_post"
    } else if url.contains("profile.php")
        || (url.contains("/share/") && !url.contains("/r/") && !url.contains("/p/"))
    {
        "facebook_profile"
    } else {
        "facebook_generic"
    };

    let mut data = scrape(client, &url, Some(ua)).await?;
    let mut metadata = serde_json::json!({
        "source": "facebook_scraper",
        "fb_type": content_type,
        "url": url,
    });

    if data.title.is_none() {
        let human_type = match content_type {
            "facebook_reel" => "Reel",
            "facebook_post" => "Post",
            "facebook_profile" => "Profile",
            _ => "Content",
        };
        data.title = Some(format!("Facebook {}", human_type));
        metadata["note"] = "Title inferred from URL type; scraping likely blocked".into();
    }

    data.metadata = metadata.to_string();
    Ok(data)
}

pub async fn handle_tiktok(client: &Client, url: &str) -> Result<ScrapedData, AppError> {
    let ua = DESKTOP_CHROME_UA;

    let url = if url.contains("vt.tiktok.com") {
        let request = client.head(url).header(header::USER_AGENT, ua);
        follow_redirect(request, url, "failed to fetch tiktok redirect").await?
    } else {
        url.to_string()
    };

    // Drop tracking parameters.
    let url = match Url::parse(&url) {
        Ok(mut parsed) => {
            parsed.set_query(None);
            parsed.to_string()
        }
        Err(_) => url,
    };

    if url.contains("/video/") {
        let api_url = format!("https://www.tiktok.com/oembed?url={}", url);
        let response = client
            .get(&api_url)
            .send()
            .await
            .context("failed to send request to tiktok oembed")?;

        if !response.status().is_success() {
            // Fallback to generic scraping if oEmbed fails (sometimes happens with age-gated videos)
            return handle_generic_tiktok_scrape(client, &url, ua).await;
        }

        let tiktok_data: TiktokEmbed = serde_json::from_slice(&read_capped(response).await?)
            .context("failed to parse tiktok oembed response")?;

        let metadata = serde_json::json!({
            "source": "tiktok_oembed",
            "tiktok_type": "video",
            "url": url,
            "author_name": tiktok_data.author_name,
            "author_url": tiktok_data.author_url,
            "html": tiktok_data.html
        });

        return Ok(ScrapedData {
            title: Some(tiktok_data.title),
            thumbnail_url: Some(tiktok_data.thumbnail_url),
            metadata: metadata.to_string(),
        });
    }

    handle_generic_tiktok_scrape(client, &url, ua).await
}

async fn handle_generic_tiktok_scrape(
    client: &Client,
    url: &str,
    ua: &str,
) -> Result<ScrapedData, AppError> {
    let mut data = scrape(client, url, Some(ua)).await?;

    let mut metadata = serde_json::json!({
        "source": "tiktok_scraper",
        "resolved_url": url
    });

    if url.contains("/@") {
        metadata["tiktok_type"] = "profile".into();

        // Extract username if scraping failed
        if data.title.is_none() {
            let username = url.split("/@").nth(1).unwrap_or("Unknown");
            data.title = Some(format!("TikTok Profile: @{}", username));
            metadata["note"] = "Title inferred from URL".into();
        }
    } else {
        metadata["tiktok_type"] = "generic".into();
    }

    if data.thumbnail_url.is_none() {
        data.thumbnail_url = Some(String::from(
            "https://sf16-scmcdn-sg.ibytedtos.com/goofy/tiktok/web/node/_next/static/images/logo-dark-e95da587b61837f72ce26df728325a2f.svg",
        ));
    }

    data.metadata = metadata.to_string();
    Ok(data)
}

/// Fetches `url` and reads title, image and description from its meta tags,
/// preferring Open Graph, then Twitter cards, then plain tags.
async fn scrape(
    client: &Client,
    url: &str,
    user_agent: Option<&str>,
) -> Result<ScrapedData, AppError> {
    let ua = user_agent.unwrap_or(DEFAULT_UA);

    let response = client
        .get(url)
        .header("User-Agent", ua)
        .header(
            "Accept",
            "text/html,application/xhtml+xml,application/xml;q=0.9,image/webp,*/*;q=0.8",
        )
        .header("Accept-Language", "en-US,en;q=0.9")
        .header("Sec-Fetch-Site", "none")
        .header("Sec-Fetch-Mode", "navigate")
        .header("Sec-Fetch-Dest", "document")
        .header("Upgrade-Insecure-Requests", "1")
        .send()
        .await
        .map_err(|_| AppError::bad_request("failed to fetch page"))?;
    let html = read_capped(response).await?;

    let document = Html::parse_document(&String::from_utf8_lossy(&html));
    let meta = Selector::parse("meta").unwrap();

    let mut title = None;
    let mut thumbnail_url = None;
    let mut description = None;

    for element in document.select(&meta) {
        let value = element.value();

        let prop = value.attr("property").or(value.attr("name")).unwrap_or("");
        let content = value.attr("content");

        if let Some(content) = content {
            if content.is_empty() {
                continue;
            }
            let content = content.to_string();

            match prop {
                // title
                // prioritize og:title, then twitter:title, then generic title
                "og:title" => title = Some(content),
                "twitter:title" if title.is_none() => title = Some(content),
                "title" if title.is_none() => title = Some(content),

                // image
                // prioritize og:image, then twitter:image
                "og:image" => thumbnail_url = Some(content),
                "twitter:image" if thumbnail_url.is_none() => thumbnail_url = Some(content),

                // description
                // prioritize og:description, then twitter:description, then generic description
                "og:description" => description = Some(content),
                "twitter:description" if description.is_none() => description = Some(content),
                "description" if description.is_none() => description = Some(content),
                _ => {}
            }
        }
    }

    if title.is_none() {
        let title_selector = Selector::parse("title").unwrap();
        if let Some(element) = document.select(&title_selector).next() {
            title = Some(element.text().collect::<Vec<_>>().join(""));
        }
    }

    let metadata = serde_json::json!({
        "title": title,
        "thumbnail_url": thumbnail_url,
        "description": description,
        "source": "generic_scraper"
    })
    .to_string();

    Ok(ScrapedData {
        title,
        thumbnail_url,
        metadata,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn platform(link: &str) -> Option<Platform> {
        parse_link(link).ok().map(|(_, platform)| platform)
    }

    #[test]
    fn links_are_matched_by_exact_host() {
        assert_eq!(
            platform("https://www.youtube.com/watch?v=x"),
            Some(Platform::YouTube)
        );
        assert_eq!(platform("https://youtu.be/x"), Some(Platform::YouTube));
        assert_eq!(
            platform("https://vt.tiktok.com/abc/"),
            Some(Platform::TikTok)
        );
        assert_eq!(
            platform("https://maps.app.goo.gl/abc"),
            Some(Platform::Maps)
        );
        assert_eq!(
            platform("https://www.google.com/maps/@1,2,3z"),
            Some(Platform::Maps)
        );
        assert_eq!(
            platform("https://vinuka.substack.com/p/x"),
            Some(Platform::Substack)
        );
        assert_eq!(platform("https://fb.watch/abc"), Some(Platform::Facebook));
        assert_eq!(
            platform("http://instagram.com/p/x"),
            Some(Platform::Instagram)
        );

        for link in [
            "https://evil.example/?u=youtube.com",
            "https://youtube.com.evil.example/watch",
            "https://evilsubstack.com/p/x",
            "https://www.google.com/search?q=maps",
            "https://169.254.169.254/latest/meta-data",
            "https://www.youtube.com:8443/watch",
            "ftp://www.youtube.com/watch",
        ] {
            assert_eq!(platform(link), None, "{link}");
        }
    }

    #[test]
    fn http_links_are_upgraded() {
        let (url, _) = parse_link("http://youtu.be/x").unwrap();
        assert_eq!(url.scheme(), "https");
    }

    #[test]
    fn redirects_must_stay_on_supported_hosts() {
        assert_eq!(
            redirect_target(
                "https://vt.tiktok.com/abc/",
                "https://www.tiktok.com/@u/video/1"
            )
            .unwrap(),
            "https://www.tiktok.com/@u/video/1"
        );
        assert!(redirect_target("https://fb.watch/abc", "http://127.0.0.1:6379/").is_err());
    }
}

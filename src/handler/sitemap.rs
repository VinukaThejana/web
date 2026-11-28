use crate::{
    cache,
    config::state::AppState,
    error::HtmlError,
    model::{post::SitemapPost, split_tags},
    util::{self, POST_LIMIT, get_domain, iso8601, verify},
};
use axum::{
    extract::State,
    http::{StatusCode, header},
    response::IntoResponse,
};
use chrono::{DateTime, Utc};
use std::{collections::BTreeMap, fmt::Write};

struct UrlEntry {
    /// Path on the site, starting with `/`.
    path: String,
    /// `None` leaves `<lastmod>` out (the page has no tracked change time).
    last_modified: Option<DateTime<Utc>>,
    priority: &'static str,
}

impl UrlEntry {
    fn new(path: String, last_modified: Option<DateTime<Utc>>, priority: &'static str) -> Self {
        Self {
            path,
            last_modified,
            priority,
        }
    }
}

/// `GET /sitemap.xml`: home, about, every post, every `/blog/{page}` and every
/// `/tags/{tag}`. `<lastmod>` comes from the posts' `updated_at`.
pub async fn render(State(state): State<AppState>) -> Result<impl IntoResponse, HtmlError> {
    let posts = cache::post::sitemap(&state).await?;

    Ok((
        StatusCode::OK,
        [(header::CONTENT_TYPE, "application/xml")],
        sitemap(&get_domain(), &urls(&posts)),
    ))
}

/// Sitemap entries for `posts` (newest first). A listing page's last change
/// is the latest `updated_at` among the posts it shows.
fn urls(posts: &[SitemapPost]) -> Vec<UrlEntry> {
    let latest = |posts: &[SitemapPost]| posts.iter().map(|post| post.updated_at).max();

    let mut urls = vec![
        UrlEntry::new("/".into(), latest(posts), "1.0"),
        UrlEntry::new("/about".into(), None, "0.8"),
    ];

    urls.extend(posts.iter().map(|post| {
        UrlEntry::new(
            format!("/posts/{}", post.slug),
            Some(post.updated_at),
            "0.8",
        )
    }));

    urls.extend(
        posts
            .chunks(POST_LIMIT)
            .zip(1..)
            .map(|(page, n)| UrlEntry::new(format!("/blog/{}", n), latest(page), "0.8")),
    );

    // Same matching as `/tags/{tag}`: lowercase, and only tags it accepts.
    let mut tags: BTreeMap<String, DateTime<Utc>> = BTreeMap::new();
    for post in posts {
        for tag in split_tags(&post.tags) {
            if verify::tag(&tag).is_ok() {
                let updated = tags.entry(tag.to_lowercase()).or_insert(post.updated_at);
                *updated = (*updated).max(post.updated_at);
            }
        }
    }
    urls.extend(tags.into_iter().map(|(tag, updated)| {
        UrlEntry::new(
            format!("/tags/{}", urlencoding::encode(&tag)),
            Some(updated),
            "0.5",
        )
    }));

    urls
}

fn sitemap(domain: &str, urls: &[UrlEntry]) -> String {
    let mut xml = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    xml.push_str("<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n");
    for url in urls {
        let _ = write!(
            xml,
            "  <url>\n    <loc>{}</loc>\n",
            util::escape_xml(&format!("{}{}", domain, url.path)),
        );
        if let Some(time) = &url.last_modified {
            let _ = writeln!(xml, "    <lastmod>{}</lastmod>", iso8601(time));
        }
        let _ = write!(
            xml,
            "    <changefreq>monthly</changefreq>\n    <priority>{}</priority>\n  </url>\n",
            url.priority,
        );
    }
    xml.push_str("</urlset>");
    xml
}

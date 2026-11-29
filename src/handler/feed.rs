use crate::{
    cache,
    config::state::AppState,
    error::HtmlError,
    model::{post::FeedPost, split_tags},
    util::{AUTHOR, escape_xml, get_domain, iso8601},
};
use axum::{
    extract::State,
    http::{StatusCode, header},
    response::IntoResponse,
};
use chrono::{DateTime, Utc};
use std::fmt::Write;

/// `GET /feed.xml`: Atom feed of the latest [`cache::post::FEED_LIMIT`] posts.
pub async fn render(State(state): State<AppState>) -> Result<impl IntoResponse, HtmlError> {
    let posts = cache::post::feed(&state).await?;

    Ok((
        StatusCode::OK,
        [(header::CONTENT_TYPE, "application/atom+xml; charset=utf-8")],
        atom(&get_domain(), &posts),
    ))
}

/// The Atom document for `posts` on `domain` (no trailing slash). The feed's
/// `<updated>` is the latest post change (the Unix epoch when there are none).
fn atom(domain: &str, posts: &[FeedPost]) -> String {
    let updated = posts
        .iter()
        .map(|post| post.updated_at)
        .max()
        .unwrap_or(DateTime::<Utc>::UNIX_EPOCH);
    let domain = escape_xml(domain);

    let mut xml = String::from("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n");
    let _ = write!(
        xml,
        r#"<feed xmlns="http://www.w3.org/2005/Atom">
  <title>{author}</title>
  <subtitle>Software Engineering &amp; System Design</subtitle>
  <link href="{domain}/feed.xml" rel="self" type="application/atom+xml"/>
  <link href="{domain}/" rel="alternate" type="text/html"/>
  <id>{domain}/</id>
  <updated>{updated}</updated>
  <author>
    <name>{author}</name>
    <uri>{domain}/</uri>
  </author>
"#,
        author = escape_xml(AUTHOR),
        updated = iso8601(&updated),
    );

    for post in posts {
        let url = format!("{}/posts/{}", domain, escape_xml(&post.slug));
        let published = DateTime::from_timestamp(post.date.into(), 0).unwrap();
        let _ = write!(
            xml,
            r#"  <entry>
    <title>{title}</title>
    <link href="{url}" rel="alternate" type="text/html"/>
    <id>{url}</id>
    <published>{published}</published>
    <updated>{updated}</updated>
    <summary>{summary}</summary>
"#,
            title = escape_xml(&post.seo_title),
            published = iso8601(&published),
            updated = iso8601(&post.updated_at),
            summary = escape_xml(&post.summary),
        );
        for tag in split_tags(&post.tags).iter().filter(|tag| !tag.is_empty()) {
            let _ = writeln!(xml, r#"    <category term="{}"/>"#, escape_xml(tag));
        }
        xml.push_str("  </entry>\n");
    }

    xml.push_str("</feed>\n");
    xml
}

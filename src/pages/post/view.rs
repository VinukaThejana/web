use crate::{
    cache,
    config::state::AppState,
    database,
    error::{AppError, HtmlError, ResultExt},
    model::{
        post::{PostLink, PublishedPost},
        split_tags,
    },
    util::{get_domain, html, parser::cmark, seo, verify},
};
use askama::Template;
use axum::{
    extract::{Path, State},
    response::{Html, IntoResponse},
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Template, Default)]
#[template(path = "posts/view.html")]
pub struct Tmpl<'a> {
    pub seo_title: &'a str,
    /// The post's title, shown in the page band when the body has no leading
    /// heading to show there instead (see [`split_heading`]).
    pub title: &'a str,
    /// The inner HTML of the body's leading `<h1>`, moved into the band.
    pub heading: Option<&'a str>,
    pub image_url: &'a str,
    pub summary: &'a str,
    /// Rendered HTML, minus the leading `<h1>` (see `heading`).
    pub content: &'a str,
    pub url: &'a str,
    pub keywords: &'a str,
    /// Publish date as shown on the page.
    pub date: &'a str,
    /// Estimated reading time, see [`reading_minutes`].
    pub minutes: usize,
    /// Tags, as on the post's row in lists (`keywords` split on commas).
    pub tags: Vec<String>,
    /// `BlogPosting` JSON-LD, see [`seo::Article`].
    pub json_ld: &'a str,
    pub newer: Option<&'a PostLink>,
    pub older: Option<&'a PostLink>,
    /// Load highlight.js (see [`cmark`]).
    pub has_code: bool,
    /// Load KaTeX.
    pub has_math: bool,
    /// Ask search engines not to index the page (admin draft previews).
    pub noindex: bool,
}

/// A post as stored in the cache: raw markdown, rendered on every request.
#[derive(Debug, Serialize, Deserialize)]
pub struct PostCache {
    title: String,
    seo_title: String,
    image_url: String,
    summary: String,
    content: String,
    url: String,
    keywords: String,
    published: DateTime<Utc>,
    updated: DateTime<Utc>,
    /// Neighbours in newest-first order; any post write invalidates them
    /// together with this entry.
    newer: Option<PostLink>,
    older: Option<PostLink>,
}

impl PostCache {
    fn new(row: PublishedPost, (newer, older): (Option<PostLink>, Option<PostLink>)) -> Self {
        let post = row.post;
        Self {
            title: post.title,
            seo_title: post.seo_title,
            image_url: post.photo_url,
            summary: post.summary,
            content: post.content,
            url: format!("{}/posts/{}", get_domain(), post.slug),
            keywords: post.tags,
            published: DateTime::from_timestamp(post.date.into(), 0).unwrap(),
            updated: row.updated_at,
            newer,
            older,
        }
    }

    fn render(&self, noindex: bool) -> Result<Html<String>, HtmlError> {
        let word_count = words_count::count(&self.content).words;
        let json_ld = seo::Article {
            url: &self.url,
            headline: &self.seo_title,
            alternative_headline: &self.title,
            description: &self.summary,
            image: &self.image_url,
            keywords: &self.keywords,
            published: self.published,
            modified: self.updated,
            word_count,
        }
        .json_ld(&get_domain());

        let body = cmark(&self.content)?;
        let (heading, content) = split_heading(&body.html);
        html::render(Tmpl {
            seo_title: &self.seo_title,
            title: &self.title,
            heading,
            image_url: &self.image_url,
            summary: &self.summary,
            content,
            url: &self.url,
            keywords: &self.keywords,
            date: &self.published.format("%Y-%m-%d %H:%M:%S").to_string(),
            minutes: reading_minutes(word_count),
            tags: split_tags(&self.keywords)
                .into_iter()
                .filter(|tag| !tag.is_empty())
                .collect(),
            json_ld: &json_ld,
            newer: self.newer.as_ref(),
            older: self.older.as_ref(),
            has_code: body.has_code,
            has_math: body.has_math,
            noindex,
        })
    }
}

/// Splits a rendered body that opens with an `<h1>` (posts start with
/// `# Title`) into that heading's inner HTML and the rest, so the page band
/// can carry the heading. Bodies without one are returned whole.
fn split_heading(html: &str) -> (Option<&str>, &str) {
    html.trim_start()
        .strip_prefix("<h1>")
        .and_then(|rest| rest.split_once("</h1>"))
        .map_or((None, html), |(heading, rest)| (Some(heading), rest))
}

/// Whole minutes to read `words` at 200 words a minute, at least one.
fn reading_minutes(words: usize) -> usize {
    words.div_ceil(200).max(1)
}

/// `row` rendered exactly as its public page, but `noindex` and without
/// neighbour links: the admin preview of a post, which may be a draft.
pub fn preview(row: PublishedPost) -> Result<Html<String>, HtmlError> {
    PostCache::new(row, (None, None)).render(true)
}

/// `GET /posts/{slug}`. Invalid slugs and missing posts 404; only found posts
/// are cached, and a database failure is a 500.
pub async fn render(
    Path(slug): Path<String>,
    State(state): State<AppState>,
) -> Result<impl IntoResponse, HtmlError> {
    if verify::slug(&slug).is_err() {
        return Err(AppError::not_found(format!("invalid post slug {:?}", slug)).into());
    }

    let post: PostCache = cache::fetch(&state, &cache::post::slug(&slug), || async {
        let db = state.db().await?;
        let post = database::post::get_published(db, &slug)
            .await
            .not_found_msg("could not find the url for the given slug")?;
        let neighbours = database::post::get_neighbours(db, post.post.date, post.post.id).await?;
        Ok(PostCache::new(post, neighbours))
    })
    .await?;

    post.render(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_heading_moves_only_a_leading_h1() {
        let (heading, rest) = split_heading("<h1>Hi <code>x</code></h1>\n<p>Body</p>");
        assert_eq!(heading, Some("Hi <code>x</code>"));
        assert_eq!(rest, "\n<p>Body</p>");

        let body = "<p>Intro</p>\n<h1>Later</h1>";
        assert_eq!(split_heading(body), (None, body));
    }

    #[test]
    fn reading_minutes_rounds_up_from_one() {
        assert_eq!(reading_minutes(0), 1);
        assert_eq!(reading_minutes(200), 1);
        assert_eq!(reading_minutes(201), 2);
    }
}

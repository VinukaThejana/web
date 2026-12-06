use crate::model::split_tags;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

/// A post as listed on the home and blog pages.
#[derive(Default, Debug, Serialize, Deserialize)]
pub struct Post {
    pub id: i32,
    pub title: String,
    /// The full title, used as the card's link text.
    pub seo_title: String,
    pub slug: String,
    pub date: String,
    pub description: String,
    pub tags: Vec<String>,
}

#[derive(FromRow, Debug, Serialize, Deserialize)]
pub struct PartialPost {
    pub id: i32,
    pub title: String,
    pub seo_title: String,
    pub slug: String,
    pub summary: String,
    pub tags: String,
    pub date: i32,
}

#[derive(FromRow, Clone, Debug, Serialize, Deserialize)]
pub struct PostModel {
    pub id: i32,
    pub title: String,
    pub seo_title: String,
    pub slug: String,
    pub photo_url: String,
    pub tags: String,
    pub summary: String,
    pub content: String,
    pub date: i32,
}

/// A post as shown on its own page: the row plus when it last changed.
#[derive(FromRow, Debug)]
pub struct PublishedPost {
    #[sqlx(flatten)]
    pub post: PostModel,
    pub updated_at: DateTime<Utc>,
}

/// A post as the admin area edits and previews it: drafts included.
#[derive(Debug)]
pub struct AdminPost {
    pub post: PostModel,
    /// Drafts (`false`) are left out of every public page.
    pub published: bool,
    pub updated_at: DateTime<Utc>,
}

/// A row of the admin post list.
#[derive(FromRow, Debug, Serialize)]
pub struct AdminPostRow {
    pub id: i32,
    pub title: String,
    pub slug: String,
    pub published: bool,
    /// Publish date, Unix seconds.
    pub date: i32,
    pub updated_at: DateTime<Utc>,
}

impl AdminPostRow {
    /// The publish date as `YYYY-MM-DD` (UTC).
    pub fn day(&self) -> String {
        DateTime::from_timestamp(self.date.into(), 0)
            .map(|d| d.format("%Y-%m-%d").to_string())
            .unwrap_or_default()
    }
}

/// A link to another post, e.g. the newer and older neighbours of a post.
#[derive(FromRow, Debug, Serialize, Deserialize)]
pub struct PostLink {
    pub slug: String,
    pub seo_title: String,
}

/// What the sitemap needs to know about a post.
#[derive(FromRow, Debug, Serialize, Deserialize)]
pub struct SitemapPost {
    pub slug: String,
    pub tags: String,
    pub updated_at: DateTime<Utc>,
}

/// One entry of the Atom feed.
#[derive(FromRow, Debug, Serialize, Deserialize)]
pub struct FeedPost {
    pub seo_title: String,
    pub slug: String,
    pub summary: String,
    pub tags: String,
    /// Publish date, Unix seconds.
    pub date: i32,
    pub updated_at: DateTime<Utc>,
}

impl From<PartialPost> for Post {
    fn from(post: PartialPost) -> Self {
        Self {
            id: post.id,
            title: post.title,
            seo_title: post.seo_title,
            slug: post.slug,
            date: DateTime::from_timestamp(post.date.into(), 0)
                .unwrap()
                .format("%Y-%m-%d")
                .to_string(),
            description: post.summary,
            tags: split_tags(&post.tags),
        }
    }
}

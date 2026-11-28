use crate::{
    model::post::{
        AdminPost, AdminPostRow, FeedPost, PartialPost, PostLink, PostModel, PublishedPost,
        SitemapPost,
    },
    util,
};
use std::num::NonZeroU64;

// The queries are checked against the schema at compile time (`.sqlx/` holds
// the offline data). The macros only take string literals, so every listing
// spells out its order: newest first, `ORDER BY date DESC, id DESC`, with the
// id as a tiebreak so posts sharing a date keep a stable position across pages.
//
// Drafts (`published = false`) are admin-only: every query the public site
// uses filters on `published`. The admin queries are at the end of the file.

/// The latest [`util::POST_LIMIT`] `+ 1` posts, newest first: the home page
/// shows [`util::POST_LIMIT`] and uses the extra one to tell whether there are more.
pub async fn get(db: &sqlx::PgPool) -> Result<Vec<PartialPost>, sqlx::Error> {
    sqlx::query_as!(
        PartialPost,
        "SELECT id, title, seo_title, slug, summary, tags, date FROM post WHERE published
        ORDER BY date DESC, id DESC LIMIT $1",
        util::POST_LIMIT as i64 + 1,
    )
    .fetch_all(db)
    .await
}

/// Every published post's slug, tags and last change, newest first.
pub async fn get_sitemap(db: &sqlx::PgPool) -> Result<Vec<SitemapPost>, sqlx::Error> {
    sqlx::query_as!(
        SitemapPost,
        "SELECT slug, tags, updated_at FROM post WHERE published ORDER BY date DESC, id DESC"
    )
    .fetch_all(db)
    .await
}

/// The latest `limit` posts for the Atom feed, newest first.
pub async fn get_feed(db: &sqlx::PgPool, limit: i64) -> Result<Vec<FeedPost>, sqlx::Error> {
    sqlx::query_as!(
        FeedPost,
        "SELECT seo_title, slug, summary, tags, date, updated_at FROM post WHERE published
        ORDER BY date DESC, id DESC LIMIT $1",
        limit,
    )
    .fetch_all(db)
    .await
}

/// Every post tagged `tag` (lowercase), newest first. Tags are compared whole
/// and case-insensitively, with whitespace removed as in `model::split_tags`,
/// so `rust` does not match `rustls`.
pub async fn get_by_tag(db: &sqlx::PgPool, tag: &str) -> Result<Vec<PartialPost>, sqlx::Error> {
    sqlx::query_as!(
        PartialPost,
        r"SELECT id, title, seo_title, slug, summary, tags, date FROM post
        WHERE published
            AND $1 = ANY(string_to_array(lower(regexp_replace(tags, '\s', '', 'g')), ','))
        ORDER BY date DESC, id DESC",
        tag,
    )
    .fetch_all(db)
    .await
}

/// The published posts on either side of the post `(date, id)` in
/// newest-first order: `(newer, older)`, each `None` at that end of the list.
pub async fn get_neighbours(
    db: &sqlx::PgPool,
    date: i32,
    id: i32,
) -> Result<(Option<PostLink>, Option<PostLink>), sqlx::Error> {
    // Postgres cannot tell that UNION columns are non-null, hence the `!` overrides.
    let rows = sqlx::query!(
        r#"(SELECT true AS "is_newer!", slug AS "slug!", seo_title AS "seo_title!" FROM post
            WHERE published AND (date, id) > ($1, $2) ORDER BY date ASC, id ASC LIMIT 1)
        UNION ALL
        (SELECT false, slug, seo_title FROM post
            WHERE published AND (date, id) < ($1, $2) ORDER BY date DESC, id DESC LIMIT 1)"#,
        date,
        id,
    )
    .fetch_all(db)
    .await?;

    let (mut newer, mut older) = (None, None);
    for row in rows {
        let link = Some(PostLink {
            slug: row.slug,
            seo_title: row.seo_title,
        });
        if row.is_newer {
            newer = link;
        } else {
            older = link;
        }
    }
    Ok((newer, older))
}

/// One page of posts and whether any come after it.
pub struct Page {
    pub posts: Vec<PartialPost>,
    pub has_more: bool,
}

/// Row offset of page `page` (1-based) of [`util::POST_LIMIT`] posts, after
/// skipping the first `skip` posts. `None` if it does not fit a Postgres
/// `bigint`, i.e. the page is past the end anyway.
fn page_offset(page: NonZeroU64, skip: u64) -> Option<i64> {
    let offset = (page.get() - 1)
        .checked_mul(util::POST_LIMIT as u64)?
        .checked_add(skip)?;
    i64::try_from(offset).ok()
}

/// Page `page` (1-based) of posts, newest first. `skip_home` skips the first
/// [`util::POST_LIMIT`] posts, which the home page has already rendered, so
/// "load more" page 1 continues right after them.
pub async fn get_by_page(
    db: &sqlx::PgPool,
    page: NonZeroU64,
    skip_home: bool,
) -> Result<Page, sqlx::Error> {
    let skip = if skip_home {
        util::POST_LIMIT as u64
    } else {
        0
    };
    let Some(offset) = page_offset(page, skip) else {
        return Ok(Page {
            posts: Vec::new(),
            has_more: false,
        });
    };

    // One extra row tells whether another page exists.
    let mut posts = sqlx::query_as!(
        PartialPost,
        "SELECT id, title, seo_title, slug, summary, tags, date FROM post WHERE published
        ORDER BY date DESC, id DESC LIMIT $1 OFFSET $2",
        util::POST_LIMIT as i64 + 1,
        offset,
    )
    .fetch_all(db)
    .await?;

    let has_more = posts.len() > util::POST_LIMIT;
    posts.truncate(util::POST_LIMIT);
    Ok(Page { posts, has_more })
}

/// The published post at `slug` with its last-change time, for its public page.
pub async fn get_published(db: &sqlx::PgPool, slug: &str) -> Result<PublishedPost, sqlx::Error> {
    // `query_as!` cannot fill the flattened `PostModel`, so the row is mapped by hand.
    let row = sqlx::query!(
        "SELECT id, title, seo_title, slug, photo_url, tags, summary, content, date, updated_at
        FROM post WHERE slug = $1 AND published",
        slug.to_lowercase(),
    )
    .fetch_one(db)
    .await?;

    Ok(PublishedPost {
        post: PostModel {
            id: row.id,
            title: row.title,
            seo_title: row.seo_title,
            slug: row.slug,
            photo_url: row.photo_url,
            tags: row.tags,
            summary: row.summary,
            content: row.content,
            date: row.date,
        },
        updated_at: row.updated_at,
    })
}

/// Saves every field of the post `post.id` and marks it changed now. `published`
/// sets whether it is public; `None` keeps it as it is. Returns whether the
/// post exists.
pub async fn update(
    db: &sqlx::PgPool,
    post: &PostModel,
    published: Option<bool>,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query!(
        "UPDATE post SET title = $1, seo_title = $2, slug = $3, summary = $4, photo_url = $5,
        tags = $6, content = $7, date = $8, published = COALESCE($9, published),
        updated_at = now() WHERE id = $10",
        post.title,
        post.seo_title,
        post.slug,
        post.summary,
        post.photo_url,
        post.tags,
        post.content,
        post.date,
        published,
        post.id,
    )
    .execute(db)
    .await?;

    Ok(result.rows_affected() == 1)
}

/// Number of published posts.
pub async fn get_total_posts(db: &sqlx::PgPool) -> Result<u64, sqlx::Error> {
    let count = sqlx::query_scalar!(r#"SELECT COUNT(*) AS "count!" FROM post WHERE published"#)
        .fetch_one(db)
        .await?;
    Ok(count as u64)
}

/// Inserts `post` (its `id` is ignored) as a draft or a published post and
/// returns the new id.
pub async fn add(db: &sqlx::PgPool, post: &PostModel, published: bool) -> Result<i32, sqlx::Error> {
    sqlx::query_scalar!(
        "INSERT INTO post (title, seo_title, slug, summary, photo_url, tags, content, date, published)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) RETURNING id",
        post.title,
        post.seo_title,
        post.slug,
        post.summary,
        post.photo_url,
        post.tags,
        post.content,
        post.date,
        published,
    )
    .fetch_one(db)
    .await
}

/// Deletes the post `id`; returns whether it existed.
pub async fn delete(db: &sqlx::PgPool, id: i32) -> Result<bool, sqlx::Error> {
    let result = sqlx::query!("DELETE FROM post WHERE id = $1", id)
        .execute(db)
        .await?;
    Ok(result.rows_affected() == 1)
}

/// Posts per page of the admin post list.
pub const ADMIN_PAGE_SIZE: usize = 20;

/// One page of the admin post list and whether another follows.
pub struct AdminPage {
    pub posts: Vec<AdminPostRow>,
    pub has_more: bool,
}

/// Page `page` (1-based) of all posts, drafts included, newest first, keeping
/// those whose title or slug contains `search` (any case; empty keeps all).
pub async fn admin_list(
    db: &sqlx::PgPool,
    search: &str,
    page: NonZeroU64,
) -> Result<AdminPage, sqlx::Error> {
    let Some(offset) = (page.get() - 1)
        .checked_mul(ADMIN_PAGE_SIZE as u64)
        .and_then(|o| i64::try_from(o).ok())
    else {
        return Ok(AdminPage {
            posts: Vec::new(),
            has_more: false,
        });
    };

    let mut posts = sqlx::query_as!(
        AdminPostRow,
        r"SELECT id, title, slug, published, date, updated_at FROM post
        WHERE title ILIKE $1 OR slug ILIKE $1
        ORDER BY date DESC, id DESC LIMIT $2 OFFSET $3",
        super::contains_pattern(search),
        ADMIN_PAGE_SIZE as i64 + 1,
        offset,
    )
    .fetch_all(db)
    .await?;

    let has_more = posts.len() > ADMIN_PAGE_SIZE;
    posts.truncate(ADMIN_PAGE_SIZE);
    Ok(AdminPage { posts, has_more })
}

/// The `limit` most recently changed posts, drafts included.
pub async fn recently_updated(
    db: &sqlx::PgPool,
    limit: i64,
) -> Result<Vec<AdminPostRow>, sqlx::Error> {
    sqlx::query_as!(
        AdminPostRow,
        "SELECT id, title, slug, published, date, updated_at FROM post
        ORDER BY updated_at DESC, id DESC LIMIT $1",
        limit,
    )
    .fetch_all(db)
    .await
}

/// The post `id`, draft or not, for the admin editor and preview.
pub async fn admin_get(db: &sqlx::PgPool, id: i32) -> Result<AdminPost, sqlx::Error> {
    let row = sqlx::query!(
        "SELECT id, title, seo_title, slug, photo_url, tags, summary, content, date, published,
        updated_at FROM post WHERE id = $1",
        id,
    )
    .fetch_one(db)
    .await?;

    Ok(AdminPost {
        post: PostModel {
            id: row.id,
            title: row.title,
            seo_title: row.seo_title,
            slug: row.slug,
            photo_url: row.photo_url,
            tags: row.tags,
            summary: row.summary,
            content: row.content,
            date: row.date,
        },
        published: row.published,
        updated_at: row.updated_at,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(n: u64) -> NonZeroU64 {
        NonZeroU64::new(n).unwrap()
    }

    #[test]
    fn pages_are_contiguous() {
        // `/blog/{page}`: page n starts right where page n - 1 ended.
        assert_eq!(page_offset(page(1), 0), Some(0));
        assert_eq!(page_offset(page(2), 0), Some(10));
        // "Load more" page 1 continues right after the home page's posts.
        assert_eq!(page_offset(page(1), 10), Some(10));
        assert_eq!(page_offset(page(2), 10), Some(20));
    }

    #[test]
    fn huge_pages_do_not_overflow() {
        assert_eq!(page_offset(page(u64::MAX), 0), None);
        assert_eq!(page_offset(page(u64::MAX / 10 + 1), 10), None);
    }
}

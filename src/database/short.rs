use crate::model::short::ShortModel;

pub async fn add(
    db: &sqlx::PgPool,
    url: &str,
    key: &str,
    description: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "INSERT INTO short (long_url, key, description) VALUES ($1, $2, $3)",
        url,
        key,
        description,
    )
    .execute(db)
    .await?;

    Ok(())
}

pub async fn get(db: &sqlx::PgPool, key: &str) -> Result<ShortModel, sqlx::Error> {
    sqlx::query_as!(
        ShortModel,
        "SELECT id, long_url, key, description, views, created_at FROM short WHERE key = $1",
        key,
    )
    .fetch_one(db)
    .await
}

/// The newest 1000 links whose key, target or description contains `search`
/// (any case; empty keeps all), newest first.
pub async fn list(db: &sqlx::PgPool, search: &str) -> Result<Vec<ShortModel>, sqlx::Error> {
    sqlx::query_as!(
        ShortModel,
        "SELECT id, long_url, key, description, views, created_at FROM short
        WHERE key ILIKE $1 OR long_url ILIKE $1 OR description ILIKE $1
        ORDER BY created_at DESC, id DESC LIMIT 1000",
        super::contains_pattern(search),
    )
    .fetch_all(db)
    .await
}

/// The `limit` most viewed links as `(key, views)`, most viewed first.
pub async fn top(db: &sqlx::PgPool, limit: i64) -> Result<Vec<(String, i32)>, sqlx::Error> {
    let rows = sqlx::query!(
        "SELECT key, views FROM short ORDER BY views DESC, key LIMIT $1",
        limit,
    )
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(|r| (r.key, r.views)).collect())
}

/// Points the link `key` at `url`; returns whether the link exists. Redirects
/// read the target on every visit, so the change applies at once.
pub async fn update_target(db: &sqlx::PgPool, key: &str, url: &str) -> Result<bool, sqlx::Error> {
    let result = sqlx::query!("UPDATE short SET long_url = $1 WHERE key = $2", url, key)
        .execute(db)
        .await?;
    Ok(result.rows_affected() == 1)
}

pub async fn increase_views(db: &sqlx::PgPool, key: &str) -> Result<(), sqlx::Error> {
    sqlx::query!("UPDATE short SET views = views + 1 WHERE key = $1", key)
        .execute(db)
        .await?;

    Ok(())
}

/// Deletes the link `key`; returns whether it existed.
pub async fn delete(db: &sqlx::PgPool, key: &str) -> Result<bool, sqlx::Error> {
    let result = sqlx::query!("DELETE FROM short WHERE key = $1", key)
        .execute(db)
        .await?;
    Ok(result.rows_affected() == 1)
}

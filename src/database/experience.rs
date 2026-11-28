//! Queries for `experience`, the "Experience" list on the about page.

use crate::model::experience::ExperienceModel;

/// Every entry, newest first: the order the about page shows them in.
pub async fn get(db: &sqlx::PgPool) -> Result<Vec<ExperienceModel>, sqlx::Error> {
    sqlx::query_as!(
        ExperienceModel,
        "SELECT id, title, company, description, tags, date FROM experience ORDER BY id DESC",
    )
    .fetch_all(db)
    .await
}

/// The entry `id`; `RowNotFound` if there is none.
pub async fn get_by_id(db: &sqlx::PgPool, id: i32) -> Result<ExperienceModel, sqlx::Error> {
    sqlx::query_as!(
        ExperienceModel,
        "SELECT id, title, company, description, tags, date FROM experience WHERE id = $1",
        id,
    )
    .fetch_one(db)
    .await
}

/// Inserts `experience` (its `id` is ignored) and returns the new id.
pub async fn add(db: &sqlx::PgPool, experience: &ExperienceModel) -> Result<i32, sqlx::Error> {
    sqlx::query_scalar!(
        "INSERT INTO experience (title, company, description, tags, date)
        VALUES ($1, $2, $3, $4, $5) RETURNING id",
        experience.title,
        experience.company,
        experience.description,
        experience.tags,
        experience.date,
    )
    .fetch_one(db)
    .await
}

/// Saves every field of the entry `experience.id`; returns whether it exists.
pub async fn update(db: &sqlx::PgPool, experience: &ExperienceModel) -> Result<bool, sqlx::Error> {
    let result = sqlx::query!(
        "UPDATE experience SET title = $1, company = $2, description = $3, tags = $4, date = $5
        WHERE id = $6",
        experience.title,
        experience.company,
        experience.description,
        experience.tags,
        experience.date,
        experience.id,
    )
    .execute(db)
    .await?;
    Ok(result.rows_affected() == 1)
}

/// Deletes the entry `id`; returns whether it existed.
pub async fn delete(db: &sqlx::PgPool, id: i32) -> Result<bool, sqlx::Error> {
    let result = sqlx::query!("DELETE FROM experience WHERE id = $1", id)
        .execute(db)
        .await?;
    Ok(result.rows_affected() == 1)
}

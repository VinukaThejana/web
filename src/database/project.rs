//! Queries for `project`, the "Key Projects" list on the about page.

use crate::model::project::ProjectModel;

/// Every project, newest first: the order the about page shows them in.
pub async fn get(db: &sqlx::PgPool) -> Result<Vec<ProjectModel>, sqlx::Error> {
    sqlx::query_as!(
        ProjectModel,
        "SELECT id, title, description, tags, url, date FROM project ORDER BY id DESC",
    )
    .fetch_all(db)
    .await
}

/// The project `id`; `RowNotFound` if there is none.
pub async fn get_by_id(db: &sqlx::PgPool, id: i32) -> Result<ProjectModel, sqlx::Error> {
    sqlx::query_as!(
        ProjectModel,
        "SELECT id, title, description, tags, url, date FROM project WHERE id = $1",
        id,
    )
    .fetch_one(db)
    .await
}

/// Inserts `project` (its `id` is ignored) and returns the new id.
pub async fn add(db: &sqlx::PgPool, project: &ProjectModel) -> Result<i32, sqlx::Error> {
    sqlx::query_scalar!(
        "INSERT INTO project (title, description, tags, url, date)
        VALUES ($1, $2, $3, $4, $5) RETURNING id",
        project.title,
        project.description,
        project.tags,
        project.url,
        project.date,
    )
    .fetch_one(db)
    .await
}

/// Saves every field of the project `project.id`; returns whether it exists.
pub async fn update(db: &sqlx::PgPool, project: &ProjectModel) -> Result<bool, sqlx::Error> {
    let result = sqlx::query!(
        "UPDATE project SET title = $1, description = $2, tags = $3, url = $4, date = $5
        WHERE id = $6",
        project.title,
        project.description,
        project.tags,
        project.url,
        project.date,
        project.id,
    )
    .execute(db)
    .await?;
    Ok(result.rows_affected() == 1)
}

/// Deletes the project `id`; returns whether it existed.
pub async fn delete(db: &sqlx::PgPool, id: i32) -> Result<bool, sqlx::Error> {
    let result = sqlx::query!("DELETE FROM project WHERE id = $1", id)
        .execute(db)
        .await?;
    Ok(result.rows_affected() == 1)
}

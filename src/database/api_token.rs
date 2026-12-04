//! Queries for API tokens (`api_token`). Tokens are found by the SHA-256 of
//! the token; see `crate::admin::token`.

use crate::model::admin::{AdminUser, ApiTokenSummary, Role, Section};
use chrono::{DateTime, Utc};
use sqlx::PgPool;
use uuid::Uuid;

/// A new token for `user_id`, as the account page creates it.
pub struct NewToken<'a> {
    pub user_id: Uuid,
    pub label: &'a str,
    pub hash: &'a [u8],
    pub scopes: &'a [Section],
    pub expires_at: Option<DateTime<Utc>>,
}

/// Stores `token` and returns its id.
pub async fn create(db: &PgPool, token: &NewToken<'_>) -> Result<i32, sqlx::Error> {
    let scopes: Vec<&str> = token.scopes.iter().map(|s| s.as_str()).collect();
    sqlx::query_scalar!(
        "INSERT INTO api_token (user_id, label, token_hash, scopes, expires_at)
        VALUES ($1, $2, $3, $4, $5) RETURNING id",
        token.user_id,
        token.label,
        token.hash,
        &scopes as &[&str],
        token.expires_at,
    )
    .fetch_one(db)
    .await
}

/// `user_id`'s tokens, newest first, expired ones included.
pub async fn list(db: &PgPool, user_id: Uuid) -> Result<Vec<ApiTokenSummary>, sqlx::Error> {
    let rows = sqlx::query!(
        "SELECT id, label, scopes, created_at, expires_at, last_used_at
        FROM api_token WHERE user_id = $1 ORDER BY created_at DESC, id DESC",
        user_id,
    )
    .fetch_all(db)
    .await?;

    Ok(rows
        .into_iter()
        .map(|row| ApiTokenSummary {
            id: row.id,
            label: row.label,
            scopes: sections(&row.scopes),
            created_at: row.created_at,
            expires_at: row.expires_at,
            last_used_at: row.last_used_at,
        })
        .collect())
}

/// Deletes `user_id`'s token `id`; `false` if they have no such token.
pub async fn revoke(db: &PgPool, user_id: Uuid, id: i32) -> Result<bool, sqlx::Error> {
    let deleted = sqlx::query!(
        "DELETE FROM api_token WHERE id = $2 AND user_id = $1",
        user_id,
        id
    )
    .execute(db)
    .await?;
    Ok(deleted.rows_affected() > 0)
}

/// The holder of an unexpired token: the token's id and scopes, and its user
/// (who may be disabled: the caller checks).
#[derive(Debug, Clone)]
pub struct Holder {
    pub token_id: i32,
    pub scopes: Vec<Section>,
    pub user: AdminUser,
}

/// The [`Holder`] of the unexpired token whose hash is `hash`, recording the
/// use in `last_used_at`. One statement, so a request costs one round trip.
pub async fn holder(db: &PgPool, hash: &[u8]) -> Result<Option<Holder>, sqlx::Error> {
    let row = sqlx::query!(
        r#"WITH used AS (
            UPDATE api_token SET last_used_at = now()
            WHERE token_hash = $1 AND (expires_at IS NULL OR expires_at > now())
            RETURNING id, user_id, scopes
        )
        SELECT used.id AS token_id, used.scopes, u.id, u.display_name,
            u.role AS "role: Role", u.created_at, u.disabled_at
        FROM used JOIN admin_user u ON u.id = used.user_id"#,
        hash,
    )
    .fetch_optional(db)
    .await?;

    Ok(row.map(|row| Holder {
        token_id: row.token_id,
        scopes: sections(&row.scopes),
        user: AdminUser {
            id: row.id,
            display_name: row.display_name,
            role: row.role,
            created_at: row.created_at,
            disabled_at: row.disabled_at,
        },
    }))
}

/// Stored scope names as sections. The column's check admits only known
/// names; anything else is dropped, which grants less, never more.
fn sections(names: &[String]) -> Vec<Section> {
    names.iter().filter_map(|n| Section::from_name(n)).collect()
}

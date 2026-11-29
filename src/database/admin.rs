//! Queries for admin users (`admin_user`) and their passkeys (`passkey`), and
//! the admin home's counts and log of recent changes.

use crate::model::admin::{AdminUser, PasskeySummary, Role, StoredPasskey};
use chrono::{DateTime, Utc};
use sqlx::{PgPool, Postgres, Transaction, types::Json};
use uuid::Uuid;
use webauthn_rs::prelude::Passkey;

/// One change in the admin home's log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// A post was saved: created, edited, published or unpublished.
    Post {
        id: i32,
        title: String,
        published: bool,
    },
    /// A short link `/{key}` to `target` was created.
    Link {
        key: String,
        target: String,
        views: i32,
    },
    /// An admin user joined.
    Person { name: String, role: Role },
}

/// A [`Change`] and when it happened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogEntry {
    pub at: DateTime<Utc>,
    pub change: Change,
}

/// Which table a log row came from.
#[derive(Debug, sqlx::Type)]
#[sqlx(type_name = "text", rename_all = "lowercase")]
enum Kind {
    Post,
    Link,
    Person,
}

/// The `limit` most recent changes, newest first, in one query: post saves
/// (`post.updated_at`) and, when `everything` (owners), link creations and
/// users joining. Nothing records edits to links or users, so those show
/// only when they were created.
pub async fn log(db: &PgPool, limit: i64, everything: bool) -> Result<Vec<LogEntry>, sqlx::Error> {
    // `short.created_at` has no time zone; the database writes it in UTC.
    let rows = sqlx::query!(
        r#"SELECT kind AS "kind!: Kind", at AS "at!", subject AS "subject!",
            post_id, published, link_key, views, role AS "role: Role"
        FROM (
            (SELECT 'post' AS kind, updated_at AS at, title AS subject, id AS post_id,
                published, NULL::text AS link_key, NULL::int AS views, NULL::text AS role
            FROM post ORDER BY updated_at DESC, id DESC LIMIT $1)
            UNION ALL
            (SELECT 'link', created_at AT TIME ZONE 'UTC', long_url, NULL, NULL, key, views, NULL
            FROM short WHERE $2 ORDER BY created_at DESC, id DESC LIMIT $1)
            UNION ALL
            (SELECT 'person', created_at, display_name, NULL, NULL, NULL, NULL, role
            FROM admin_user WHERE $2 ORDER BY created_at DESC, id DESC LIMIT $1)
        ) AS log
        ORDER BY at DESC
        LIMIT $1"#,
        limit,
        everything,
    )
    .fetch_all(db)
    .await?;

    // Each branch fills the columns of its kind, so the `?`s never skip a row.
    Ok(rows
        .into_iter()
        .filter_map(|row| {
            let change = match row.kind {
                Kind::Post => Change::Post {
                    id: row.post_id?,
                    title: row.subject,
                    published: row.published?,
                },
                Kind::Link => Change::Link {
                    key: row.link_key?,
                    target: row.subject,
                    views: row.views?,
                },
                Kind::Person => Change::Person {
                    name: row.subject,
                    role: row.role?,
                },
            };
            Some(LogEntry { at: row.at, change })
        })
        .collect())
}

/// Counts shown on the admin dashboard.
#[derive(Debug, Clone, Copy)]
pub struct Stats {
    /// Published posts.
    pub posts: i64,
    pub drafts: i64,
    pub links: i64,
    pub link_views: i64,
    pub projects: i64,
    pub experiences: i64,
}

/// Number of published posts, drafts, links, projects and experience
/// entries, and the views of all links.
pub async fn stats(db: &PgPool) -> Result<Stats, sqlx::Error> {
    sqlx::query_as!(
        Stats,
        r#"SELECT
            (SELECT count(*) FROM post WHERE published) AS "posts!",
            (SELECT count(*) FROM post WHERE NOT published) AS "drafts!",
            (SELECT count(*) FROM short) AS "links!",
            (SELECT COALESCE(sum(views), 0) FROM short) AS "link_views!",
            (SELECT count(*) FROM project) AS "projects!",
            (SELECT count(*) FROM experience) AS "experiences!""#
    )
    .fetch_one(db)
    .await
}

/// Whether any admin user exists; the one-time setup is offered only while none does.
pub async fn any_user(db: &PgPool) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar!(r#"SELECT EXISTS (SELECT 1 FROM admin_user) AS "exists!""#)
        .fetch_one(db)
        .await
}

/// Creates the first owner and their passkey, unless an admin user already
/// exists, in which case nothing is written and `false` is returned. The
/// table lock makes concurrent calls run one after the other, so at most one
/// of them creates a user.
pub async fn create_first_owner(
    db: &PgPool,
    id: Uuid,
    display_name: &str,
    passkey: &Passkey,
    label: &str,
) -> Result<bool, sqlx::Error> {
    let mut tx = db.begin().await?;
    sqlx::query!("LOCK TABLE admin_user IN EXCLUSIVE MODE")
        .execute(&mut *tx)
        .await?;
    let exists = sqlx::query_scalar!(r#"SELECT EXISTS (SELECT 1 FROM admin_user) AS "exists!""#)
        .fetch_one(&mut *tx)
        .await?;
    if exists {
        return Ok(false);
    }

    insert_user(&mut tx, id, display_name, Role::Owner, passkey, label).await?;
    tx.commit().await?;
    Ok(true)
}

/// Creates a user with `role` and their first passkey.
pub async fn create_user(
    db: &PgPool,
    id: Uuid,
    display_name: &str,
    role: Role,
    passkey: &Passkey,
    label: &str,
) -> Result<(), sqlx::Error> {
    let mut tx = db.begin().await?;
    insert_user(&mut tx, id, display_name, role, passkey, label).await?;
    tx.commit().await
}

async fn insert_user(
    tx: &mut Transaction<'_, Postgres>,
    id: Uuid,
    display_name: &str,
    role: Role,
    passkey: &Passkey,
    label: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "INSERT INTO admin_user (id, display_name, role) VALUES ($1, $2, $3)",
        id,
        display_name,
        role.as_str(),
    )
    .execute(&mut **tx)
    .await?;
    sqlx::query!(
        "INSERT INTO passkey (user_id, credential, label) VALUES ($1, $2, $3)",
        id,
        Json(passkey) as _,
        label,
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// The user with `id`, disabled or not.
pub async fn get_user(db: &PgPool, id: Uuid) -> Result<Option<AdminUser>, sqlx::Error> {
    sqlx::query_as!(
        AdminUser,
        r#"SELECT id, display_name, role AS "role: Role", created_at, disabled_at
        FROM admin_user WHERE id = $1"#,
        id,
    )
    .fetch_optional(db)
    .await
}

/// Every admin user, oldest first.
pub async fn list_users(db: &PgPool) -> Result<Vec<AdminUser>, sqlx::Error> {
    sqlx::query_as!(
        AdminUser,
        r#"SELECT id, display_name, role AS "role: Role", created_at, disabled_at
        FROM admin_user ORDER BY created_at, id"#,
    )
    .fetch_all(db)
    .await
}

/// Disables (keeping the first `disabled_at`) or re-enables a user. `false`
/// when there is no such user.
pub async fn set_disabled(db: &PgPool, id: Uuid, disabled: bool) -> Result<bool, sqlx::Error> {
    let result = sqlx::query!(
        "UPDATE admin_user
        SET disabled_at = CASE WHEN $2 THEN COALESCE(disabled_at, now()) END
        WHERE id = $1",
        id,
        disabled,
    )
    .execute(db)
    .await?;
    Ok(result.rows_affected() == 1)
}

/// The key material of every passkey of `user_id`.
pub async fn credentials(db: &PgPool, user_id: Uuid) -> Result<Vec<StoredPasskey>, sqlx::Error> {
    sqlx::query_as!(
        StoredPasskey,
        r#"SELECT id, credential AS "credential: Json<Passkey>"
        FROM passkey WHERE user_id = $1 ORDER BY id"#,
        user_id,
    )
    .fetch_all(db)
    .await
}

/// Adds another passkey to `user_id`.
pub async fn add_passkey(
    db: &PgPool,
    user_id: Uuid,
    passkey: &Passkey,
    label: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "INSERT INTO passkey (user_id, credential, label) VALUES ($1, $2, $3)",
        user_id,
        Json(passkey) as _,
        label,
    )
    .execute(db)
    .await?;
    Ok(())
}

/// The passkeys of `user_id` for the account page, oldest first.
pub async fn list_passkeys(db: &PgPool, user_id: Uuid) -> Result<Vec<PasskeySummary>, sqlx::Error> {
    sqlx::query_as!(
        PasskeySummary,
        "SELECT id, label, created_at, last_used_at
        FROM passkey WHERE user_id = $1 ORDER BY created_at, id",
        user_id,
    )
    .fetch_all(db)
    .await
}

/// Renames passkey `id` if it belongs to `user_id`; `false` otherwise.
pub async fn rename_passkey(
    db: &PgPool,
    user_id: Uuid,
    id: i32,
    label: &str,
) -> Result<bool, sqlx::Error> {
    let result = sqlx::query!(
        "UPDATE passkey SET label = $3 WHERE id = $2 AND user_id = $1",
        user_id,
        id,
        label,
    )
    .execute(db)
    .await?;
    Ok(result.rows_affected() == 1)
}

/// Outcome of [`remove_passkey`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Removal {
    Removed,
    NotFound,
    /// Refused: it is the user's only passkey.
    LastPasskey,
}

/// Removes passkey `id` of `user_id`, unless it is their last one. The user's
/// row is locked first, so two concurrent removals cannot both pass the check
/// and leave the user without a passkey.
pub async fn remove_passkey(db: &PgPool, user_id: Uuid, id: i32) -> Result<Removal, sqlx::Error> {
    let mut tx = db.begin().await?;
    sqlx::query!(
        "SELECT id FROM admin_user WHERE id = $1 FOR UPDATE",
        user_id
    )
    .fetch_optional(&mut *tx)
    .await?;
    let counts = sqlx::query!(
        r#"SELECT count(*) AS "total!", count(*) FILTER (WHERE id = $2) AS "matching!"
        FROM passkey WHERE user_id = $1"#,
        user_id,
        id,
    )
    .fetch_one(&mut *tx)
    .await?;

    if counts.matching == 0 {
        return Ok(Removal::NotFound);
    }
    if counts.total <= 1 {
        return Ok(Removal::LastPasskey);
    }
    sqlx::query!(
        "DELETE FROM passkey WHERE id = $2 AND user_id = $1",
        user_id,
        id
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Removal::Removed)
}

/// Records a sign-in with passkey `id`: sets `last_used_at` and, when the
/// authenticator reported a new counter or backup state, stores `updated`.
pub async fn record_use(
    db: &PgPool,
    id: i32,
    updated: Option<&Passkey>,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "UPDATE passkey SET last_used_at = now(), credential = COALESCE($2, credential)
        WHERE id = $1",
        id,
        updated.map(Json) as _,
    )
    .execute(db)
    .await?;
    Ok(())
}

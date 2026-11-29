//! Admin area accounts and their passkeys.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::types::Json;
use uuid::Uuid;
use webauthn_rs::prelude::Passkey;

/// What an admin user may do. Stored as `owner`/`editor` in `admin_user.role`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, sqlx::Type)]
#[serde(rename_all = "lowercase")]
#[sqlx(type_name = "text", rename_all = "lowercase")]
pub enum Role {
    /// Everything, including users and the cache.
    Owner,
    /// Posts, asset uploads, chat and secrets.
    Editor,
}

/// An area of the admin shell, used to decide what a [`Role`] may open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Posts,
    Assets,
    Links,
    Projects,
    Experience,
    Users,
    Cache,
    /// Ephemeral chat rooms and their guest links.
    Chat,
    /// One-time secret links.
    Secrets,
}

impl Role {
    /// Whether this role may use `section`: owners everything, editors posts,
    /// assets, chat and secrets.
    pub fn can(self, section: Section) -> bool {
        match self {
            Self::Owner => true,
            Self::Editor => matches!(
                section,
                Section::Posts | Section::Assets | Section::Chat | Section::Secrets
            ),
        }
    }

    /// The role as stored and shown, e.g. `"owner"`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Owner => "owner",
            Self::Editor => "editor",
        }
    }
}

/// A row of `admin_user`. `id` is also the WebAuthn user handle.
#[derive(Debug, Clone)]
pub struct AdminUser {
    pub id: Uuid,
    pub display_name: String,
    pub role: Role,
    pub created_at: DateTime<Utc>,
    pub disabled_at: Option<DateTime<Utc>>,
}

impl AdminUser {
    /// Whether an owner disabled this user; they cannot sign in until re-enabled.
    pub fn is_disabled(&self) -> bool {
        self.disabled_at.is_some()
    }
}

/// A passkey as listed on the account page (no key material).
#[derive(Debug, Clone)]
pub struct PasskeySummary {
    pub id: i32,
    pub label: String,
    pub created_at: DateTime<Utc>,
    pub last_used_at: Option<DateTime<Utc>>,
}

/// A stored passkey with its key material, used to sign in and to stop a
/// user registering the same authenticator twice.
#[derive(Debug, Clone)]
pub struct StoredPasskey {
    pub id: i32,
    pub credential: Json<Passkey>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editors_reach_posts_assets_chat_and_secrets() {
        use Section::*;
        let all = [
            Posts, Assets, Links, Projects, Experience, Users, Cache, Chat, Secrets,
        ];
        assert!(all.iter().all(|&s| Role::Owner.can(s)));

        let allowed: Vec<_> = all.into_iter().filter(|&s| Role::Editor.can(s)).collect();
        assert_eq!(allowed, [Posts, Assets, Chat, Secrets]);
    }
}

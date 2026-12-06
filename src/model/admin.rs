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
    /// Everything, including users, the cache and analytics.
    Owner,
    /// Posts, asset uploads, chat and secrets.
    Editor,
}

/// An area of the admin shell, used to decide what a [`Role`] may open and
/// what an API token is scoped to.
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
    /// The site's visitor analytics (`crate::analytics`).
    Analytics,
}

impl Section {
    /// Every section.
    pub const ALL: [Self; 10] = [
        Self::Posts,
        Self::Assets,
        Self::Links,
        Self::Projects,
        Self::Experience,
        Self::Users,
        Self::Cache,
        Self::Chat,
        Self::Secrets,
        Self::Analytics,
    ];

    /// The sections an API token may be scoped to: all but [`Section::Users`],
    /// so no token can invite, disable or enable people.
    pub fn token_scopes() -> impl Iterator<Item = Self> {
        Self::ALL.into_iter().filter(|&s| s != Self::Users)
    }

    /// The section's name as stored in `api_token.scopes` and shown, e.g. `"posts"`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Posts => "posts",
            Self::Assets => "assets",
            Self::Links => "links",
            Self::Projects => "projects",
            Self::Experience => "experience",
            Self::Users => "users",
            Self::Cache => "cache",
            Self::Chat => "chat",
            Self::Secrets => "secrets",
            Self::Analytics => "analytics",
        }
    }

    /// The section named `name` (see [`Section::as_str`]).
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.as_str() == name)
    }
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

/// An API token as listed on the account page. The token itself is never
/// stored, only its hash, so it cannot be shown again.
#[derive(Debug, Clone)]
pub struct ApiTokenSummary {
    pub id: i32,
    pub label: String,
    pub scopes: Vec<Section>,
    pub created_at: DateTime<Utc>,
    /// `None`: the token does not expire.
    pub expires_at: Option<DateTime<Utc>>,
    pub last_used_at: Option<DateTime<Utc>>,
}

impl ApiTokenSummary {
    /// Whether the token has expired and is refused.
    pub fn is_expired(&self) -> bool {
        self.expires_at.is_some_and(|at| at <= Utc::now())
    }

    /// The scopes as shown, e.g. `"posts, links"`.
    pub fn scope_names(&self) -> String {
        let names: Vec<_> = self.scopes.iter().map(|s| s.as_str()).collect();
        names.join(", ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editors_reach_posts_assets_chat_and_secrets() {
        use Section::*;
        assert!(Section::ALL.iter().all(|&s| Role::Owner.can(s)));

        let allowed: Vec<_> = Section::ALL
            .into_iter()
            .filter(|&s| Role::Editor.can(s))
            .collect();
        assert_eq!(allowed, [Posts, Assets, Chat, Secrets]);
    }

    #[test]
    fn section_names_round_trip_and_tokens_never_reach_users() {
        for section in Section::ALL {
            assert_eq!(Section::from_name(section.as_str()), Some(section));
        }
        assert_eq!(Section::from_name("Posts"), None);
        assert!(Section::token_scopes().all(|s| s != Section::Users));
        assert_eq!(Section::token_scopes().count(), Section::ALL.len() - 1);
    }
}

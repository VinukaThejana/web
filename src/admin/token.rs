//! API tokens: how scripts and agents (a CLI, MCP clients) call the JSON API
//! as an admin user, since they cannot sign in with a passkey. Users create
//! and revoke them on `/admin/account`.
//!
//! A token is [`PREFIX`] followed by a [`random_token`], sent as
//! `Authorization: Bearer <token>`. Only its SHA-256 is stored (the token is
//! 256 random bits, so a fast hash is enough), and it is shown once. A request
//! with one is an [`ApiCaller`]: the token's user, re-read on every request so
//! disabling them or changing their role applies at once, limited to the
//! token's scopes (see [`ApiCaller::can`]). Handlers that need a section take
//! [`Authorized`], e.g. `Authorized<scope::Links>`, which answers 403 when
//! the token may not use it.

use super::{is_token, random_token};
use crate::{
    config::state::AppState,
    database::api_token::{self, Holder},
    error::{AppError, JsonError},
    model::admin::{AdminUser, Section},
};
use axum::{
    extract::FromRequestParts,
    http::{header, request::Parts},
};
use sha2::{Digest, Sha256};
use std::marker::PhantomData;

/// Starts every token, so they are recognisable in logs, configs and secret
/// scanners.
pub const PREFIX: &str = "vkt_";

/// A new token and the hash to store for it.
pub struct Generated {
    pub token: String,
    pub hash: [u8; 32],
}

/// A new random token.
pub fn generate() -> Generated {
    let token = format!("{PREFIX}{}", random_token());
    let hash = hash(&token);
    Generated { token, hash }
}

fn hash(token: &str) -> [u8; 32] {
    Sha256::digest(token.as_bytes()).into()
}

/// The hash to look `token` up by, if it has the shape of one of ours;
/// anything else is refused without a database query.
fn lookup_hash(token: &str) -> Option<[u8; 32]> {
    token
        .strip_prefix(PREFIX)
        .is_some_and(is_token)
        .then(|| hash(token))
}

/// The bearer token in `Authorization`, if there is one.
fn bearer(parts: &Parts) -> Option<&str> {
    let value = parts.headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    let (scheme, token) = value.split_once(' ')?;
    scheme.eq_ignore_ascii_case("bearer").then(|| token.trim())
}

/// A request made with a valid API token of an enabled user. Extracting it
/// answers 401 to anything else.
#[derive(Debug, Clone)]
pub struct ApiCaller {
    pub user: AdminUser,
    pub token_id: i32,
    scopes: Vec<Section>,
}

impl ApiCaller {
    /// Whether this request may use `section`: the user's role and the
    /// token's scopes must both allow it.
    pub fn can(&self, section: Section) -> bool {
        self.user.role.can(section) && self.scopes.contains(&section)
    }

    /// Every section this request may use, in [`Section::ALL`] order.
    pub fn sections(&self) -> impl Iterator<Item = Section> + '_ {
        Section::ALL.into_iter().filter(|&s| self.can(s))
    }
}

impl FromRequestParts<AppState> for ApiCaller {
    type Rejection = JsonError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, JsonError> {
        let refused = || AppError::unauthorized("a valid API token is required");
        let hash = bearer(parts).and_then(lookup_hash).ok_or_else(refused)?;

        match api_token::holder(state.db().await?, &hash).await? {
            Some(Holder {
                token_id,
                scopes,
                user,
            }) if !user.is_disabled() => Ok(Self {
                user,
                token_id,
                scopes,
            }),
            _ => Err(refused().into()),
        }
    }
}

/// A section as a type, for [`Authorized`].
pub trait Scope {
    const SECTION: Section;
}

/// The sections a token-authenticated handler can require.
pub mod scope {
    use super::{Scope, Section};

    macro_rules! scopes {
        ($($name:ident),*) => {$(
            #[doc = concat!("[`Section::", stringify!($name), "`].")]
            #[derive(Debug, Clone, Copy)]
            pub struct $name;

            impl Scope for $name {
                const SECTION: Section = Section::$name;
            }
        )*};
    }

    scopes!(
        Posts, Assets, Links, Projects, Experience, Cache, Chat, Secrets, Analytics
    );
}

/// An [`ApiCaller`] that may use `S`'s section. Extracting it answers 401
/// without a valid token and 403 when the role or the token's scopes do not
/// allow the section.
#[derive(Debug, Clone)]
pub struct Authorized<S> {
    pub caller: ApiCaller,
    scope: PhantomData<S>,
}

impl<S: Scope + Send + Sync> FromRequestParts<AppState> for Authorized<S> {
    type Rejection = JsonError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, JsonError> {
        let caller = ApiCaller::from_request_parts(parts, state).await?;
        if caller.can(S::SECTION) {
            Ok(Self {
                caller,
                scope: PhantomData,
            })
        } else {
            let message = format!("this token may not use {}", S::SECTION.as_str());
            Err(AppError::forbidden(message).into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::admin::Role;
    use axum::http::Request;
    use chrono::Utc;
    use uuid::Uuid;

    #[test]
    fn only_well_formed_tokens_are_looked_up() {
        let Generated { token, hash } = generate();
        assert_eq!(lookup_hash(&token), Some(hash));
        assert_ne!(generate().token, token);

        let bare = token.strip_prefix(PREFIX).unwrap();
        for bad in [bare, &token[..token.len() - 1], "vkt_", "", "vkt_../x"] {
            assert_eq!(lookup_hash(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn bearer_scheme_is_case_insensitive() {
        let parts = |value: &str| {
            Request::get("/")
                .header(header::AUTHORIZATION, value)
                .body(())
                .unwrap()
                .into_parts()
                .0
        };
        assert_eq!(bearer(&parts("Bearer vkt_a")), Some("vkt_a"));
        assert_eq!(bearer(&parts("bearer vkt_a")), Some("vkt_a"));
        assert_eq!(bearer(&parts("Basic dXNlcg==")), None);
        assert_eq!(bearer(&parts("vkt_a")), None);
    }

    #[test]
    fn a_caller_gets_what_both_role_and_scopes_allow() {
        let caller = |role, scopes: &[Section]| ApiCaller {
            user: AdminUser {
                id: Uuid::nil(),
                display_name: "Tester".into(),
                role,
                created_at: Utc::now(),
                disabled_at: None,
            },
            token_id: 1,
            scopes: scopes.to_vec(),
        };
        let scopes = [Section::Posts, Section::Links];

        let owner = caller(Role::Owner, &scopes);
        assert_eq!(owner.sections().collect::<Vec<_>>(), scopes);

        // Editors cannot use links, whatever their token says.
        let editor = caller(Role::Editor, &scopes);
        assert_eq!(editor.sections().collect::<Vec<_>>(), [Section::Posts]);
    }
}

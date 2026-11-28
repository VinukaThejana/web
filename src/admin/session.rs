//! Admin sessions. Signing in stores `{user_id, role}` under a new random id
//! at `{REDIS_SCHEMA}:session:{id}` for [`TTL_SECS`] and sends the id in the
//! `__Host-session` cookie. Each user's session ids are also kept in a set,
//! so disabling a user can end all of them.
//!
//! Every request re-reads the user from Postgres, so disabling a user takes
//! effect immediately; a session whose role no longer matches the user's is
//! rejected too, so a role change means signing in again.
//!
//! Handlers take [`AdminSession`] (any signed-in user), [`OwnerSession`], or
//! [`ChatSession`]/[`SecretsSession`] (roles that may use that section);
//! the protected `/admin` router also runs [`require_session`] as a layer, so
//! a route cannot be left open by forgetting the extractor.

use super::{is_token, random_token, redis_unavailable};
use crate::{
    cache::bounded,
    config::{ENV, state::AppState},
    database,
    error::{AppError, HtmlError},
    model::admin::{AdminUser, Role, Section},
    pages::admin::message,
};
use axum::{
    extract::{FromRequestParts, OriginalUri, Request, State},
    http::{HeaderMap, HeaderValue, Method, StatusCode, header, request::Parts},
    middleware::Next,
    response::{IntoResponse, Redirect, Response},
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Name of the session cookie. The `__Host-` prefix makes browsers insist on
/// `Secure`, `Path=/` and no `Domain`, so no subdomain can set or read it.
pub const COOKIE: &str = "__Host-session";

/// Session lifetime: 7 days from sign-in.
pub const TTL_SECS: u64 = 7 * 24 * 60 * 60;

/// Where signed-out visitors are sent.
pub const LOGIN_PATH: &str = "/admin/login";

/// What a session id points to in Redis.
#[derive(Serialize, Deserialize)]
struct Stored {
    user_id: Uuid,
    role: Role,
}

fn session_key(id: &str) -> String {
    format!("{}:session:{}", ENV.redis_schema, id)
}

/// Key of the set holding every session id of `user_id`.
fn user_sessions_key(user_id: Uuid) -> String {
    format!("{}:user-sessions:{}", ENV.redis_schema, user_id)
}

/// Starts a session for `user` under a new id and returns the `Set-Cookie`
/// header value carrying it.
pub async fn start(state: &AppState, user: &AdminUser) -> Result<HeaderValue, AppError> {
    let id = random_token();
    let stored = serde_json::to_string(&Stored {
        user_id: user.id,
        role: user.role,
    })
    .map_err(anyhow::Error::from)?;
    let user_key = user_sessions_key(user.id);

    let mut conn = state.redis().await.map_err(redis_unavailable)?;
    let saved: redis::RedisResult<()> = bounded(
        redis::pipe()
            .atomic()
            .set_ex(session_key(&id), stored, TTL_SECS)
            .ignore()
            .sadd(&user_key, &id)
            .ignore()
            .expire(&user_key, TTL_SECS as i64)
            .ignore()
            .query_async(&mut conn),
    )
    .await;
    saved.map_err(redis_unavailable)?;

    Ok(HeaderValue::from_str(&cookie(&id)).map_err(anyhow::Error::from)?)
}

/// Ends `session` (logout).
pub async fn end(state: &AppState, session: &AdminSession) -> Result<(), AppError> {
    let mut conn = state.redis().await.map_err(redis_unavailable)?;
    let ended: redis::RedisResult<()> = bounded(
        redis::pipe()
            .del(session_key(&session.id))
            .ignore()
            .srem(user_sessions_key(session.user.id), &session.id)
            .ignore()
            .query_async(&mut conn),
    )
    .await;
    ended.map_err(redis_unavailable)
}

/// Ends every session of `user_id`, e.g. after disabling them.
pub async fn end_all(state: &AppState, user_id: Uuid) -> Result<(), AppError> {
    let user_key = user_sessions_key(user_id);
    let mut conn = state.redis().await.map_err(redis_unavailable)?;
    let ids: Vec<String> = bounded(redis::cmd("SMEMBERS").arg(&user_key).query_async(&mut conn))
        .await
        .map_err(redis_unavailable)?;

    let mut pipe = redis::pipe();
    for id in &ids {
        pipe.del(session_key(id)).ignore();
    }
    pipe.del(&user_key).ignore();
    let ended: redis::RedisResult<()> = bounded(pipe.query_async(&mut conn)).await;
    ended.map_err(redis_unavailable)
}

/// The session stored under `id`, if it has not expired or ended.
async fn load(state: &AppState, id: &str) -> Result<Option<Stored>, AppError> {
    let mut conn = state.redis().await.map_err(redis_unavailable)?;
    let stored: Option<String> = bounded(
        redis::cmd("GET")
            .arg(session_key(id))
            .query_async(&mut conn),
    )
    .await
    .map_err(redis_unavailable)?;

    Ok(stored.and_then(|s| serde_json::from_str(&s).ok()))
}

/// `Set-Cookie` value for session `id`.
fn cookie(id: &str) -> String {
    format!("{COOKIE}={id}; Max-Age={TTL_SECS}; Path=/; HttpOnly; Secure; SameSite=Strict")
}

/// `Set-Cookie` value that removes the session cookie.
pub const REMOVAL_COOKIE: &str =
    "__Host-session=; Max-Age=0; Path=/; HttpOnly; Secure; SameSite=Strict";

/// The session id in the request's cookies, if one is there and well formed.
pub fn session_id(headers: &HeaderMap) -> Option<&str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(name, _)| *name == COOKIE)
        .map(|(_, id)| id)
        .filter(|id| is_token(id))
}

/// `next` if it is a path on this site (so redirecting to it after sign-in
/// cannot send the user elsewhere): it starts with a single `/`, and has no
/// backslash (browsers read `/\host` as `//host`) or control characters.
pub fn safe_next(next: &str) -> Option<&str> {
    let local = next.starts_with('/')
        && !next.starts_with("//")
        && !next.contains('\\')
        && !next.chars().any(char::is_control);
    local.then_some(next)
}

/// A signed-in, enabled admin user. Extracting it rejects everyone else: see
/// [`Rejection`].
#[derive(Debug, Clone)]
pub struct AdminSession {
    id: String,
    pub user: AdminUser,
}

/// An [`AdminSession`] whose user is an owner; editors get 403.
#[derive(Debug, Clone)]
pub struct OwnerSession(pub AdminSession);

/// An [`AdminSession`] whose role may use chat ([`Section::Chat`]); others get 403.
#[derive(Debug, Clone)]
pub struct ChatSession(pub AdminSession);

/// An [`AdminSession`] whose role may create secrets ([`Section::Secrets`]);
/// others get 403.
#[derive(Debug, Clone)]
pub struct SecretsSession(pub AdminSession);

/// Why a request did not get a session.
#[derive(Debug)]
pub enum Rejection {
    /// No valid session. Page loads (a `GET` that is not from htmx) are
    /// redirected (303) to the login page with `next` set to the requested
    /// path; anything else gets 401 with `HX-Redirect` to the login page.
    SignedOut { navigation: bool, next: String },
    /// Signed in, but the role may not do this (403).
    Forbidden,
    /// Redis or Postgres failed: the admin area fails closed.
    Failed(AppError),
}

impl IntoResponse for Rejection {
    fn into_response(self) -> Response {
        match self {
            Self::SignedOut {
                navigation: true,
                next,
            } => {
                let target = match safe_next(&next) {
                    Some(next) => format!("{LOGIN_PATH}?next={}", urlencoding::encode(next)),
                    None => LOGIN_PATH.to_string(),
                };
                Redirect::to(&target).into_response()
            }
            Self::SignedOut { .. } => (
                StatusCode::UNAUTHORIZED,
                [("hx-redirect", LOGIN_PATH)],
                "sign in required",
            )
                .into_response(),
            Self::Forbidden => message::forbidden(),
            Self::Failed(error) => HtmlError(error).into_response(),
        }
    }
}

impl FromRequestParts<AppState> for AdminSession {
    type Rejection = Rejection;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Rejection> {
        if let Some(session) = parts.extensions.get::<Self>() {
            return Ok(session.clone());
        }

        let signed_out = || Rejection::SignedOut {
            navigation: matches!(parts.method, Method::GET | Method::HEAD)
                && !parts.headers.contains_key("hx-request"),
            // The full path: inside the nested `/admin` router `parts.uri` lacks the prefix.
            next: parts
                .extensions
                .get::<OriginalUri>()
                .map_or(&parts.uri, |original| &original.0)
                .path_and_query()
                .map_or_else(String::new, |p| p.as_str().to_owned()),
        };

        let Some(id) = session_id(&parts.headers) else {
            return Err(signed_out());
        };
        let Some(stored) = load(state, id).await.map_err(Rejection::Failed)? else {
            return Err(signed_out());
        };
        let db = state.db().await.map_err(|e| Rejection::Failed(e.into()))?;
        let user = database::admin::get_user(db, stored.user_id)
            .await
            .map_err(|e| Rejection::Failed(e.into()))?;

        match user {
            Some(user) if !user.is_disabled() && user.role == stored.role => Ok(Self {
                id: id.to_owned(),
                user,
            }),
            _ => Err(signed_out()),
        }
    }
}

impl FromRequestParts<AppState> for OwnerSession {
    type Rejection = Rejection;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Rejection> {
        let session = AdminSession::from_request_parts(parts, state).await?;
        if session.user.role == Role::Owner {
            Ok(Self(session))
        } else {
            Err(Rejection::Forbidden)
        }
    }
}

/// The request's [`AdminSession`] if its role may use `section`.
async fn session_for(
    parts: &mut Parts,
    state: &AppState,
    section: Section,
) -> Result<AdminSession, Rejection> {
    let session = AdminSession::from_request_parts(parts, state).await?;
    if session.user.role.can(section) {
        Ok(session)
    } else {
        Err(Rejection::Forbidden)
    }
}

impl FromRequestParts<AppState> for ChatSession {
    type Rejection = Rejection;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Rejection> {
        session_for(parts, state, Section::Chat).await.map(Self)
    }
}

impl FromRequestParts<AppState> for SecretsSession {
    type Rejection = Rejection;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Rejection> {
        session_for(parts, state, Section::Secrets).await.map(Self)
    }
}

/// Layer for the protected `/admin` router: rejects requests without an
/// [`AdminSession`] and hands the session on to the handler's extractor.
pub async fn require_session(
    State(state): State<AppState>,
    request: Request,
    next: Next,
) -> Response {
    let (mut parts, body) = request.into_parts();
    match AdminSession::from_request_parts(&mut parts, &state).await {
        Ok(session) => {
            parts.extensions.insert(session);
            next.run(Request::from_parts(parts, body)).await
        }
        Err(rejection) => rejection.into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_cookie_is_host_only_and_strict() {
        let id = random_token();
        let set = cookie(&id);
        let attributes: Vec<&str> = set.split("; ").collect();
        assert_eq!(attributes[0], format!("__Host-session={id}"));
        for attribute in ["Path=/", "HttpOnly", "Secure", "SameSite=Strict"] {
            assert!(attributes.contains(&attribute), "{set}");
        }
        assert!(!set.contains("Domain"));
        assert!(
            REMOVAL_COOKIE.contains("Max-Age=0") && REMOVAL_COOKIE.starts_with("__Host-session=;")
        );
    }

    #[test]
    fn session_id_is_read_from_any_cookie_header() {
        let id = random_token();
        let mut headers = HeaderMap::new();
        assert_eq!(session_id(&headers), None);

        headers.append(header::COOKIE, "theme=dark".parse().unwrap());
        headers.append(
            header::COOKIE,
            format!("a=1; {COOKIE}={id}; b=2").parse().unwrap(),
        );
        assert_eq!(session_id(&headers), Some(id.as_str()));

        let mut malformed = HeaderMap::new();
        malformed.insert(header::COOKIE, format!("{COOKIE}=../x").parse().unwrap());
        assert_eq!(session_id(&malformed), None);
        malformed.insert(header::COOKIE, format!("session={id}").parse().unwrap());
        assert_eq!(session_id(&malformed), None);
    }

    #[test]
    fn next_must_stay_on_this_site() {
        for ok in ["/admin", "/admin/users?x=1", "/posts/a-b/edit"] {
            assert_eq!(safe_next(ok), Some(ok));
        }
        for bad in [
            "",
            "admin",
            "//evil.example",
            "/\\evil.example",
            "https://evil.example",
            "/admin\n",
            "/a\\b",
        ] {
            assert_eq!(safe_next(bad), None, "{bad:?}");
        }
    }
}

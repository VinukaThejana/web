//! Passkey (WebAuthn) ceremonies, verified by webauthn-rs. Each ceremony takes
//! two requests: *start* answers with the options for
//! `navigator.credentials.create/get` and keeps webauthn-rs' state in Redis
//! under a random ceremony id for [`CEREMONY_TTL_SECS`]; *finish* takes that
//! state back with `GETDEL` (so it works once) and verifies the browser's
//! response against it.
//!
//! The relying party is the site's public origin ([`crate::config::env::Env::origin`]),
//! and its RP ID the origin's host. Credentials are discoverable and need user
//! verification, so signing in is one tap with no username.

use super::{is_token, random_token, redis_unavailable};
use crate::{
    cache::bounded,
    config::{ENV, state::AppState},
    database,
    error::AppError,
    model::admin::{AdminUser, StoredPasskey},
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::sync::LazyLock;
use uuid::Uuid;
use webauthn_rs::prelude::{
    CreationChallengeResponse, DiscoverableAuthentication, Passkey, PasskeyRegistration,
    PublicKeyCredential, RegisterPublicKeyCredential, RequestChallengeResponse, Webauthn,
    WebauthnBuilder,
};
use webauthn_rs_proto::ResidentKeyRequirement;

/// How long a started ceremony can be finished: 5 minutes.
pub const CEREMONY_TTL_SECS: u64 = 5 * 60;

/// `None` (logged once) when the public origin is unusable; the passkey
/// endpoints then answer 503.
static RELYING_PARTY: LazyLock<Option<Webauthn>> = LazyLock::new(|| {
    let Some(origin) = ENV.origin() else {
        log::error!("passkeys disabled: PUBLIC_ORIGIN/DOMAIN is not an http(s) origin");
        return None;
    };
    let rp_id = origin.host_str()?;
    WebauthnBuilder::new(rp_id, &origin)
        .and_then(|builder| builder.rp_name(rp_id).build())
        .inspect_err(|e| log::error!("passkeys disabled: {:?}", e))
        .ok()
});

fn relying_party() -> Result<&'static Webauthn, AppError> {
    RELYING_PARTY
        .as_ref()
        .ok_or_else(|| AppError::unavailable("passkeys are not configured"))
}

/// Why a passkey is being registered; checked again when it finishes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Purpose {
    /// The first owner, through `/admin/setup`.
    Setup,
    /// A new user, through the invite with this token.
    Invite(String),
    /// Another passkey for an existing user.
    AddPasskey,
}

/// A registration between its start and finish requests.
#[derive(Serialize, Deserialize)]
pub struct PendingRegistration {
    pub purpose: Purpose,
    pub user_id: Uuid,
    pub display_name: String,
    pub label: String,
    state: PasskeyRegistration,
}

/// A sign-in between its start and finish requests.
#[derive(Serialize, Deserialize)]
struct PendingLogin {
    next: Option<String>,
    state: DiscoverableAuthentication,
}

/// Ceremony state kept in Redis; `KIND` keeps the kinds' ids apart.
trait Ceremony: Serialize + DeserializeOwned {
    const KIND: &'static str;
}

impl Ceremony for PendingRegistration {
    const KIND: &'static str = "register";
}

impl Ceremony for PendingLogin {
    const KIND: &'static str = "login";
}

/// What a start request answers with: the ceremony id to send back with the
/// result, and the options for the browser (`{"publicKey": ...}`).
#[derive(Serialize)]
pub struct Started<T> {
    ceremony: String,
    options: T,
}

/// A registration's details, before the browser creates the passkey.
pub struct NewPasskey<'a> {
    pub purpose: Purpose,
    pub user_id: Uuid,
    pub display_name: &'a str,
    pub label: &'a str,
}

/// Starts registering a passkey. `existing` are the user's current passkeys,
/// which the browser is told not to register again.
pub async fn start_registration(
    state: &AppState,
    new: NewPasskey<'_>,
    existing: &[StoredPasskey],
) -> Result<Started<CreationChallengeResponse>, AppError> {
    let exclude = existing
        .iter()
        .map(|p| p.credential.cred_id().clone())
        .collect();
    let (mut options, reg) = relying_party()?
        .start_passkey_registration(
            new.user_id,
            new.display_name,
            new.display_name,
            Some(exclude),
        )
        .map_err(|e| AppError::Other(anyhow::anyhow!("failed to start registration: {e:?}")))?;

    // webauthn-rs leaves resident keys optional; ask for a discoverable
    // credential so signing in needs no username. Only the browser reads this.
    if let Some(selection) = options.public_key.authenticator_selection.as_mut() {
        selection.resident_key = Some(ResidentKeyRequirement::Required);
        selection.require_resident_key = true;
    }

    let pending = PendingRegistration {
        purpose: new.purpose,
        user_id: new.user_id,
        display_name: new.display_name.to_owned(),
        label: new.label.to_owned(),
        state: reg,
    };
    let ceremony = stash(state, &pending).await?;
    Ok(Started { ceremony, options })
}

/// Finishes a registration: takes its state (once) and verifies `credential`.
/// The caller checks [`PendingRegistration::purpose`] before storing the passkey.
pub async fn finish_registration(
    state: &AppState,
    ceremony: &str,
    credential: &RegisterPublicKeyCredential,
) -> Result<(PendingRegistration, Passkey), AppError> {
    let pending: PendingRegistration = take(state, ceremony).await?.ok_or_else(expired)?;
    let passkey = relying_party()?
        .finish_passkey_registration(credential, &pending.state)
        .map_err(|e| AppError::bad_request("the passkey could not be verified").with_source(e))?;
    Ok((pending, passkey))
}

/// Starts a sign-in with any discoverable passkey of this site. `next` is
/// where to go afterwards, already checked to be a local path.
pub async fn start_login(
    state: &AppState,
    next: Option<String>,
) -> Result<Started<RequestChallengeResponse>, AppError> {
    let (mut options, auth) = relying_party()?
        .start_discoverable_authentication()
        .map_err(|e| AppError::Other(anyhow::anyhow!("failed to start sign-in: {e:?}")))?;
    // webauthn-rs asks for conditional (autofill) mediation; the login page
    // prompts from a button instead.
    options.mediation = None;

    let ceremony = stash(state, &PendingLogin { next, state: auth }).await?;
    Ok(Started { ceremony, options })
}

/// Finishes a sign-in: identifies the user from `credential`, verifies it
/// against their stored passkey and records the use. Returns the user and the
/// `next` path given at the start.
pub async fn finish_login(
    state: &AppState,
    ceremony: &str,
    credential: &PublicKeyCredential,
) -> Result<(AdminUser, Option<String>), AppError> {
    let pending: PendingLogin = take(state, ceremony).await?.ok_or_else(expired)?;
    let rp = relying_party()?;
    let not_recognised =
        || AppError::unauthorized("this passkey is not registered, or its account is disabled");

    let (user_id, credential_id) = rp
        .identify_discoverable_authentication(credential)
        .map_err(|e| not_recognised().with_source(e))?;
    let db = state.db().await?;
    let user = database::admin::get_user(db, user_id)
        .await?
        .filter(|user| !user.is_disabled())
        .ok_or_else(not_recognised)?;
    let mut stored = database::admin::credentials(db, user.id)
        .await?
        .into_iter()
        .find(|p| p.credential.cred_id().as_ref() == credential_id)
        .ok_or_else(not_recognised)?;

    let result = rp
        .finish_discoverable_authentication(
            credential,
            pending.state,
            &[(&stored.credential.0).into()],
        )
        .map_err(|e| AppError::unauthorized("the passkey could not be verified").with_source(e))?;
    let changed = stored.credential.update_credential(&result) == Some(true);
    database::admin::record_use(db, stored.id, changed.then_some(&stored.credential.0)).await?;

    Ok((user, pending.next))
}

fn expired() -> AppError {
    AppError::bad_request("this attempt expired or was already used, please try again")
}

fn ceremony_key(kind: &str, id: &str) -> String {
    format!("{}:webauthn:{}:{}", ENV.redis_schema, kind, id)
}

/// Stores `value` for [`CEREMONY_TTL_SECS`] under a new ceremony id.
async fn stash<T: Ceremony>(state: &AppState, value: &T) -> Result<String, AppError> {
    let id = random_token();
    let payload = serde_json::to_string(value).map_err(anyhow::Error::from)?;
    let mut conn = state.redis().await.map_err(redis_unavailable)?;
    let stored: redis::RedisResult<()> = bounded(
        redis::cmd("SET")
            .arg(ceremony_key(T::KIND, &id))
            .arg(payload)
            .arg("EX")
            .arg(CEREMONY_TTL_SECS)
            .query_async(&mut conn),
    )
    .await;
    stored.map_err(redis_unavailable)?;
    Ok(id)
}

/// Takes (and deletes) the state stored under ceremony `id`.
async fn take<T: Ceremony>(state: &AppState, id: &str) -> Result<Option<T>, AppError> {
    if !is_token(id) {
        return Ok(None);
    }
    let mut conn = state.redis().await.map_err(redis_unavailable)?;
    let payload: Option<String> = bounded(
        redis::cmd("GETDEL")
            .arg(ceremony_key(T::KIND, id))
            .query_async(&mut conn),
    )
    .await
    .map_err(redis_unavailable)?;
    Ok(payload.and_then(|p| serde_json::from_str(&p).ok()))
}

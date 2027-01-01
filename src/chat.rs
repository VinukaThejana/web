//! Chat: the app's side. The relay itself is the Cloudflare Worker's
//! `ChatRoom` Durable Object (`GET /chat/ws/{room}`), which orders messages
//! and keeps their ciphertext for 30 days. The app only
//!
//! - issues short-lived [tickets](sign_ticket) that the Worker verifies before
//!   it upgrades a socket, and
//! - keeps [guest links](create_guest): Redis entries at
//!   `{REDIS_SCHEMA}:chat-guest:{token}` that admit people without an account
//!   to one room for [`GUEST_TTL_SECS`].
//!
//! Messages are encrypted with MLS on each device (`chat-core/`). Its keys
//! never reach the app or the relay, and a member approves every new device.

use crate::{
    admin::{is_token, random_token},
    cache::bounded,
    config::{ENV, state::AppState},
    error::AppError,
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use hmac::{Hmac, KeyInit, Mac};
use redis::RedisResult;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use uuid::Uuid;

/// A room id: 16 random bytes as unpadded base64url.
pub const ROOM_LEN: usize = 22;

/// How long a ticket can be used to open a socket: 60 seconds.
pub const TICKET_TTL_SECS: i64 = 60;

/// How long a guest link admits people: 12 hours.
pub const GUEST_TTL_SECS: u64 = 12 * 60 * 60;

/// Longest display name in a ticket, in characters (Unicode code points).
pub const NAME_MAX: usize = 40;

/// Whether `room` has the shape of a room id; checked before it is used in a
/// path, a Redis value or a ticket.
pub fn is_room(room: &str) -> bool {
    room.len() == ROOM_LEN
        && room
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Who a ticket admits: a signed-in admin user or a guest from a guest link.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Member,
    Guest,
}

/// A ticket's payload. Field order is the JSON order the Worker receives.
#[derive(Debug, Serialize)]
pub struct Ticket<'a> {
    pub room: &'a str,
    pub name: &'a str,
    pub kind: Kind,
    /// Unix seconds after which the Worker refuses the ticket.
    pub exp: i64,
}

/// What both ticket endpoints answer: the ticket and the socket path to open
/// with it (`?t={ticket}`).
#[derive(Debug, Serialize)]
pub struct Issued {
    pub ticket: String,
    pub ws: String,
}

/// The chat ticket key, or 503 when chat is not configured.
pub fn ticket_key() -> Result<&'static str, AppError> {
    ENV.chat_ticket_key
        .as_deref()
        .ok_or_else(|| AppError::unavailable("chat is not configured"))
}

/// Signs `ticket` with `key`:
/// `base64url(json) + "." + base64url(HMAC-SHA256(key, base64url(json)))`,
/// unpadded, the MAC taken over the encoded payload string. `key` is used as
/// its UTF-8 bytes.
pub fn sign_ticket(key: &str, ticket: &Ticket) -> Result<String, AppError> {
    let json = serde_json::to_vec(ticket).map_err(anyhow::Error::from)?;
    let payload = URL_SAFE_NO_PAD.encode(json);
    let mut mac = Hmac::<Sha256>::new_from_slice(key.as_bytes()).map_err(anyhow::Error::from)?;
    mac.update(payload.as_bytes());
    let signature = URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes());
    Ok(format!("{payload}.{signature}"))
}

/// Issues a ticket for `name` to join `room` as `kind`, valid for
/// [`TICKET_TTL_SECS`] from `now` (unix seconds). 503 without a ticket key.
pub fn issue(room: &str, name: &str, kind: Kind, now: i64) -> Result<Issued, AppError> {
    let ticket = Ticket {
        room,
        name,
        kind,
        exp: now + TICKET_TTL_SECS,
    };
    Ok(Issued {
        ticket: sign_ticket(ticket_key()?, &ticket)?,
        ws: format!("/chat/ws/{room}"),
    })
}

/// An admin user's display name cut to [`NAME_MAX`] characters for a ticket.
pub fn member_name(display_name: &str) -> String {
    display_name.trim().chars().take(NAME_MAX).collect()
}

/// A guest's chosen name, trimmed; `None` unless it is 1 to [`NAME_MAX`]
/// characters without control characters.
pub fn guest_name(name: &str) -> Option<&str> {
    let name = name.trim();
    let length = name.chars().count();
    ((1..=NAME_MAX).contains(&length) && !name.chars().any(char::is_control)).then_some(name)
}

/// What a guest token admits: one room, and who made the link.
#[derive(Debug, Serialize, Deserialize)]
struct Guest {
    room: String,
    created_by: Uuid,
}

fn guest_key(token: &str) -> String {
    format!("{}:chat-guest:{}", ENV.redis_schema, token)
}

/// The error for a Redis failure: guest links cannot work without it.
fn unavailable(error: redis::RedisError) -> AppError {
    AppError::unavailable("chat is unavailable, try again later").with_source(error)
}

/// Creates a guest link for `room` made by `created_by` and returns its
/// token. The link stops working after [`GUEST_TTL_SECS`] or when revoked.
pub async fn create_guest(
    state: &AppState,
    room: &str,
    created_by: Uuid,
) -> Result<String, AppError> {
    let token = random_token();
    let guest = serde_json::to_string(&Guest {
        room: room.to_owned(),
        created_by,
    })
    .map_err(anyhow::Error::from)?;
    let mut conn = state.redis().await.map_err(unavailable)?;
    let saved: RedisResult<()> = bounded(
        redis::cmd("SET")
            .arg(guest_key(&token))
            .arg(guest)
            .arg("EX")
            .arg(GUEST_TTL_SECS)
            .query_async(&mut conn),
    )
    .await;
    saved.map_err(unavailable)?;
    Ok(token)
}

/// Whether `token` is a live guest link for `room`.
pub async fn guest_admits(state: &AppState, room: &str, token: &str) -> Result<bool, AppError> {
    if !is_token(token) || !is_room(room) {
        return Ok(false);
    }
    let mut conn = state.redis().await.map_err(unavailable)?;
    let value: Option<String> = bounded(
        redis::cmd("GET")
            .arg(guest_key(token))
            .query_async(&mut conn),
    )
    .await
    .map_err(unavailable)?;
    Ok(value
        .and_then(|v| serde_json::from_str::<Guest>(&v).ok())
        .is_some_and(|guest| guest.room == room))
}

/// Revokes guest link `token` if it belongs to `room`. People already in the
/// room stay until they leave; nobody new can join with it.
pub async fn revoke_guest(state: &AppState, room: &str, token: &str) -> Result<(), AppError> {
    if guest_admits(state, room, token).await? {
        let mut conn = state.redis().await.map_err(unavailable)?;
        let deleted: RedisResult<()> = bounded(
            redis::cmd("DEL")
                .arg(guest_key(token))
                .query_async(&mut conn),
        )
        .await;
        deleted.map_err(unavailable)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "test-chat-ticket-key";
    const ROOM: &str = "AAAAAAAAAAAAAAAAAAAAAA";

    /// The vectors the Worker's verifier is checked against (computed
    /// independently with Python's `hmac`). Names are raw UTF-8 in the JSON.
    #[test]
    fn tickets_match_the_shared_test_vectors() {
        let member = Ticket {
            room: ROOM,
            name: "Vinuka",
            kind: Kind::Member,
            exp: 1_800_000_000,
        };
        assert_eq!(
            sign_ticket(KEY, &member).unwrap(),
            "eyJyb29tIjoiQUFBQUFBQUFBQUFBQUFBQUFBQUFBQSIsIm5hbWUiOiJWaW51a2EiLCJraW5kIjoibWVtYmVyIiwiZXhwIjoxODAwMDAwMDAwfQ\
             .C1Sgz-y6j13ha8y-FEOOb_TOpOjG8r1M8jcwRRGlvpY"
        );

        let guest = Ticket {
            name: "Amaya \u{2713}",
            kind: Kind::Guest,
            ..member
        };
        assert_eq!(
            sign_ticket(KEY, &guest).unwrap(),
            "eyJyb29tIjoiQUFBQUFBQUFBQUFBQUFBQUFBQUFBQSIsIm5hbWUiOiJBbWF5YSDinJMiLCJraW5kIjoiZ3Vlc3QiLCJleHAiOjE4MDAwMDAwMDB9\
             .PMAyAVNTDB3KbpKxcqps1Uxb6fTgxluDEy9x_9phBJA"
        );
    }

    #[test]
    fn tickets_expire_a_minute_after_issue() {
        // `issue` needs the key from the environment; the expiry is plain data.
        let ticket = Ticket {
            room: ROOM,
            name: "a",
            kind: Kind::Member,
            exp: 100 + TICKET_TTL_SECS,
        };
        let signed = sign_ticket(KEY, &ticket).unwrap();
        let payload = URL_SAFE_NO_PAD
            .decode(signed.split_once('.').unwrap().0)
            .unwrap();
        assert_eq!(
            String::from_utf8(payload).unwrap(),
            r#"{"room":"AAAAAAAAAAAAAAAAAAAAAA","name":"a","kind":"member","exp":160}"#
        );
        assert!(!signed.contains('='));
    }

    #[test]
    fn room_ids_are_22_base64url_characters() {
        assert!(is_room(ROOM));
        assert!(is_room("abcdefghij-_0123456789"));
        for bad in [
            "",
            &ROOM[1..],
            "AAAAAAAAAAAAAAAAAAAAA=",
            "AAAAAAAAAAAAAAAAAAAA/A",
            "AAAAAAAAAAAAAAAAAAAAAAA",
        ] {
            assert!(!is_room(bad), "{bad:?}");
        }
    }

    #[test]
    fn names_are_cut_or_refused_at_40_characters() {
        assert_eq!(guest_name("  Amaya  "), Some("Amaya"));
        assert_eq!(
            guest_name(&"é".repeat(40)).map(|n| n.chars().count()),
            Some(40)
        );
        for bad in ["", "   ", "a\nb", "x\u{7}"] {
            assert_eq!(guest_name(bad), None, "{bad:?}");
        }
        assert_eq!(guest_name(&"é".repeat(41)), None);

        assert_eq!(member_name(&"é".repeat(60)).chars().count(), 40);
        assert_eq!(member_name(" Vinuka Kodituwakku "), "Vinuka Kodituwakku");
    }
}

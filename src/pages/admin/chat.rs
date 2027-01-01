//! `/admin/chat`: saved, end-to-end encrypted rooms. The lobby makes a room
//! id in the browser and opens `/admin/chat/{room}`; the room page runs the
//! shared client (`public/assets/js/chat.js`, MLS from `chat-core/`). The
//! endpoints here issue member tickets and guest links; nothing about a
//! room's messages ever reaches the app. See `crate::chat`.

use super::{Shell, Tab, message};
use crate::{
    admin::session::ChatSession,
    chat::{self, GUEST_TTL_SECS, Issued, Kind},
    config::{ENV, state::AppState},
    error::{AppError, HtmlError, JsonError},
    pages::chat::{ADMIN_KIT, ChatView},
    util::{html, security::CHAT_CONTENT_SECURITY_POLICY},
};
use askama::Template;
use axum::{
    Json,
    extract::{Path, State},
    http::{StatusCode, header},
    response::{Html, IntoResponse, Response},
};
use chrono::Utc;
use serde::Serialize;

#[derive(Template)]
#[template(path = "admin/chat.html")]
pub struct Lobby {
    pub shell: Shell,
    /// Whether chat is configured (`CHAT_TICKET_KEY`).
    pub enabled: bool,
}

/// `GET /admin/chat`
pub async fn lobby(ChatSession(session): ChatSession) -> Result<Html<String>, HtmlError> {
    html::render(Lobby {
        shell: Shell::new(&session, Tab::Chat),
        enabled: ENV.chat_ticket_key.is_some(),
    })
}

#[derive(Template)]
#[template(path = "admin/chat-room.html")]
pub struct Room {
    pub shell: Shell,
    pub enabled: bool,
    pub chat: ChatView,
}

/// `GET /admin/chat/{room}`; a 404 page unless `room` is a room id.
pub async fn room(
    ChatSession(session): ChatSession,
    Path(room): Path<String>,
) -> Result<Response, HtmlError> {
    if !chat::is_room(&room) {
        return Ok(message::render(
            StatusCode::NOT_FOUND,
            "Room not found",
            "That is not a chat room address. Start a new room from the Chat page.",
        ));
    }
    let chat = ChatView {
        ticket_url: format!("/admin/chat/{room}/ticket"),
        guests_url: Some(format!("/admin/chat/{room}/guests")),
        room,
        kit: &ADMIN_KIT,
    };
    let page = Room {
        shell: Shell::new(&session, Tab::Chat),
        enabled: ENV.chat_ticket_key.is_some(),
        chat,
    };
    let policy = [(
        header::CONTENT_SECURITY_POLICY,
        CHAT_CONTENT_SECURITY_POLICY,
    )];
    Ok((policy, html::render(page)?).into_response())
}

fn no_room() -> AppError {
    AppError::not_found("no such room")
}

/// Scope browser storage to the signed-in account, even for identical display names.
#[derive(Serialize)]
pub struct MemberTicket {
    account: uuid::Uuid,
    #[serde(flatten)]
    issued: Issued,
}

/// `POST /admin/chat/{room}/ticket`: a member ticket in the user's name.
pub async fn ticket(
    ChatSession(session): ChatSession,
    Path(room): Path<String>,
) -> Result<Json<MemberTicket>, JsonError> {
    if !chat::is_room(&room) {
        return Err(no_room().into());
    }
    let name = chat::member_name(&session.user.display_name);
    Ok(Json(MemberTicket {
        account: session.user.id,
        issued: chat::issue(&room, &name, Kind::Member, Utc::now().timestamp())?,
    }))
}

/// A new guest link. It admits to the room's relay; a member still approves
/// the guest's device before it can read anything.
#[derive(Debug, Serialize)]
pub struct GuestLink {
    pub token: String,
    pub path: String,
    /// Unix seconds.
    pub expires_at: i64,
}

/// `POST /admin/chat/{room}/guests`: a guest link to `room` for 12 hours.
pub async fn create_guest(
    State(state): State<AppState>,
    ChatSession(session): ChatSession,
    Path(room): Path<String>,
) -> Result<(StatusCode, Json<GuestLink>), JsonError> {
    chat::ticket_key()?;
    if !chat::is_room(&room) {
        return Err(no_room().into());
    }
    let token = chat::create_guest(&state, &room, session.user.id).await?;
    let link = GuestLink {
        path: format!("/chat/{room}/join/{token}"),
        token,
        expires_at: Utc::now().timestamp() + GUEST_TTL_SECS as i64,
    };
    Ok((StatusCode::CREATED, Json(link)))
}

/// `POST /admin/chat/{room}/guests/{token}/revoke`: nobody new can join with
/// the link; people already in the room stay until they leave.
pub async fn revoke_guest(
    State(state): State<AppState>,
    _session: ChatSession,
    Path((room, token)): Path<(String, String)>,
) -> Result<StatusCode, JsonError> {
    chat::revoke_guest(&state, &room, &token).await?;
    Ok(StatusCode::NO_CONTENT)
}

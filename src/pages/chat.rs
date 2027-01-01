//! The chat client's page data, shared by the admin room page
//! (`pages::admin::chat`), and the public guest join page here:
//! `GET /chat/{room}/join/{token}` and the guest ticket endpoint. The client
//! is `public/assets/js/chat.js`; see `crate::chat` for tickets and guest links.

use crate::{
    chat::{self, Issued, Kind},
    config::{ENV, state::AppState},
    error::{AppError, HtmlError, JsonError},
    util::security::CHAT_CONTENT_SECURITY_POLICY,
};
use askama::Template;
use axum::{
    Json,
    extract::{Path, State},
    http::{StatusCode, header},
    response::{Html, IntoResponse, Response},
};
use chrono::Utc;
use serde::Deserialize;

/// The class names of one livery's controls, so the shared chat markup
/// (`templates/chat/client.html`) and the elements `chat.js` adds use each
/// world's own buttons and fields.
pub struct Kit {
    pub btn: &'static str,
    pub primary: &'static str,
    pub field: &'static str,
    pub label: &'static str,
}

/// The admin's controls (`.adm`).
pub const ADMIN_KIT: Kit = Kit {
    btn: "adm-btn adm-btn-sm",
    primary: "adm-btn adm-btn-primary",
    field: "adm-field",
    label: "adm-label",
};

/// The public site's controls (`.pub`).
pub const PUBLIC_KIT: Kit = Kit {
    btn: "pub-btn chat-btn-sm",
    primary: "pub-btn pub-btn-go",
    field: "pub-field",
    label: "pub-label",
};

/// What `templates/chat/client.html` needs for one room.
pub struct ChatView {
    pub room: String,
    /// Where the client asks for a ticket (`POST`).
    pub ticket_url: String,
    /// Where a member creates guest links (`POST`); `None` for guests, who
    /// can neither share the room nor create secrets.
    pub guests_url: Option<String>,
    pub kit: &'static Kit,
}

impl ChatView {
    /// Whether the viewer is a signed-in member rather than a guest.
    pub fn is_member(&self) -> bool {
        self.guests_url.is_some()
    }
}

#[derive(Template)]
#[template(path = "chat/join.html")]
pub struct Join {
    /// `None` when the guest link is unknown, expired, revoked or for another room.
    pub chat: Option<ChatView>,
    /// Whether chat is configured (`CHAT_TICKET_KEY`).
    pub enabled: bool,
}

/// `GET /chat/{room}/join/{token}`: asks a guest for a name, then joins the
/// room. A 404 page unless `token` is a live guest link for `room`.
pub async fn join(
    State(state): State<AppState>,
    Path((room, token)): Path<(String, String)>,
) -> Result<Response, HtmlError> {
    let admitted = chat::guest_admits(&state, &room, &token).await?;
    let chat = admitted.then(|| ChatView {
        ticket_url: format!("/chat/{room}/join/{token}/ticket"),
        room,
        guests_url: None,
        kit: &PUBLIC_KIT,
    });
    let status = if admitted {
        StatusCode::OK
    } else {
        StatusCode::NOT_FOUND
    };
    let page = Join {
        chat,
        enabled: ENV.chat_ticket_key.is_some(),
    };
    let policy = [(
        header::CONTENT_SECURITY_POLICY,
        CHAT_CONTENT_SECURITY_POLICY,
    )];
    Ok((status, policy, Html(page.render()?)).into_response())
}

/// The guest's chosen display name.
#[derive(Deserialize)]
pub struct GuestName {
    name: String,
}

/// `POST /chat/{room}/join/{token}/ticket` with JSON `{"name"}`: a guest
/// ticket for `room` (503 when chat is off, 400 for a bad name, 404 unless
/// `token` admits to `room`).
pub async fn guest_ticket(
    State(state): State<AppState>,
    Path((room, token)): Path<(String, String)>,
    Json(body): Json<GuestName>,
) -> Result<Json<Issued>, JsonError> {
    chat::ticket_key()?;
    let name = chat::guest_name(&body.name)
        .ok_or_else(|| AppError::bad_request("enter a name of 1 to 40 characters"))?;
    if !chat::guest_admits(&state, &room, &token).await? {
        return Err(AppError::not_found("this guest link is invalid, expired or revoked").into());
    }
    Ok(Json(chat::issue(
        &room,
        name,
        Kind::Guest,
        Utc::now().timestamp(),
    )?))
}

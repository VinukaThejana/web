//! Admin area pages (`/admin/*`) and the JSON endpoints their scripts call:
//! the passkey ceremonies (`public/assets/js/admin/passkey.js`) and the asset
//! uploader (`public/assets/js/admin/assets.js`). Routes and their protection
//! are in `routes::admin`; access control in `crate::admin`.

pub mod account;
pub mod app;
pub mod assets;
pub mod chat;
pub mod confirm;
pub mod dashboard;
pub mod experience;
pub mod invite;
pub mod links;
pub mod login;
pub mod message;
pub mod posts;
pub mod projects;
pub mod secrets;
pub mod setup;
pub mod users;

use crate::{
    admin::session::AdminSession,
    error::{AppError, ErrorKind},
    model::admin::{Role, Section},
};
use axum::{
    Json,
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::json;
use validator::Validate;

/// A section tab in the admin top bar; each page names its own when it
/// builds the [`Shell`]. [`Tab::Account`] is the account menu's page and
/// highlights no tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Home,
    Posts,
    Links,
    Assets,
    /// Projects and experience, the two lists on the about page.
    About,
    Chat,
    Secrets,
    People,
    Account,
}

/// The top bar's tabs: tab, label, path, and the section a role needs to see
/// it (`None` = everyone).
const TABS: [(Tab, &str, &str, Option<Section>); 8] = [
    (Tab::Home, "Home", "/admin", None),
    (Tab::Posts, "Posts", "/admin/posts", Some(Section::Posts)),
    (Tab::Links, "Links", "/admin/links", Some(Section::Links)),
    (
        Tab::Assets,
        "Assets",
        "/admin/assets",
        Some(Section::Assets),
    ),
    (
        Tab::About,
        "About",
        "/admin/projects",
        Some(Section::Projects),
    ),
    (Tab::Chat, "Chat", "/admin/chat", Some(Section::Chat)),
    (
        Tab::Secrets,
        "Secrets",
        "/admin/secrets",
        Some(Section::Secrets),
    ),
    (Tab::People, "People", "/admin/users", Some(Section::Users)),
];

/// One tab of the top bar.
pub struct NavItem {
    pub label: &'static str,
    pub href: &'static str,
    pub current: bool,
}

/// What `templates/admin/layout.html` needs: who is signed in, the tabs
/// their role may see, and which page is open.
pub struct Shell {
    pub display_name: String,
    pub role: Role,
    pub nav: Vec<NavItem>,
    /// The open page's tab.
    pub tab: Tab,
}

impl Shell {
    /// The shell for `session` with `tab` highlighted.
    pub fn new(session: &AdminSession, tab: Tab) -> Self {
        let role = session.user.role;
        let nav = TABS
            .into_iter()
            .filter(|(_, _, _, section)| section.is_none_or(|s| role.can(s)))
            .map(|(item, label, href, _)| NavItem {
                label,
                href,
                current: item == tab,
            })
            .collect();
        Self {
            display_name: session.user.display_name.clone(),
            role,
            nav,
            tab,
        }
    }

    /// The initials of the user's first two names, uppercased, for the
    /// account button: "Vinuka Kodituwakku" → "VK".
    pub fn initials(&self) -> String {
        let initials: String = self
            .display_name
            .split_whitespace()
            .take(2)
            .filter_map(|word| word.chars().next())
            .flat_map(char::to_uppercase)
            .collect();
        if initials.is_empty() {
            "?".to_owned()
        } else {
            initials
        }
    }
}

/// An integer `n` with thousands separators, as the admin shows counts:
/// 2995 → "2,995". Takes any `Display` so templates can pass values or
/// references alike.
pub fn grouped(n: impl std::fmt::Display) -> String {
    let n = n.to_string();
    let (sign, digits) = n.split_at(usize::from(n.starts_with('-')));
    let mut out = String::with_capacity(n.len() + digits.len() / 3);
    out.push_str(sign);
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// The body of a ceremony's finish request.
#[derive(Deserialize)]
pub struct Finish<C> {
    pub ceremony: String,
    pub credential: C,
}

/// A new account's details, sent to start registering its first passkey.
#[derive(Debug, Deserialize, Validate)]
pub struct NewAccount {
    #[serde(deserialize_with = "trimmed")]
    #[validate(length(min = 1, max = 100, message = "enter a name of up to 100 characters"))]
    pub display_name: String,
    #[serde(default, deserialize_with = "trimmed")]
    #[validate(length(max = 100, message = "keep the passkey name under 100 characters"))]
    pub label: String,
}

/// A passkey's label from a form or JSON body.
#[derive(Debug, Deserialize, Validate)]
pub struct PasskeyLabel {
    #[serde(default, deserialize_with = "trimmed")]
    #[validate(length(max = 100, message = "keep the passkey name under 100 characters"))]
    pub label: String,
}

/// `label`, or a default when it was left empty.
pub fn label_or_default(label: &str) -> &str {
    if label.is_empty() { "Passkey" } else { label }
}

fn trimmed<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    String::deserialize(deserializer).map(|s| s.trim().to_owned())
}

/// The status to re-render a form with when saving it failed in a way the
/// page can explain (invalid fields, a taken slug or key); `None` for
/// anything else, which becomes the error page.
fn shown_status(error: &AppError) -> Option<StatusCode> {
    if matches!(error, AppError::Validation(_)) {
        return Some(StatusCode::UNPROCESSABLE_ENTITY);
    }
    match error.kind() {
        Some(ErrorKind::BadRequest) => Some(StatusCode::BAD_REQUEST),
        Some(ErrorKind::Conflict) => Some(StatusCode::CONFLICT),
        _ => None,
    }
}

/// A finished sign-in or registration: sets the session cookie and tells the
/// script where to go.
fn signed_in(cookie: HeaderValue, redirect: &str) -> Response {
    (
        [(header::SET_COOKIE, cookie)],
        Json(json!({ "redirect": redirect })),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_get_thousands_separators() {
        let shown: Vec<_> = [0, 999, 1000, 2995, 1_234_567, -4200]
            .into_iter()
            .map(grouped)
            .collect();
        assert_eq!(shown, ["0", "999", "1,000", "2,995", "1,234,567", "-4,200"]);
    }
}

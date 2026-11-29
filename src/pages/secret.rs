//! `GET /s/{id}`: the public page that reveals a one-time secret. It never
//! opens the secret itself, so link previews and bots cannot use up reads:
//! the visitor presses Reveal and `public/assets/js/secret.js` calls
//! `POST /api/secrets/{id}/open` and decrypts with the key in the fragment.

use crate::{
    config::state::AppState,
    error::HtmlError,
    secret::{self, Meta},
};
use askama::Template;
use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::{Html, IntoResponse, Response},
};
use chrono::Utc;

#[derive(Template)]
#[template(path = "secret.html")]
pub struct Tmpl {
    pub id: String,
    /// `None` once the secret has expired or used its last read.
    pub meta: Option<Meta>,
    /// How long until it expires, e.g. "23 hours".
    pub time_left: String,
}

/// `GET /s/{id}`; status 404 (with the same page saying so) once it is gone.
pub async fn reveal(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Response, HtmlError> {
    let meta = secret::peek(&state, &id).await?;
    let time_left = meta
        .map(|m| time_left(m.expires_at - Utc::now().timestamp()))
        .unwrap_or_default();
    let status = if meta.is_some() {
        StatusCode::OK
    } else {
        StatusCode::NOT_FOUND
    };
    let page = Tmpl {
        id,
        meta,
        time_left,
    };
    Ok((status, Html(page.render()?)).into_response())
}

/// `secs` as the largest whole unit: "7 days", "1 hour", "5 minutes"
/// (at least "1 minute").
pub fn time_left(secs: i64) -> String {
    let (n, unit) = match secs.max(60) {
        s if s >= 86_400 => (s / 86_400, "day"),
        s if s >= 3600 => (s / 3600, "hour"),
        s => (s / 60, "minute"),
    };
    format!("{n} {unit}{}", if n == 1 { "" } else { "s" })
}

#[cfg(test)]
mod tests {
    use super::time_left;

    #[test]
    fn time_left_uses_the_largest_whole_unit() {
        let shown: Vec<_> = [0, 119, 3599, 3600, 86_399, 86_400, 604_800]
            .into_iter()
            .map(time_left)
            .collect();
        assert_eq!(
            shown,
            [
                "1 minute",
                "1 minute",
                "59 minutes",
                "1 hour",
                "23 hours",
                "1 day",
                "7 days"
            ]
        );
    }
}

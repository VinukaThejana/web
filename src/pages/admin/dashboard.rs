//! `/admin`, the admin home: the head band (date, last change, drafts in
//! progress, and the new post / shorten link / upload actions), recent
//! changes grouped by day, the totals board and, for owners, the top links.
//! Purging the content cache (owners) lives in the account menu and posts
//! here too.

use super::{Shell, Tab};
use crate::{
    admin::session::{AdminSession, OwnerSession},
    cache,
    config::state::AppState,
    database::{
        self,
        admin::{Change, LogEntry, Stats},
    },
    error::HtmlError,
    model::admin::Section,
    util::html,
};
use askama::Template;
use axum::{
    extract::State,
    http::HeaderMap,
    response::{Html, IntoResponse, Redirect, Response},
};
use chrono::{DateTime, Datelike, NaiveDate, Utc};

/// Changes shown in the log.
const LOG_SIZE: i64 = 30;

/// Links listed under "Top links".
const TOP_LINKS: i64 = 4;

#[derive(Template)]
#[template(path = "admin/dashboard.html")]
pub struct Tmpl {
    pub shell: Shell,
    pub stats: Stats,
    /// The head band's line: today's date, the last change, drafts in progress.
    pub status: String,
    /// The recent changes, newest day first.
    pub days: Vec<Day>,
    /// The most viewed links (owners; empty for editors).
    pub top_links: Vec<TopLink>,
    /// Links: the "Shorten link" action and the link totals (owners).
    pub show_links: bool,
}

/// One day of the log: its heading, its date and its rows, newest first.
#[derive(Debug, PartialEq, Eq)]
pub struct Day {
    /// "Today", "Yesterday" or the weekday, e.g. "Wednesday".
    pub label: String,
    /// The date beside the label: "Sat 28 Nov" for today and yesterday,
    /// "25 Nov" for earlier days (with the year when it is not this year).
    pub date: String,
    pub rows: Vec<Row>,
}

/// A log row: the change and when it happened, ready to show.
#[derive(Debug, PartialEq, Eq)]
pub struct Row {
    pub change: Change,
    /// The time of day, `14:05` (UTC).
    pub time: String,
    /// The time as RFC 3339 (UTC), for `<time datetime>`.
    pub iso: String,
}

impl Row {
    /// Where the row links to: the post's editor, the link's page, or the people list.
    pub fn href(&self) -> String {
        match &self.change {
            Change::Post { id, .. } => format!("/admin/posts/{id}"),
            Change::Link { key, .. } => {
                format!("/admin/links/{}", urlencoding::encode(key))
            }
            Change::Person { .. } => "/admin/users".to_owned(),
        }
    }
}

/// A row of "Top links": the link and its share of the top link's views.
#[derive(Debug, PartialEq, Eq)]
pub struct TopLink {
    pub key: String,
    pub views: i32,
    /// Percent of the most viewed link's views, 0–100, for the share bar.
    pub share: i64,
}

/// `links` (most viewed first) with each one's share of the first's views.
fn top_links(links: Vec<(String, i32)>) -> Vec<TopLink> {
    let max = links.first().map_or(0, |(_, views)| i64::from(*views));
    links
        .into_iter()
        .map(|(key, views)| TopLink {
            share: if max > 0 {
                (i64::from(views) * 100 + max / 2) / max
            } else {
                0
            },
            key,
            views,
        })
        .collect()
}

/// `target` without its scheme, `www.` or trailing `/`: `https://www.a.dev/x/` → `a.dev/x`.
pub fn short_target(target: &str) -> &str {
    let rest = target
        .strip_prefix("https://")
        .or_else(|| target.strip_prefix("http://"))
        .unwrap_or(target);
    let rest = rest.strip_prefix("www.").unwrap_or(rest);
    rest.strip_suffix('/').unwrap_or(rest)
}

/// A day's heading and date, relative to `today` (both UTC).
fn day_heading(day: NaiveDate, today: NaiveDate) -> (String, String) {
    let short = if day.year() == today.year() {
        day.format("%-d %b").to_string()
    } else {
        day.format("%-d %b %Y").to_string()
    };
    match (today - day).num_days() {
        0 => ("Today".to_owned(), day.format("%a %-d %b").to_string()),
        1 => ("Yesterday".to_owned(), day.format("%a %-d %b").to_string()),
        _ => (day.format("%A").to_string(), short),
    }
}

/// The head band's line, e.g. "Saturday 28 November · last change at 14:20 ·
/// 2 drafts in progress": parts without data are left out.
fn status_line(now: DateTime<Utc>, last: Option<DateTime<Utc>>, drafts: i64) -> String {
    let mut parts = vec![now.format("%A %-d %B").to_string()];
    match last {
        Some(at) if at.date_naive() == now.date_naive() => {
            parts.push(at.format("last change at %H:%M").to_string());
        }
        Some(at) => parts.push(at.format("last change on %-d %b").to_string()),
        None => {}
    }
    match drafts {
        0 => {}
        1 => parts.push("1 draft in progress".to_owned()),
        n => parts.push(format!("{n} drafts in progress")),
    }
    parts.join(" · ")
}

/// `entries` (newest first) grouped into days, as of `now` (UTC).
fn group_by_day(entries: Vec<LogEntry>, now: DateTime<Utc>) -> Vec<Day> {
    let today = now.date_naive();
    let mut days: Vec<(NaiveDate, Day)> = Vec::new();
    for LogEntry { at, change } in entries {
        let row = Row {
            change,
            time: at.format("%H:%M").to_string(),
            iso: at.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        };
        let date = at.date_naive();
        match days.last_mut() {
            Some((last, day)) if *last == date => day.rows.push(row),
            _ => {
                let (label, shown) = day_heading(date, today);
                days.push((
                    date,
                    Day {
                        label,
                        date: shown,
                        rows: vec![row],
                    },
                ));
            }
        }
    }
    days.into_iter().map(|(_, day)| day).collect()
}

/// `GET /admin`
pub async fn page(
    State(state): State<AppState>,
    session: AdminSession,
) -> Result<impl IntoResponse, HtmlError> {
    let role = session.user.role;
    let show_links = role.can(Section::Links);
    let db = state.db().await?;
    let stats = database::admin::stats(db).await?;
    // Owners see every kind of change; editors only posts.
    let log = database::admin::log(db, LOG_SIZE, role.can(Section::Users)).await?;
    let top = if show_links {
        database::short::top(db, TOP_LINKS).await?
    } else {
        Vec::new()
    };
    let now = Utc::now();
    html::render(Tmpl {
        shell: Shell::new(&session, Tab::Home),
        status: status_line(now, log.first().map(|e| e.at), stats.drafts),
        stats,
        days: group_by_day(log, now),
        top_links: top_links(top),
        show_links,
    })
}

/// `POST /admin/cache/purge` (owners, from the account menu): makes all
/// cached content stale (see [`cache::invalidate`]). htmx gets a status line
/// for the menu; a plain form post is sent back to the home page.
pub async fn purge(
    State(state): State<AppState>,
    _owner: OwnerSession,
    headers: HeaderMap,
) -> Response {
    cache::invalidate(&state).await;
    if headers.contains_key("hx-request") {
        Html(r#"<span class="adm-flash">Cache purged.</span>"#).into_response()
    } else {
        Redirect::to("/admin").into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn at(day: u32, hour: u32, minute: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 11, day, hour, minute, 0)
            .unwrap()
    }

    fn post(id: i32, at: DateTime<Utc>) -> LogEntry {
        LogEntry {
            at,
            change: Change::Post {
                id,
                title: format!("post {id}"),
                published: true,
            },
        }
    }

    #[test]
    fn rows_group_by_day_newest_first() {
        let entries = vec![
            post(1, at(28, 14, 50)),
            post(2, at(28, 9, 0)),
            post(3, at(27, 23, 59)),
            post(4, at(25, 8, 5)),
        ];
        let days = group_by_day(entries, at(28, 15, 0));

        let headings: Vec<_> = days
            .iter()
            .map(|d| (d.label.as_str(), d.date.as_str(), d.rows.len()))
            .collect();
        assert_eq!(
            headings,
            [
                ("Today", "Sat 28 Nov", 2),
                ("Yesterday", "Fri 27 Nov", 1),
                ("Wednesday", "25 Nov", 1)
            ]
        );
        assert_eq!(days[0].rows[0].time, "14:50");
        assert_eq!(days[0].rows[0].iso, "2026-11-28T14:50:00Z");
        let last_year = NaiveDate::from_ymd_opt(2025, 12, 31).unwrap();
        assert_eq!(
            day_heading(last_year, at(28, 0, 0).date_naive()).1,
            "31 Dec 2025"
        );
    }

    #[test]
    fn the_status_line_leaves_out_what_it_does_not_know() {
        let now = at(28, 15, 0);
        assert_eq!(
            status_line(now, Some(at(28, 14, 20)), 2),
            "Saturday 28 November · last change at 14:20 · 2 drafts in progress"
        );
        assert_eq!(
            status_line(now, Some(at(25, 9, 0)), 1),
            "Saturday 28 November · last change on 25 Nov · 1 draft in progress"
        );
        assert_eq!(status_line(now, None, 0), "Saturday 28 November");
    }

    #[test]
    fn share_bars_are_relative_to_the_top_link() {
        let links = vec![
            ("gh".to_owned(), 1284),
            ("in".to_owned(), 912),
            ("x".to_owned(), 0),
        ];
        let shares: Vec<_> = top_links(links).iter().map(|l| l.share).collect();
        assert_eq!(shares, [100, 71, 0]);
        assert_eq!(top_links(vec![("a".to_owned(), 0)])[0].share, 0);
    }

    #[test]
    fn targets_drop_scheme_www_and_trailing_slash() {
        assert_eq!(
            short_target("https://www.github.com/vinuka/"),
            "github.com/vinuka"
        );
        assert_eq!(short_target("http://a.dev"), "a.dev");
        assert_eq!(short_target("ftp://x/"), "ftp://x");
    }

    #[test]
    fn rows_link_to_their_item() {
        let row = |change| Row {
            change,
            time: String::new(),
            iso: String::new(),
        };
        let link = Change::Link {
            key: "a b".to_owned(),
            target: String::new(),
            views: 0,
        };
        assert_eq!(row(link).href(), "/admin/links/a%20b");
        assert_eq!(row(post(7, at(1, 0, 0)).change).href(), "/admin/posts/7");
    }
}

//! `/admin/posts` (owners and editors): the post list, the editor with its
//! live preview, drafts, and deleting. Every write invalidates the content
//! cache, so the public site shows the change on the next request.

use super::{Shell, Tab, confirm, shown_status};
use crate::{
    admin::session::AdminSession,
    cache,
    config::state::AppState,
    database::{self, admin::Stats, post::AdminPage},
    error::{AppError, HtmlError, ResultExt},
    model::post::{AdminPostRow, PostModel, PublishedPost},
    pages::post::view,
    util::{html, parser::cmark, verify},
};
use askama::Template;
use axum::{
    Form,
    extract::{Path, Query, State},
    http::{HeaderName, HeaderValue, StatusCode, header},
    response::{Html, IntoResponse, Redirect, Response},
};
use chrono::{DateTime, NaiveDateTime, Utc};
use serde::Deserialize;
use std::num::NonZeroU64;
use validator::Validate;

const LIST: &str = "/admin/posts";

/// Longest post body, in characters; the same limit as `PostForm::content`.
const MAX_CONTENT: usize = 100_000;

/// `datetime-local` input format, with seconds so saved dates round-trip.
const DATE_INPUT: &str = "%Y-%m-%dT%H:%M:%S";

#[derive(Template)]
#[template(path = "admin/posts.html")]
pub struct ListTmpl {
    pub shell: Shell,
    /// All-time counts for the band (drafts, published).
    pub stats: Stats,
    pub posts: Vec<AdminPostRow>,
    pub search: String,
    pub prev: Option<String>,
    pub next: Option<String>,
}

#[derive(Deserialize)]
pub struct ListQuery {
    #[serde(default)]
    q: String,
    page: Option<NonZeroU64>,
}

/// `/admin/posts?q=&page=` for page `page` of the search `search`.
fn list_href(search: &str, page: u64) -> String {
    match (search.is_empty(), page) {
        (true, 1) => LIST.to_owned(),
        (true, _) => format!("{LIST}?page={page}"),
        (false, _) => format!("{LIST}?q={}&page={page}", urlencoding::encode(search)),
    }
}

/// `GET /admin/posts?q=&page=`: all posts, drafts included, newest first.
pub async fn list(
    State(state): State<AppState>,
    session: AdminSession,
    Query(query): Query<ListQuery>,
) -> Result<impl IntoResponse, HtmlError> {
    let page = query.page.unwrap_or(NonZeroU64::MIN);
    let search = query.q.trim();
    let db = state.db().await?;
    let AdminPage { posts, has_more } = database::post::admin_list(db, search, page).await?;
    let stats = database::admin::stats(db).await?;
    let page = page.get();
    html::render(ListTmpl {
        shell: Shell::new(&session, Tab::Posts),
        stats,
        posts,
        search: search.to_owned(),
        prev: (page > 1).then(|| list_href(search, page - 1)),
        next: has_more.then(|| list_href(search, page + 1)),
    })
}

/// Which editor button was pressed. Both save every field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    /// Save as a draft: "Save draft", or "Unpublish" on a published post.
    Draft,
    /// Save and publish: "Publish", or "Save" on a published post.
    Publish,
}

/// The editor's fields. The length and slug rules match the old post forms.
#[derive(Debug, Default, Deserialize, Validate)]
pub struct PostForm {
    #[validate(length(
        min = 5,
        max = 50,
        message = "title must be between 5 and 50 characters"
    ))]
    pub title: String,
    #[validate(length(
        min = 5,
        max = 255,
        message = "seo_title must be between 5 and 255 characters"
    ))]
    pub seo_title: String,
    #[validate(custom(function = "verify::slug"))]
    pub slug: String,
    #[validate(length(
        min = 50,
        max = 160,
        message = "summary must be between 50 and 160 characters"
    ))]
    pub summary: String,
    #[validate(length(max = 255, message = "photo_url must be less than 255 characters"))]
    pub photo_url: String,
    #[validate(length(max = 50, message = "tags must be less than 50 characters"))]
    pub tags: String,
    #[validate(length(max = 100_000, message = "content must be less than 100000 characters"))]
    pub content: String,
    /// The publish date as a `datetime-local` value, read as UTC.
    pub date: String,
}

impl PostForm {
    /// The form filled with `post`.
    fn from_post(post: PostModel) -> Self {
        Self {
            date: date_input(post.date),
            title: post.title,
            seo_title: post.seo_title,
            slug: post.slug,
            summary: post.summary,
            photo_url: post.photo_url,
            tags: post.tags,
            content: post.content,
        }
    }

    /// The validated post with id `id`, dated by the form's `date` field.
    fn to_post(&self, id: i32) -> Result<PostModel, AppError> {
        self.validate()?;
        let date = parse_date(&self.date)
            .ok_or_else(|| AppError::bad_request("date must be a valid date and time"))?;
        self.to_post_at(id, date)
    }

    /// The validated post with id `id` published at `date` (Unix seconds,
    /// not negative); the `date` field is ignored. Slugs are stored
    /// lowercase, as the public pages look them up. The JSON API, which
    /// sends Unix seconds, calls this directly.
    pub(crate) fn to_post_at(&self, id: i32, date: i32) -> Result<PostModel, AppError> {
        self.validate()?;
        if date < 0 {
            return Err(AppError::bad_request("date must not be before 1970"));
        }
        Ok(PostModel {
            id,
            title: self.title.trim().to_owned(),
            seo_title: self.seo_title.trim().to_owned(),
            slug: self.slug.trim().to_lowercase(),
            photo_url: self.photo_url.trim().to_owned(),
            tags: self.tags.trim().to_owned(),
            summary: self.summary.trim().to_owned(),
            content: self.content.clone(),
            date,
        })
    }
}

/// A `datetime-local` value (`YYYY-MM-DDTHH:MM`, seconds optional) read as
/// UTC, in Unix seconds; `None` if malformed or outside `0..=i32::MAX`.
fn parse_date(value: &str) -> Option<i32> {
    let value = value.trim();
    let parsed = NaiveDateTime::parse_from_str(value, DATE_INPUT)
        .or_else(|_| NaiveDateTime::parse_from_str(value, "%Y-%m-%dT%H:%M"))
        .ok()?;
    i32::try_from(parsed.and_utc().timestamp())
        .ok()
        .filter(|&s| s >= 0)
}

/// Unix seconds as a `datetime-local` value in UTC.
fn date_input(seconds: i32) -> String {
    DateTime::from_timestamp(seconds.into(), 0)
        .map(|d| d.format(DATE_INPUT).to_string())
        .unwrap_or_default()
}

/// The editor's submission: the fields and the button pressed.
#[derive(Deserialize)]
pub struct Submission {
    #[serde(flatten)]
    form: PostForm,
    action: Action,
}

#[derive(Template)]
#[template(path = "admin/post.html")]
pub struct EditorTmpl {
    pub shell: Shell,
    /// `None` for a new post.
    pub id: Option<i32>,
    pub published: bool,
    pub form: PostForm,
    pub notice: Option<&'static str>,
    pub error: Option<String>,
}

impl EditorTmpl {
    /// The editor for post `id` (`None`: a new one) in `published` state.
    fn new(session: &AdminSession, id: Option<i32>, published: bool, form: PostForm) -> Self {
        Self {
            shell: Shell::new(session, Tab::Posts),
            id,
            published,
            form,
            notice: None,
            error: None,
        }
    }

    /// The editor as a response with `status`.
    fn respond(self, status: StatusCode) -> Result<Response, HtmlError> {
        Ok((status, Html(self.render()?)).into_response())
    }
}

/// `GET /admin/posts/new`: an empty editor dated now.
pub async fn new(session: AdminSession) -> Result<Response, HtmlError> {
    let form = PostForm {
        date: Utc::now().format(DATE_INPUT).to_string(),
        ..PostForm::default()
    };
    EditorTmpl::new(&session, None, false, form).respond(StatusCode::OK)
}

/// `POST /admin/posts`: creates the post as a draft or published, then opens
/// it in the editor.
pub async fn create(
    State(state): State<AppState>,
    session: AdminSession,
    Form(Submission { form, action }): Form<Submission>,
) -> Result<Response, HtmlError> {
    let publish = action == Action::Publish;
    let saved = match form.to_post(0) {
        Ok(post) => database::post::add(state.db().await?, &post, publish)
            .await
            .conflict_msg("a post with this slug already exists"),
        Err(e) => Err(e),
    };
    match saved {
        Ok(id) => {
            cache::invalidate(&state).await;
            Ok(Redirect::to(&saved_href(id, action)).into_response())
        }
        Err(e) => match shown_status(&e) {
            Some(status) => EditorTmpl {
                error: Some(e.to_string()),
                ..EditorTmpl::new(&session, None, false, form)
            }
            .respond(status),
            None => Err(e.into()),
        },
    }
}

/// Where the editor goes after saving post `id` with `action`.
fn saved_href(id: i32, action: Action) -> String {
    let saved = match action {
        Action::Draft => "draft",
        Action::Publish => "publish",
    };
    format!("{LIST}/{id}?saved={saved}")
}

#[derive(Deserialize)]
pub struct EditQuery {
    saved: Option<Action>,
}

/// `GET /admin/posts/{id}?saved=`: the editor for post `id`.
pub async fn edit(
    State(state): State<AppState>,
    session: AdminSession,
    Path(id): Path<i32>,
    Query(query): Query<EditQuery>,
) -> Result<Response, HtmlError> {
    let post = database::post::admin_get(state.db().await?, id)
        .await
        .not_found_msg("no such post")?;
    let notice = query.saved.map(|action| match action {
        Action::Draft => "Saved as a draft. Drafts are not on the public site.",
        Action::Publish => "Saved and published.",
    });
    let form = PostForm::from_post(post.post);
    EditorTmpl {
        notice,
        ..EditorTmpl::new(&session, Some(id), post.published, form)
    }
    .respond(StatusCode::OK)
}

/// `POST /admin/posts/{id}`: saves every field and publishes or unpublishes
/// the post per the button pressed.
pub async fn update(
    State(state): State<AppState>,
    session: AdminSession,
    Path(id): Path<i32>,
    Form(Submission { form, action }): Form<Submission>,
) -> Result<Response, HtmlError> {
    let saved = match form.to_post(id) {
        Ok(post) => {
            database::post::update(state.db().await?, &post, Some(action == Action::Publish))
                .await
                .conflict_msg("a post with this slug already exists")
        }
        Err(e) => Err(e),
    };
    match saved {
        Ok(true) => {
            cache::invalidate(&state).await;
            Ok(Redirect::to(&saved_href(id, action)).into_response())
        }
        Ok(false) => Err(AppError::not_found("no such post").into()),
        Err(e) => match shown_status(&e) {
            Some(status) => {
                // The editor keeps showing the state the post is still in.
                let published = database::post::admin_get(state.db().await?, id)
                    .await
                    .not_found_msg("no such post")?
                    .published;
                EditorTmpl {
                    error: Some(e.to_string()),
                    ..EditorTmpl::new(&session, Some(id), published, form)
                }
                .respond(status)
            }
            None => Err(e.into()),
        },
    }
}

#[derive(Deserialize)]
pub struct PreviewForm {
    #[serde(default)]
    content: String,
}

/// `POST /admin/posts/preview` (htmx, from the editor): `content` rendered by
/// the same parser and sanitizer as the public post page.
pub async fn preview(
    _session: AdminSession,
    Form(form): Form<PreviewForm>,
) -> Result<Html<String>, HtmlError> {
    if form.content.chars().count() > MAX_CONTENT {
        return Ok(Html(
            "<p>The content is too long to preview (over 100000 characters).</p>".to_owned(),
        ));
    }
    Ok(Html(cmark(&form.content)?.html))
}

/// `GET /admin/posts/{id}/preview`: the post, draft or not, as its public
/// page renders it, marked `noindex` and never stored by caches.
pub async fn page_preview(
    State(state): State<AppState>,
    _session: AdminSession,
    Path(id): Path<i32>,
) -> Result<Response, HtmlError> {
    let post = database::post::admin_get(state.db().await?, id)
        .await
        .not_found_msg("no such post")?;
    let html = view::preview(PublishedPost {
        post: post.post,
        updated_at: post.updated_at,
    })?;
    Ok((
        [
            (
                HeaderName::from_static("x-robots-tag"),
                HeaderValue::from_static("noindex, nofollow"),
            ),
            (header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
        ],
        html,
    )
        .into_response())
}

/// `GET /admin/posts/{id}/delete`: asks to confirm deleting post `id`.
pub async fn confirm_delete(
    State(state): State<AppState>,
    session: AdminSession,
    Path(id): Path<i32>,
) -> Result<Response, HtmlError> {
    let post = database::post::admin_get(state.db().await?, id)
        .await
        .not_found_msg("no such post")?;
    confirm::render(confirm::Tmpl {
        shell: Shell::new(&session, Tab::Posts),
        title: "Delete post",
        subject: confirm::Subject {
            mark: "P",
            name: post.post.title.clone(),
            detail: format!("/posts/{}", post.post.slug),
            mono: false,
            published: Some(post.published),
        },
        message: format!(
            "Delete \u{201c}{}\u{201d} (/posts/{})? This cannot be undone.",
            post.post.title, post.post.slug
        ),
        action: format!("{LIST}/{id}/delete"),
        key: None,
        cancel: format!("{LIST}/{id}"),
    })
}

/// `POST /admin/posts/{id}/delete`
pub async fn delete(
    State(state): State<AppState>,
    _session: AdminSession,
    Path(id): Path<i32>,
) -> Result<Redirect, HtmlError> {
    if !database::post::delete(state.db().await?, id).await? {
        return Err(AppError::not_found("no such post").into());
    }
    cache::invalidate(&state).await;
    Ok(Redirect::to(LIST))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_round_trip_through_the_input() {
        assert_eq!(date_input(1_700_000_000), "2023-11-14T22:13:20");
        assert_eq!(parse_date("2023-11-14T22:13:20"), Some(1_700_000_000));
        // Browsers drop zero seconds.
        assert_eq!(parse_date("2023-11-14T22:13"), Some(1_699_999_980));
        for bad in [
            "",
            "2023-11-14",
            "1969-12-31T23:59:59",
            "2040-01-01T00:00:00",
            "now",
        ] {
            assert_eq!(parse_date(bad), None, "{bad}");
        }
    }
}

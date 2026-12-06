//! `/admin/experience` (owners): the "Experience" list on the about page.
//! Listing, creating, editing and deleting entries. Every write invalidates
//! the content cache, so `/about` shows the change on the next request.

use super::{Shell, Tab, confirm, shown_status, trimmed};
use crate::{
    admin::session::OwnerSession,
    cache,
    config::state::AppState,
    database::{self, admin::Stats},
    error::{AppError, HtmlError, ResultExt},
    model::experience::ExperienceModel,
};
use askama::Template;
use axum::{
    Form,
    extract::{Path, Query, State},
    http::StatusCode,
    response::{Html, IntoResponse, Redirect, Response},
};
use serde::Deserialize;
use validator::Validate;

const LIST: &str = "/admin/experience";

#[derive(Template)]
#[template(path = "admin/experiences.html")]
pub struct ListTmpl {
    pub shell: Shell,
    /// All-time counts for the band (projects, experience entries).
    pub stats: Stats,
    /// Newest first, as on the about page.
    pub entries: Vec<ExperienceModel>,
}

/// `GET /admin/experience`: every entry, in the about page's order.
pub async fn list(
    State(state): State<AppState>,
    owner: OwnerSession,
) -> Result<Response, HtmlError> {
    let db = state.db().await?;
    let entries = database::experience::get(db).await?;
    let stats = database::admin::stats(db).await?;
    let html = ListTmpl {
        shell: Shell::new(&owner.0, Tab::About),
        stats,
        entries,
    }
    .render()?;
    Ok(Html(html).into_response())
}

/// The editor's fields, trimmed. `description` is HTML that the about page
/// shows as is; `tags` is a comma-separated list (tags may contain spaces).
#[derive(Debug, Default, Deserialize, Validate)]
pub struct ExperienceForm {
    #[serde(deserialize_with = "trimmed")]
    #[validate(length(
        min = 1,
        max = 255,
        message = "title must be between 1 and 255 characters"
    ))]
    pub title: String,
    #[serde(deserialize_with = "trimmed")]
    #[validate(length(
        min = 1,
        max = 255,
        message = "company must be between 1 and 255 characters"
    ))]
    pub company: String,
    #[serde(deserialize_with = "trimmed")]
    #[validate(length(
        min = 1,
        max = 255,
        message = "date must be between 1 and 255 characters"
    ))]
    pub date: String,
    #[serde(deserialize_with = "trimmed")]
    #[validate(length(
        min = 1,
        max = 255,
        message = "tags must be between 1 and 255 characters"
    ))]
    pub tags: String,
    #[serde(deserialize_with = "trimmed")]
    #[validate(length(
        min = 1,
        max = 5000,
        message = "description must be between 1 and 5000 characters"
    ))]
    pub description: String,
}

impl ExperienceForm {
    /// The form filled with `experience`.
    fn from_model(experience: ExperienceModel) -> Self {
        Self {
            title: experience.title,
            company: experience.company,
            date: experience.date,
            tags: experience.tags,
            description: experience.description,
        }
    }

    /// The validated entry with id `id`.
    pub(crate) fn to_model(&self, id: i32) -> Result<ExperienceModel, AppError> {
        self.validate()?;
        Ok(ExperienceModel {
            id,
            title: self.title.clone(),
            company: self.company.clone(),
            description: self.description.clone(),
            tags: self.tags.clone(),
            date: self.date.clone(),
        })
    }
}

#[derive(Template)]
#[template(path = "admin/experience.html")]
pub struct EditorTmpl {
    pub shell: Shell,
    /// `None` for a new entry.
    pub id: Option<i32>,
    pub form: ExperienceForm,
    pub notice: Option<&'static str>,
    pub error: Option<String>,
}

impl EditorTmpl {
    /// The editor for entry `id` (`None`: a new one) showing `form`.
    fn new(owner: &OwnerSession, id: Option<i32>, form: ExperienceForm) -> Self {
        Self {
            shell: Shell::new(&owner.0, Tab::About),
            id,
            form,
            notice: None,
            error: None,
        }
    }

    /// The editor as a response with `status`.
    fn respond(self, status: StatusCode) -> Result<Response, HtmlError> {
        Ok((status, Html(self.render()?)).into_response())
    }

    /// The editor showing why saving failed, or the error page when the
    /// failure is not one the form can explain.
    fn failed(self, error: AppError) -> Result<Response, HtmlError> {
        match shown_status(&error) {
            Some(status) => EditorTmpl {
                error: Some(error.to_string()),
                ..self
            }
            .respond(status),
            None => Err(error.into()),
        }
    }
}

/// Where the editor goes after saving entry `id`.
fn saved_href(id: i32) -> String {
    format!("{LIST}/{id}?saved=true")
}

/// `GET /admin/experience/new`: an empty editor.
pub async fn new(owner: OwnerSession) -> Result<Response, HtmlError> {
    EditorTmpl::new(&owner, None, ExperienceForm::default()).respond(StatusCode::OK)
}

/// `POST /admin/experience`: creates the entry, then opens it in the editor.
pub async fn create(
    State(state): State<AppState>,
    owner: OwnerSession,
    Form(form): Form<ExperienceForm>,
) -> Result<Response, HtmlError> {
    let saved = match form.to_model(0) {
        Ok(experience) => database::experience::add(state.db().await?, &experience)
            .await
            .map_err(AppError::from),
        Err(e) => Err(e),
    };
    match saved {
        Ok(id) => {
            cache::invalidate(&state).await;
            Ok(Redirect::to(&saved_href(id)).into_response())
        }
        Err(e) => EditorTmpl::new(&owner, None, form).failed(e),
    }
}

#[derive(Deserialize)]
pub struct EditQuery {
    #[serde(default)]
    saved: bool,
}

/// `GET /admin/experience/{id}?saved=`: the editor for entry `id`.
pub async fn edit(
    State(state): State<AppState>,
    owner: OwnerSession,
    Path(id): Path<i32>,
    Query(query): Query<EditQuery>,
) -> Result<Response, HtmlError> {
    let experience = database::experience::get_by_id(state.db().await?, id)
        .await
        .not_found_msg("no such experience entry")?;
    EditorTmpl {
        notice: query.saved.then_some("Saved. The about page shows it now."),
        ..EditorTmpl::new(&owner, Some(id), ExperienceForm::from_model(experience))
    }
    .respond(StatusCode::OK)
}

/// `POST /admin/experience/{id}`: saves every field of entry `id`.
pub async fn update(
    State(state): State<AppState>,
    owner: OwnerSession,
    Path(id): Path<i32>,
    Form(form): Form<ExperienceForm>,
) -> Result<Response, HtmlError> {
    let saved = match form.to_model(id) {
        Ok(experience) => database::experience::update(state.db().await?, &experience)
            .await
            .map_err(AppError::from),
        Err(e) => Err(e),
    };
    match saved {
        Ok(true) => {
            cache::invalidate(&state).await;
            Ok(Redirect::to(&saved_href(id)).into_response())
        }
        Ok(false) => Err(AppError::not_found("no such experience entry").into()),
        Err(e) => EditorTmpl::new(&owner, Some(id), form).failed(e),
    }
}

/// `GET /admin/experience/{id}/delete`: asks to confirm deleting entry `id`.
pub async fn confirm_delete(
    State(state): State<AppState>,
    owner: OwnerSession,
    Path(id): Path<i32>,
) -> Result<Response, HtmlError> {
    let experience = database::experience::get_by_id(state.db().await?, id)
        .await
        .not_found_msg("no such experience entry")?;
    confirm::render(confirm::Tmpl {
        shell: Shell::new(&owner.0, Tab::About),
        title: "Delete experience entry",
        subject: confirm::Subject {
            mark: "E",
            name: experience.title.clone(),
            detail: format!("{} · {}", experience.company, experience.date),
            mono: false,
            published: None,
        },
        message: format!(
            "Delete \u{201c}{}\u{201d} at {}? It disappears from the about page. This cannot be undone.",
            experience.title, experience.company
        ),
        action: format!("{LIST}/{id}/delete"),
        key: None,
        cancel: format!("{LIST}/{id}"),
    })
}

/// `POST /admin/experience/{id}/delete`
pub async fn delete(
    State(state): State<AppState>,
    _owner: OwnerSession,
    Path(id): Path<i32>,
) -> Result<Redirect, HtmlError> {
    if !database::experience::delete(state.db().await?, id).await? {
        return Err(AppError::not_found("no such experience entry").into());
    }
    cache::invalidate(&state).await;
    Ok(Redirect::to(LIST))
}

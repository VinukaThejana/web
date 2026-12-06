//! `/admin/projects` (owners): the "Key Projects" list on the about page.
//! Listing, creating, editing and deleting projects. Every write invalidates
//! the content cache, so `/about` shows the change on the next request.

use super::{Shell, Tab, confirm, shown_status, trimmed};
use crate::{
    admin::session::OwnerSession,
    cache,
    config::state::AppState,
    database::{self, admin::Stats},
    error::{AppError, HtmlError, ResultExt},
    model::project::ProjectModel,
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

const LIST: &str = "/admin/projects";

#[derive(Template)]
#[template(path = "admin/projects.html")]
pub struct ListTmpl {
    pub shell: Shell,
    /// All-time counts for the band (projects, experience entries).
    pub stats: Stats,
    /// Newest first, as on the about page.
    pub projects: Vec<ProjectModel>,
}

/// `GET /admin/projects`: every project, in the about page's order.
pub async fn list(
    State(state): State<AppState>,
    owner: OwnerSession,
) -> Result<Response, HtmlError> {
    let db = state.db().await?;
    let projects = database::project::get(db).await?;
    let stats = database::admin::stats(db).await?;
    let html = ListTmpl {
        shell: Shell::new(&owner.0, Tab::About),
        stats,
        projects,
    }
    .render()?;
    Ok(Html(html).into_response())
}

/// The editor's fields, trimmed. `description` is HTML that the about page
/// shows as is; `tags` is a comma-separated list.
#[derive(Debug, Default, Deserialize, Validate)]
pub struct ProjectForm {
    #[serde(deserialize_with = "trimmed")]
    #[validate(length(
        min = 1,
        max = 255,
        message = "title must be between 1 and 255 characters"
    ))]
    pub title: String,
    #[serde(deserialize_with = "trimmed")]
    #[validate(
        url(message = "url must be a valid URL (e.g. https://github.com/...)"),
        length(max = 255, message = "url must be at most 255 characters")
    )]
    pub url: String,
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

impl ProjectForm {
    /// The form filled with `project`.
    fn from_model(project: ProjectModel) -> Self {
        Self {
            title: project.title,
            url: project.url,
            date: project.date,
            tags: project.tags,
            description: project.description,
        }
    }

    /// The validated project with id `id`.
    pub(crate) fn to_model(&self, id: i32) -> Result<ProjectModel, AppError> {
        self.validate()?;
        Ok(ProjectModel {
            id,
            title: self.title.clone(),
            description: self.description.clone(),
            tags: self.tags.clone(),
            url: self.url.clone(),
            date: self.date.clone(),
        })
    }
}

#[derive(Template)]
#[template(path = "admin/project.html")]
pub struct EditorTmpl {
    pub shell: Shell,
    /// `None` for a new project.
    pub id: Option<i32>,
    pub form: ProjectForm,
    pub notice: Option<&'static str>,
    pub error: Option<String>,
}

impl EditorTmpl {
    /// The editor for project `id` (`None`: a new one) showing `form`.
    fn new(owner: &OwnerSession, id: Option<i32>, form: ProjectForm) -> Self {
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

/// Where the editor goes after saving project `id`.
fn saved_href(id: i32) -> String {
    format!("{LIST}/{id}?saved=true")
}

/// `GET /admin/projects/new`: an empty editor.
pub async fn new(owner: OwnerSession) -> Result<Response, HtmlError> {
    EditorTmpl::new(&owner, None, ProjectForm::default()).respond(StatusCode::OK)
}

/// `POST /admin/projects`: creates the project, then opens it in the editor.
pub async fn create(
    State(state): State<AppState>,
    owner: OwnerSession,
    Form(form): Form<ProjectForm>,
) -> Result<Response, HtmlError> {
    let saved = match form.to_model(0) {
        Ok(project) => database::project::add(state.db().await?, &project)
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

/// `GET /admin/projects/{id}?saved=`: the editor for project `id`.
pub async fn edit(
    State(state): State<AppState>,
    owner: OwnerSession,
    Path(id): Path<i32>,
    Query(query): Query<EditQuery>,
) -> Result<Response, HtmlError> {
    let project = database::project::get_by_id(state.db().await?, id)
        .await
        .not_found_msg("no such project")?;
    EditorTmpl {
        notice: query.saved.then_some("Saved. The about page shows it now."),
        ..EditorTmpl::new(&owner, Some(id), ProjectForm::from_model(project))
    }
    .respond(StatusCode::OK)
}

/// `POST /admin/projects/{id}`: saves every field of project `id`.
pub async fn update(
    State(state): State<AppState>,
    owner: OwnerSession,
    Path(id): Path<i32>,
    Form(form): Form<ProjectForm>,
) -> Result<Response, HtmlError> {
    let saved = match form.to_model(id) {
        Ok(project) => database::project::update(state.db().await?, &project)
            .await
            .map_err(AppError::from),
        Err(e) => Err(e),
    };
    match saved {
        Ok(true) => {
            cache::invalidate(&state).await;
            Ok(Redirect::to(&saved_href(id)).into_response())
        }
        Ok(false) => Err(AppError::not_found("no such project").into()),
        Err(e) => EditorTmpl::new(&owner, Some(id), form).failed(e),
    }
}

/// `GET /admin/projects/{id}/delete`: asks to confirm deleting project `id`.
pub async fn confirm_delete(
    State(state): State<AppState>,
    owner: OwnerSession,
    Path(id): Path<i32>,
) -> Result<Response, HtmlError> {
    let project = database::project::get_by_id(state.db().await?, id)
        .await
        .not_found_msg("no such project")?;
    confirm::render(confirm::Tmpl {
        shell: Shell::new(&owner.0, Tab::About),
        title: "Delete project",
        subject: confirm::Subject {
            mark: "#",
            name: project.title.clone(),
            detail: project.url.clone(),
            mono: false,
            published: None,
        },
        message: format!(
            "Delete \u{201c}{}\u{201d}? It disappears from the about page. This cannot be undone.",
            project.title
        ),
        action: format!("{LIST}/{id}/delete"),
        key: None,
        cancel: format!("{LIST}/{id}"),
    })
}

/// `POST /admin/projects/{id}/delete`
pub async fn delete(
    State(state): State<AppState>,
    _owner: OwnerSession,
    Path(id): Path<i32>,
) -> Result<Redirect, HtmlError> {
    if !database::project::delete(state.db().await?, id).await? {
        return Err(AppError::not_found("no such project").into());
    }
    cache::invalidate(&state).await;
    Ok(Redirect::to(LIST))
}

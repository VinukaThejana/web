//! `/api/v1/projects` (projects) and `/api/v1/experience` (experience): the
//! two lists on the about page. The field rules are the admin editors'
//! (`ProjectForm`, `ExperienceForm`); every write invalidates the content
//! cache, as the editors' do.

use crate::{
    admin::token::{Authorized, scope},
    cache,
    config::state::AppState,
    database,
    error::{AppError, JsonError, ResultExt},
    model::{experience::ExperienceModel, project::ProjectModel},
    pages::admin::{experience::ExperienceForm, projects::ProjectForm},
};
use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};

/// `GET /api/v1/projects`: every project, newest first.
pub async fn list_projects(
    State(state): State<AppState>,
    _caller: Authorized<scope::Projects>,
) -> Result<Json<Vec<ProjectModel>>, JsonError> {
    Ok(Json(database::project::get(state.db().await?).await?))
}

async fn get_project(state: &AppState, id: i32) -> Result<ProjectModel, AppError> {
    database::project::get_by_id(state.db().await?, id)
        .await
        .not_found_msg("no such project")
}

/// `GET /api/v1/projects/{id}`
pub async fn project(
    State(state): State<AppState>,
    _caller: Authorized<scope::Projects>,
    Path(id): Path<i32>,
) -> Result<Json<ProjectModel>, JsonError> {
    Ok(Json(get_project(&state, id).await?))
}

/// `POST /api/v1/projects`
pub async fn create_project(
    State(state): State<AppState>,
    _caller: Authorized<scope::Projects>,
    Json(form): Json<ProjectForm>,
) -> Result<(StatusCode, Json<ProjectModel>), JsonError> {
    let mut project = form.to_model(0)?;
    project.id = database::project::add(state.db().await?, &project).await?;
    cache::invalidate(&state).await;
    Ok((StatusCode::CREATED, Json(project)))
}

/// `PUT /api/v1/projects/{id}`: saves every field.
pub async fn update_project(
    State(state): State<AppState>,
    _caller: Authorized<scope::Projects>,
    Path(id): Path<i32>,
    Json(form): Json<ProjectForm>,
) -> Result<Json<ProjectModel>, JsonError> {
    let project = form.to_model(id)?;
    if !database::project::update(state.db().await?, &project).await? {
        return Err(AppError::not_found("no such project").into());
    }
    cache::invalidate(&state).await;
    Ok(Json(project))
}

/// `DELETE /api/v1/projects/{id}`
pub async fn delete_project(
    State(state): State<AppState>,
    _caller: Authorized<scope::Projects>,
    Path(id): Path<i32>,
) -> Result<StatusCode, JsonError> {
    if !database::project::delete(state.db().await?, id).await? {
        return Err(AppError::not_found("no such project").into());
    }
    cache::invalidate(&state).await;
    Ok(StatusCode::NO_CONTENT)
}

/// `GET /api/v1/experience`: every entry, newest first.
pub async fn list_experience(
    State(state): State<AppState>,
    _caller: Authorized<scope::Experience>,
) -> Result<Json<Vec<ExperienceModel>>, JsonError> {
    Ok(Json(database::experience::get(state.db().await?).await?))
}

async fn get_experience(state: &AppState, id: i32) -> Result<ExperienceModel, AppError> {
    database::experience::get_by_id(state.db().await?, id)
        .await
        .not_found_msg("no such experience entry")
}

/// `GET /api/v1/experience/{id}`
pub async fn experience(
    State(state): State<AppState>,
    _caller: Authorized<scope::Experience>,
    Path(id): Path<i32>,
) -> Result<Json<ExperienceModel>, JsonError> {
    Ok(Json(get_experience(&state, id).await?))
}

/// `POST /api/v1/experience`
pub async fn create_experience(
    State(state): State<AppState>,
    _caller: Authorized<scope::Experience>,
    Json(form): Json<ExperienceForm>,
) -> Result<(StatusCode, Json<ExperienceModel>), JsonError> {
    let mut entry = form.to_model(0)?;
    entry.id = database::experience::add(state.db().await?, &entry).await?;
    cache::invalidate(&state).await;
    Ok((StatusCode::CREATED, Json(entry)))
}

/// `PUT /api/v1/experience/{id}`: saves every field.
pub async fn update_experience(
    State(state): State<AppState>,
    _caller: Authorized<scope::Experience>,
    Path(id): Path<i32>,
    Json(form): Json<ExperienceForm>,
) -> Result<Json<ExperienceModel>, JsonError> {
    let entry = form.to_model(id)?;
    if !database::experience::update(state.db().await?, &entry).await? {
        return Err(AppError::not_found("no such experience entry").into());
    }
    cache::invalidate(&state).await;
    Ok(Json(entry))
}

/// `DELETE /api/v1/experience/{id}`
pub async fn delete_experience(
    State(state): State<AppState>,
    _caller: Authorized<scope::Experience>,
    Path(id): Path<i32>,
) -> Result<StatusCode, JsonError> {
    if !database::experience::delete(state.db().await?, id).await? {
        return Err(AppError::not_found("no such experience entry").into());
    }
    cache::invalidate(&state).await;
    Ok(StatusCode::NO_CONTENT)
}

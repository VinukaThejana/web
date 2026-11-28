use crate::{
    cache,
    config::state::AppState,
    database,
    error::HtmlError,
    model::{experience::Experience, project::Project},
    util::{cache_control, html},
};
use askama::Template;
use axum::{
    extract::State,
    response::{IntoResponse, Response},
};

#[derive(Debug, Template, Default)]
#[template(path = "about.html")]
pub struct Tmpl {
    pub projects: Vec<Project>,
    pub experiences: Vec<Experience>,
}

/// `GET /about`, loading both lists concurrently. Database failures degrade to
/// empty lists, which are kept out of Redis and the edge cache.
pub async fn render(State(state): State<AppState>) -> Result<Response, HtmlError> {
    let (projects, experiences) = tokio::join!(
        cache::fetch(&state, cache::project::NAME, || async {
            let rows = database::project::get(state.db().await?).await?;
            Ok(rows.into_iter().map(Project::from).collect())
        }),
        cache::fetch(&state, cache::experience::NAME, || async {
            let rows = database::experience::get(state.db().await?).await?;
            Ok(rows.into_iter().map(Experience::from).collect())
        }),
    );
    let projects =
        projects.inspect_err(|e| log::error!("about page rendered without projects: {:#}", e));
    let experiences = experiences
        .inspect_err(|e| log::error!("about page rendered without experiences: {:#}", e));

    let degraded = projects.is_err() || experiences.is_err();
    let mut response = html::render(Tmpl {
        projects: projects.unwrap_or_default(),
        experiences: experiences.unwrap_or_default(),
    })?
    .into_response();
    if degraded {
        cache_control::set_no_store(&mut response);
    }
    Ok(response)
}

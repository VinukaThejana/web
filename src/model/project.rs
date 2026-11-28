use crate::model::split_tags;
use serde::{Deserialize, Serialize};

#[derive(Default, Debug, Serialize, Deserialize)]
pub struct Project {
    pub id: i32,
    pub title: String,
    pub description: String,
    pub url: String,
    pub tags: Vec<String>,
    pub date: String,
}

#[derive(sqlx::FromRow, Clone, Debug, Serialize, Deserialize)]
pub struct ProjectModel {
    pub id: i32,
    pub title: String,
    pub description: String,
    pub tags: String,
    pub url: String,
    pub date: String,
}

impl From<ProjectModel> for Project {
    fn from(project: ProjectModel) -> Self {
        Self {
            id: project.id,
            title: project.title,
            description: project.description,
            url: project.url,
            tags: split_tags(&project.tags),
            date: project.date,
        }
    }
}

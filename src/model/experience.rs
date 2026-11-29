use serde::{Deserialize, Serialize};

#[derive(Default, Debug, Serialize, Deserialize)]
pub struct Experience {
    pub id: i32,
    pub title: String,
    pub company: String,
    pub description: String,
    pub tags: Vec<String>,
    pub date: String,
}

#[derive(sqlx::FromRow, Clone, Debug, Serialize, Deserialize)]
pub struct ExperienceModel {
    pub id: i32,
    pub title: String,
    pub company: String,
    pub description: String,
    pub tags: String,
    pub date: String,
}

impl From<ExperienceModel> for Experience {
    fn from(exp: ExperienceModel) -> Self {
        Self {
            id: exp.id,
            title: exp.title,
            company: exp.company,
            description: exp.description,
            // Unlike posts and projects, experience tags keep inner spaces.
            tags: exp.tags.split(',').map(|s| s.trim().to_string()).collect(),
            date: exp.date,
        }
    }
}

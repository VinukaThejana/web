use crate::{
    config::state::AppState, error::HtmlError, handler::upload::objects,
    model::aws_object::AwsObject, util::html,
};
use askama::Template;
use axum::{
    extract::{Query, State},
    response::IntoResponse,
};
use serde::Deserialize;

const LIMIT: i32 = 10;

#[derive(Default, Template)]
#[template(path = "upload/list.html")]
pub struct Tmpl<'a> {
    pub active: &'a str,
    pub next_key: &'a str,
    pub objects: Vec<AwsObject>,
    pub has_next: bool,
}

impl<'a> Tmpl<'a> {
    pub fn new(objects: Vec<AwsObject>, next_key: &'a str, has_next: bool) -> Self {
        Self {
            active: "list",
            objects,
            next_key,
            has_next,
        }
    }
}

#[derive(Deserialize)]
pub struct Params {
    pub key: Option<String>,
}

pub async fn render(
    State(state): State<AppState>,
    query: Query<Params>,
) -> Result<impl IntoResponse, HtmlError> {
    let key = query
        .key
        .as_ref()
        .map(|k| {
            String::from_utf8(base64_url::decode(k).ok().unwrap_or_default()).unwrap_or_default()
        })
        .unwrap_or_default();

    let objects::Listing { objects, has_next } = objects::list(&state, &key, LIMIT).await?;
    let next_key = base64_url::encode(
        &objects
            .last()
            .map(|object| object.path.clone())
            .unwrap_or_default(),
    );

    html::render(Tmpl::new(objects, &next_key, has_next))
}

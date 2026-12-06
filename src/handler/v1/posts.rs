//! `/api/v1/posts` (posts): the admin post list, drafts included, and
//! creating, reading, saving, previewing and deleting posts. The field rules
//! are the editor's (`pages::admin::posts::PostForm`); every write
//! invalidates the content cache, as the editor's do.

use crate::{
    admin::token::{Authorized, scope},
    cache,
    config::state::AppState,
    database::{self, post::AdminPage},
    error::{AppError, JsonError, ResultExt},
    model::post::{AdminPostRow, PostModel},
    pages::admin::posts::PostForm,
    util::parser::cmark,
};
use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::num::NonZeroU64;

/// Longest post body, in characters; the editor's limit.
const MAX_CONTENT: usize = 100_000;

#[derive(Debug, Deserialize)]
pub struct ListQuery {
    #[serde(default)]
    q: String,
    page: Option<NonZeroU64>,
}

/// One page of the post list.
#[derive(Debug, Serialize)]
pub struct PostPage {
    pub posts: Vec<AdminPostRow>,
    pub has_more: bool,
}

/// `GET /api/v1/posts?q=&page=`: page `page` (1-based) of all posts whose
/// title or slug contains `q`, newest first.
pub async fn list(
    State(state): State<AppState>,
    _caller: Authorized<scope::Posts>,
    Query(query): Query<ListQuery>,
) -> Result<Json<PostPage>, JsonError> {
    let page = query.page.unwrap_or(NonZeroU64::MIN);
    let AdminPage { posts, has_more } =
        database::post::admin_list(state.db().await?, query.q.trim(), page).await?;
    Ok(Json(PostPage { posts, has_more }))
}

/// A post with its state, as the API answers it.
#[derive(Debug, Serialize)]
pub struct PostDetail {
    #[serde(flatten)]
    pub post: PostModel,
    pub published: bool,
    pub updated_at: DateTime<Utc>,
}

async fn get_post(state: &AppState, id: i32) -> Result<PostDetail, AppError> {
    let post = database::post::admin_get(state.db().await?, id)
        .await
        .not_found_msg("no such post")?;
    Ok(PostDetail {
        post: post.post,
        published: post.published,
        updated_at: post.updated_at,
    })
}

/// A post to create or save: every field, the publish date in Unix seconds,
/// and whether it is public.
#[derive(Debug, Deserialize)]
pub struct PostBody {
    pub title: String,
    pub seo_title: String,
    pub slug: String,
    pub summary: String,
    #[serde(default)]
    pub photo_url: String,
    #[serde(default)]
    pub tags: String,
    pub content: String,
    pub date: i32,
    pub published: bool,
}

impl PostBody {
    /// The validated post with id `id`, by the editor's rules.
    fn to_post(&self, id: i32) -> Result<PostModel, AppError> {
        PostForm {
            title: self.title.clone(),
            seo_title: self.seo_title.clone(),
            slug: self.slug.clone(),
            summary: self.summary.clone(),
            photo_url: self.photo_url.clone(),
            tags: self.tags.clone(),
            content: self.content.clone(),
            date: String::new(),
        }
        .to_post_at(id, self.date)
    }
}

/// `POST /api/v1/posts`: creates the post as a draft or published.
pub async fn create(
    State(state): State<AppState>,
    _caller: Authorized<scope::Posts>,
    Json(body): Json<PostBody>,
) -> Result<(StatusCode, Json<PostDetail>), JsonError> {
    let post = body.to_post(0)?;
    let id = database::post::add(state.db().await?, &post, body.published)
        .await
        .conflict_msg("a post with this slug already exists")?;
    cache::invalidate(&state).await;
    Ok((StatusCode::CREATED, Json(get_post(&state, id).await?)))
}

/// `GET /api/v1/posts/{id}`: the post, draft or not.
pub async fn get(
    State(state): State<AppState>,
    _caller: Authorized<scope::Posts>,
    Path(id): Path<i32>,
) -> Result<Json<PostDetail>, JsonError> {
    Ok(Json(get_post(&state, id).await?))
}

/// `PUT /api/v1/posts/{id}`: saves every field and publishes or unpublishes
/// the post per `published`.
pub async fn update(
    State(state): State<AppState>,
    _caller: Authorized<scope::Posts>,
    Path(id): Path<i32>,
    Json(body): Json<PostBody>,
) -> Result<Json<PostDetail>, JsonError> {
    let post = body.to_post(id)?;
    let saved = database::post::update(state.db().await?, &post, Some(body.published))
        .await
        .conflict_msg("a post with this slug already exists")?;
    if !saved {
        return Err(AppError::not_found("no such post").into());
    }
    cache::invalidate(&state).await;
    Ok(Json(get_post(&state, id).await?))
}

/// `DELETE /api/v1/posts/{id}`
pub async fn delete(
    State(state): State<AppState>,
    _caller: Authorized<scope::Posts>,
    Path(id): Path<i32>,
) -> Result<StatusCode, JsonError> {
    if !database::post::delete(state.db().await?, id).await? {
        return Err(AppError::not_found("no such post").into());
    }
    cache::invalidate(&state).await;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
pub struct Preview {
    content: String,
}

#[derive(Debug, Serialize)]
pub struct Rendered {
    pub html: String,
}

/// `POST /api/v1/posts/preview` with `{content}`: the markdown rendered by
/// the same parser and sanitizer as the public post page.
pub async fn preview(
    _caller: Authorized<scope::Posts>,
    Json(preview): Json<Preview>,
) -> Result<Json<Rendered>, JsonError> {
    if preview.content.chars().count() > MAX_CONTENT {
        return Err(AppError::bad_request("content must be less than 100000 characters").into());
    }
    Ok(Json(Rendered {
        html: cmark(&preview.content)?.html,
    }))
}

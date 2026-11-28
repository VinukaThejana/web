use crate::{
    cache,
    config::state::AppState,
    database,
    error::{AppError, ResultExt},
    handler::{
        auth::check_admin_form,
        form::{self, FormError, FormSpec, Subject},
    },
    model::post::{EditPost, PostModel},
    util::ClientIp,
};
use axum::{Form, extract::State, response::Html};

pub struct EditPostForm;

impl FormSpec for EditPostForm {
    const SUBJECT: Subject = Subject::Post;
}

/// Updates a post (keeping it a draft or published), then invalidates the
/// content caches.
pub async fn run(
    ClientIp(ip): ClientIp,
    State(state): State<AppState>,
    Form(payload): Form<EditPost>,
) -> Result<Html<String>, FormError<EditPostForm>> {
    check_admin_form(&state, &ip, &payload).await?;

    let post = PostModel {
        id: payload.id,
        title: payload.title,
        seo_title: payload.seo_title,
        slug: payload.slug,
        photo_url: payload.photo_url,
        content: payload.content,
        tags: payload.tags,
        summary: payload.summary,
        date: i32::try_from(payload.date)
            .map_err(|_| AppError::bad_request("date is out of range"))?,
    };
    database::post::update(state.db().await?, &post, None)
        .await
        .conflict_msg("post with this slug already exists")?;

    cache::invalidate(&state).await;

    form::success(
        "Edited",
        "Your post has been successfully edited. It will be visible to others shortly.",
    )
}

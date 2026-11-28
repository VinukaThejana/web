use crate::{
    cache,
    config::state::AppState,
    database,
    error::{AppError, ResultExt},
    handler::{
        auth::check_admin_form,
        form::{self, FormError, FormSpec, Subject},
    },
    model::post::{AddPost, PostModel},
    util::ClientIp,
};
use axum::{Form, extract::State, response::Html};

pub struct CreatePostForm;

impl FormSpec for CreatePostForm {
    const SUBJECT: Subject = Subject::Post;
}

/// Creates a published post, then invalidates the content caches.
pub async fn run(
    ClientIp(ip): ClientIp,
    State(state): State<AppState>,
    Form(payload): Form<AddPost>,
) -> Result<Html<String>, FormError<CreatePostForm>> {
    check_admin_form(&state, &ip, &payload).await?;
    let date =
        i32::try_from(payload.date).map_err(|_| AppError::bad_request("date is out of range"))?;

    let post = PostModel {
        id: 0,
        title: payload.title,
        seo_title: payload.seo_title,
        slug: payload.slug,
        photo_url: payload.photo_url,
        tags: payload.tags,
        summary: payload.summary,
        content: payload.content,
        date,
    };
    database::post::add(state.db().await?, &post, true)
        .await
        .conflict_msg("post with this slug already exists")?;
    log::info!("post added");
    cache::invalidate(&state).await;

    form::success(
        "Added",
        "Your post has been successfully created. It will appear in the blog soon!",
    )
}

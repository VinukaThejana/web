use crate::{
    cache,
    config::state::AppState,
    database,
    handler::{
        auth::check_admin_form,
        form::{self, FormError, FormSpec, Subject},
    },
    model::post::DelPost,
    util::ClientIp,
};
use axum::{Form, extract::State, response::Html};

pub struct DeletePostForm;

impl FormSpec for DeletePostForm {
    const SUBJECT: Subject = Subject::Post;
}

/// Deletes a post by slug, then invalidates the content caches.
pub async fn run(
    ClientIp(ip): ClientIp,
    State(state): State<AppState>,
    Form(payload): Form<DelPost>,
) -> Result<Html<String>, FormError<DeletePostForm>> {
    check_admin_form(&state, &ip, &payload).await?;

    database::post::del_by_slug(state.db().await?, &payload.slug).await?;
    cache::invalidate(&state).await;

    form::success(
        "Deleted",
        "Your post has been successfully deleted from the database.",
    )
}

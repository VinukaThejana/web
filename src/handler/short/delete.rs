use crate::{
    config::state::AppState,
    database,
    error::ResultExt,
    handler::{
        auth::check_admin_form,
        form::{self, FormError, FormSpec, Subject},
    },
    model::short::DelShort,
    util::ClientIp,
};
use axum::{Form, extract::State, response::Html};

pub struct DeleteShortForm;

impl FormSpec for DeleteShortForm {
    const SUBJECT: Subject = Subject::Link;
}

pub async fn run(
    ClientIp(ip): ClientIp,
    State(state): State<AppState>,
    Form(payload): Form<DelShort>,
) -> Result<Html<String>, FormError<DeleteShortForm>> {
    check_admin_form(&state, &ip, &payload).await?;

    database::short::delete(state.db().await?, &payload.key)
        .await
        .not_found_msg("key is not found")?;

    form::success(
        "Deleted",
        "Your link has been successfully deleted from the database.",
    )
}

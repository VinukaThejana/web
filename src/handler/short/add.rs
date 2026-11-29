use crate::{
    config::state::AppState,
    database,
    error::ResultExt,
    handler::{
        auth::check_admin_form,
        form::{self, FormError, FormSpec, Subject},
    },
    model::short::AddShort,
    util::ClientIp,
};
use axum::{Form, extract::State, response::Html};

pub struct AddShortForm;

impl FormSpec for AddShortForm {
    const SUBJECT: Subject = Subject::Link;
}

pub async fn run(
    ClientIp(ip): ClientIp,
    State(state): State<AppState>,
    Form(payload): Form<AddShort>,
) -> Result<Html<String>, FormError<AddShortForm>> {
    check_admin_form(&state, &ip, &payload).await?;

    database::short::add(
        state.db().await?,
        &payload.long_url,
        &payload.key,
        &payload.description,
    )
    .await
    .conflict_msg("key is already in use")?;

    form::success(
        "Shortened",
        "Your link has been successfully shortened. You can now use it to access your content easily.",
    )
}

use crate::{
    config::state::AppState,
    handler::{
        auth::check_admin_form,
        form::{self, FormError, FormSpec, Subject},
        upload::objects,
    },
    model::r2::DelResource,
    util::ClientIp,
};
use axum::{Form, extract::State, response::Html};

pub struct DeleteResourceForm;

impl FormSpec for DeleteResourceForm {
    const SUBJECT: Subject = Subject::Resource;
}

/// Deletes an object from the R2 bucket.
pub async fn run(
    ClientIp(ip): ClientIp,
    State(state): State<AppState>,
    Form(payload): Form<DelResource>,
) -> Result<Html<String>, FormError<DeleteResourceForm>> {
    check_admin_form(&state, &ip, &payload).await?;

    objects::delete(&state, &payload.key).await?;

    form::success(
        "Deleted",
        "The resource has been successfully deleted from the storage bucket.",
    )
}

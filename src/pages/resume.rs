use crate::{
    config::state::AppState,
    database,
    error::{AppError, HtmlError},
};
use axum::{
    extract::State,
    http::{HeaderMap, header},
    response::IntoResponse,
};

/// Serves the resume as a PDF download. The `resume-pdf` short link wins when
/// it points straight at a PDF over https; otherwise the Google Doc behind the
/// `resume` short link is exported as a PDF.
pub async fn render(State(state): State<AppState>) -> Result<impl IntoResponse, HtmlError> {
    let custom_filename = "Vinuka_Kodituwakku_Resume.pdf";
    let db = state.db().await?;

    let direct = database::short::get(db, "resume-pdf")
        .await
        .ok()
        .map(|short| short.long_url)
        .filter(|url| url.starts_with("https://") && url.ends_with(".pdf"));

    let url = match direct {
        Some(url) => url,
        None => {
            let short = database::short::get(db, "resume").await?;
            let url = short.long_url;
            // https://docs.google.com/document/d/1uOOD2jIkuyOUloVVQ6V5rGUtiImiurZ1kHKShmLxTjc/edit?usp=sharing
            if url.is_empty() || !url.contains("docs.google.com/document/d/") {
                return Err(AppError::not_found("page not found").into());
            }
            let id = url
                .strip_prefix("https://docs.google.com/document/d/")
                .or_else(|| url.split("/d/").nth(1))
                .and_then(|s| s.split('/').next())
                .ok_or_else(|| AppError::not_found("page not found"))?;
            format!(
                "https://docs.google.com/document/d/{}/export?format=pdf",
                id
            )
        }
    };

    let client = state.http();
    let resp = client.get(&url).send().await?;
    if !resp.status().is_success() {
        return Err(AppError::not_found("page not found").into());
    }

    let bytes = resp.bytes().await?;
    let mut headers = HeaderMap::new();

    headers.insert(header::CONTENT_TYPE, "application/pdf".parse().unwrap());
    headers.insert(
        header::CONTENT_DISPOSITION,
        format!("attachment; filename=\"{}\"", custom_filename)
            .parse()
            .unwrap(),
    );

    Ok((headers, bytes))
}

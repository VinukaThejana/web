use crate::{
    config::{ENV, state::AppState},
    error::{AppError, JsonError},
    handler::auth::{BearerToken, has_api_token},
    model::metadata::GetSocialMetadata,
    util::{
        llm,
        metadata::{
            Platform, handle_fb, handle_ig, handle_maps, handle_substack, handle_tiktok, handle_yt,
            parse_link,
        },
    },
};
use axum::{Json, extract::State, response::IntoResponse};
use serde_json::json;
use validator::Validate;

/// `POST /api/metadata/social`: scrapes title, thumbnail and metadata for a
/// link to a supported platform, then has Gemini write a short description.
/// Links to other sites are refused (400); without `GEMINI_API_KEY` it answers 503.
pub async fn run(
    authorization: BearerToken,
    State(state): State<AppState>,
    Json(payload): Json<GetSocialMetadata>,
) -> Result<impl IntoResponse, JsonError> {
    if !has_api_token(&authorization) {
        return Err(AppError::unauthorized("password is incorrect").into());
    }
    // Checked up front so an unconfigured Gemini does not cost the scrape first.
    if ENV.gemini_api_key.is_none() {
        return Err(AppError::unavailable("gemini is not configured").into());
    }
    payload.validate()?;
    let (url, platform) = parse_link(payload.url.trim())?;
    let url = url.as_str();

    let client = state.http_no_redirect();

    let data = match platform {
        Platform::TikTok => handle_tiktok(client, url).await?,
        Platform::YouTube => handle_yt(client, url).await?,
        Platform::Maps => handle_maps(client, url).await?,
        Platform::Instagram => handle_ig(client, url).await?,
        Platform::Substack => handle_substack(client, url).await?,
        Platform::Facebook => handle_fb(client, url).await?,
    };

    let description = llm::gemini(state.http(), format!(
        "You are a Senior Editor for a knowledge database. 
        Your job is to convert raw social media metadata into a **dense, high-value encyclopedia entry** (approx. 3 sentences).

        ### RULES
        1. **Subject-First:** Never start with 'This video', 'The author', or 'Here is'. Start with the main topic (e.g., 'Kiribati', 'Quantum Mechanics', 'The Eiffel Tower').
        2. **Hallucinate Context:** Use your internal knowledge to explain *why* the topic is important. If the title is 'Ferrari vs Red Bull', explain the F1 rivalry, don't just say 'it is a race'.
        3. **Translate implicitly:** If the input is non-English, output the summary in English without mentioning it was translated.

        ### EXAMPLES (Follow this style)

        Input: {{ Title: '2026 නව වසර මුලින්ම උදාවන රට', Metadata: 'Top 10 Srilanka' }}
        Output: The Pacific nation of Kiribati, specifically Kiritimati (Christmas Island), is historically the first inhabited place to welcome the New Year due to its position on the International Date Line. This content contrasts early celebrants in Oceania with the last locations in American Samoa, highlighting the 26-hour span of global festivities.

        Input: {{ Title: 'Formula 1 Q3 Highlights Monaco', Metadata: 'Verstappen Pole' }}
        Output: Max Verstappen secured pole position at the Monaco Grand Prix, a circuit notorious for its narrow streets where qualifying position is critical for race victory. The session likely highlights his precision driving through the swimming pool chicane, crucial for maintaining Red Bull's championship dominance against rivals like Ferrari.

        Input: {{ Title: 'Shared Location', Metadata: 'Lat: 48.8584, Lon: 2.2945' }}
        Output: These coordinates point to the Eiffel Tower in Paris, France, a global cultural icon and architectural marvel of the 19th century. Located on the Champ de Mars, it serves as a central landmark for the city and a historic symbol of French industrial ingenuity.

        ### YOUR TASK
        Input: {{ URL: '{}', Title: '{}', Raw Metadata: {} }}
        Output:",
        url,
        data.title.as_deref().unwrap_or("Unknown"),
        data.metadata
    ), None).await?;

    Ok(Json(json!({
        "title": data.title,
        "thumbnail": data.thumbnail_url,
        "description": description,
    })))
}

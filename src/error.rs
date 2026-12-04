use crate::pages::status::{notfound, servererror};
use askama::Template;
use axum::{
    Json,
    extract::Request,
    http::{Method, StatusCode, header},
    middleware::Next,
    response::{Html, IntoResponse, Response},
};
use serde_json::json;
use std::{borrow::Cow, sync::Arc};
use validator::{ValidationError, ValidationErrors};

/// Category of an expected failure. Decides the HTTP status code and the
/// `status` tag returned in JSON error bodies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    NotFound,
    BadRequest,
    Conflict,
    Unauthorized,
    /// Authenticated, but not allowed to do this.
    Forbidden,
    /// A feature whose configuration (e.g. an API key) is missing.
    Unavailable,
}

impl ErrorKind {
    fn tag(self) -> &'static str {
        match self {
            Self::NotFound => "not_found",
            Self::BadRequest => "bad_request",
            Self::Conflict => "conflict",
            Self::Unauthorized => "unauthorized",
            Self::Forbidden => "forbidden",
            Self::Unavailable => "unavailable",
        }
    }

    fn status_code(self) -> StatusCode {
        match self {
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::Conflict => StatusCode::CONFLICT,
            Self::Unauthorized => StatusCode::UNAUTHORIZED,
            Self::Forbidden => StatusCode::FORBIDDEN,
            Self::BadRequest => StatusCode::BAD_REQUEST,
            Self::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
        }
    }
}

/// Application error. Return it wrapped in [`HtmlError`] or [`JsonError`],
/// which decide how it is rendered.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    /// An expected failure. `message` is safe to show to the user.
    #[error("{message}")]
    Http {
        kind: ErrorKind,
        message: String,
        #[source]
        source: Option<anyhow::Error>,
    },

    #[error("{}", display_validation(.0))]
    Validation(#[from] ValidationErrors),

    /// An unexpected failure; details are logged, never shown to the user.
    #[error(transparent)]
    Other(#[from] anyhow::Error),
}

impl AppError {
    fn http(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self::Http {
            kind,
            message: message.into(),
            source: None,
        }
    }

    pub fn not_found(msg: impl Into<String>) -> Self {
        Self::http(ErrorKind::NotFound, msg)
    }

    /// Like [`AppError::not_found`], keeping `source` for the logs.
    pub fn not_found_with_source<E>(msg: impl Into<String>, source: E) -> Self
    where
        E: std::error::Error + Send + Sync + 'static,
    {
        Self::Http {
            kind: ErrorKind::NotFound,
            message: msg.into(),
            source: Some(anyhow::Error::new(source)),
        }
    }

    pub fn bad_request(msg: impl Into<String>) -> Self {
        Self::http(ErrorKind::BadRequest, msg)
    }

    pub fn unauthorized(msg: impl Into<String>) -> Self {
        Self::http(ErrorKind::Unauthorized, msg)
    }

    pub fn forbidden(msg: impl Into<String>) -> Self {
        Self::http(ErrorKind::Forbidden, msg)
    }

    pub fn conflict(msg: impl Into<String>) -> Self {
        Self::http(ErrorKind::Conflict, msg)
    }

    pub fn unavailable(msg: impl Into<String>) -> Self {
        Self::http(ErrorKind::Unavailable, msg)
    }

    pub fn from_generic_error<E>(e: E) -> Self
    where
        E: std::error::Error + Send + Sync + 'static,
    {
        Self::Other(anyhow::Error::new(e))
    }

    /// Keeps `source` for the logs of an expected failure; other errors are
    /// returned unchanged.
    pub fn with_source<E>(mut self, error: E) -> Self
    where
        E: std::error::Error + Send + Sync + 'static,
    {
        if let Self::Http { source, .. } = &mut self {
            *source = Some(anyhow::Error::new(error));
        }
        self
    }

    /// Replaces the user-facing message if this is an expected failure of `kind`.
    pub fn with_message(mut self, kind: ErrorKind, msg: &str) -> Self {
        if let Self::Http {
            kind: k, message, ..
        } = &mut self
            && *k == kind
        {
            *message = msg.to_owned();
        }
        self
    }

    /// The kind of an expected failure, or `None` for validation and unexpected errors.
    pub fn kind(&self) -> Option<ErrorKind> {
        match self {
            Self::Http { kind, .. } => Some(*kind),
            Self::Validation(_) | Self::Other(_) => None,
        }
    }

    fn tag(&self) -> &'static str {
        match self {
            Self::Http { kind, .. } => kind.tag(),
            Self::Validation(_) => "validation",
            Self::Other(_) => "other",
        }
    }

    fn status_code(&self) -> StatusCode {
        match self {
            Self::Http { kind, .. } => kind.status_code(),
            Self::Validation(_) => StatusCode::UNPROCESSABLE_ENTITY,
            Self::Other(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }

    /// Short message for JSON bodies. For validation errors, the first message
    /// in field-name order.
    fn user_message(&self) -> String {
        match self {
            Self::Http { message, .. } => message.clone(),
            Self::Validation(errs) => sorted_field_errors(errs)
                .into_iter()
                .flat_map(|(_, errors)| errors)
                .find_map(|e| e.message.as_ref().map(|m| m.to_string()))
                .unwrap_or_else(|| "invalid value".to_string()),
            Self::Other(_) => String::from("something went wrong"),
        }
    }

    fn log(&self, method: &Method, path: &str) {
        let tag = self.tag();
        let (msg, source) = match self {
            Self::Http {
                message, source, ..
            } => (message.clone(), source.as_ref()),
            Self::Validation(errs) => (format!("{:?}", errs), None),
            Self::Other(e) => (format!("{:#}", e), Some(e)),
        };
        let level = match self {
            Self::Other(_) => log::Level::Error,
            _ => log::Level::Warn,
        };

        match source {
            Some(source) => log::log!(
                level,
                "AppError [{}] {} {}: {} | source: {:#?}",
                tag,
                method,
                path,
                msg,
                source
            ),
            None => log::log!(level, "AppError [{}] {} {}: {}", tag, method, path, msg),
        }
    }

    /// Turns `body` into a response carrying `self`, so [`log_errors`] can log it.
    pub(crate) fn respond(self, body: impl IntoResponse) -> Response {
        let mut response = body.into_response();
        response
            .extensions_mut()
            .insert(LoggedError(Arc::new(self)));
        response
    }
}

/// Maps `RowNotFound` to [`ErrorKind::NotFound`] and Postgres unique violations
/// to [`ErrorKind::Conflict`]; everything else is unexpected. Use [`ResultExt`]
/// to replace the generic messages with ones that make sense to the user.
impl From<sqlx::Error> for AppError {
    fn from(error: sqlx::Error) -> Self {
        let (kind, message) = match &error {
            sqlx::Error::RowNotFound => (ErrorKind::NotFound, "record not found"),
            err if is_unique_violation(err) => (ErrorKind::Conflict, "unique violation"),
            _ => return Self::Other(error.into()),
        };

        Self::Http {
            kind,
            message: message.to_string(),
            source: Some(anyhow::anyhow!(error)),
        }
    }
}

/// Domain-specific messages for expected failures, e.g.
/// `database::short::add(..).await.conflict_msg("key is already in use")?`.
pub trait ResultExt<T> {
    /// Replaces the message of an [`ErrorKind::Conflict`] error.
    fn conflict_msg(self, msg: &str) -> Result<T, AppError>;
    /// Replaces the message of an [`ErrorKind::NotFound`] error.
    fn not_found_msg(self, msg: &str) -> Result<T, AppError>;
}

impl<T, E: Into<AppError>> ResultExt<T> for Result<T, E> {
    fn conflict_msg(self, msg: &str) -> Result<T, AppError> {
        self.map_err(|e| e.into().with_message(ErrorKind::Conflict, msg))
    }

    fn not_found_msg(self, msg: &str) -> Result<T, AppError> {
        self.map_err(|e| e.into().with_message(ErrorKind::NotFound, msg))
    }
}

/// Field errors ordered by field name. `ValidationErrors` is backed by a
/// `HashMap`, so its own iteration order changes between runs.
fn sorted_field_errors(errs: &ValidationErrors) -> Vec<(Cow<'static, str>, &Vec<ValidationError>)> {
    let mut fields: Vec<_> = errs.field_errors().into_iter().collect();
    fields.sort_by(|(a, _), (b, _)| a.cmp(b));
    fields
}

/// Same format as `ValidationErrors`' `Display` (`field: msg, msg` per line),
/// in a stable order.
fn display_validation(errs: &ValidationErrors) -> String {
    sorted_field_errors(errs)
        .into_iter()
        .map(|(field, errors)| {
            let messages: Vec<String> = errors.iter().map(ToString::to_string).collect();
            format!("{}: {}", field, messages.join(", "))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

const FALLBACK_HTML: &str =
    "<!doctype html><title>Something went wrong</title><p>Something went wrong.</p>";

/// Renders a template on an error path, falling back to a static page so that
/// reporting an error can never panic.
pub fn render_or_fallback(template: &impl Template) -> String {
    template.render().unwrap_or_else(|e| {
        log::error!("failed to render error template: {:?}", e);
        FALLBACK_HTML.to_string()
    })
}

/// Response extension carrying the error a handler failed with.
#[derive(Clone)]
struct LoggedError(Arc<AppError>);

/// Middleware that logs the [`AppError`] behind an error response together
/// with the request's method and path.
pub async fn log_errors(request: Request, next: Next) -> Response {
    let method = request.method().clone();
    let path = request.uri().path().to_owned();

    let response = next.run(request).await;
    if let Some(LoggedError(error)) = response.extensions().get() {
        error.log(&method, &path);
    }
    response
}

/// Renders an [`AppError`] as the 404 or 500 HTML page.
pub struct HtmlError(pub AppError);

impl<E> From<E> for HtmlError
where
    E: Into<AppError>,
{
    fn from(e: E) -> Self {
        HtmlError(e.into())
    }
}

impl IntoResponse for HtmlError {
    fn into_response(self) -> Response {
        let html = match self.0.kind() {
            Some(ErrorKind::NotFound) => render_or_fallback(&notfound::Tmpl::default()),
            _ => render_or_fallback(&servererror::Tmpl::default()),
        };
        let status = self.0.status_code();

        self.0.respond((status, Html(html)))
    }
}

/// Renders an [`AppError`] as `{ "status": <tag>, "message": <user message> }`.
pub struct JsonError(pub AppError);

impl<E> From<E> for JsonError
where
    E: Into<AppError>,
{
    fn from(e: E) -> Self {
        JsonError(e.into())
    }
}

impl IntoResponse for JsonError {
    fn into_response(self) -> Response {
        let body = (
            self.0.status_code(),
            [(header::CONTENT_TYPE, "application/json")],
            Json(json!({
                "status": self.0.tag(),
                "message": self.0.user_message(),
            })),
        );

        self.0.respond(body)
    }
}

fn is_unique_violation(err: &sqlx::Error) -> bool {
    const PG_UNIQUE_VIOLATION: &str = "23505";

    matches!(err, sqlx::Error::Database(db_err) if db_err.code().as_deref() == Some(PG_UNIQUE_VIOLATION))
}

macro_rules! impl_from_error {
    ($($t:ty),+ $(,)?) => {
        $(
            impl From<$t> for AppError {
                fn from(err: $t) -> Self {
                    Self::Other(anyhow::Error::new(err))
                }
            }
        )+
    };
}

impl_from_error!(
    std::io::Error,
    base64::DecodeError,
    std::string::FromUtf8Error,
    reqwest::Error,
    reqwest::header::InvalidHeaderValue,
    reqwest::header::ToStrError,
    redis::RedisError,
    askama::Error,
);

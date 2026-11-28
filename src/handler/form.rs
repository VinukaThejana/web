//! Feedback fragments for the admin forms (posts, short links, uploads).
//!
//! HTMX only swaps 2xx responses into the page, so every outcome, failures
//! included, is rendered with status 200. The fragments go into a status
//! region next to the form, so a failed submission keeps what was typed. A handler returns
//! `Result<Html<String>, FormError<F>>` and uses `?` on anything that converts
//! into an [`AppError`]:
//!
//! - captcha failures render the captcha fragment;
//! - validation and other expected failures render their message;
//! - unexpected failures render the generic "failed" fragment.

use crate::error::{AppError, ErrorKind, render_or_fallback};
use askama::Template;
use axum::response::{Html, IntoResponse, Response};
use std::marker::PhantomData;

/// What an admin form manages; decides the wording of its fragments.
#[derive(Debug, Clone, Copy)]
pub enum Subject {
    Post,
    Link,
    Resource,
}

impl Subject {
    fn noun(self) -> &'static str {
        match self {
            Self::Post => "Post",
            Self::Link => "Link",
            Self::Resource => "Resource",
        }
    }

    fn failure_message(self) -> &'static str {
        match self {
            Self::Post => "Sorry, there was an issue with your post. Please try again later.",
            Self::Link | Self::Resource => {
                "Sorry, there was an issue. Please check the details and try again."
            }
        }
    }
}

/// Describes one admin form at the type level, so its handler can use `?`.
pub trait FormSpec {
    const SUBJECT: Subject;
}

/// An admin form submission that failed; renders as a feedback fragment for form `F`.
pub struct FormError<F> {
    error: AppError,
    form: PhantomData<F>,
}

impl<F, E: Into<AppError>> From<E> for FormError<F> {
    fn from(error: E) -> Self {
        Self {
            error: error.into(),
            form: PhantomData,
        }
    }
}

impl<F: FormSpec> IntoResponse for FormError<F> {
    fn into_response(self) -> Response {
        let html = match &self.error {
            e if e.kind() == Some(ErrorKind::CaptchaFailed) => render_or_fallback(&CaptchaFailed),
            AppError::Other(_) => render_or_fallback(&Failed {
                subject: F::SUBJECT.noun(),
                message: F::SUBJECT.failure_message(),
            }),
            e => render_or_fallback(&Invalid {
                message: &e.to_string(),
            }),
        };

        self.error.respond(Html(html))
    }
}

/// The success fragment for form `F`, e.g. "Post Added!" followed by `message`.
pub fn success<F: FormSpec>(action: &str, message: &str) -> Result<Html<String>, FormError<F>> {
    let html = Success {
        subject: F::SUBJECT.noun(),
        action,
        message,
    }
    .render()?;
    Ok(Html(html))
}

#[derive(Template)]
#[template(path = "components/form/captcha.html")]
struct CaptchaFailed;

#[derive(Template)]
#[template(path = "components/form/invalid.html")]
struct Invalid<'a> {
    message: &'a str,
}

#[derive(Template)]
#[template(path = "components/form/failed.html")]
struct Failed<'a> {
    subject: &'a str,
    message: &'a str,
}

#[derive(Template)]
#[template(path = "components/form/success.html")]
struct Success<'a> {
    subject: &'a str,
    action: &'a str,
    message: &'a str,
}

use crate::{
    config::state::AppState,
    error::{AppError, HtmlError},
    model::contact::ContactUs,
    util::{AUTHOR_EMAIL, ClientIp, cloudflare_verify, html, resend, srilankan_time},
};
use askama::Template;
use axum::{Form, extract::State, response::IntoResponse};
use validator::Validate;

#[derive(Debug, Default, Template)]
#[template(path = "components/contact/success.html")]
pub struct Success {}

#[derive(Debug, Default, Template)]
#[template(path = "components/contact/failed.html")]
pub struct Failed {}

#[derive(Debug, Default, Template)]
#[template(path = "components/contact/invalid.html")]
pub struct Invalid<'a> {
    message: &'a str,
}
impl<'a> Invalid<'a> {
    pub fn new(message: &'a str) -> Self {
        Self { message }
    }
}

#[derive(Debug, Default, Template)]
#[template(path = "components/contact/captcha.html")]
pub struct CaptchaFailed {}

#[derive(Debug, Default, Template)]
#[template(path = "components/email/contact.html")]
pub struct SendEmail<'a> {
    name: &'a str,
    email: &'a str,
    message: &'a str,
    date: &'a str,
}
impl<'a> SendEmail<'a> {
    pub fn new(name: &'a str, email: &'a str, message: &'a str, date: &'a str) -> Self {
        Self {
            name,
            email,
            message,
            date,
        }
    }
}

pub async fn run(
    ClientIp(ip): ClientIp,
    State(state): State<AppState>,
    Form(payload): Form<ContactUs>,
) -> Result<impl IntoResponse, HtmlError> {
    if !cloudflare_verify(state.http(), &payload.cf_turnstile_response, &ip).await {
        return html::render(CaptchaFailed::default());
    }

    if let Err(e) = payload.validate() {
        return html::render(Invalid::new(&AppError::Validation(e).to_string()));
    }

    let body = SendEmail::new(
        &payload.name,
        &payload.email,
        &payload.message,
        &srilankan_time().format("%Y-%m-%d %H:%M:%S").to_string(),
    )
    .render();
    let body = match body {
        Ok(body) => body,
        Err(e) => {
            log::error!("failed to render contact email : {:?}", e);
            return html::render(Failed::default());
        }
    };

    let email = resend::Email {
        from: "vinuka.dev <contact-form@vinuka.dev>",
        to: &[AUTHOR_EMAIL],
        subject: &format!("[{}] Contact form submission", payload.name),
        html: &body,
    };
    if let Err(e) = resend::send_email(state.http(), &email).await {
        log::error!("failed to send email : {:?}", e);
        return html::render(Failed::default());
    };

    html::render(Success::default())
}

//! The application router, shared by the binary and the integration tests.

use crate::{
    config::state::AppState,
    error::{self, render_or_fallback},
    pages, routes,
    util::{cache_control, rate_limit, security, server_timing},
};
use axum::{
    Router,
    extract::Request,
    http::{HeaderName, HeaderValue, StatusCode, header},
    middleware,
    response::{Html, IntoResponse, Response},
};
use std::{any::Any, time::Duration};
use tower::ServiceBuilder;
use tower_governor::GovernorLayer;
use tower_http::{
    catch_panic::CatchPanicLayer,
    request_id::{MakeRequestUuid, PropagateRequestIdLayer, RequestId, SetRequestIdLayer},
    set_header::SetResponseHeaderLayer,
    timeout::TimeoutLayer,
    trace::{DefaultOnResponse, TraceLayer},
};
use tracing::Level;

/// The application routes. Layers run outermost first: `Server-Timing`
/// (total, Postgres and Redis time, cache hit/miss), the request id
/// (`x-request-id`, kept if the caller sent one, echoed on the response),
/// security headers (and the `no-store` default for `Cache-Control`), the
/// origin lock, the rate limiter, then the tracing span (which carries the
/// request id), the timeout, panic recovery and error logging.
/// No CORS layer: the browser only calls the API same-origin, and the
/// token-protected endpoints are called server-to-server.
pub fn router(state: AppState) -> Router {
    Router::new()
        .merge(routes::pages::routes())
        .nest("/admin", routes::admin::routes(state.clone()))
        .fallback(pages::status::notfound::render)
        .nest(
            "/api",
            routes::api::routes().nest("/components", routes::components::routes()),
        )
        .layer(middleware::from_fn(error::log_errors))
        .layer(
            ServiceBuilder::new()
                .layer(
                    TraceLayer::new_for_http()
                        .make_span_with(request_span)
                        .on_response(DefaultOnResponse::new().level(Level::INFO)),
                )
                .layer(TimeoutLayer::with_status_code(
                    StatusCode::GATEWAY_TIMEOUT,
                    Duration::from_secs(10),
                ))
                .layer(CatchPanicLayer::custom(on_panic)),
        )
        .layer(GovernorLayer {
            config: rate_limit::config(),
        })
        .layer(middleware::from_fn(security::require_origin_secret))
        .layer(
            ServiceBuilder::new()
                .layer(header_layer(header::CACHE_CONTROL, cache_control::NO_STORE))
                .layer(header_layer(header::X_CONTENT_TYPE_OPTIONS, "nosniff"))
                .layer(header_layer(
                    header::REFERRER_POLICY,
                    "strict-origin-when-cross-origin",
                ))
                .layer(header_layer(header::X_FRAME_OPTIONS, "DENY"))
                .layer(header_layer(
                    header::CONTENT_SECURITY_POLICY_REPORT_ONLY,
                    security::CONTENT_SECURITY_POLICY,
                )),
        )
        .layer(
            ServiceBuilder::new()
                .layer(SetRequestIdLayer::x_request_id(MakeRequestUuid))
                .layer(PropagateRequestIdLayer::x_request_id()),
        )
        .layer(middleware::from_fn(server_timing::layer))
        .with_state(state)
}

/// The span every request's logs are recorded in, tagged with its request id.
fn request_span(request: &Request) -> tracing::Span {
    let request_id = request
        .extensions()
        .get::<RequestId>()
        .and_then(|id| id.header_value().to_str().ok())
        .unwrap_or_default();

    tracing::info_span!(
        "request",
        method = %request.method(),
        path = request.uri().path(),
        request_id,
    )
}

/// Answers a request whose handler panicked with the 500 page; the process
/// (and so a Lambda instance) keeps serving.
fn on_panic(panic: Box<dyn Any + Send + 'static>) -> Response {
    let message = panic
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| panic.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("unknown panic payload");
    log::error!("request handler panicked: {}", message);

    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Html(render_or_fallback(
            &pages::status::servererror::Tmpl::default(),
        )),
    )
        .into_response()
}

/// Sets `name: value` on every response that does not already have it.
fn header_layer(name: HeaderName, value: &'static str) -> SetResponseHeaderLayer<HeaderValue> {
    SetResponseHeaderLayer::if_not_present(name, HeaderValue::from_static(value))
}

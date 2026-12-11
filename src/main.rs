use axum::{Router, handler::Handler, middleware};
use portfolio::{
    app::router,
    config::{ENV, log, on_lambda, state::AppState},
    pages,
    util::cache_control,
};
use std::net::SocketAddr;
use tower_http::services::{ServeDir, ServeFile};

/// Runs on AWS Lambda when `AWS_LAMBDA_RUNTIME_API` is set; otherwise serves
/// on `0.0.0.0:$PORT` (default 8080). Locally it also serves `public/`; on
/// Lambda only with `SERVE_STATIC=true`, since production leaves static files
/// to the CDN.
#[tokio::main]
async fn main() -> Result<(), lambda_http::Error> {
    rustls::crypto::ring::default_provider()
        .install_default()
        .expect("failed to install rustls crypto provider");
    log::setup();

    let state = AppState::new();
    let app = router(state.clone());

    if on_lambda() {
        let app = if ENV.serve_static {
            with_static(app, state)
        } else {
            app
        };
        return lambda_http::run(app).await;
    }

    let app = with_static(app, state);
    let addr = SocketAddr::from(([0, 0, 0, 0], ENV.port));
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    ::log::info!("listening on http://{}", addr);

    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await?;

    ::log::info!("shut down cleanly");
    Ok(())
}

/// Adds `public/` (relative to the working directory): `/assets/*` with asset
/// cache headers, the files at its root, and a 404 page for anything else.
fn with_static(app: Router, state: AppState) -> Router {
    let public = ServeDir::new("public")
        .not_found_service(pages::status::notfound::render.with_state(state));
    let assets = Router::new()
        .fallback_service(ServeDir::new("public/assets"))
        .layer(middleware::from_fn(cache_control::assets));
    root_files(app.nest_service("/assets", assets)).fallback_service(public)
}

/// Routes each file directly in `public/` (`/robots.txt`,
/// `/favicon.ico`, ...) explicitly, since the `/{key}` short-link route would
/// otherwise catch them before the `public/` fallback. A file named like an
/// existing route (e.g. `public/feed.xml`) makes startup panic.
fn root_files(mut app: Router) -> Router {
    let entries = std::fs::read_dir("public").into_iter().flatten().flatten();
    for entry in entries {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        let routable = !name.starts_with('.')
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'));
        if routable && entry.path().is_file() {
            app = app.route_service(&format!("/{name}"), ServeFile::new(entry.path()));
        }
    }
    app
}

/// Resolves on ctrl-c or SIGTERM (what `docker stop` sends), after which
/// `axum::serve` stops accepting connections and drains in-flight requests.
async fn shutdown_signal() {
    let ctrl_c = async {
        if let Err(e) = tokio::signal::ctrl_c().await {
            ::log::error!("failed to listen for ctrl-c: {}", e);
            std::future::pending::<()>().await;
        }
    };
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(e) => {
                ::log::error!("failed to listen for SIGTERM: {}", e);
                std::future::pending::<()>().await;
            }
        }
    };

    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }
    ::log::info!("shutdown signal received, draining requests");
}

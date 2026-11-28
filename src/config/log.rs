use super::on_lambda;
use std::io::IsTerminal;
use tracing_subscriber::{EnvFilter, fmt};

/// Used when `RUST_LOG` is unset. Keeps sqlx's per-statement logs (debug) out
/// while still showing its slow-query warnings.
const DEFAULT_FILTER: &str = "info,sqlx=warn";

/// Installs the global `tracing` subscriber, writing to stderr. `log::` records
/// are bridged into it, so they carry the current request span (and its id).
///
/// - Level: `RUST_LOG` (e.g. `debug`, `portfolio=debug,info`), else [`DEFAULT_FILTER`].
/// - Format: `LOG_FORMAT=json` or `LOG_FORMAT=text`; defaults to JSON on Lambda
///   and human-readable text elsewhere.
pub fn setup() {
    let filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(DEFAULT_FILTER));
    let json = match std::env::var("LOG_FORMAT").as_deref() {
        Ok("json") => true,
        Ok("text") => false,
        _ => on_lambda(),
    };

    let builder = fmt().with_env_filter(filter).with_writer(std::io::stderr);
    if json {
        builder
            .json()
            .with_current_span(true)
            .with_span_list(false)
            .init();
    } else {
        builder.with_ansi(std::io::stderr().is_terminal()).init();
    }
}

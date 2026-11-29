pub mod env;
pub mod log;
pub mod state;

pub use env::ENV;

/// Whether the process runs on AWS Lambda (the runtime sets `AWS_LAMBDA_RUNTIME_API`).
pub fn on_lambda() -> bool {
    std::env::var_os("AWS_LAMBDA_RUNTIME_API").is_some()
}

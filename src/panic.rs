//! What a client gets when a request stops unexpectedly: a 500 with the service standard's error
//! body, never a dropped connection. A panic inside the engine (a function node, a decision
//! table, the serializer) is caught twice: the evaluation's own task answers `evaluate.failed`
//! so the decision log records the failure, and a layer over every route answers `internal` for
//! anything else.

use std::any::Any;

use axum::Json;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde_json::json;
use tokio::task::JoinError;

/// The answer to a request whose handler panicked. The request reference and the message are
/// added by the request middleware, as for any error.
pub fn response(_panic: Box<dyn Any + Send + 'static>) -> Response {
    tracing::error!("A request stopped unexpectedly");
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(json!({ "code": "internal" })),
    )
        .into_response()
}

/// The value a spawned evaluation returned, or `stopped()` when its task panicked.
pub fn joined<T>(result: Result<T, JoinError>, stopped: impl FnOnce() -> T) -> T {
    result.unwrap_or_else(|error| {
        tracing::error!(error = %error, "An evaluation stopped unexpectedly");
        stopped()
    })
}

#[cfg(test)]
mod tests;

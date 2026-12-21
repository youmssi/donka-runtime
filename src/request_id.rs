//! Request references (DNK-116, the service standard): every request has an `X-Request-Id`,
//! the caller's when it is safe, a new one otherwise. It is returned in the response header,
//! written in the request's log line, and added to every error body with a readable `message`,
//! so one reference follows a request from Fieldkit to the decision.

use axum::body::{Body, to_bytes};
use axum::extract::{MatchedPath, Request};
use axum::http::{HeaderName, HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::Response;
use serde_json::Value;
use std::time::Instant;
use tracing::Instrument;

pub const REQUEST_ID: HeaderName = HeaderName::from_static("x-request-id");

/// The longest reference kept from a caller.
const MAX_LEN: usize = 64;
/// Error bodies larger than this are passed on as they are.
const MAX_ERROR_BODY: usize = 1024 * 1024;

/// The reference of the request being answered.
#[derive(Clone, Debug)]
pub struct RequestId(pub String);

/// The caller's reference when it is letters, digits, `-` and `_`, 64 characters at most.
pub fn safe(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_LEN
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

pub async fn middleware(mut request: Request, next: Next) -> Response {
    let id = request
        .headers()
        .get(&REQUEST_ID)
        .and_then(|v| v.to_str().ok())
        .filter(|v| safe(v))
        .map(str::to_owned)
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let method = request.method().clone();
    let route = request
        .extensions()
        .get::<MatchedPath>()
        .map(|p| p.as_str().to_owned())
        .unwrap_or_else(|| request.uri().path().to_owned());
    request.extensions_mut().insert(RequestId(id.clone()));

    let span = tracing::info_span!("request", requestId = %id);
    let started = Instant::now();
    let response = next.run(request).instrument(span.clone()).await;
    let status = response.status();
    let mut response = if status.is_client_error() || status.is_server_error() {
        with_reference(response, &id).await
    } else {
        response
    };
    if let Ok(value) = HeaderValue::from_str(&id) {
        response.headers_mut().insert(REQUEST_ID, value);
    }
    // The decision this request made, when it made one: Studio's decision record has the same id.
    let decision = response
        .headers()
        .get("x-decision-id")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_owned();
    span.in_scope(|| {
        tracing::info!(
            method = %method,
            route = %route,
            status = status.as_u16(),
            durationMs = started.elapsed().as_millis() as u64,
            decisionId = %decision,
            "request"
        );
    });
    response
}

/// Adds `requestId`, and `message` where the body has none, to a JSON object error body.
async fn with_reference(response: Response, id: &str) -> Response {
    let is_json = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.starts_with("application/json"));
    if !is_json {
        return response;
    }
    let (mut parts, body) = response.into_parts();
    let Ok(bytes) = to_bytes(body, MAX_ERROR_BODY).await else {
        // Too large to rewrite, and already consumed: say so rather than send half a body.
        parts.headers.remove(header::CONTENT_LENGTH);
        return Response::from_parts(parts, Body::empty());
    };
    let Ok(Value::Object(mut fields)) = serde_json::from_slice::<Value>(&bytes) else {
        return Response::from_parts(parts, Body::from(bytes));
    };
    if !fields.get("message").is_some_and(Value::is_string) {
        let message = fields
            .get("details")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .or_else(|| {
                fields
                    .get("source")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
            })
            .unwrap_or_else(|| reason(parts.status));
        fields.insert("message".into(), Value::String(message));
    }
    fields.insert("requestId".into(), Value::String(id.to_owned()));
    let body = Value::Object(fields).to_string();
    parts.headers.remove(header::CONTENT_LENGTH);
    Response::from_parts(parts, Body::from(body))
}

fn reason(status: StatusCode) -> String {
    status
        .canonical_reason()
        .unwrap_or("The request could not be answered")
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::safe;

    #[test]
    fn only_short_plain_references_are_kept() {
        assert!(safe("req_01J9Z3-abc"));
        assert!(safe(&"a".repeat(64)));
        assert!(!safe(&"a".repeat(65)));
        assert!(!safe(""));
        assert!(!safe("a b"));
        assert!(!safe("a\nb"));
        assert!(!safe("<script>"));
    }
}

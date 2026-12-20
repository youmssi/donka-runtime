//! The service standard (DNK-116): health, readiness and version routes, request references and
//! error bodies, as every Donka service answers them.

use agent::app;
use agent::config::{EnvironmentConfig, ProviderConfig, ZipProviderConfig};
use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode};
use serde_json::{Value, json};
use tower::ServiceExt;

async fn runtime() -> Router {
    let config = EnvironmentConfig {
        provider: ProviderConfig::Zip(ZipProviderConfig {
            root_dir: "tests/data".to_string(),
            watch: false,
        }),
        ..Default::default()
    };
    let agent = app::create_agent(config.clone(), Default::default()).await;
    app::create_app(agent, config).await
}

async fn send(app: &Router, request: Request<Body>) -> (StatusCode, Option<String>, String) {
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let id = response
        .headers()
        .get("x-request-id")
        .map(|v| v.to_str().unwrap().to_owned());
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, id, String::from_utf8(body.to_vec()).unwrap())
}

#[tokio::test]
async fn health_readiness_and_version_answer_like_every_service() {
    let app = runtime().await;
    let (status, _, body) = send(&app, Request::get("/health").body(Body::empty()).unwrap()).await;
    assert_eq!((status, body.as_str()), (StatusCode::OK, "ok"));
    let (status, _, body) = send(&app, Request::get("/ready").body(Body::empty()).unwrap()).await;
    assert_eq!((status, body.as_str()), (StatusCode::OK, "ready"));
    let (status, _, body) = send(&app, Request::get("/version").body(Body::empty()).unwrap()).await;
    assert_eq!(status, StatusCode::OK);
    let version: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(version["service"], "donka-runtime");
    assert!(version["version"].is_string());
    // The routes clients used before stay.
    let (status, _, body) = send(
        &app,
        Request::get("/api/health").body(Body::empty()).unwrap(),
    )
    .await;
    assert_eq!((status, body.as_str()), (StatusCode::OK, "healthy"));
}

#[tokio::test]
async fn a_safe_request_reference_is_kept_and_an_unsafe_one_replaced() {
    let app = runtime().await;
    let kept = Request::get("/health")
        .header("x-request-id", "fieldkit-req_42")
        .body(Body::empty())
        .unwrap();
    assert_eq!(send(&app, kept).await.1.as_deref(), Some("fieldkit-req_42"));

    let unsafe_id = Request::get("/health")
        .header("x-request-id", "<script>alert(1)</script>")
        .body(Body::empty())
        .unwrap();
    let replaced = send(&app, unsafe_id).await.1.unwrap();
    assert_ne!(replaced, "<script>alert(1)</script>");
    assert!(uuid::Uuid::parse_str(&replaced).is_ok());

    let none = send(&app, Request::get("/health").body(Body::empty()).unwrap())
        .await
        .1;
    assert!(none.is_some());
}

#[tokio::test]
async fn error_bodies_keep_their_code_and_gain_a_message_and_the_reference() {
    let app = runtime().await;
    let request = Request::post("/api/rules/no-such-project/evaluate/limit")
        .header("content-type", "application/json")
        .header("x-request-id", "req-1")
        .body(Body::from(json!({ "context": {} }).to_string()))
        .unwrap();
    let (status, id, body) = send(&app, request).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(id.as_deref(), Some("req-1"));
    let error: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(error["code"], "project.notFound");
    assert_eq!(error["requestId"], "req-1");
    assert!(error["message"].as_str().is_some_and(|m| !m.is_empty()));
}

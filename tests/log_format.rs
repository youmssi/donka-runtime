//! The service standard's log lines (DNK-116): one JSON object per line, one line per request
//! with its route template, status, duration and reference. In a test binary of its own: a
//! subscriber set for one test only sees every event when no other test runs beside it.

use agent::app;
use agent::config::{EnvironmentConfig, ProviderConfig, ZipProviderConfig};
use axum::Router;
use axum::body::Body;
use axum::http::Request;
use serde_json::Value;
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

/// Collects what the log layer writes.
#[derive(Clone, Default)]
struct Lines(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

impl std::io::Write for Lines {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'w> tracing_subscriber::fmt::MakeWriter<'w> for Lines {
    type Writer = Lines;
    fn make_writer(&'w self) -> Self::Writer {
        self.clone()
    }
}

#[tokio::test(flavor = "current_thread")]
async fn each_request_writes_one_json_line_with_its_route_status_and_reference() {
    use tracing_subscriber::layer::SubscriberExt;
    let lines = Lines::default();
    let subscriber =
        tracing_subscriber::registry().with(agent::telemetry::json_layer(lines.clone(), true));
    let _guard = tracing::subscriber::set_default(subscriber);
    let app = runtime().await;
    let request = Request::post("/api/projects/credit/evaluate/missing")
        .header("x-request-id", "req-77")
        .header("content-type", "application/json")
        .body(Body::from(r#"{"context":{}}"#))
        .unwrap();
    let status = app.oneshot(request).await.unwrap().status();
    assert!(status.is_client_error(), "{status}");

    let written = String::from_utf8(lines.0.lock().unwrap().clone()).unwrap();
    let parsed: Vec<Value> = written
        .lines()
        .map(|line| serde_json::from_str(line).expect("every log line is one JSON object"))
        .collect();
    let request_line = parsed
        .iter()
        .find(|line| line["message"] == "request")
        .unwrap_or_else(|| panic!("a request line in: {written}"));
    assert!(request_line["timestamp"].is_string());
    assert_eq!(request_line["level"], "INFO");
    assert_eq!(request_line["method"], "POST");
    assert_eq!(
        request_line["route"],
        "/api/projects/{project}/evaluate/{*key}"
    );
    assert_eq!(request_line["status"], status.as_u16());
    assert!(request_line["durationMs"].is_u64());
    assert_eq!(request_line["span"]["requestId"], "req-77");
}

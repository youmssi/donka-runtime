use axum::http::StatusCode;
use axum::response::IntoResponse;

use super::{joined, response};

#[tokio::test]
async fn a_task_that_panicked_gives_the_stopped_answer() {
    let failed = tokio::spawn(async { panic!("engine") }).await;
    assert_eq!(joined::<u8>(failed, || 7), 7);

    let finished = tokio::spawn(async { 3u8 }).await;
    assert_eq!(joined(finished, || 7), 3);
}

#[tokio::test]
async fn a_panic_answers_500_with_a_code() {
    let response = response(Box::new("handler")).into_response();
    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    let body = axum::body::to_bytes(response.into_body(), 1024)
        .await
        .unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&body).unwrap()["code"],
        "internal"
    );
}

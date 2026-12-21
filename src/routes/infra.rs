use axum::http::StatusCode;

#[utoipa::path(
    get,
    path = "/api/health",
    responses(
        (status = OK, body = String)
    )
)]
pub async fn health() -> (StatusCode, &'static str) {
    (StatusCode::OK, "healthy")
}

#[utoipa::path(
    get,
    path = "/api/version",
    responses(
        (status = OK, body = String)
    )
)]
pub async fn version() -> (StatusCode, String) {
    let service_version =
        std::env::var("SERVICE_VERSION").unwrap_or_else(|_| "unknown".to_string());

    (StatusCode::OK, service_version)
}

/// Liveness (DNK-116, the service standard): the process serves requests.
#[utoipa::path(
    get,
    path = "/health",
    responses((status = OK, description = "The Runtime is running", body = String, example = "ok"))
)]
pub async fn live() -> &'static str {
    "ok"
}

/// Readiness: the Runtime serves only once its first load of releases is done, so answering is
/// being ready.
#[utoipa::path(
    get,
    path = "/ready",
    responses((status = OK, description = "Releases are loaded", body = String, example = "ready"))
)]
pub async fn ready() -> &'static str {
    "ready"
}

#[derive(serde::Serialize, utoipa::ToSchema)]
pub struct VersionResponse {
    /// Always `donka-runtime`.
    #[schema(example = "donka-runtime")]
    pub service: &'static str,
    /// The release, from `SERVICE_VERSION`; `unknown` for a local build.
    #[schema(example = "1.29.3")]
    pub version: String,
}

/// The running release, in the shape every Donka service answers.
#[utoipa::path(
    get,
    path = "/version",
    responses((status = OK, body = VersionResponse))
)]
pub async fn service_version() -> axum::Json<VersionResponse> {
    axum::Json(VersionResponse {
        service: "donka-runtime",
        version: std::env::var("SERVICE_VERSION").unwrap_or_else(|_| "unknown".to_string()),
    })
}

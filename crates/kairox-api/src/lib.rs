//! KairosDB-compatible REST API (from the kairos-rs prototype).
//!
//! | Endpoint                        | Notes                                        |
//! |---------------------------------|----------------------------------------------|
//! | `POST /api/v1/datapoints`       | JSON or gzip body; 204, or 400 `{"errors"}`  |
//! | `POST /api/v1/datapoints/query` | KairosDB query JSON                          |
//! | `GET  /api/v1/metricnames`      | `{"results": [...]}`                         |
//! | `GET  /api/v1/version`          |                                              |
//! | `GET  /api/v1/health/check`     | 204 when storage is healthy, else 503        |
//!
//! TODO(phase 1): telnet listener, query/tags, delete, auth middleware,
//! OpenAPI spec (`utoipa`) for the frontend's generated types, serving the
//! built UI from `frontend/dist`.

use axum::{
    Json, Router,
    body::Bytes,
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use kairox_query::QueryError;
use kairox_storage::Storage;
use serde_json::json;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use tower_http::decompression::RequestDecompressionLayer;

pub type AppState = Arc<dyn Storage>;

/// Request body limit. GUESS: 64 MiB; axum's 2 MiB default is too small for batch writes.
const BODY_LIMIT: usize = 64 << 20;

pub fn router(store: AppState) -> Router {
    Router::new()
        .route("/api/v1/datapoints", post(write))
        .route("/api/v1/datapoints/query", post(query))
        .route("/api/v1/metricnames", get(metric_names))
        .route("/api/v1/version", get(version))
        .route("/api/v1/health/check", get(health))
        .layer(RequestDecompressionLayer::new())
        .layer(axum::extract::DefaultBodyLimit::max(BODY_LIMIT))
        .with_state(store)
}

fn errors(code: StatusCode, errs: Vec<String>) -> Response {
    (code, Json(json!({ "errors": errs }))).into_response()
}

fn parse_json(body: &Bytes) -> Result<serde_json::Value, Response> {
    serde_json::from_slice(body).map_err(|e| errors(StatusCode::BAD_REQUEST, vec![format!("Invalid json: {e}")]))
}

fn storage_error(e: kairox_core::Error) -> Response {
    let code = match e {
        // Backpressure: tell clients to retry instead of dropping data.
        kairox_core::Error::Unavailable(_) => StatusCode::SERVICE_UNAVAILABLE,
        _ => StatusCode::INTERNAL_SERVER_ERROR,
    };
    errors(code, vec![e.to_string()])
}

async fn write(State(store): State<AppState>, body: Bytes) -> Response {
    let body = match parse_json(&body) {
        Ok(b) => b,
        Err(r) => return r,
    };
    let batches = match kairox_ingest::json::parse(&body) {
        Ok(b) => b,
        Err(e) => return errors(StatusCode::BAD_REQUEST, e),
    };
    match store.write(batches).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => storage_error(e),
    }
}

async fn query(State(store): State<AppState>, body: Bytes) -> Response {
    let body = match parse_json(&body) {
        Ok(b) => b,
        Err(r) => return r,
    };
    let req: kairox_query::QueryRequest = match serde_json::from_value(body) {
        Ok(r) => r,
        Err(e) => return errors(StatusCode::BAD_REQUEST, vec![format!("Invalid query: {e}")]),
    };
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
    match kairox_query::execute(store.as_ref(), req, now).await {
        Ok(v) => Json(v).into_response(),
        Err(QueryError::Invalid(e)) => errors(StatusCode::BAD_REQUEST, e),
        Err(QueryError::Storage(e)) => errors(StatusCode::INTERNAL_SERVER_ERROR, vec![e]),
    }
}

async fn metric_names(State(store): State<AppState>) -> Response {
    match store.metric_names().await {
        Ok(names) => Json(json!({ "results": names })).into_response(),
        Err(e) => storage_error(e),
    }
}

async fn version() -> Json<serde_json::Value> {
    Json(json!({ "version": concat!("KairoX ", env!("CARGO_PKG_VERSION")) }))
}

async fn health(State(store): State<AppState>) -> StatusCode {
    match store.health().await {
        Ok(()) => StatusCode::NO_CONTENT,
        Err(e) => {
            tracing::warn!(error = %e, "health check failed");
            StatusCode::SERVICE_UNAVAILABLE
        }
    }
}

//! KairosDB-compatible REST API and telnet listener.
//!
//! | Endpoint                               | Notes                                          |
//! |----------------------------------------|------------------------------------------------|
//! | `POST   /api/v1/datapoints`            | JSON or gzip body; 204, or 400 `{"errors"}`    |
//! | `POST   /api/v1/datapoints/query`      | KairosDB query JSON                            |
//! | `POST   /api/v1/datapoints/query/tags` | tags of matching series                        |
//! | `POST   /api/v1/datapoints/delete`     | delete points matched by a query; 204          |
//! | `DELETE /api/v1/metric/{name}`         | delete a metric; 204                           |
//! | `GET    /api/v1/metricnames`           | `{"results": [...]}`, optional `?prefix=`      |
//! | `GET    /api/v1/tagnames`              | `{"results": [...]}`                           |
//! | `GET    /api/v1/tagvalues`             | `{"results": [...]}`                           |
//! | `GET    /api/v1/version`               |                                                |
//! | `GET    /api/v1/health/check`          | 204 when storage is healthy, else 503          |
//! | `GET    /api/v1/health/status`         | JSON list of status lines                      |
//!
//! Security endpoints and the access rules are in [`auth`]. Telnet (`put`,
//! `putm`, `version`, `auth`) is served by [`telnet::serve`]. Anything
//! outside `/api/` is served from the built web UI, when configured.
//!
//! TODO: OpenAPI spec (`utoipa`).

pub mod auth;
pub mod telnet;
pub mod tls;

use axum::{
    Json, Router,
    body::Bytes,
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{delete, get, post},
};
use kairox_auth::{AccessMode, Security};
use kairox_query::QueryError;
use kairox_storage::Storage;
use serde_json::json;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use tower_http::decompression::RequestDecompressionLayer;

pub type AppState = Arc<dyn Storage>;

/// Request body limit. GUESS: 64 MiB; axum's 2 MiB default is too small for batch writes.
const BODY_LIMIT: usize = 64 << 20;

pub const VERSION: &str = concat!("KairoX ", env!("CARGO_PKG_VERSION"));

/// How the HTTP API is served.
#[derive(Clone)]
pub struct ApiOptions {
    pub security: Arc<Security>,
    /// Mark the session cookie `Secure` (HTTPS).
    pub secure_cookie: bool,
    /// Directory of the built web UI (`frontend/dist`); `None` serves no UI.
    pub ui_dir: Option<PathBuf>,
}

/// The API in passwordless mode with in-memory security records and no UI
/// (tests and embedding).
pub fn router(store: AppState) -> Router {
    router_with(
        store,
        ApiOptions {
            security: Arc::new(Security::in_memory(AccessMode::Passwordless)),
            secure_cookie: false,
            ui_dir: None,
        },
    )
}

pub fn router_with(store: AppState, opts: ApiOptions) -> Router {
    let auth_state = auth::AuthState { security: opts.security.clone(), secure_cookie: opts.secure_cookie };
    let mut app = data_routes(store).merge(auth::routes(auth_state.clone()));
    // Unknown API paths answer 404 JSON, never the UI's index.html.
    app = app.route("/api/{*rest}", axum::routing::any(api_not_found));
    if let Some(dir) = opts.ui_dir {
        let index = dir.join("index.html");
        // Client-side routes (`/explorer`, ...) fall back to index.html.
        let ui = tower_http::services::ServeDir::new(dir).fallback(tower_http::services::ServeFile::new(index));
        app = app.fallback_service(ui);
    }
    use axum::http::{HeaderName, HeaderValue, header};
    use tower_http::set_header::SetResponseHeaderLayer;
    let hdr = |name: HeaderName, value: &'static str| {
        SetResponseHeaderLayer::if_not_present(name, HeaderValue::from_static(value))
    };
    if opts.secure_cookie {
        app = app.layer(hdr(header::STRICT_TRANSPORT_SECURITY, "max-age=31536000"));
    }
    app.layer(hdr(header::X_FRAME_OPTIONS, "DENY"))
        .layer(hdr(header::X_CONTENT_TYPE_OPTIONS, "nosniff"))
        .layer(hdr(header::REFERRER_POLICY, "no-referrer"))
        .layer(axum::middleware::from_fn_with_state(auth_state, auth::middleware))
        .layer(RequestDecompressionLayer::new())
        .layer(axum::extract::DefaultBodyLimit::max(BODY_LIMIT))
}

fn data_routes(store: AppState) -> Router {
    Router::new()
        .route("/api/v1/datapoints", post(write))
        .route("/api/v1/datapoints/query", post(query))
        .route("/api/v1/datapoints/query/tags", post(query_tags))
        .route("/api/v1/datapoints/delete", post(delete_points))
        .route("/api/v1/metric/{name}", delete(delete_metric))
        .route("/api/v1/metricnames", get(metric_names))
        .route("/api/v1/tagnames", get(tag_names))
        .route("/api/v1/tagvalues", get(tag_values))
        .route("/api/v1/version", get(version))
        .route("/api/v1/health/check", get(health))
        .route("/api/v1/health/status", get(status))
        .with_state(store)
}

async fn api_not_found(uri: axum::http::Uri) -> Response {
    errors(StatusCode::NOT_FOUND, vec![format!("no such endpoint: {}", uri.path())])
}

fn errors(code: StatusCode, errs: Vec<String>) -> Response {
    (code, Json(json!({ "errors": errs }))).into_response()
}

fn parse_json(body: &Bytes) -> Result<serde_json::Value, Response> {
    serde_json::from_slice(body).map_err(|e| errors(StatusCode::BAD_REQUEST, vec![format!("Invalid json: {e}")]))
}

fn parse_query(body: &Bytes) -> Result<kairox_query::QueryRequest, Response> {
    let body = parse_json(body)?;
    serde_json::from_value(body).map_err(|e| errors(StatusCode::BAD_REQUEST, vec![format!("Invalid query: {e}")]))
}

fn storage_error(e: kairox_core::Error) -> Response {
    let code = match e {
        // Backpressure: tell clients to retry instead of dropping data.
        kairox_core::Error::Unavailable(_) => StatusCode::SERVICE_UNAVAILABLE,
        _ => StatusCode::INTERNAL_SERVER_ERROR,
    };
    errors(code, vec![e.to_string()])
}

fn query_error(e: QueryError) -> Response {
    match e {
        QueryError::Invalid(e) => errors(StatusCode::BAD_REQUEST, e),
        QueryError::Storage(e) => storage_error(e),
    }
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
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
    let req = match parse_query(&body) {
        Ok(r) => r,
        Err(r) => return r,
    };
    match kairox_query::execute(store.as_ref(), req, now_ms()).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => query_error(e),
    }
}

async fn query_tags(State(store): State<AppState>, body: Bytes) -> Response {
    let req = match parse_query(&body) {
        Ok(r) => r,
        Err(r) => return r,
    };
    match kairox_query::query_tags(store.as_ref(), req, now_ms()).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => query_error(e),
    }
}

async fn delete_points(State(store): State<AppState>, body: Bytes) -> Response {
    let req = match parse_query(&body) {
        Ok(r) => r,
        Err(r) => return r,
    };
    match kairox_query::delete(store.as_ref(), req, now_ms()).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => query_error(e),
    }
}

async fn delete_metric(State(store): State<AppState>, Path(name): Path<String>) -> Response {
    match store.delete_metric(&name).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => storage_error(e),
    }
}

fn results(r: kairox_core::Result<Vec<String>>) -> Response {
    match r {
        Ok(names) => Json(json!({ "results": names })).into_response(),
        Err(e) => storage_error(e),
    }
}

async fn metric_names(State(store): State<AppState>, Query(q): Query<HashMap<String, String>>) -> Response {
    let r = store.metric_names().await.map(|mut names| {
        if let Some(prefix) = q.get("prefix") {
            names.retain(|n| n.starts_with(prefix.as_str()));
        }
        names
    });
    results(r)
}

async fn tag_names(State(store): State<AppState>) -> Response {
    results(store.tag_names().await)
}

async fn tag_values(State(store): State<AppState>) -> Response {
    results(store.tag_values().await)
}

async fn version() -> Json<serde_json::Value> {
    Json(json!({ "version": VERSION }))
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

async fn status(State(store): State<AppState>) -> Json<serde_json::Value> {
    Json(json!(store.status().await))
}

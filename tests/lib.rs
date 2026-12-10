//! Shared helpers for KairoX integration tests.

use axum::{Router, body::Body, http::Request};
use http_body_util::BodyExt;
use serde_json::Value;
use tower::ServiceExt;

/// POST `body` as JSON to `path`; returns status and parsed JSON (Null if empty).
pub async fn post_json(app: &Router, path: &str, body: Value) -> (u16, Value) {
    let req = Request::post(path)
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .expect("request");
    send(app, req).await
}

pub async fn get(app: &Router, path: &str) -> (u16, Value) {
    send(app, Request::get(path).body(Body::empty()).expect("request")).await
}

/// DELETE `path`; returns the status.
pub async fn delete(app: &Router, path: &str) -> u16 {
    send(app, Request::delete(path).body(Body::empty()).expect("request")).await.0
}

async fn send(app: &Router, req: Request<Body>) -> (u16, Value) {
    let res = app.clone().oneshot(req).await.expect("response");
    let status = res.status().as_u16();
    let bytes = res.into_body().collect().await.expect("body").to_bytes();
    (status, if bytes.is_empty() { Value::Null } else { serde_json::from_slice(&bytes).expect("json") })
}

/// Send `req` and return status, response headers and parsed JSON (Null if empty).
pub async fn send_full(app: &Router, req: Request<Body>) -> (u16, axum::http::HeaderMap, Value) {
    let res = app.clone().oneshot(req).await.expect("response");
    let status = res.status().as_u16();
    let headers = res.headers().clone();
    let bytes = res.into_body().collect().await.expect("body").to_bytes();
    (status, headers, if bytes.is_empty() { Value::Null } else { serde_json::from_slice(&bytes).expect("json") })
}

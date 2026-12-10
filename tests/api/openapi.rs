//! The OpenAPI spec: served, committed copy current, examples accepted.
//!
//! Regenerate the committed copy after changing `crates/kairox-api/src/openapi.rs`:
//! `KAIROX_UPDATE_OPENAPI=1 cargo test -p kairox-integration-tests --test openapi`,
//! then `npm run gen:api` in `frontend/`.

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use kairox_storage::memory::MemoryStore;
use serde_json::Value;
use std::sync::Arc;
use tower::ServiceExt;

const COMMITTED: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../docs/openapi.json");

async fn call(app: &axum::Router, method: &str, path: &str, body: Option<Value>) -> (StatusCode, Vec<u8>) {
    let mut req = Request::builder().method(method).uri(path);
    if body.is_some() {
        req = req.header("content-type", "application/json");
    }
    let req = req.body(body.map(|b| Body::from(b.to_string())).unwrap_or_default()).unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    (status, res.into_body().collect().await.unwrap().to_bytes().to_vec())
}

#[tokio::test]
async fn spec_is_served_and_committed_copy_is_current() {
    let app = kairox_api::router(Arc::new(MemoryStore::new()));
    let (status, body) = call(&app, "GET", "/api/v1/openapi.json", None).await;
    assert_eq!(status, StatusCode::OK);
    let served: Value = serde_json::from_slice(&body).unwrap();
    assert!(served["openapi"].as_str().unwrap().starts_with("3.1"));
    assert!(served["paths"]["/api/v1/datapoints/query"]["post"].is_object());

    // Every $ref points at a defined schema.
    let text = kairox_api::openapi::json();
    let schemas = served["components"]["schemas"].as_object().unwrap();
    for part in text.split("#/components/schemas/").skip(1) {
        let name: String = part.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
        assert!(schemas.contains_key(&name), "undefined schema {name}");
    }

    let generated = text + "\n";
    if std::env::var_os("KAIROX_UPDATE_OPENAPI").is_some() {
        std::fs::write(COMMITTED, &generated).unwrap();
    }
    let committed = std::fs::read_to_string(COMMITTED).unwrap_or_default().replace("\r\n", "\n");
    assert!(
        committed == generated,
        "docs/openapi.json is out of date: run KAIROX_UPDATE_OPENAPI=1 cargo test -p kairox-integration-tests --test openapi"
    );
}

#[tokio::test]
async fn documented_examples_are_accepted() {
    let spec: Value = serde_json::from_str(&kairox_api::openapi::json()).unwrap();
    let schemas = &spec["components"]["schemas"];
    let app = kairox_api::router(Arc::new(MemoryStore::new()));

    let metric = schemas["Metric"]["example"].clone();
    assert!(metric.is_object(), "Metric has an example");
    let (status, body) = call(&app, "POST", "/api/v1/datapoints", Some(Value::Array(vec![metric]))).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{}", String::from_utf8_lossy(&body));

    let query = schemas["QueryRequest"]["example"].clone();
    assert!(query.is_object(), "QueryRequest has an example");
    let (status, body) = call(&app, "POST", "/api/v1/datapoints/query", Some(query)).await;
    assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
}

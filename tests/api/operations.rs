//! Operations: Prometheus metrics, query admission, clock drift and the
//! split data / admin listeners.

use async_trait::async_trait;
use axum::{Router, body::Body, http::Request};
use http_body_util::BodyExt;
use kairox_api::{Api, ApiOptions, Limits, router_with};
use kairox_auth::{AccessMode, Security};
use kairox_core::{Result, Tags, Timestamp, WriteBatch};
use kairox_integration_tests::{get, post_json};
use kairox_storage::memory::MemoryStore;
use kairox_storage::{MetaStore, PointStore, SeriesData, SeriesIndex, Storage, TagFilter};
use serde_json::json;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tower::ServiceExt;

fn app_with(store: Arc<dyn Storage>, limits: Limits, admin: bool) -> Router {
    let security = Arc::new(Security::in_memory(AccessMode::Passwordless));
    router_with(Api::new(store, limits), ApiOptions { security, secure_cookie: false, ui_dir: None, admin, jobs: None })
}

async fn metrics_text(app: &Router) -> String {
    let res = app.clone().oneshot(Request::get("/metrics").body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(res.status(), 200);
    assert!(res.headers()["content-type"].to_str().unwrap().starts_with("text/plain"));
    String::from_utf8(res.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap()
}

fn value(text: &str, name: &str) -> f64 {
    text.lines()
        .find_map(|l| l.strip_prefix(name).and_then(|r| r.strip_prefix(' ')))
        .unwrap_or_else(|| panic!("{name} missing in:\n{text}"))
        .parse()
        .unwrap()
}

fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as i64
}

#[tokio::test]
async fn prometheus_metrics_and_clock_drift() {
    let app = app_with(Arc::new(MemoryStore::new()), Limits::default(), true);
    let ahead = now_ms() + 3_600_000;
    let body = json!([{"name": "m", "tags": {"h": "a"}, "datapoints": [[1000, 1], [2000, 2], [ahead, 3]]}]);
    assert_eq!(post_json(&app, "/api/v1/datapoints", body).await.0, 204);
    assert_eq!(post_json(&app, "/api/v1/datapoints", json!([{"name": "m"}])).await.0, 400);
    let q = json!({"start_absolute": 0, "metrics": [{"name": "m"}]});
    assert_eq!(post_json(&app, "/api/v1/datapoints/query", q).await.0, 200);

    let t = metrics_text(&app).await;
    assert_eq!(value(&t, "kairox_write_requests_total"), 2.0);
    assert_eq!(value(&t, "kairox_write_rejected_total"), 1.0);
    assert_eq!(value(&t, "kairox_points_received_total"), 3.0);
    assert_eq!(value(&t, "kairox_queries_total"), 1.0);
    assert_eq!(value(&t, "kairox_queries_in_flight"), 0.0);
    // The point an hour ahead counts as clock drift; it is still stored.
    assert_eq!(value(&t, "kairox_future_points_total"), 1.0);
    assert!(value(&t, "kairox_max_future_seconds") > 3500.0);
    assert!(t.contains("kairox_build_info{version="));
}

/// A store whose scans take a while, to hold query slots.
struct Slow(MemoryStore);

#[async_trait]
impl SeriesIndex for Slow {
    async fn metric_names(&self) -> Result<Vec<String>> {
        self.0.metric_names().await
    }
    async fn tag_names(&self) -> Result<Vec<String>> {
        self.0.tag_names().await
    }
    async fn tag_values(&self) -> Result<Vec<String>> {
        self.0.tag_values().await
    }
    async fn series(&self, m: &str, f: &TagFilter, s: Timestamp, e: Timestamp) -> Result<Vec<Tags>> {
        self.0.series(m, f, s, e).await
    }
}

#[async_trait]
impl PointStore for Slow {
    async fn write(&self, b: Vec<WriteBatch>) -> Result<()> {
        self.0.write(b).await
    }
    async fn scan(&self, m: &str, s: Timestamp, e: Timestamp, f: &TagFilter) -> Result<Vec<SeriesData>> {
        tokio::time::sleep(Duration::from_millis(500)).await;
        self.0.scan(m, s, e, f).await
    }
    async fn delete_range(&self, m: &str, s: Timestamp, e: Timestamp, f: &TagFilter) -> Result<()> {
        self.0.delete_range(m, s, e, f).await
    }
    async fn delete_metric(&self, m: &str) -> Result<()> {
        self.0.delete_metric(m).await
    }
}

#[async_trait]
impl MetaStore for Slow {
    async fn health(&self) -> Result<()> {
        Ok(())
    }
}

#[tokio::test]
async fn query_slots_protect_writes() {
    let limits =
        Limits { max_concurrent_queries: 1, query_queue_timeout: Duration::from_millis(100), ..Limits::default() };
    let app = app_with(Arc::new(Slow(MemoryStore::new())), limits, true);
    let q = json!({"start_absolute": 0, "metrics": [{"name": "m"}]});
    let first = tokio::spawn({
        let (app, q) = (app.clone(), q.clone());
        async move { post_json(&app, "/api/v1/datapoints/query", q).await.0 }
    });
    tokio::time::sleep(Duration::from_millis(50)).await;
    // The only slot is taken: a second query waits 100 ms, then gets 503...
    let (s, r) = post_json(&app, "/api/v1/datapoints/query", q).await;
    assert_eq!(s, 503, "{r}");
    // ...while writes are not affected.
    let body = json!([{"name": "m", "tags": {"h": "a"}, "datapoints": [[1000, 1]]}]);
    assert_eq!(post_json(&app, "/api/v1/datapoints", body).await.0, 204);
    assert_eq!(first.await.unwrap(), 200);
    assert_eq!(value(&metrics_text(&app).await, "kairox_queries_rejected_total"), 1.0);
}

#[tokio::test]
async fn data_listener_without_admin_endpoints() {
    let app = app_with(Arc::new(MemoryStore::new()), Limits::default(), false);
    assert_eq!(get(&app, "/api/v1/auth/status").await.0, 404);
    assert_eq!(post_json(&app, "/api/v1/auth/login", json!({"username": "admin", "password": "x"})).await.0, 404);
    let body = json!([{"name": "m", "tags": {"h": "a"}, "datapoints": [[1000, 1]]}]);
    assert_eq!(post_json(&app, "/api/v1/datapoints", body).await.0, 204);
    assert_eq!(get(&app, "/api/v1/version").await.0, 200);
}

async fn send_text(app: &Router, method: &str, path: &str, body: &str) -> (u16, String) {
    let req = Request::builder().method(method).uri(path).body(Body::from(body.to_string())).unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status().as_u16();
    (status, String::from_utf8(res.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap())
}

#[tokio::test]
async fn metadata_and_features() {
    let app = app_with(Arc::new(MemoryStore::new()), Limits::default(), false);
    assert_eq!(send_text(&app, "POST", "/api/v1/metadata/svc/k1/b", "world").await.0, 204);
    assert_eq!(send_text(&app, "POST", "/api/v1/metadata/svc/k1/a", "hello").await.0, 204);
    assert_eq!(send_text(&app, "POST", "/api/v1/metadata/svc/k2/a", "x").await.0, 204);
    assert_eq!(get(&app, "/api/v1/metadata/svc").await.1, json!({"results": ["k1", "k2"]}));
    assert_eq!(get(&app, "/api/v1/metadata/svc/k1").await.1, json!({"results": ["a", "b"]}));
    assert_eq!(send_text(&app, "GET", "/api/v1/metadata/svc/k1/a", "").await, (200, "hello".into()));
    assert_eq!(send_text(&app, "GET", "/api/v1/metadata/svc/k1/zz", "").await.0, 404);
    assert_eq!(send_text(&app, "DELETE", "/api/v1/metadata/svc/k1/b", "").await.0, 204);
    assert_eq!(get(&app, "/api/v1/metadata/svc/k1").await.1, json!({"results": ["a"]}));
    assert_eq!(get(&app, "/api/v1/metadata/none").await.1, json!({"results": []}));

    let (s, f) = get(&app, "/api/v1/features").await;
    assert_eq!(s, 200);
    assert_eq!(f[0]["name"], "group_by");
    assert_eq!(f[1]["properties"].as_array().unwrap().len(), 21);
    let (s, a) = get(&app, "/api/v1/features/aggregators").await;
    assert_eq!(s, 200);
    assert!(a.as_array().unwrap().iter().any(|x| x["name"] == "save_as"));
    assert_eq!(get(&app, "/api/v1/features/nope").await.0, 404);
}

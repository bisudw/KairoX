//! REST API tests, ported from the kairos-rs prototype.

use kairox_api::router;
use kairox_integration_tests::{get, post_json};
use kairox_storage::memory::MemoryStore;
use serde_json::{Value, json};
use std::sync::Arc;

fn app() -> axum::Router {
    router(Arc::new(MemoryStore::new()))
}

fn seed() -> Value {
    json!([
        {"name": "cpu", "tags": {"host": "a", "dc": "x"}, "datapoints": [[1000, 1], [2000, 2], [61000, 10]]},
        {"name": "cpu", "tags": {"host": "b", "dc": "x"}, "datapoints": [[1000, 3], [2000, 4.5]]},
        {"name": "cpu", "tags": {"host": "c", "dc": "y"}, "timestamp": 1500, "value": 100}
    ])
}

#[tokio::test]
async fn write_and_raw_query() {
    let app = app();
    assert_eq!(post_json(&app, "/api/v1/datapoints", seed()).await.0, 204);
    let (s, r) = post_json(
        &app,
        "/api/v1/datapoints/query",
        json!({
            "start_absolute": 0, "end_absolute": 100000,
            "metrics": [{"name": "cpu", "tags": {"dc": ["x"]}}]
        }),
    )
    .await;
    assert_eq!(s, 200);
    let q = &r["queries"][0];
    assert_eq!(q["sample_size"], 5);
    assert_eq!(q["results"][0]["values"], json!([[1000, 1], [1000, 3], [2000, 2], [2000, 4.5], [61000, 10]]));
    assert_eq!(q["results"][0]["tags"], json!({"dc": ["x"], "host": ["a", "b"]}));
}

#[tokio::test]
async fn aggregators() {
    let app = app();
    post_json(&app, "/api/v1/datapoints", seed()).await;
    for (name, expect) in [
        ("sum", json!([[0, 110.5], [60000, 10.0]])),
        ("avg", json!([[0, 22.1], [60000, 10.0]])),
        ("min", json!([[0, 1.0], [60000, 10.0]])),
        ("max", json!([[0, 100.0], [60000, 10.0]])),
    ] {
        let (s, r) = post_json(&app, "/api/v1/datapoints/query", json!({
            "start_absolute": 0, "end_absolute": 100000,
            "metrics": [{"name": "cpu", "aggregators": [{"name": name, "align_sampling": true, "align_start_time": true, "sampling": {"value": 1, "unit": "minutes"}}]}]
        })).await;
        assert_eq!(s, 200, "{name}: {r}");
        assert_eq!(r["queries"][0]["results"][0]["values"], expect, "{name}");
    }
}

#[tokio::test]
async fn group_by_tag_and_errors() {
    let app = app();
    post_json(&app, "/api/v1/datapoints", seed()).await;
    let (_, r) = post_json(&app, "/api/v1/datapoints/query", json!({
        "start_absolute": 0,
        "metrics": [{"name": "cpu", "group_by": [{"name": "tag", "tags": ["dc"]}], "aggregators": [{"name": "sum", "sampling": {"value": 1, "unit": "hours"}}]}]
    })).await;
    let res = r["queries"][0]["results"].as_array().unwrap();
    assert_eq!(res.len(), 2);
    assert_eq!(res[0]["values"], json!([[1000, 20.5]]));
    assert_eq!(res[1]["group_by"][0]["group"], json!({"dc": "y"}));

    let (s, r) = post_json(&app, "/api/v1/datapoints", json!([{"name": "m", "datapoints": [[1, 1]]}])).await;
    assert_eq!(s, 400);
    assert!(r["errors"][0].as_str().unwrap().contains("tags count"));
    let (s, _) = post_json(&app, "/api/v1/datapoints/query", json!({"metrics": [{"name": "cpu"}]})).await;
    assert_eq!(s, 400);
}

#[tokio::test]
async fn data_survives_restart() {
    let dir = tempfile::tempdir().unwrap();
    {
        let app = router(Arc::new(MemoryStore::open(dir.path()).unwrap()));
        post_json(&app, "/api/v1/datapoints", seed()).await;
    }
    let app = router(Arc::new(MemoryStore::open(dir.path()).unwrap()));
    let (_, r) = post_json(
        &app,
        "/api/v1/datapoints/query",
        json!({
            "start_absolute": 0, "metrics": [{"name": "cpu", "aggregators": [{"name": "sum"}]}]
        }),
    )
    .await;
    assert_eq!(r["queries"][0]["results"][0]["values"], json!([[1000, 120.5]]));
}

#[tokio::test]
async fn metricnames_version_health() {
    let app = app();
    post_json(&app, "/api/v1/datapoints", seed()).await;
    assert_eq!(get(&app, "/api/v1/metricnames").await.1, json!({"results": ["cpu"]}));
    assert!(get(&app, "/api/v1/version").await.1["version"].as_str().unwrap().starts_with("KairoX "));
    assert_eq!(get(&app, "/api/v1/health/check").await.0, 204);
}

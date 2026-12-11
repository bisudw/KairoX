//! Settings API: admin only, masked secrets, per-field errors, live apply.

use axum::{Router, body::Body, http::Request};
use kairox_api::settings::{Layers, SettingsService};
use kairox_api::{Api, ApiOptions, Limits, router_with};
use kairox_auth::{AccessMode, Security};
use kairox_core::settings::{Registry, Setting};
use kairox_integration_tests::send_full;
use kairox_storage::memory::MemoryStore;
use serde_json::{Value, json};
use std::sync::Arc;

const PASSWORD: &str = "correct horse battery";

fn registry() -> Registry {
    let mut r = Registry::new();
    r.section("http", "Web and API", "")
        .add(Setting::int("http.query_queue_timeout_secs", "Query wait", 1, 3600).default(10).live().help("h"))
        .add(Setting::int("http.query_cache_points", "Cache", 0, 1000).default(100).help("h"));
    r.section("cassandra", "Cassandra", "")
        .add(Setting::text("storage.cassandra.password", "Password").optional().secret().help("h"));
    r
}

async fn app(dir: &std::path::Path) -> (Router, Arc<Api>, String) {
    let security = Arc::new(Security::in_memory(AccessMode::Passwordless));
    let api = Api::new(Arc::new(MemoryStore::new()), Limits::default());
    let layers = Layers { file: json!({"storage": {"cassandra": {"password": "hunter2"}}}), ..Default::default() };
    let svc = SettingsService::new(registry(), layers, dir.join("settings.json"), Default::default());
    let a = api.clone();
    svc.on_change("http.query_queue_timeout_secs", move |v| {
        a.set_query_queue_timeout(std::time::Duration::from_secs(v.as_u64().unwrap()));
        Ok(())
    });
    api.set_settings(Arc::new(svc));
    let opts = ApiOptions { security: security.clone(), secure_cookie: false, ui_dir: None, admin: true, jobs: None };
    let app = router_with(api.clone(), opts);
    let token = security.setup_token().unwrap();
    let (s, _, _) =
        send_full(&app, req("POST", "/api/v1/auth/setup", None, Some(json!({"token": token, "password": PASSWORD}))))
            .await;
    assert_eq!(s, 204);
    let (s, h, _) = send_full(
        &app,
        req("POST", "/api/v1/auth/login", None, Some(json!({"username": "admin", "password": PASSWORD}))),
    )
    .await;
    assert_eq!(s, 204);
    let cookie = h["set-cookie"].to_str().unwrap().split(';').next().unwrap().to_string();
    (app, api, cookie)
}

fn req(method: &str, path: &str, cookie: Option<&str>, body: Option<Value>) -> Request<Body> {
    let mut b = Request::builder().method(method).uri(path);
    if let Some(c) = cookie {
        b = b.header("cookie", c);
    }
    match body {
        Some(v) => b.header("content-type", "application/json").body(Body::from(v.to_string())),
        None => b.body(Body::empty()),
    }
    .unwrap()
}

fn entry<'a>(view: &'a Value, key: &str) -> &'a Value {
    view["settings"].as_array().unwrap().iter().find(|s| s["key"] == key).unwrap()
}

#[tokio::test]
async fn settings_api() {
    let dir = tempfile::tempdir().unwrap();
    let (app, _api, cookie) = app(dir.path()).await;
    let c = Some(cookie.as_str());

    // Admin only, even in passwordless mode.
    let (s, _, _) = send_full(&app, req("GET", "/api/v1/settings", None, None)).await;
    assert_eq!(s, 401);

    let (s, _, v) = send_full(&app, req("GET", "/api/v1/settings", c, None)).await;
    assert_eq!(s, 200);
    assert!(!v.to_string().contains("hunter2"), "secret leaked");
    assert_eq!(entry(&v, "storage.cassandra.password")["is_set"], true);
    assert_eq!(entry(&v, "http.query_queue_timeout_secs")["type"], "integer");
    assert_eq!(entry(&v, "http.query_queue_timeout_secs")["max"], 3600);

    // Bad values: 400 with per-field errors, nothing saved.
    let body = json!({"values": {"http.query_queue_timeout_secs": 0, "http.query_cache_points": 5, "x.y": 1}});
    let (s, _, e) = send_full(&app, req("PATCH", "/api/v1/settings", c, Some(body))).await;
    assert_eq!(s, 400);
    assert_eq!(e["field_errors"]["http.query_queue_timeout_secs"], "Must be at least 1.");
    assert_eq!(e["field_errors"]["x.y"], "Unknown setting.");
    assert!(!dir.path().join("settings.json").exists());

    // A live and a restart setting.
    let body = json!({"values": {"http.query_queue_timeout_secs": 30, "http.query_cache_points": 5}});
    let (s, _, v) = send_full(&app, req("PATCH", "/api/v1/settings", c, Some(body))).await;
    assert_eq!(s, 200, "{v}");
    assert_eq!(v["applied"], json!(["http.query_queue_timeout_secs"]));
    assert_eq!(v["restart_required"], true);
    assert_eq!(entry(&v, "http.query_cache_points")["pending_restart"], true);
    assert_eq!(entry(&v, "http.query_queue_timeout_secs")["source"], "ui");

    let (s, _, v) =
        send_full(&app, req("POST", "/api/v1/settings/reset", c, Some(json!({"keys": ["http.query_cache_points"]}))))
            .await;
    assert_eq!(s, 200);
    assert_eq!(v["restart_required"], false);
    assert_eq!(entry(&v, "http.query_cache_points")["value"], 100);

    let (s, _, _) = send_full(&app, req("PATCH", "/api/v1/settings", c, Some(json!({"values": {}})))).await;
    assert_eq!(s, 400);
}

//! End to end on the production stack: REST and telnet into the WAL, the
//! WAL flushed into a real Cassandra, queries back out.
//!
//! Set `KAIROX_TEST_CASSANDRA=host:9042` to run; skipped otherwise.

use kairox_api::router;
use kairox_integration_tests::post_json;
use kairox_storage::buffered::{BufferConfig, BufferedStore};
use kairox_storage_cassandra::{CassandraConfig, CassandraStore};
use kairox_wal::WalConfig;
use serde_json::json;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[tokio::test(flavor = "multi_thread")]
async fn rest_wal_cassandra_round_trip() {
    let Some(cp) = std::env::var("KAIROX_TEST_CASSANDRA").ok().filter(|s| !s.is_empty()) else {
        eprintln!("KAIROX_TEST_CASSANDRA not set; skipping");
        return;
    };
    let mut cfg = CassandraConfig::new(vec![cp]);
    let n = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos() % 1_000_000_000;
    cfg.keyspace = format!("kairox_test_e2e_{n}");
    let ks = cfg.keyspace.clone();
    let cass = Arc::new(CassandraStore::connect(cfg).await.expect("connect"));
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(BufferedStore::open(cass, BufferConfig::new(WalConfig::new(dir.path()))).unwrap());
    let app = router(store.clone());

    let body = json!([
        {"name": "e2e.cpu", "tags": {"host": "a", "dc": "x"}, "datapoints": [[1000, 1], [2000, 2], [61000, 10]]},
        {"name": "e2e.cpu", "tags": {"host": "b", "dc": "x"}, "datapoints": [[1000, 3], [2000, 4.5]]}
    ]);
    assert_eq!(post_json(&app, "/api/v1/datapoints", body).await.0, 204);
    store.flush(Duration::from_secs(30)).await.expect("flushed into cassandra");

    let (s, r) = post_json(
        &app,
        "/api/v1/datapoints/query",
        json!({"start_absolute": 0, "end_absolute": 100000, "metrics": [{"name": "e2e.cpu",
               "aggregators": [{"name": "sum", "sampling": {"value": 1, "unit": "minutes"}, "align_sampling": true, "align_start_time": true}]}]}),
    )
    .await;
    assert_eq!(s, 200, "{r}");
    assert_eq!(r["queries"][0]["sample_size"], 5);
    assert_eq!(r["queries"][0]["results"][0]["values"], json!([[0, 10.5], [60000, 10.0]]));

    let (_, r) = post_json(
        &app,
        "/api/v1/datapoints/query/tags",
        json!({"start_absolute": 0, "metrics": [{"name": "e2e.cpu", "tags": {"host": "b"}}]}),
    )
    .await;
    assert_eq!(r["queries"][0]["results"][0]["tags"], json!({"dc": ["x"], "host": ["b"]}));

    let st = store.stats();
    assert!(st.backend_ok && st.flushed_lsn == st.head_lsn, "{st:?}");

    if let Ok(s) = scylla::client::session_builder::SessionBuilder::new()
        .known_nodes(&store.inner().config().contact_points)
        .build()
        .await
    {
        let _ = s.query_unpaged(format!("DROP KEYSPACE IF EXISTS {ks}"), &[]).await;
    }
}

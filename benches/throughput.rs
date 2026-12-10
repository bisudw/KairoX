//! End-to-end throughput, printed as points per second.
//!
//! ```text
//! cargo bench -p kairox-benches --bench throughput
//! KAIROX_TEST_CASSANDRA=127.0.0.1:9042 cargo bench -p kairox-benches --bench throughput
//! ```
//!
//! 1. WAL: concurrent writers appending 1,000-point batches with fsync
//!    (group commit), the path every acknowledged write takes.
//! 2. Cassandra (when `KAIROX_TEST_CASSANDRA` is set): points written
//!    through the WAL and flushed into Cassandra, then a 1-hour query.

use kairox_core::{Point, Value, WriteBatch};
use kairox_storage::buffered::{BufferConfig, BufferedStore};
use kairox_storage::{PointStore, TagFilter};
use kairox_storage_cassandra::{CassandraConfig, CassandraStore};
use kairox_wal::{Wal, WalConfig, codec};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const BASE: i64 = 1_700_000_000_000;

fn batches(series: usize, per_series: usize, offset: usize) -> Vec<WriteBatch> {
    (0..series)
        .map(|s| WriteBatch {
            name: "bench.cpu".into(),
            tags: [("host".to_string(), format!("h{s}")), ("dc".to_string(), format!("dc{}", s % 4))].into(),
            points: (0..per_series)
                .map(|i| Point::new(BASE + ((offset + i) as i64) * 1000, Value::Double((offset + i) as f64)))
                .collect(),
        })
        .collect()
}

fn report(label: &str, points: usize, d: Duration) {
    println!(
        "{label:<52} {points:>10} points in {:>8.3}s = {:>12.0} points/s",
        d.as_secs_f64(),
        points as f64 / d.as_secs_f64()
    );
}

async fn wal_bench() {
    let dir = tempfile::tempdir().unwrap();
    let wal = Arc::new(Wal::open(WalConfig::new(dir.path())).unwrap());
    for writers in [1usize, 8, 32] {
        let per_writer = 200usize;
        let payload = codec::encode(&batches(10, 100, 0)); // 1,000 points
        let t = Instant::now();
        let mut tasks = Vec::new();
        for _ in 0..writers {
            let wal = wal.clone();
            let payload = payload.clone();
            tasks.push(tokio::spawn(async move {
                for _ in 0..per_writer {
                    wal.append(payload.clone()).await.unwrap();
                }
            }));
        }
        for t in tasks {
            t.await.unwrap();
        }
        report(
            &format!("wal append+fsync, {writers} writers x 1k-point batches"),
            writers * per_writer * 1000,
            t.elapsed(),
        );
    }
}

async fn cassandra_bench(cp: String) {
    let mut cfg = CassandraConfig::new(vec![cp.clone()]);
    let n = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos() % 1_000_000_000;
    cfg.keyspace = format!("kairox_bench_{n}");
    let ks = cfg.keyspace.clone();
    let cass = Arc::new(CassandraStore::connect(cfg).await.expect("connect"));

    // Direct backend writes: 1,000 series x 1,000 points.
    let (series, per) = (1000usize, 1000usize);
    let t = Instant::now();
    for chunk in 0..(per / 100) {
        cass.write(batches(series, 100, chunk * 100)).await.unwrap();
    }
    report("cassandra direct write (1k series x 1k points)", series * per, t.elapsed());

    // Through the WAL: acknowledged rate, then time until flushed.
    let dir = tempfile::tempdir().unwrap();
    let store = BufferedStore::open(cass.clone(), BufferConfig::new(WalConfig::new(dir.path()))).unwrap();
    let t = Instant::now();
    for chunk in 0..(per / 100) {
        store.write(batches(series, 100, per + chunk * 100)).await.unwrap();
    }
    let acked = t.elapsed();
    store.flush(Duration::from_secs(600)).await.unwrap();
    report("wal-buffered write, acknowledged", series * per, acked);
    report("wal-buffered write, flushed into cassandra", series * per, t.elapsed());

    let q = Instant::now();
    let got = cass.scan("bench.cpu", BASE, BASE + 3_600_000, &TagFilter::all().with("dc", &["dc1"])).await.unwrap();
    let pts: usize = got.iter().map(|s| s.points.len()).sum();
    println!(
        "{:<52} {} series, {pts} points in {:.3}s",
        "query 1h, dc=dc1 (250 series)",
        got.len(),
        q.elapsed().as_secs_f64()
    );

    if let Ok(s) = scylla::client::session_builder::SessionBuilder::new().known_node(&cp).build().await {
        let _ = s.query_unpaged(format!("DROP KEYSPACE IF EXISTS {ks}"), &[]).await;
    }
}

fn main() {
    // `cargo test --benches` passes --bench too; only run under `cargo bench`.
    if !std::env::args().any(|a| a == "--bench") {
        return;
    }
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        wal_bench().await;
        match std::env::var("KAIROX_TEST_CASSANDRA").ok().filter(|s| !s.is_empty()) {
            Some(cp) => cassandra_bench(cp).await,
            None => println!("KAIROX_TEST_CASSANDRA not set; skipping the cassandra benchmark"),
        }
    });
}

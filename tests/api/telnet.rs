//! Telnet listener over a real TCP socket.

use kairox_api::telnet::{TelnetStats, serve};
use kairox_storage::memory::MemoryStore;
use kairox_storage::{PointStore, TagFilter};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};

#[tokio::test]
async fn put_putm_version_and_bad_lines() {
    let store = Arc::new(MemoryStore::new());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let stats = Arc::new(TelnetStats::default());
    tokio::spawn(serve(listener, store.clone(), stats.clone(), std::future::pending()));

    let mut c = TcpStream::connect(addr).await.unwrap();
    let mut lines = String::new();
    for i in 0..5000 {
        lines.push_str(&format!("put tel.m {} {i} host=a\n", 1_700_000_000 + i));
    }
    lines.push_str("putm tel.m 1800000000123 1.5 host=b\r\n");
    lines.push_str("this is not a command\n");
    lines.push_str("put tel.m 1 2\n"); // no tags
    c.write_all(lines.as_bytes()).await.unwrap();
    c.write_all(b"version\n").await.unwrap();
    let mut r = BufReader::new(c);
    let mut v = String::new();
    tokio::time::timeout(Duration::from_secs(5), r.read_line(&mut v)).await.unwrap().unwrap();
    assert!(v.starts_with("KairoX "), "{v}");
    r.get_mut().write_all(b"exit\n").await.unwrap();

    let got = store.scan("tel.m", 0, i64::MAX, &TagFilter::all()).await.unwrap();
    assert_eq!(got.len(), 2);
    let a = got.iter().find(|s| s.tags["host"] == "a").unwrap();
    assert_eq!(a.points.len(), 5000);
    assert_eq!(a.points[0].0, 1_700_000_000_000, "put seconds became ms");
    let b = got.iter().find(|s| s.tags["host"] == "b").unwrap();
    assert_eq!(b.points, vec![(1_800_000_000_123, kairox_core::Value::Double(1.5))]);
    assert_eq!(stats.bad_lines.load(std::sync::atomic::Ordering::Relaxed), 2);
}

//! Telnet listener over a real TCP socket.

use kairox_api::telnet::{TelnetStats, serve};
use kairox_auth::{AccessMode, Permission, Security};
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
    let security = Arc::new(Security::in_memory(AccessMode::Passwordless));
    tokio::spawn(serve(listener, store.clone(), security, None, stats.clone(), std::future::pending()));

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

async fn read_line(c: TcpStream) -> String {
    let mut r = BufReader::new(c);
    let mut v = String::new();
    tokio::time::timeout(Duration::from_secs(5), r.read_line(&mut v)).await.unwrap().unwrap();
    v
}

#[tokio::test]
async fn auth_in_authenticated_mode() {
    let store = Arc::new(MemoryStore::new());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let stats = Arc::new(TelnetStats::default());
    let security = Arc::new(Security::in_memory(AccessMode::Authenticated));
    let (write_rec, write_key) = security.create_key("collector", Permission::Write).await.unwrap();
    let (_, read_key) = security.create_key("dash", Permission::Read).await.unwrap();
    tokio::spawn(serve(listener, store.clone(), security.clone(), None, stats.clone(), std::future::pending()));

    // No auth: closed, nothing written.
    let mut c = TcpStream::connect(addr).await.unwrap();
    c.write_all(b"put a.m 1700000000 1 h=a\n").await.unwrap();
    assert_eq!(read_line(c).await, "auth required\n");

    // A read-only key cannot write.
    let mut c = TcpStream::connect(addr).await.unwrap();
    c.write_all(format!("auth {read_key}\nput a.m 1700000000 1 h=a\n").as_bytes()).await.unwrap();
    assert_eq!(read_line(c).await, "auth failed\n");

    // A write key works.
    let mut c = TcpStream::connect(addr).await.unwrap();
    c.write_all(format!("auth {write_key}\nput a.m 1700000000 1 h=a\nversion\n").as_bytes()).await.unwrap();
    assert!(read_line(c).await.starts_with("KairoX "));
    let got = store.scan("a.m", 0, i64::MAX, &TagFilter::all()).await.unwrap();
    assert_eq!(got.len(), 1);
    assert_eq!(stats.auth_failures.load(std::sync::atomic::Ordering::Relaxed), 2);

    // Revoking the key ends connections that use it.
    let mut c = TcpStream::connect(addr).await.unwrap();
    c.write_all(format!("auth {write_key}\nversion\n").as_bytes()).await.unwrap();
    let mut r = BufReader::new(c);
    let mut v = String::new();
    tokio::time::timeout(Duration::from_secs(5), r.read_line(&mut v)).await.unwrap().unwrap();
    assert!(v.starts_with("KairoX "));
    assert!(security.revoke_key(&write_rec.id).await.unwrap());
    r.get_mut().write_all(b"put a.m 1700000001 1 h=b\n").await.unwrap();
    v.clear();
    tokio::time::timeout(Duration::from_secs(5), r.read_line(&mut v)).await.unwrap().unwrap();
    assert_eq!(v, "auth revoked\n");
    let got = store.scan("a.m", 0, i64::MAX, &TagFilter::all()).await.unwrap();
    assert_eq!(got.len(), 1, "nothing written after the revoke");
}

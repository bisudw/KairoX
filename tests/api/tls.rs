//! HTTPS and telnet over TLS with a throwaway self-signed certificate.

use kairox_api::telnet::{TelnetStats, serve};
use kairox_api::tls::{TlsAcceptor, provider, server_config};
use kairox_auth::{AccessMode, Security};
use kairox_storage::memory::MemoryStore;
use kairox_storage::{PointStore, TagFilter};
use rustls::pki_types::{CertificateDer, ServerName};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::TlsConnector;

struct Pki {
    _dir: tempfile::TempDir,
    cert: std::path::PathBuf,
    key: std::path::PathBuf,
    der: CertificateDer<'static>,
}

fn pki() -> Pki {
    // A CA, and a server certificate for localhost signed by it.
    let mut ca_params = rcgen::CertificateParams::new(Vec::<String>::new()).unwrap();
    ca_params.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
    let ca_key = rcgen::KeyPair::generate().unwrap();
    let ca = ca_params.self_signed(&ca_key).unwrap();
    let issuer = rcgen::Issuer::new(ca_params, ca_key);
    let leaf_key = rcgen::KeyPair::generate().unwrap();
    let leaf =
        rcgen::CertificateParams::new(vec!["localhost".to_string()]).unwrap().signed_by(&leaf_key, &issuer).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let cert = dir.path().join("server.pem");
    let key = dir.path().join("server.key");
    std::fs::write(&cert, leaf.pem()).unwrap();
    std::fs::write(&key, leaf_key.serialize_pem()).unwrap();
    Pki { der: ca.der().clone(), cert, key, _dir: dir }
}

fn connector(p: &Pki) -> TlsConnector {
    let mut roots = rustls::RootCertStore::empty();
    roots.add(p.der.clone()).unwrap();
    let cfg = rustls::ClientConfig::builder_with_provider(provider())
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_root_certificates(roots)
        .with_no_client_auth();
    TlsConnector::from(Arc::new(cfg))
}

#[tokio::test]
async fn telnet_over_tls() {
    let p = pki();
    let store = Arc::new(MemoryStore::new());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let acceptor = TlsAcceptor::from(server_config(&p.cert, &p.key, &[]).unwrap());
    let security = Arc::new(Security::in_memory(AccessMode::Passwordless));
    let stats = Arc::new(TelnetStats::default());
    tokio::spawn(serve(listener, store.clone(), security, Some(acceptor), stats, std::future::pending()));

    let tcp = TcpStream::connect(addr).await.unwrap();
    let mut s = connector(&p).connect(ServerName::try_from("localhost").unwrap(), tcp).await.unwrap();
    s.write_all(b"put tls.m 1700000000 1 h=a\nversion\n").await.unwrap();
    let mut buf = [0u8; 64];
    let n = tokio::time::timeout(Duration::from_secs(5), s.read(&mut buf)).await.unwrap().unwrap();
    assert!(String::from_utf8_lossy(&buf[..n]).starts_with("KairoX "));
    assert_eq!(store.scan("tls.m", 0, i64::MAX, &TagFilter::all()).await.unwrap().len(), 1);

    // A plain-text client gets nothing stored.
    let mut plain = TcpStream::connect(addr).await.unwrap();
    plain.write_all(b"put tls.plain 1700000000 1 h=a\n").await.unwrap();
    let _ = tokio::time::timeout(Duration::from_secs(5), plain.read(&mut buf)).await;
    assert!(store.scan("tls.plain", 0, i64::MAX, &TagFilter::all()).await.unwrap().is_empty());
}

#[tokio::test]
async fn https() {
    let p = pki();
    let cfg = server_config(&p.cert, &p.key, &[b"http/1.1"]).unwrap();
    let app = kairox_api::router(Arc::new(MemoryStore::new()));
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let addr = listener.local_addr().unwrap();
    let rustls = axum_server::tls_rustls::RustlsConfig::from_config(cfg);
    let server = axum_server::from_tcp_rustls(listener, rustls).unwrap();
    tokio::spawn(server.serve(app.into_make_service()));

    let tcp = TcpStream::connect(addr).await.unwrap();
    let mut s = connector(&p).connect(ServerName::try_from("localhost").unwrap(), tcp).await.unwrap();
    s.write_all(b"GET /api/v1/version HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n").await.unwrap();
    let mut out = Vec::new();
    tokio::time::timeout(Duration::from_secs(5), s.read_to_end(&mut out)).await.unwrap().ok();
    let text = String::from_utf8_lossy(&out);
    assert!(text.starts_with("HTTP/1.1 200"), "{text}");
    assert!(text.contains("KairoX"), "{text}");
}

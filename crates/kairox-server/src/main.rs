//! `kairox` server binary.
//!
//! ```text
//! kairox [--config /etc/kairox/kairox.toml]
//! ```
//! Environment: `KAIROX_CONFIG`, `KAIROX_LISTEN`, `KAIROX_TELNET_LISTEN`,
//! `KAIROX_DATA_DIR`, `KAIROX_CASSANDRA` (comma-separated contact points;
//! selects the Cassandra backend), `KAIROX_ACCESS_MODE`, `KAIROX_UI_DIR`,
//! `RUST_LOG`.
//!
//! Signals: SIGTERM / Ctrl-C shut down gracefully; SIGHUP reloads TLS
//! certificates.

mod config;

use config::{Backend, Config, TlsFiles};
use kairox_auth::{FileStore, SecretStore, Security};
use kairox_storage::buffered::{BufferConfig, BufferedStore};
use kairox_storage::memory::MemoryStore;
use kairox_storage_cassandra::CassandraStore;
use kairox_wal::WalConfig;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

/// Security records in `kairos_security.kv`, shared by all nodes.
struct CassandraSecrets(Arc<CassandraStore>);

#[async_trait::async_trait]
impl SecretStore for CassandraSecrets {
    async fn list(&self) -> kairox_core::Result<Vec<(String, String)>> {
        self.0.kv_list().await
    }
    async fn put(&self, key: &str, value: &str) -> kairox_core::Result<()> {
        self.0.kv_put(key, value).await
    }
    async fn delete(&self, key: &str) -> kairox_core::Result<()> {
        self.0.kv_delete(key).await
    }
}

fn tls_config(files: &TlsFiles, alpn: &[&[u8]]) -> Result<Arc<kairox_api::tls::ServerConfig>, String> {
    kairox_api::tls::server_config(&files.cert_file, &files.key_file, alpn)
}

const HTTP_ALPN: &[&[u8]] = &[b"h2", b"http/1.1"];

#[tokio::main]
async fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();

    let mut args = std::env::args().skip(1);
    let mut config_path: Option<PathBuf> = None;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--config" | "-c" => config_path = args.next().map(PathBuf::from),
            "--version" | "-V" => {
                println!("kairox {}", env!("CARGO_PKG_VERSION"));
                return ExitCode::SUCCESS;
            }
            "--help" | "-h" => {
                println!("usage: kairox [--config <path>]  (default {})", config::DEFAULT_CONFIG_PATH);
                return ExitCode::SUCCESS;
            }
            other => {
                eprintln!("unknown argument: {other}");
                return ExitCode::from(2);
            }
        }
    }

    let (cfg, path) = match Config::load(config_path.as_deref()) {
        Ok(c) => c,
        Err(e) => {
            tracing::error!("{e}");
            return ExitCode::FAILURE;
        }
    };
    tracing::info!(config = ?path, role = ?cfg.node.role, access_mode = ?cfg.security.access_mode, "starting kairox");
    kairox_api::tls::install_default_provider();

    let mut secrets: Arc<dyn SecretStore> = Arc::new(FileStore::new(cfg.node.data_dir.join("security.json")));
    let store: kairox_api::AppState = match cfg.storage.backend {
        Backend::Memory => match MemoryStore::open(&cfg.node.data_dir) {
            Ok(s) => Arc::new(s),
            Err(e) => {
                tracing::error!(data_dir = %cfg.node.data_dir.display(), "open memory store: {e}");
                return ExitCode::FAILURE;
            }
        },
        Backend::Cassandra => {
            let Some(ccfg) = cfg.storage.cassandra.clone() else {
                tracing::error!("storage.backend = \"cassandra\" needs a [storage.cassandra] section");
                return ExitCode::FAILURE;
            };
            if let Some(t) = &ccfg.tls
                && let Err(e) = t.client_config()
            {
                tracing::error!("{e}");
                return ExitCode::FAILURE;
            }
            let cassandra = Arc::new(CassandraStore::new(ccfg));
            secrets = Arc::new(CassandraSecrets(cassandra.clone()));
            // Connect now to report problems early; if Cassandra is down the
            // node still starts and buffers writes in the WAL.
            if let Err(e) = kairox_storage::MetaStore::health(cassandra.as_ref()).await {
                tracing::warn!(error = %e, "cassandra is not reachable yet; buffering writes in the wal");
            }
            let wal_dir = cfg.wal.dir.clone().unwrap_or_else(|| cfg.node.data_dir.join("wal"));
            let wal = WalConfig {
                dir: wal_dir.clone(),
                segment_bytes: cfg.wal.segment_bytes,
                max_bytes: cfg.wal.max_bytes,
                sync: cfg.wal.sync,
            };
            let mut bcfg = BufferConfig::new(wal);
            bcfg.replay_points_per_sec = cfg.wal.replay_points_per_sec;
            match BufferedStore::open(cassandra, bcfg) {
                Ok(s) => Arc::new(s),
                Err(e) => {
                    tracing::error!(wal_dir = %wal_dir.display(), "open write-ahead log: {e}");
                    return ExitCode::FAILURE;
                }
            }
        }
    };

    let security = Arc::new(Security::open(cfg.security.access_mode, secrets).await);

    let http_tls = match cfg.http.tls.as_ref().map(|f| tls_config(f, HTTP_ALPN)).transpose() {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("http tls: {e}");
            return ExitCode::FAILURE;
        }
    };
    let telnet_tls = match cfg.telnet.tls.as_ref().map(|f| tls_config(f, &[])).transpose() {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("telnet tls: {e}");
            return ExitCode::FAILURE;
        }
    };

    let (stop_tx, stop_rx) = tokio::sync::watch::channel(false);
    let wait_stop = |mut rx: tokio::sync::watch::Receiver<bool>| async move {
        let _ = rx.wait_for(|s| *s).await;
    };
    let telnet = if cfg.telnet.enabled {
        match tokio::net::TcpListener::bind(&cfg.telnet.listen).await {
            Ok(l) => {
                tracing::info!(listen = %cfg.telnet.listen, tls = telnet_tls.is_some(), "telnet listening");
                let stats = Arc::new(kairox_api::telnet::TelnetStats::default());
                let acceptor = telnet_tls.clone().map(kairox_api::tls::TlsAcceptor::from);
                Some(tokio::spawn(kairox_api::telnet::serve(
                    l,
                    store.clone(),
                    security.clone(),
                    acceptor,
                    stats,
                    wait_stop(stop_rx.clone()),
                )))
            }
            Err(e) => {
                tracing::error!(listen = %cfg.telnet.listen, "telnet bind: {e}");
                return ExitCode::FAILURE;
            }
        }
    } else {
        None
    };

    let listener = match tokio::net::TcpListener::bind(&cfg.http.listen).await {
        Ok(l) => l,
        Err(e) => {
            tracing::error!(listen = %cfg.http.listen, "bind: {e}");
            return ExitCode::FAILURE;
        }
    };
    if let Some(dir) = &cfg.http.ui_dir {
        tracing::info!(ui_dir = %dir.display(), "serving the web ui");
    }
    let app = kairox_api::router_with(
        store,
        kairox_api::ApiOptions { security, secure_cookie: http_tls.is_some(), ui_dir: cfg.http.ui_dir.clone() },
    );
    tracing::info!(
        listen = %cfg.http.listen,
        tls = http_tls.is_some(),
        data_dir = %cfg.node.data_dir.display(),
        "listening"
    );
    let result = match http_tls {
        None => axum::serve(listener, app)
            .with_graceful_shutdown(async move {
                shutdown_signal().await;
                let _ = stop_tx.send(true);
            })
            .await
            .map_err(|e| e.to_string()),
        Some(tls) => {
            let rustls = axum_server::tls_rustls::RustlsConfig::from_config(tls);
            let handle = axum_server::Handle::new();
            let h = handle.clone();
            tokio::spawn(async move {
                shutdown_signal().await;
                let _ = stop_tx.send(true);
                h.graceful_shutdown(Some(Duration::from_secs(30)));
            });
            spawn_cert_reload(cfg.http.tls.clone(), rustls.clone());
            serve_https(listener, rustls, handle, app).await
        }
    };
    if let Err(e) = result {
        tracing::error!("server: {e}");
        return ExitCode::FAILURE;
    }
    if let Some(t) = telnet {
        let _ = t.await;
    }
    ExitCode::SUCCESS
}

async fn serve_https(
    listener: tokio::net::TcpListener,
    rustls: axum_server::tls_rustls::RustlsConfig,
    handle: axum_server::Handle<std::net::SocketAddr>,
    app: axum::Router,
) -> Result<(), String> {
    let std = listener.into_std().map_err(|e| e.to_string())?;
    let server = axum_server::from_tcp_rustls(std, rustls).map_err(|e| e.to_string())?;
    server.handle(handle).serve(app.into_make_service()).await.map_err(|e| e.to_string())
}

/// Reload the HTTPS certificate on SIGHUP (after renewal).
fn spawn_cert_reload(files: Option<TlsFiles>, rustls: axum_server::tls_rustls::RustlsConfig) {
    #[cfg(unix)]
    tokio::spawn(async move {
        let Some(files) = files else { return };
        let Ok(mut hup) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::hangup()) else { return };
        while hup.recv().await.is_some() {
            match tls_config(&files, HTTP_ALPN) {
                Ok(c) => {
                    rustls.reload_from_config(c);
                    tracing::info!("https certificate reloaded");
                }
                Err(e) => tracing::error!("https certificate reload failed, keeping the old one: {e}"),
            }
        }
    });
    #[cfg(not(unix))]
    let _ = (files, rustls);
}

/// SIGTERM (systemd, Docker, Kubernetes) or Ctrl-C.
async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let term = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut s) => {
                s.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let term = std::future::pending::<()>();
    tokio::select! {
        _ = ctrl_c => {},
        _ = term => {},
    }
    tracing::info!("shutting down");
}

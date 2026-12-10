//! `kairox` server binary.
//!
//! ```text
//! kairox [--config /etc/kairox/kairox.toml]
//! ```
//! Environment: `KAIROX_CONFIG`, `KAIROX_LISTEN`, `KAIROX_TELNET_LISTEN`,
//! `KAIROX_DATA_DIR`, `KAIROX_CASSANDRA` (comma-separated contact points;
//! selects the Cassandra backend), `RUST_LOG`.

mod config;

use config::{Backend, Config};
use kairox_storage::buffered::{BufferConfig, BufferedStore};
use kairox_storage::memory::MemoryStore;
use kairox_storage_cassandra::CassandraStore;
use kairox_wal::WalConfig;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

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
            let cassandra = Arc::new(CassandraStore::new(ccfg));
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

    let (stop_tx, stop_rx) = tokio::sync::watch::channel(false);
    let wait_stop = |mut rx: tokio::sync::watch::Receiver<bool>| async move {
        let _ = rx.wait_for(|s| *s).await;
    };
    let telnet = if cfg.telnet.enabled {
        match tokio::net::TcpListener::bind(&cfg.telnet.listen).await {
            Ok(l) => {
                tracing::info!(listen = %cfg.telnet.listen, "telnet listening");
                let stats = Arc::new(kairox_api::telnet::TelnetStats::default());
                Some(tokio::spawn(kairox_api::telnet::serve(l, store.clone(), stats, wait_stop(stop_rx.clone()))))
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
    tracing::info!(listen = %cfg.http.listen, data_dir = %cfg.node.data_dir.display(), "listening");
    let server = axum::serve(listener, kairox_api::router(store)).with_graceful_shutdown(async move {
        shutdown_signal().await;
        let _ = stop_tx.send(true);
    });
    if let Err(e) = server.await {
        tracing::error!("server: {e}");
        return ExitCode::FAILURE;
    }
    if let Some(t) = telnet {
        let _ = t.await;
    }
    ExitCode::SUCCESS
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

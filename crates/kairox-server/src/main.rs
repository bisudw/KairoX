//! `kairox` server binary.
//!
//! ```text
//! kairox [--config /etc/kairox/kairox.toml]
//! ```
//! Environment: `KAIROX_CONFIG`, `KAIROX_LISTEN`, `KAIROX_DATA_DIR`, `RUST_LOG`.

mod config;

use config::{Backend, Config};
use kairox_storage::memory::MemoryStore;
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
            tracing::error!("the cassandra backend is not implemented yet (phase 1)");
            return ExitCode::FAILURE;
        }
    };

    let listener = match tokio::net::TcpListener::bind(&cfg.http.listen).await {
        Ok(l) => l,
        Err(e) => {
            tracing::error!(listen = %cfg.http.listen, "bind: {e}");
            return ExitCode::FAILURE;
        }
    };
    tracing::info!(listen = %cfg.http.listen, data_dir = %cfg.node.data_dir.display(), "listening");
    let server = axum::serve(listener, kairox_api::router(store)).with_graceful_shutdown(shutdown_signal());
    if let Err(e) = server.await {
        tracing::error!("server: {e}");
        return ExitCode::FAILURE;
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

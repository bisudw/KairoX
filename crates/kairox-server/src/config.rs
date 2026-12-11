//! Node configuration.
//!
//! Precedence, lowest to highest: built-in defaults, the TOML file, then
//! environment variables. The file is `--config <path>`, else `$KAIROX_CONFIG`,
//! else `/etc/kairox/kairox.toml` if it exists (Linux-first, ADR 0008).

use kairox_auth::AccessMode;
use kairox_cluster::NodeRole;
use kairox_storage_cassandra::CassandraConfig;
use kairox_wal::SyncMode;
use serde::Deserialize;
use std::path::{Path, PathBuf};

pub const DEFAULT_CONFIG_PATH: &str = "/etc/kairox/kairox.toml";
pub const DEFAULT_UI_DIR: &str = "/usr/share/kairox/ui";

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub node: NodeConfig,
    pub http: HttpConfig,
    pub storage: StorageConfig,
    pub wal: WalSettings,
    pub security: SecurityConfig,
    pub jobs: JobsSettings,
    pub connectors: ConnectorSettings,
}

/// gRPC endpoint for connectors (OPC UA, MQTT, ...; ADR 0004).
#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ConnectorSettings {
    /// Serve the connector API. Default false.
    pub enabled: bool,
    /// Address of the gRPC listener. Default `127.0.0.1:8090` (this host
    /// only); use `0.0.0.0:8090` for connectors on other machines.
    pub listen: String,
    /// gRPC over TLS when set (PEM files, like `[http] tls`).
    pub tls: Option<TlsFiles>,
    /// Most points in one write batch. Default 50000.
    pub max_batch_points: u32,
}

impl Default for ConnectorSettings {
    fn default() -> Self {
        ConnectorSettings {
            enabled: false,
            listen: "127.0.0.1:8090".into(),
            tls: None,
            max_batch_points: kairox_api::connector::DEFAULT_MAX_BATCH_POINTS,
        }
    }
}

/// Background jobs: export, import, configuration backup.
#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct JobsSettings {
    /// Job files (exports, uploads, backups). Default `<data_dir>/jobs`.
    /// Use a shared volume when several nodes serve the UI.
    pub dir: Option<PathBuf>,
    /// Jobs running at once. Default 1.
    pub max_concurrent: usize,
    /// Points per second each job may read or write (0 = no limit).
    /// Default 500000.
    pub points_per_sec: u64,
    /// Days finished jobs and their files are kept. Default 7.
    pub retention_days: u64,
    /// Start scheduled jobs on this node. Default true; with several
    /// nodes, set it on one only.
    pub run_schedules: bool,
    /// Run roll-up tasks on this node. Default true; with several nodes,
    /// set it on one only.
    pub run_rollups: bool,
    /// Keep finished job files in object storage: `s3://bucket/folder`,
    /// `az://container/folder`, `gs://bucket/folder` or a directory.
    /// Default: none (files stay under `dir`). `$KAIROX_JOBS_STORAGE`.
    pub storage: Option<String>,
    /// Settings and credentials for `storage`, e.g. `region`, `endpoint`,
    /// `access_key_id`, `secret_access_key`, `account_name`, `account_key`.
    /// Without them the provider's environment variables are used.
    pub storage_options: std::collections::BTreeMap<String, String>,
}

impl Default for JobsSettings {
    fn default() -> Self {
        JobsSettings {
            dir: None,
            max_concurrent: 1,
            points_per_sec: 500_000,
            retention_days: 7,
            run_schedules: true,
            run_rollups: true,
            storage: None,
            storage_options: Default::default(),
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct NodeConfig {
    pub role: NodeRole,
    /// WAL and local state. Default `/var/lib/kairox`.
    pub data_dir: PathBuf,
}

#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct HttpConfig {
    pub listen: String,
    /// HTTPS when set.
    pub tls: Option<TlsFiles>,
    /// Built web UI. Default `/usr/share/kairox/ui` when it exists.
    pub ui_dir: Option<PathBuf>,
    /// Separate listener for the web UI and the login, password and API key
    /// endpoints (e.g. `127.0.0.1:8081`). When set, `listen` serves only the
    /// data API and `/metrics`, so the admin side can be firewalled off.
    pub admin_listen: Option<String>,
    /// Queries running at once; more wait for a slot. Default 2 × CPUs.
    pub max_concurrent_queries: Option<usize>,
    /// Seconds a query waits for a slot before it gets 503. Default 10.
    pub query_queue_timeout_secs: u64,
    /// Warn when written points are this many seconds ahead of the server
    /// clock. Default 300.
    pub max_clock_drift_secs: u64,
    /// Points the query cache (`cache_time`) holds in all. Default
    /// 2,000,000 (about 50 MB); 0 turns the cache off.
    pub query_cache_points: usize,
}

/// PEM certificate chain and private key. Reloaded on SIGHUP.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TlsFiles {
    pub cert_file: PathBuf,
    pub key_file: PathBuf,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct StorageConfig {
    pub backend: Backend,
    pub cassandra: Option<CassandraConfig>,
}

/// Write-ahead log in front of the Cassandra backend.
#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct WalSettings {
    /// Default `<data_dir>/wal`. Must be a local disk.
    pub dir: Option<PathBuf>,
    /// Disk budget; writes get 503 when it is used up. Default 10 GiB.
    pub max_bytes: u64,
    /// Segment size. Default 64 MiB.
    pub segment_bytes: u64,
    /// `fsync` (default) or `os`.
    pub sync: SyncMode,
    /// Cap on points/s replayed into Cassandra (0 = no cap).
    pub replay_points_per_sec: u64,
}

impl Default for WalSettings {
    fn default() -> Self {
        WalSettings {
            dir: None,
            max_bytes: 10 << 30,
            segment_bytes: 64 << 20,
            sync: SyncMode::Fsync,
            replay_points_per_sec: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Backend {
    /// In-memory with a local WAL. Development and demos only.
    #[default]
    Memory,
    /// Cassandra 5.0.7+, with the write-ahead log in front.
    Cassandra,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SecurityConfig {
    pub access_mode: AccessMode,
}

impl Default for NodeConfig {
    fn default() -> Self {
        NodeConfig { role: NodeRole::All, data_dir: PathBuf::from("/var/lib/kairox") }
    }
}

impl Default for HttpConfig {
    fn default() -> Self {
        HttpConfig {
            listen: "0.0.0.0:8080".into(),
            tls: None,
            ui_dir: None,
            admin_listen: None,
            max_concurrent_queries: None,
            query_queue_timeout_secs: 10,
            max_clock_drift_secs: 300,
            query_cache_points: kairox_api::DEFAULT_QUERY_CACHE_POINTS,
        }
    }
}

impl Config {
    /// Load from `explicit` path (must exist), else `$KAIROX_CONFIG`, else
    /// the default path if present; then apply env overrides.
    pub fn load(explicit: Option<&Path>) -> Result<(Self, Option<PathBuf>), String> {
        let path = explicit
            .map(Path::to_path_buf)
            .or_else(|| std::env::var_os("KAIROX_CONFIG").map(PathBuf::from))
            .or_else(|| Some(PathBuf::from(DEFAULT_CONFIG_PATH)).filter(|p| p.exists()));
        let mut cfg = match &path {
            Some(p) => {
                let text = std::fs::read_to_string(p).map_err(|e| format!("read {}: {e}", p.display()))?;
                toml::from_str(&text).map_err(|e| format!("parse {}: {e}", p.display()))?
            }
            None => Config::default(),
        };
        if let Ok(v) = std::env::var("KAIROX_ADMIN_LISTEN") {
            cfg.http.admin_listen = Some(v).filter(|v| !v.is_empty());
        }
        if let Ok(v) = std::env::var("KAIROX_CASSANDRA") {
            let cps: Vec<String> = v.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
            match cfg.storage.cassandra.as_mut() {
                Some(c) => c.contact_points = cps,
                None => cfg.storage.cassandra = Some(CassandraConfig::new(cps)),
            }
            cfg.storage.backend = Backend::Cassandra;
        }
        if let Ok(v) = std::env::var("KAIROX_JOBS_STORAGE") {
            cfg.jobs.storage = Some(v).filter(|v| !v.trim().is_empty());
        }
        if let Ok(v) = std::env::var("KAIROX_CONNECTORS_LISTEN") {
            cfg.connectors.enabled = !v.is_empty();
            if !v.is_empty() {
                cfg.connectors.listen = v;
            }
        }
        if let Ok(v) = std::env::var("KAIROX_LISTEN") {
            cfg.http.listen = v;
        }
        if let Some(v) = std::env::var_os("KAIROX_DATA_DIR") {
            cfg.node.data_dir = PathBuf::from(v);
        }
        if let Some(v) = std::env::var_os("KAIROX_UI_DIR") {
            cfg.http.ui_dir = Some(PathBuf::from(v));
        }
        if let Ok(v) = std::env::var("KAIROX_ACCESS_MODE") {
            cfg.security.access_mode = toml::Value::String(v.clone())
                .try_into()
                .map_err(|_| format!("KAIROX_ACCESS_MODE: unknown mode '{v}'"))?;
        }
        if cfg.http.ui_dir.is_none() {
            let default = PathBuf::from(DEFAULT_UI_DIR);
            cfg.http.ui_dir = Some(default).filter(|d| d.join("index.html").exists());
        }
        Ok((cfg, path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn example_config_parses() {
        let text = include_str!("../../../deploy/config/kairox.toml");
        let cfg: Config = toml::from_str(text).expect("deploy/config/kairox.toml must parse");
        assert_eq!(cfg.node.data_dir, PathBuf::from("/var/lib/kairox"));
        assert!(cfg.http.admin_listen.is_none());
        assert_eq!(cfg.wal.max_bytes, 10 << 30);
    }

    #[test]
    fn cassandra_section_parses() {
        let cfg: Config = toml::from_str(
            r#"
            [storage]
            backend = "cassandra"
            [storage.cassandra]
            contact_points = ["c1:9042"]
            replication = { dc_write = 3 }
            [wal]
            max_bytes = 1000
            sync = "os"
            "#,
        )
        .unwrap();
        assert_eq!(cfg.storage.backend, Backend::Cassandra);
        let c = cfg.storage.cassandra.unwrap();
        assert_eq!(c.replication.get("dc_write"), Some(&3));
        assert_eq!(cfg.wal.sync, SyncMode::Os);
    }

    #[test]
    fn tls_sections_parse() {
        let cfg: Config = toml::from_str(
            r#"
            [http]
            listen = "0.0.0.0:8443"
            tls = { cert_file = "/etc/kairox/tls/server.pem", key_file = "/etc/kairox/tls/server.key" }
            admin_listen = "127.0.0.1:8081"
            max_concurrent_queries = 4
            [security]
            access_mode = "authenticated"
            [storage.cassandra]
            contact_points = ["c1:9042"]
            tls = { ca_file = "/etc/kairox/tls/ca.pem", verify_hostname = false }
            "#,
        )
        .unwrap();
        assert!(cfg.http.tls.is_some());
        assert_eq!(cfg.http.admin_listen.as_deref(), Some("127.0.0.1:8081"));
        assert_eq!(cfg.http.max_concurrent_queries, Some(4));
        // Telnet was removed: an old [telnet] section is an error, not silently ignored.
        assert!(toml::from_str::<Config>("[telnet]\nlisten = \"0.0.0.0:4242\"").is_err());
        assert_eq!(cfg.security.access_mode, AccessMode::Authenticated);
        assert!(!cfg.storage.cassandra.unwrap().tls.unwrap().verify_hostname);
    }

    #[test]
    fn jobs_section() {
        let d = Config::default();
        assert!(d.jobs.dir.is_none());
        assert_eq!((d.jobs.max_concurrent, d.jobs.points_per_sec, d.jobs.retention_days), (1, 500_000, 7));
        assert!(d.jobs.run_schedules && d.jobs.run_rollups);
        let cfg: Config = toml::from_str(
            r#"
            [jobs]
            dir = "/mnt/shared/jobs"
            max_concurrent = 2
            points_per_sec = 0
            retention_days = 30
            run_schedules = false
            run_rollups = false
            "#,
        )
        .unwrap();
        assert_eq!(cfg.jobs.dir, Some(PathBuf::from("/mnt/shared/jobs")));
        assert_eq!((cfg.jobs.max_concurrent, cfg.jobs.points_per_sec, cfg.jobs.retention_days), (2, 0, 30));
        assert!(!cfg.jobs.run_schedules && !cfg.jobs.run_rollups);
        assert!(cfg.jobs.storage.is_none() && cfg.jobs.storage_options.is_empty());
        let cfg: Config = toml::from_str(
            r#"
            [jobs]
            storage = "s3://plant-data/kairox"
            [jobs.storage_options]
            region = "eu-west-1"
            "#,
        )
        .unwrap();
        assert_eq!(cfg.jobs.storage.as_deref(), Some("s3://plant-data/kairox"));
        assert_eq!(cfg.jobs.storage_options["region"], "eu-west-1");
        assert!(toml::from_str::<Config>("[jobs]\nschedule = true").is_err(), "unknown keys rejected");
    }

    #[test]
    fn connectors_section() {
        let d = Config::default();
        assert!(!d.connectors.enabled, "off by default");
        assert_eq!(d.connectors.listen, "127.0.0.1:8090");
        assert_eq!(d.connectors.max_batch_points, 50_000);
        let cfg: Config = toml::from_str(
            r#"
            [connectors]
            enabled = true
            listen = "0.0.0.0:8090"
            tls = { cert_file = "/etc/kairox/tls/server.pem", key_file = "/etc/kairox/tls/server.key" }
            max_batch_points = 1000
            "#,
        )
        .unwrap();
        assert!(cfg.connectors.enabled && cfg.connectors.tls.is_some());
        assert_eq!((cfg.connectors.listen.as_str(), cfg.connectors.max_batch_points), ("0.0.0.0:8090", 1000));
    }
}

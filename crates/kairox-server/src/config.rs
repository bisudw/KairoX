//! Node configuration.
//!
//! Precedence, lowest to highest: built-in defaults, the TOML file, then
//! environment variables. The file is `--config <path>`, else `$KAIROX_CONFIG`,
//! else `/etc/kairox/kairox.toml` if it exists (Linux-first, ADR 0008).

use kairox_auth::AccessMode;
use kairox_cluster::NodeRole;
use kairox_storage_cassandra::CassandraConfig;
use serde::Deserialize;
use std::path::{Path, PathBuf};

pub const DEFAULT_CONFIG_PATH: &str = "/etc/kairox/kairox.toml";

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub node: NodeConfig,
    pub http: HttpConfig,
    pub storage: StorageConfig,
    pub security: SecurityConfig,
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
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct StorageConfig {
    pub backend: Backend,
    #[allow(dead_code)] // read once the Cassandra backend lands (phase 1)
    pub cassandra: Option<CassandraConfig>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Backend {
    /// In-memory with a local WAL. Development and demos only.
    #[default]
    Memory,
    /// Cassandra 5.0.7+ (phase 1).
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
        HttpConfig { listen: "0.0.0.0:8080".into() }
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
        if let Ok(v) = std::env::var("KAIROX_LISTEN") {
            cfg.http.listen = v;
        }
        if let Some(v) = std::env::var_os("KAIROX_DATA_DIR") {
            cfg.node.data_dir = PathBuf::from(v);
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
    }
}

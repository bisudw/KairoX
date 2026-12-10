//! Cassandra backend (phase 1, not implemented yet).
//!
//! Target: Apache Cassandra 5.0.7 or later (5.0.7 fixes CVE-2026-27314).
//! Proposed schema (docs/architecture.md, "Cassandra schema"):
//!
//! | Table          | Primary key                                    | Holds                                   |
//! |----------------|------------------------------------------------|-----------------------------------------|
//! | `series`       | `((metric, shard), series_id)`                 | tag map of each series, shard 0..63     |
//! | `tag_index`    | `((metric, tag_key, tag_value, day), series_id)` | series carrying a tag pair on a day   |
//! | `points`       | `((series_id, day), block_start)`              | Gorilla-compressed block + count/min/max/sum |
//! | `metric_names` | `((bucket), name)`                             | metric name list for the UI             |
//!
//! Writes go to datacenter `dc_write` at `LOCAL_QUORUM`; reads come from
//! `dc_read`. Security data lives in its own keyspace, `kairos_security`.

use serde::Deserialize;

/// Connection settings, read from `[storage.cassandra]` in kairox.toml.
#[derive(Debug, Clone, Deserialize)]
pub struct CassandraConfig {
    /// Contact points, e.g. `["cass-1:9042", "cass-2:9042"]`.
    pub contact_points: Vec<String>,
    /// Data keyspace. Default `kairox`.
    #[serde(default = "default_keyspace")]
    pub keyspace: String,
    /// Datacenter used for writes. Default `dc_write`.
    #[serde(default = "default_write_dc")]
    pub write_datacenter: String,
    /// Datacenter used for reads. Default `dc_read`.
    #[serde(default = "default_read_dc")]
    pub read_datacenter: String,
}

fn default_keyspace() -> String {
    "kairox".into()
}
fn default_write_dc() -> String {
    "dc_write".into()
}
fn default_read_dc() -> String {
    "dc_read".into()
}

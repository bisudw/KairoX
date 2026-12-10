//! Connector SDK (phase 2; ADR 0004).
//!
//! Protocol support beyond REST and telnet (OPC UA, MQTT / Sparkplug B,
//! OTLP, Modbus, ...) ships as separate connectors with their own release
//! cycle. A connector is a separate process that talks to a KairoX node over
//! a versioned gRPC API (`proto/kairox/connector/v1/connector.proto`, to be
//! added with `tonic`), authenticates with an API key and is limited by the
//! ACL like any app. Connectors reuse `kairox-wal` for store-and-forward.

use kairox_core::{Quality, Tags, Timestamp, Value};
use serde::{Deserialize, Serialize};

/// Version of the connector API this SDK speaks.
pub const API_VERSION: &str = "v1";

/// One value as a connector delivers it: with quality and both timestamps.
#[derive(Debug, Clone, PartialEq)]
pub struct Sample {
    pub metric: String,
    pub tags: Tags,
    /// Device (source) time.
    pub source_time: Timestamp,
    /// Arrival time at the connector; `None` means "use the node's clock".
    pub server_time: Option<Timestamp>,
    pub value: Value,
    pub quality: Quality,
}

/// Health a connector reports to the node, shown on the Connectors page.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Health {
    pub healthy: bool,
    pub message: String,
    pub samples_per_second: f64,
}

/// Implemented by a connector. The SDK runtime drives it and ships samples
/// to the node.
pub trait Connector: Send {
    /// Stable name, e.g. `opcua`.
    fn name(&self) -> &str;
    /// JSON schema (as JSON text) of the connector's settings, rendered as a
    /// form on the UI's Connectors page.
    fn settings_schema(&self) -> String;
    fn health(&self) -> Health;
}

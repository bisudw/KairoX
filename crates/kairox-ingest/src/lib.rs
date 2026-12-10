//! Ingest parsers. Network listeners live in `kairox-api`; this crate only
//! turns bytes into [`kairox_core::WriteBatch`]es so parsers can be fuzzed
//! and benchmarked on their own.
//!
//! Graphite is intentionally not supported (ADR 0003). Plant protocols
//! (OPC UA, MQTT, ...) arrive through connectors (ADR 0004).

pub mod json;
pub mod telnet;

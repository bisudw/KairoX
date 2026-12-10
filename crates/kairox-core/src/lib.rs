//! Core data model shared by every KairoX crate.
//!
//! Nothing in here knows about HTTP, Cassandra or the network. Keep it small
//! and dependency-light so every other crate can depend on it.

pub mod time;

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub use time::{RelTime, TimeUnit};

/// A series' tags. Sorted so a tag set has one canonical form and can be a map key.
pub type Tags = BTreeMap<String, String>;

/// Milliseconds since the Unix epoch, as in KairosDB.
pub type Timestamp = i64;

/// A data point value.
///
/// Phase 1 keeps KairosDB's numeric types. Strings, booleans and states
/// (historian feature, phase 2) will be added here.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Value {
    Long(i64),
    Double(f64),
}

impl Value {
    pub fn as_f64(self) -> f64 {
        match self {
            Value::Long(v) => v as f64,
            Value::Double(v) => v,
        }
    }
}

/// Data quality of a value, following OPC UA status code severity.
///
/// Stored with every value from phase 1 (storage format); surfaced in the UI
/// in phase 2. Not yet persisted by the prototype memory store.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Quality {
    #[default]
    Good,
    Uncertain,
    Bad,
}

/// One point of one series.
pub type Point = (Timestamp, Value);

/// Points for one series (metric name + full tag set), as accepted by ingest.
#[derive(Debug, Clone, PartialEq)]
pub struct WriteBatch {
    pub name: String,
    pub tags: Tags,
    pub points: Vec<Point>,
}

/// Errors shared across crates.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("storage error: {0}")]
    Storage(String),
    #[error("storage unavailable: {0}")]
    Unavailable(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

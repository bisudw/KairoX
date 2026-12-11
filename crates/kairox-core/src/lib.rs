//! Core data model shared by every KairoX crate.
//!
//! Nothing in here knows about HTTP, Cassandra or the network. Keep it small
//! and dependency-light so every other crate can depend on it.

pub mod settings;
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
/// Stored with every value. Ordered from best to worst, so `max` of a set
/// of qualities is the worst one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Quality {
    #[default]
    Good,
    Uncertain,
    Bad,
}

impl Quality {
    /// Two-bit code used by the storage formats (0 good, 1 uncertain, 2 bad).
    pub fn code(self) -> u8 {
        match self {
            Quality::Good => 0,
            Quality::Uncertain => 1,
            Quality::Bad => 2,
        }
    }

    pub fn from_code(c: u8) -> Option<Quality> {
        match c {
            0 => Some(Quality::Good),
            1 => Some(Quality::Uncertain),
            2 => Some(Quality::Bad),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Quality::Good => "good",
            Quality::Uncertain => "uncertain",
            Quality::Bad => "bad",
        }
    }
}

/// One point of one series.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub ts: Timestamp,
    pub value: Value,
    pub quality: Quality,
}

impl Point {
    /// A point with good quality.
    pub fn new(ts: Timestamp, value: Value) -> Point {
        Point { ts, value, quality: Quality::Good }
    }

    pub fn with_quality(ts: Timestamp, value: Value, quality: Quality) -> Point {
        Point { ts, value, quality }
    }
}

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

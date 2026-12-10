//! Storage translation layer.
//!
//! Every read and write in KairoX goes through these traits, so Cassandra is
//! one implementation and Postgres can be added later without touching
//! ingest, query or UI code (ADR 0002).
//!
//! | Trait         | Responsibility                                                     |
//! |---------------|--------------------------------------------------------------------|
//! | [`SeriesIndex`] | metric + tags to series, tag filter lookup, metric/tag names     |
//! | [`PointStore`]  | write points, read a series over a time range, delete, TTL       |
//! | [`MetaStore`]   | rollups, metadata, cluster membership fallback, retention, health|
//!
//! A backend is done when it passes [`conformance`] (run it from the
//! backend's own tests).

pub mod conformance;
pub mod memory;

use async_trait::async_trait;
use kairox_core::{Point, Result, Tags, Timestamp, WriteBatch};

/// A tag filter: `true` if a series with these tags should be read.
pub type TagFilter<'a> = &'a (dyn Fn(&Tags) -> bool + Send + Sync);

/// Points of one series returned by a scan, sorted by timestamp.
#[derive(Debug, Clone, PartialEq)]
pub struct SeriesData {
    pub tags: Tags,
    pub points: Vec<Point>,
}

#[async_trait]
pub trait SeriesIndex: Send + Sync {
    /// All metric names, sorted.
    async fn metric_names(&self) -> Result<Vec<String>>;
}

#[async_trait]
pub trait PointStore: Send + Sync {
    /// Durably write batches. Same series + same timestamp overwrites.
    async fn write(&self, batches: Vec<WriteBatch>) -> Result<()>;

    /// Every series of `metric` whose tags pass `filter`, restricted to
    /// `[start, end]` inclusive.
    async fn scan(
        &self,
        metric: &str,
        start: Timestamp,
        end: Timestamp,
        filter: TagFilter<'_>,
    ) -> Result<Vec<SeriesData>>;
}

#[async_trait]
pub trait MetaStore: Send + Sync {
    /// `Ok` when the backend can serve reads and writes.
    async fn health(&self) -> Result<()>;
}

/// Everything a KairoX node needs from a backend.
pub trait Storage: SeriesIndex + PointStore + MetaStore {}
impl<T: SeriesIndex + PointStore + MetaStore> Storage for T {}

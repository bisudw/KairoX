//! In-memory backend with an optional write-ahead log, from the kairos-rs
//! prototype. Used for tests, development and single-node demos.
//! All data must fit in RAM; no compaction or retention.

use crate::{MetaStore, PointStore, SeriesData, SeriesIndex, TagFilter};
use async_trait::async_trait;
use kairox_core::{Point, Result, Tags, Timestamp, Value, WriteBatch};
use kairox_wal::Wal;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::RwLock;

#[derive(Serialize, Deserialize)]
struct WalRecord {
    n: String,
    t: Tags,
    p: Vec<(i64, Value)>,
}

#[derive(Default)]
struct Index {
    /// metric -> tag set -> timestamp -> value
    metrics: HashMap<String, BTreeMap<Tags, BTreeMap<Timestamp, Value>>>,
}

impl Index {
    fn apply(&mut self, name: String, tags: Tags, points: Vec<Point>) {
        let s = self.metrics.entry(name).or_default().entry(tags).or_default();
        s.extend(points);
    }
}

pub struct MemoryStore {
    index: RwLock<Index>,
    wal: Option<Wal>,
}

impl MemoryStore {
    /// No persistence at all.
    pub fn new() -> Self {
        MemoryStore { index: RwLock::new(Index::default()), wal: None }
    }

    /// Persist to `dir/datapoints.wal`, replaying it on open.
    pub fn open(dir: &Path) -> Result<Self> {
        let (wal, records) = Wal::open::<WalRecord>(&dir.join("datapoints.wal"))?;
        let mut index = Index::default();
        for r in records {
            index.apply(r.n, r.t, r.p);
        }
        Ok(MemoryStore { index: RwLock::new(index), wal: Some(wal) })
    }
}

impl Default for MemoryStore {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl SeriesIndex for MemoryStore {
    async fn metric_names(&self) -> Result<Vec<String>> {
        let idx = self.index.read().unwrap_or_else(|e| e.into_inner());
        let mut v: Vec<String> = idx.metrics.keys().cloned().collect();
        v.sort();
        Ok(v)
    }
}

#[async_trait]
impl PointStore for MemoryStore {
    async fn write(&self, batches: Vec<WriteBatch>) -> Result<()> {
        if let Some(wal) = &self.wal {
            let recs: Vec<WalRecord> = batches
                .iter()
                .map(|b| WalRecord { n: b.name.clone(), t: b.tags.clone(), p: b.points.clone() })
                .collect();
            // TODO(phase 1): run blocking IO off the async runtime.
            wal.append(&recs)?;
        }
        let mut idx = self.index.write().unwrap_or_else(|e| e.into_inner());
        for b in batches {
            idx.apply(b.name, b.tags, b.points);
        }
        Ok(())
    }

    async fn scan(
        &self,
        metric: &str,
        start: Timestamp,
        end: Timestamp,
        filter: TagFilter<'_>,
    ) -> Result<Vec<SeriesData>> {
        let idx = self.index.read().unwrap_or_else(|e| e.into_inner());
        let Some(series) = idx.metrics.get(metric) else { return Ok(Vec::new()) };
        if start > end {
            return Ok(Vec::new());
        }
        Ok(series
            .iter()
            .filter(|(tags, _)| filter(tags))
            .map(|(tags, pts)| SeriesData {
                tags: tags.clone(),
                points: pts.range(start..=end).map(|(t, v)| (*t, *v)).collect(),
            })
            .collect())
    }
}

#[async_trait]
impl MetaStore for MemoryStore {
    async fn health(&self) -> Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn conformance_in_memory() {
        crate::conformance::run_all(&MemoryStore::new()).await;
    }

    #[tokio::test]
    async fn survives_reopen() {
        let dir = tempfile::tempdir().unwrap();
        {
            let s = MemoryStore::open(dir.path()).unwrap();
            crate::conformance::run_all(&s).await;
        }
        let s = MemoryStore::open(dir.path()).unwrap();
        assert!(s.metric_names().await.unwrap().contains(&"conf.cpu".to_string()));
    }
}

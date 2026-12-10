//! In-memory backend, optionally persisted with the write-ahead log.
//! Used for tests, development and single-node demos. All data must fit in
//! RAM; there is no compaction or retention.

use crate::{MetaStore, PointStore, SeriesData, SeriesIndex, TagFilter};
use async_trait::async_trait;
use kairox_core::{Point, Quality, Result, Tags, Timestamp, Value, WriteBatch};
use kairox_wal::{Wal, WalConfig, codec};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::sync::RwLock;

/// One series: timestamp -> (value, quality).
type Series = BTreeMap<Timestamp, (Value, Quality)>;

#[derive(Default)]
struct Index {
    /// metric -> tag set -> series
    metrics: HashMap<String, BTreeMap<Tags, Series>>,
    tag_names: BTreeSet<String>,
    tag_values: BTreeSet<String>,
}

impl Index {
    fn apply(&mut self, name: String, tags: Tags, points: Vec<Point>) {
        for (k, v) in &tags {
            if !self.tag_names.contains(k) {
                self.tag_names.insert(k.clone());
            }
            if !self.tag_values.contains(v) {
                self.tag_values.insert(v.clone());
            }
        }
        self.metrics
            .entry(name)
            .or_default()
            .entry(tags)
            .or_default()
            .extend(points.into_iter().map(|p| (p.ts, (p.value, p.quality))));
    }
}

pub struct MemoryStore {
    index: RwLock<Index>,
    /// Persistence: every write and delete is logged and replayed on open.
    /// The log is never truncated.
    wal: Option<Wal>,
}

/// WAL record kinds of the memory store (first payload byte).
const REC_WRITE: u8 = 0;
const REC_DELETE_RANGE: u8 = 1;
const REC_DELETE_METRIC: u8 = 2;

impl MemoryStore {
    /// No persistence at all.
    pub fn new() -> Self {
        MemoryStore { index: RwLock::new(Index::default()), wal: None }
    }

    /// Persist to `dir/memory-wal/`, replaying it on open.
    pub fn open(dir: &Path) -> Result<Self> {
        let wal = Wal::open(WalConfig { max_bytes: u64::MAX, ..WalConfig::new(dir.join("memory-wal")) })?;
        let store = MemoryStore { index: RwLock::new(Index::default()), wal: None };
        let mut reader = wal.reader(1);
        loop {
            let recs = reader.read(64 << 20)?;
            if recs.is_empty() {
                break;
            }
            for (lsn, rec) in recs {
                if let Err(e) = store.replay(&rec) {
                    tracing::warn!(lsn, error = %e, "memory store: skipping bad wal record");
                }
            }
        }
        Ok(MemoryStore { wal: Some(wal), ..store })
    }

    fn replay(&self, rec: &[u8]) -> std::io::Result<()> {
        let bad = || std::io::Error::new(std::io::ErrorKind::InvalidData, "bad record");
        let (&kind, body) = rec.split_first().ok_or_else(bad)?;
        match kind {
            REC_WRITE => self.apply_write(codec::decode(body)?),
            REC_DELETE_RANGE | REC_DELETE_METRIC => {
                let mut b = codec::decode(body)?;
                let d = b.pop().ok_or_else(bad)?;
                if kind == REC_DELETE_METRIC {
                    self.apply_delete_metric(&d.name);
                } else {
                    let (start, end) = match d.points.as_slice() {
                        [s, e] => (s.ts, e.ts),
                        _ => return Err(bad()),
                    };
                    let filter = TagFilter { tags: d.tags.into_iter().map(|(k, v)| (k, split_values(&v))).collect() };
                    self.apply_delete_range(&d.name, start, end, &filter);
                }
            }
            _ => return Err(bad()),
        }
        Ok(())
    }

    async fn log(&self, kind: u8, batches: &[WriteBatch]) -> Result<()> {
        if let Some(wal) = &self.wal {
            let mut rec = vec![kind];
            rec.extend(codec::encode(batches));
            wal.append(rec).await?;
        }
        Ok(())
    }

    fn apply_write(&self, batches: Vec<WriteBatch>) {
        let mut idx = self.index.write().unwrap_or_else(|e| e.into_inner());
        for b in batches {
            idx.apply(b.name, b.tags, b.points);
        }
    }

    fn apply_delete_range(&self, metric: &str, start: Timestamp, end: Timestamp, filter: &TagFilter) {
        let mut idx = self.index.write().unwrap_or_else(|e| e.into_inner());
        if let Some(series) = idx.metrics.get_mut(metric) {
            for (tags, pts) in series.iter_mut() {
                if filter.matches(tags) && start <= end {
                    let doomed: Vec<Timestamp> = pts.range(start..=end).map(|(t, _)| *t).collect();
                    for t in doomed {
                        pts.remove(&t);
                    }
                }
            }
            series.retain(|_, pts| !pts.is_empty());
            if series.is_empty() {
                idx.metrics.remove(metric);
            }
        }
    }

    fn apply_delete_metric(&self, metric: &str) {
        self.index.write().unwrap_or_else(|e| e.into_inner()).metrics.remove(metric);
    }
}

/// Tag filter values are stored in delete records joined by `\u{1}`.
fn split_values(v: &str) -> Vec<String> {
    v.split('\u{1}').map(str::to_string).collect()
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

    async fn tag_names(&self) -> Result<Vec<String>> {
        Ok(self.index.read().unwrap_or_else(|e| e.into_inner()).tag_names.iter().cloned().collect())
    }

    async fn tag_values(&self) -> Result<Vec<String>> {
        Ok(self.index.read().unwrap_or_else(|e| e.into_inner()).tag_values.iter().cloned().collect())
    }

    async fn series(&self, metric: &str, filter: &TagFilter, start: Timestamp, end: Timestamp) -> Result<Vec<Tags>> {
        let idx = self.index.read().unwrap_or_else(|e| e.into_inner());
        let Some(series) = idx.metrics.get(metric) else { return Ok(Vec::new()) };
        if start > end {
            return Ok(Vec::new());
        }
        Ok(series
            .iter()
            .filter(|(tags, pts)| filter.matches(tags) && pts.range(start..=end).next().is_some())
            .map(|(tags, _)| tags.clone())
            .collect())
    }
}

#[async_trait]
impl PointStore for MemoryStore {
    async fn write(&self, batches: Vec<WriteBatch>) -> Result<()> {
        self.log(REC_WRITE, &batches).await?;
        self.apply_write(batches);
        Ok(())
    }

    async fn scan(
        &self,
        metric: &str,
        start: Timestamp,
        end: Timestamp,
        filter: &TagFilter,
    ) -> Result<Vec<SeriesData>> {
        let idx = self.index.read().unwrap_or_else(|e| e.into_inner());
        let Some(series) = idx.metrics.get(metric) else { return Ok(Vec::new()) };
        if start > end {
            return Ok(Vec::new());
        }
        Ok(series
            .iter()
            .filter(|(tags, _)| filter.matches(tags))
            .map(|(tags, pts)| SeriesData {
                tags: tags.clone(),
                points: pts.range(start..=end).map(|(&ts, &(value, quality))| Point { ts, value, quality }).collect(),
            })
            .filter(|s| !s.points.is_empty())
            .collect())
    }

    async fn delete_range(&self, metric: &str, start: Timestamp, end: Timestamp, filter: &TagFilter) -> Result<()> {
        if self.wal.is_some() {
            let rec = WriteBatch {
                name: metric.to_string(),
                tags: filter.tags.iter().map(|(k, v)| (k.clone(), v.join("\u{1}"))).collect(),
                points: vec![Point::new(start, Value::Long(0)), Point::new(end, Value::Long(0))],
            };
            self.log(REC_DELETE_RANGE, &[rec]).await?;
        }
        self.apply_delete_range(metric, start, end, filter);
        Ok(())
    }

    async fn delete_metric(&self, metric: &str) -> Result<()> {
        let rec = WriteBatch { name: metric.to_string(), tags: Tags::new(), points: vec![] };
        self.log(REC_DELETE_METRIC, &[rec]).await?;
        self.apply_delete_metric(metric);
        Ok(())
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
    async fn survives_reopen_including_deletes() {
        let dir = tempfile::tempdir().unwrap();
        {
            let s = MemoryStore::open(dir.path()).unwrap();
            crate::conformance::run_all(&s).await;
        }
        let s = MemoryStore::open(dir.path()).unwrap();
        let names = s.metric_names().await.unwrap();
        assert!(names.contains(&"conf.cpu".to_string()));
        assert!(!names.contains(&"conf.gone".to_string()), "metric delete replayed");
        let got = s.scan("conf.del", 0, 100, &TagFilter::all()).await.unwrap();
        assert_eq!(got.len(), 1, "range delete replayed: {got:?}");
    }
}

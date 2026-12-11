//! Annotations: notes on a moment or a time span ("pump P3 replaced",
//! "batch 42 started"), on one metric or on everything.
//!
//! Stored as text points in the hidden metric [`ANNOTATIONS`], one series
//! per annotated metric (tag [`METRIC_TAG`]; `*` for annotations on every
//! metric), at the annotation's start; the value is a JSON array of the
//! annotations starting at that millisecond. A span may last at most
//! [`MAX_SPAN_MS`], so a query finds every annotation that overlaps its
//! range by reading from that much before its start.

use crate::corrections::{METRIC_TAG, RESERVED};
use kairox_core::{Error, Point, Result, Tags, Timestamp, Value, WriteBatch};
use kairox_storage::{Storage, TagFilter};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const ANNOTATIONS: &str = "_kairox.annotations";
/// The series of annotations that apply to every metric.
pub const ALL: &str = "*";
/// Longest span: 31 days.
pub const MAX_SPAN_MS: i64 = 31 * 86_400_000;
const MAX_TEXT: usize = 4096;
const MAX_LABELS: usize = 32;

/// One annotation as stored and returned.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Annotation {
    /// `<start>-<random hex>`.
    pub id: String,
    /// The annotated metric, or `*` for all.
    pub metric: String,
    pub start: Timestamp,
    /// Absent for a moment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<Timestamp>,
    pub text: String,
    /// Free labels, e.g. `maintenance`, to filter on.
    #[serde(default)]
    pub labels: Vec<String>,
    /// Series the note is about, e.g. `{"pump": "P3"}`; empty: every series.
    #[serde(default)]
    pub tags: BTreeMap<String, String>,
    pub by: String,
    pub created: Timestamp,
}

/// What a client sends to create one.
#[derive(Debug, Clone, Deserialize)]
pub struct NewAnnotation {
    pub metric: Option<String>,
    pub start: Timestamp,
    pub end: Option<Timestamp>,
    pub text: String,
    #[serde(default)]
    pub labels: Vec<String>,
    #[serde(default)]
    pub tags: BTreeMap<String, String>,
}

impl NewAnnotation {
    pub fn validate(&self) -> std::result::Result<(), String> {
        if self.text.trim().is_empty() || self.text.len() > MAX_TEXT {
            return Err(format!("text must be 1 to {MAX_TEXT} bytes"));
        }
        if let Some(end) = self.end {
            if end < self.start {
                return Err("end must not be before start".into());
            }
            if end - self.start > MAX_SPAN_MS {
                return Err("an annotation may span at most 31 days".into());
            }
        }
        if self.labels.len() > MAX_LABELS || self.labels.iter().any(|l| l.is_empty() || l.len() > 256) {
            return Err(format!("at most {MAX_LABELS} labels of 1 to 256 bytes"));
        }
        match self.metric.as_deref() {
            Some(m) if m.starts_with(RESERVED) => Err(format!("metric names starting with {RESERVED} are reserved")),
            Some("") => Err("metric may not be empty (leave it out for every metric)".into()),
            _ => Ok(()),
        }
    }
}

fn series(metric: &str) -> Tags {
    [(METRIC_TAG.to_string(), metric.to_string())].into()
}

/// Annotations stored at `ts` in `metric`'s series.
async fn at(store: &dyn Storage, metric: &str, ts: Timestamp) -> Result<Vec<Annotation>> {
    let f = TagFilter::all().with(METRIC_TAG, &[metric]);
    let found = store.scan(ANNOTATIONS, ts, ts, &f).await?;
    Ok(found.iter().flat_map(|s| &s.points).flat_map(|p| parse(&p.value)).collect())
}

fn parse(v: &Value) -> Vec<Annotation> {
    match v {
        Value::Text(t) => serde_json::from_str(t).unwrap_or_default(),
        _ => Vec::new(),
    }
}

async fn put(store: &dyn Storage, metric: &str, ts: Timestamp, list: &[Annotation]) -> Result<()> {
    let text = serde_json::to_string(list).map_err(|e| Error::Storage(e.to_string()))?;
    if list.is_empty() {
        let f = TagFilter::all().with(METRIC_TAG, &[metric]);
        return store.delete_range(ANNOTATIONS, ts, ts, &f).await;
    }
    let points = vec![Point::new(ts, Value::text(&text))];
    store.write(vec![WriteBatch { name: ANNOTATIONS.into(), tags: series(metric), points }]).await
}

/// Store a validated annotation; returns it with its id.
pub async fn create(store: &dyn Storage, a: NewAnnotation, by: &str, now: Timestamp) -> Result<Annotation> {
    let metric = a.metric.unwrap_or_else(|| ALL.into());
    let id = format!("{}-{:016x}", a.start, rand_id());
    let ann = Annotation {
        id,
        metric: metric.clone(),
        start: a.start,
        end: a.end,
        text: a.text,
        labels: a.labels,
        tags: a.tags,
        by: by.into(),
        created: now,
    };
    let mut list = at(store, &metric, a.start).await?;
    list.push(ann.clone());
    put(store, &metric, a.start, &list).await?;
    Ok(ann)
}

/// Delete by id; false when there is no such annotation.
pub async fn delete(store: &dyn Storage, metric: &str, id: &str) -> Result<bool> {
    let Some(start) = id.split_once('-').and_then(|(s, _)| s.parse::<i64>().ok()).or_else(|| {
        // Negative start: "-123-abc".
        id.strip_prefix('-').and_then(|r| r.split_once('-')).and_then(|(s, _)| s.parse::<i64>().ok()).map(|s| -s)
    }) else {
        return Ok(false);
    };
    let mut list = at(store, metric, start).await?;
    let before = list.len();
    list.retain(|a| a.id != id);
    if list.len() == before {
        return Ok(false);
    }
    put(store, metric, start, &list).await?;
    Ok(true)
}

/// Annotations on any of `metrics` (and those on every metric) that
/// overlap `[start, end]`, carry all of `labels` and match `tags`
/// (an annotation without tags matches every series), by start time.
pub async fn query(
    store: &dyn Storage,
    metrics: &[String],
    start: Timestamp,
    end: Timestamp,
    labels: &[String],
    tags: &BTreeMap<String, String>,
) -> Result<Vec<Annotation>> {
    let mut names: Vec<&str> = metrics.iter().map(String::as_str).collect();
    names.push(ALL);
    let filter = TagFilter { tags: [(METRIC_TAG.to_string(), names.iter().map(|s| s.to_string()).collect())].into() };
    let found = store.scan(ANNOTATIONS, start.saturating_sub(MAX_SPAN_MS), end, &filter).await?;
    let mut out: Vec<Annotation> = found
        .iter()
        .flat_map(|s| &s.points)
        .flat_map(|p| parse(&p.value))
        .filter(|a| a.end.unwrap_or(a.start) >= start && a.start <= end)
        .filter(|a| labels.iter().all(|l| a.labels.contains(l)))
        .filter(|a| a.tags.iter().all(|(k, v)| tags.get(k).is_none_or(|w| w == v)))
        .collect();
    out.sort_by(|a, b| a.start.cmp(&b.start).then(a.id.cmp(&b.id)));
    Ok(out)
}

fn rand_id() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos()));
    h.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use kairox_storage::memory::MemoryStore;

    fn new(metric: Option<&str>, start: i64, end: Option<i64>, text: &str, labels: &[&str]) -> NewAnnotation {
        NewAnnotation {
            metric: metric.map(str::to_string),
            start,
            end,
            text: text.into(),
            labels: labels.iter().map(|s| s.to_string()).collect(),
            tags: BTreeMap::new(),
        }
    }

    #[tokio::test]
    async fn create_query_delete() {
        let s = MemoryStore::new();
        let a =
            create(&s, new(Some("flow"), 1000, Some(5000), "pump swap", &["maintenance"]), "admin", 1).await.unwrap();
        let b = create(&s, new(Some("flow"), 1000, None, "same ms", &[]), "admin", 2).await.unwrap();
        let g = create(&s, new(None, 3000, None, "plant shutdown", &["plant"]), "admin", 3).await.unwrap();
        create(&s, new(Some("other"), 3000, None, "not mine", &[]), "admin", 4).await.unwrap();
        assert_ne!(a.id, b.id);
        assert_eq!(g.metric, ALL);
        let m = vec!["flow".to_string()];
        let no = BTreeMap::new();
        let all = query(&s, &m, 0, 10_000, &[], &no).await.unwrap();
        assert_eq!(all.iter().map(|a| a.text.as_str()).collect::<Vec<_>>().len(), 3);
        // A span that began before the range still overlaps it.
        let late = query(&s, &m, 4000, 4500, &[], &no).await.unwrap();
        assert_eq!(late.iter().map(|a| a.text.as_str()).collect::<Vec<_>>(), vec!["pump swap"]);
        let labelled = query(&s, &m, 0, 10_000, &["plant".into()], &no).await.unwrap();
        assert_eq!(labelled, vec![g.clone()]);
        assert!(delete(&s, "flow", &a.id).await.unwrap());
        assert!(!delete(&s, "flow", &a.id).await.unwrap());
        assert!(!delete(&s, "flow", "junk").await.unwrap());
        let left = query(&s, &m, 0, 10_000, &[], &no).await.unwrap();
        assert_eq!(left.iter().map(|a| a.text.as_str()).collect::<Vec<_>>(), vec!["same ms", "plant shutdown"]);
        assert!(delete(&s, "flow", &b.id).await.unwrap());
        assert!(delete(&s, ALL, &g.id).await.unwrap());
        assert!(query(&s, &m, 0, 10_000, &[], &no).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn series_tags_and_negative_times() {
        let s = MemoryStore::new();
        let mut n = new(Some("flow"), -5000, None, "before 1970", &[]);
        n.tags.insert("pump".into(), "P3".into());
        let a = create(&s, n, "x", 1).await.unwrap();
        let m = vec!["flow".to_string()];
        let p3: BTreeMap<String, String> = [("pump".to_string(), "P3".to_string())].into();
        let p4: BTreeMap<String, String> = [("pump".to_string(), "P4".to_string())].into();
        assert_eq!(query(&s, &m, -10_000, 0, &[], &p3).await.unwrap().len(), 1);
        assert!(query(&s, &m, -10_000, 0, &[], &p4).await.unwrap().is_empty());
        assert_eq!(query(&s, &m, -10_000, 0, &[], &BTreeMap::new()).await.unwrap().len(), 1);
        assert!(delete(&s, "flow", &a.id).await.unwrap());
    }

    #[test]
    fn validation() {
        assert!(new(Some("m"), 0, None, "ok", &[]).validate().is_ok());
        assert!(new(Some("m"), 0, None, " ", &[]).validate().is_err());
        assert!(new(Some("m"), 10, Some(5), "x", &[]).validate().is_err());
        assert!(new(Some("m"), 0, Some(MAX_SPAN_MS + 1), "x", &[]).validate().is_err());
        assert!(new(Some("_kairox.x"), 0, None, "x", &[]).validate().is_err());
        assert!(new(Some(""), 0, None, "x", &[]).validate().is_err());
    }
}

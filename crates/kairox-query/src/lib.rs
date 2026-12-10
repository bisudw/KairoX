//! `POST /api/v1/datapoints/query`: request parsing, execution and the
//! sum / avg / min / max / count range aggregators (from the kairos-rs
//! prototype). Phase 1 adds the remaining phase-1 aggregators with
//! KairosDB's exact bucketing rules; see docs/features.md.

use kairox_core::{RelTime, Tags, Value};
use kairox_storage::Storage;
use serde::Deserialize;
use serde_json::{Map, Value as J, json};
use std::collections::{BTreeMap, BTreeSet};

/// Why a query failed.
#[derive(Debug)]
pub enum QueryError {
    /// The request is invalid; maps to HTTP 400 with these messages.
    Invalid(Vec<String>),
    /// The backend failed; maps to HTTP 500.
    Storage(String),
}

#[derive(Deserialize)]
pub struct QueryRequest {
    pub start_absolute: Option<i64>,
    pub start_relative: Option<RelTime>,
    pub end_absolute: Option<i64>,
    pub end_relative: Option<RelTime>,
    #[serde(default)]
    pub metrics: Vec<MetricQuery>,
    // Accepted for compatibility, not used.
    #[allow(dead_code)]
    pub cache_time: Option<i64>,
    #[allow(dead_code)]
    pub time_zone: Option<String>,
}

#[derive(Deserialize)]
pub struct MetricQuery {
    pub name: String,
    #[serde(default)]
    pub tags: BTreeMap<String, TagValues>,
    #[serde(default)]
    pub group_by: Vec<GroupBy>,
    #[serde(default)]
    pub aggregators: Vec<AggregatorSpec>,
    pub limit: Option<usize>,
    pub order: Option<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
pub enum TagValues {
    One(String),
    Many(Vec<String>),
}

impl TagValues {
    fn contains(&self, v: &str) -> bool {
        match self {
            TagValues::One(s) => s == v,
            TagValues::Many(l) => l.iter().any(|s| s == v),
        }
    }
}

#[derive(Deserialize)]
pub struct GroupBy {
    pub name: String,
    #[serde(default)]
    pub tags: Vec<String>,
}

#[derive(Deserialize)]
pub struct AggregatorSpec {
    pub name: String,
    pub sampling: Option<RelTime>,
    #[serde(default)]
    pub align_sampling: bool,
    #[serde(default)]
    pub align_start_time: bool,
    #[serde(default)]
    pub align_end_time: bool,
}

/// Run a query. `now` is the current time in ms (passed in for testability).
pub async fn execute<S: Storage + ?Sized>(store: &S, req: QueryRequest, now: i64) -> Result<J, QueryError> {
    let start = match (req.start_absolute, req.start_relative) {
        (Some(s), _) => s,
        (None, Some(r)) => now - r.millis(),
        (None, None) => {
            return Err(QueryError::Invalid(vec!["query.start_time relative or absolute time must be set".into()]));
        }
    };
    let end = match (req.end_absolute, req.end_relative) {
        (Some(e), _) => e,
        (None, Some(r)) => now - r.millis(),
        (None, None) => now,
    };
    if end < start {
        return Err(QueryError::Invalid(vec!["query.end_time must be greater than or equal to the start time".into()]));
    }
    if req.metrics.is_empty() {
        return Err(QueryError::Invalid(vec!["query.metric[] must have a size of at least 1".into()]));
    }

    let mut errors = Vec::new();
    for (i, m) in req.metrics.iter().enumerate() {
        if m.name.is_empty() {
            errors.push(format!("query.metric[{i}].name may not be empty."));
        }
        for (j, a) in m.aggregators.iter().enumerate() {
            if Agg::parse(&a.name).is_none() {
                errors.push(format!("query.metric[{i}].aggregators[{j}] invalid aggregator name '{}'", a.name));
            }
        }
        for (j, g) in m.group_by.iter().enumerate() {
            if g.name != "tag" {
                errors.push(format!("query.metric[{i}].group_by[{j}] unsupported group_by '{}'", g.name));
            }
        }
    }
    if !errors.is_empty() {
        return Err(QueryError::Invalid(errors));
    }

    let mut queries = Vec::new();
    for m in &req.metrics {
        queries.push(run_metric(store, m, start, end).await?);
    }
    Ok(json!({ "queries": queries }))
}

struct Group {
    key: BTreeMap<String, String>,
    tags: BTreeMap<String, BTreeSet<String>>,
    points: Vec<(i64, Value)>,
}

async fn run_metric<S: Storage + ?Sized>(store: &S, m: &MetricQuery, start: i64, end: i64) -> Result<J, QueryError> {
    let group_tags: Vec<String> = m.group_by.iter().flat_map(|g| g.tags.iter().cloned()).collect();
    let filter = |t: &Tags| -> bool { m.tags.iter().all(|(k, want)| t.get(k).is_some_and(|v| want.contains(v))) };

    let mut groups: BTreeMap<Vec<Option<String>>, Group> = BTreeMap::new();
    let mut sample_size = 0usize;
    let series = store.scan(&m.name, start, end, &filter).await.map_err(|e| QueryError::Storage(e.to_string()))?;
    for sd in series {
        let tags = &sd.tags;
        let key: Vec<Option<String>> = group_tags.iter().map(|g| tags.get(g).cloned()).collect();
        let g = groups.entry(key).or_insert_with(|| Group {
            key: group_tags.iter().filter_map(|k| tags.get(k).map(|v| (k.clone(), v.clone()))).collect(),
            tags: BTreeMap::new(),
            points: Vec::new(),
        });
        for (k, v) in tags {
            g.tags.entry(k.clone()).or_default().insert(v.clone());
        }
        sample_size += sd.points.len();
        g.points.extend(sd.points);
    }

    let desc = m.order.as_deref() == Some("desc");
    let mut results = Vec::new();
    if groups.is_empty() {
        // KairosDB returns one empty result for an unknown or empty metric.
        results.push(json!({
            "name": m.name,
            "group_by": [{"name": "type", "type": "number"}],
            "tags": {},
            "values": [],
        }));
    }
    for (_, mut g) in groups {
        // Stable sort keeps series order for equal timestamps.
        g.points.sort_by_key(|p| p.0);
        if let Some(limit) = m.limit {
            if desc {
                let n = g.points.len();
                g.points.drain(..n.saturating_sub(limit));
            } else {
                g.points.truncate(limit);
            }
        }
        let mut values: Vec<(i64, Value)> = g.points;
        for spec in &m.aggregators {
            values = aggregate(&values, spec, start, end);
        }
        if desc {
            values.reverse();
        }

        let mut group_by = Vec::new();
        if !group_tags.is_empty() {
            group_by.push(json!({"name": "tag", "tags": group_tags, "group": g.key}));
        }
        group_by.push(json!({"name": "type", "type": "number"}));
        let tags: Map<String, J> = g.tags.into_iter().map(|(k, v)| (k, json!(v))).collect();
        let values: Vec<J> = values.into_iter().map(|(t, v)| json!([t, v])).collect();
        results.push(json!({
            "name": m.name,
            "group_by": group_by,
            "tags": tags,
            "values": values,
        }));
    }
    Ok(json!({ "sample_size": sample_size, "results": results }))
}

#[derive(Clone, Copy)]
enum Agg {
    Sum,
    Avg,
    Min,
    Max,
    Count,
}

impl Agg {
    fn parse(s: &str) -> Option<Agg> {
        Some(match s {
            "sum" => Agg::Sum,
            "avg" => Agg::Avg,
            "min" => Agg::Min,
            "max" => Agg::Max,
            "count" => Agg::Count,
            _ => return None,
        })
    }
}

/// Range aggregation. Input must be sorted by timestamp.
///
/// Buckets are `sampling` wide. They start at the query start time, or at a
/// multiple of the sampling width when `align_sampling` is set. The output
/// timestamp is the bucket start (`align_start_time`), the bucket end
/// (`align_end_time`) or, by default, the first point's timestamp in the bucket.
/// GUESS: with no `sampling`, one bucket spans the whole query range.
fn aggregate(points: &[(i64, Value)], spec: &AggregatorSpec, start: i64, end: i64) -> Vec<(i64, Value)> {
    let agg = Agg::parse(&spec.name).expect("validated");
    let width = spec.sampling.map(|s| s.millis()).filter(|w| *w > 0).unwrap_or((end - start).saturating_add(1).max(1));
    let origin = if spec.align_sampling { start - start.rem_euclid(width) } else { start };

    let mut out = Vec::new();
    let mut i = 0;
    while i < points.len() {
        let bucket = (points[i].0 - origin).div_euclid(width);
        let b_start = origin + bucket * width;
        let b_end = b_start + width;
        let first_ts = points[i].0;
        let (mut sum, mut min, mut max, mut n) = (0.0f64, f64::INFINITY, f64::NEG_INFINITY, 0u64);
        while i < points.len() && points[i].0 < b_end {
            let v = points[i].1.as_f64();
            sum += v;
            min = min.min(v);
            max = max.max(v);
            n += 1;
            i += 1;
        }
        let ts = if spec.align_start_time {
            b_start
        } else if spec.align_end_time {
            b_end
        } else {
            first_ts
        };
        let v = match agg {
            Agg::Sum => Value::Double(sum),
            Agg::Avg => Value::Double(sum / n as f64),
            Agg::Min => Value::Double(min),
            Agg::Max => Value::Double(max),
            Agg::Count => Value::Long(n as i64),
        };
        out.push((ts, v));
    }
    out
}

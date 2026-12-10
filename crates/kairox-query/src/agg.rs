//! Phase-1 aggregators (15), applied in order as a chain.
//!
//! | Kind   | Aggregators                                                                  |
//! |--------|------------------------------------------------------------------------------|
//! | Range  | `avg` `count` `dev` `first` `last` `least_squares` `max` `min` `percentile` `sum` |
//! | Point  | `diff` `div` `rate` `sampler` `scale`                                        |
//!
//! Range aggregators cut the series into `sampling`-wide buckets (default
//! 1 millisecond, as KairosDB: without sampling they merge points with the
//! same timestamp). As in KairosDB 1.3, buckets are counted from the start
//! of the query start's day (sampling up to days), week (Monday), month or
//! year in the query time zone, whether or not `align_sampling` is set.
//! Each output point is stamped with the bucket start (`align_start_time`),
//! the bucket end (`align_end_time`) or else the first point in the bucket
//! (`last`: the last point). These rules are checked against KairosDB 1.3.0
//! by `tests/golden`.
//!
//! GUESS markers below are behaviours to confirm with the golden tests
//! against KairosDB 1.3.

use crate::time::{Buckets, CalUnit, Step, Tz, anchor_unit, floor_to, parse_tz};
use kairox_core::{RelTime, TimeUnit, Value};
use serde::Deserialize;

/// One entry of a metric's `aggregators` array.
#[derive(Debug, Clone, Deserialize)]
pub struct AggregatorSpec {
    pub name: String,
    pub sampling: Option<RelTime>,
    #[serde(default)]
    pub align_sampling: bool,
    #[serde(default)]
    pub align_start_time: bool,
    #[serde(default)]
    pub align_end_time: bool,
    pub time_zone: Option<String>,
    /// `percentile`: 0 < p <= 1.
    pub percentile: Option<f64>,
    /// `scale`.
    pub factor: Option<f64>,
    /// `div`.
    pub divisor: Option<f64>,
    /// `rate` and `sampler`.
    pub unit: Option<TimeUnit>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RangeKind {
    Avg,
    Count,
    Dev,
    First,
    Last,
    LeastSquares,
    Max,
    Min,
    Percentile(f64),
    Sum,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Aggregator {
    Range { kind: RangeKind, step: Step, anchor: CalUnit, tz: Tz, align_start: bool, align_end: bool },
    Diff,
    Div(f64),
    Rate(f64),
    Sampler(f64),
    Scale(f64),
}

pub const NAMES: [&str; 15] = [
    "avg",
    "count",
    "dev",
    "diff",
    "div",
    "first",
    "last",
    "least_squares",
    "max",
    "min",
    "percentile",
    "rate",
    "sampler",
    "scale",
    "sum",
];

impl Aggregator {
    /// Validate a spec. `query_tz` applies when the aggregator has no `time_zone`.
    pub fn parse(spec: &AggregatorSpec, query_tz: &Tz) -> Result<Aggregator, String> {
        let tz = match &spec.time_zone {
            Some(z) => parse_tz(Some(z))?,
            None => query_tz.clone(),
        };
        let kind = match spec.name.as_str() {
            "avg" => RangeKind::Avg,
            "count" => RangeKind::Count,
            "dev" => RangeKind::Dev,
            "first" => RangeKind::First,
            "last" => RangeKind::Last,
            "least_squares" => RangeKind::LeastSquares,
            "max" => RangeKind::Max,
            "min" => RangeKind::Min,
            "sum" => RangeKind::Sum,
            "percentile" => match spec.percentile {
                Some(p) if p > 0.0 && p <= 1.0 => RangeKind::Percentile(p),
                Some(_) => return Err("percentile must be greater than 0 and less than or equal to 1".into()),
                None => return Err("percentile may not be null".into()),
            },
            "diff" => return Ok(Aggregator::Diff),
            "scale" => {
                return spec.factor.map(Aggregator::Scale).ok_or_else(|| "factor may not be null".to_string());
            }
            "div" => {
                return match spec.divisor {
                    Some(d) if d != 0.0 => Ok(Aggregator::Div(d)),
                    Some(_) => Err("divisor may not be zero".into()),
                    None => Err("divisor may not be null".into()),
                };
            }
            // GUESS: `unit` wins over `sampling`; default 1 millisecond.
            "rate" | "sampler" => {
                let per = match (spec.unit, spec.sampling) {
                    (Some(u), _) => u.millis() as f64,
                    (None, Some(s)) if s.value > 0 => s.millis() as f64,
                    (None, Some(_)) => return Err("sampling value must be greater than 0".into()),
                    (None, None) => 1.0,
                };
                return Ok(if spec.name == "rate" { Aggregator::Rate(per) } else { Aggregator::Sampler(per) });
            }
            other => return Err(format!("invalid aggregator name '{other}'")),
        };
        let sampling = spec.sampling.unwrap_or(RelTime { value: 1, unit: TimeUnit::Milliseconds });
        Ok(Aggregator::Range {
            kind,
            step: Step::new(sampling, &tz)?,
            anchor: anchor_unit(sampling.unit),
            tz,
            align_start: spec.align_start_time,
            align_end: spec.align_end_time,
        })
    }

    /// Apply to points sorted by timestamp; output is sorted too.
    pub fn apply(&self, points: &[(i64, Value)], query_start: i64) -> Vec<(i64, Value)> {
        match self {
            Aggregator::Range { kind, step, anchor, tz, align_start, align_end } => {
                let origin = floor_to(*anchor, tz, query_start);
                range(points, *kind, &Buckets::new(step.clone(), origin), *align_start, *align_end)
            }
            Aggregator::Diff => {
                points.windows(2).map(|w| (w[1].0, Value::Double(w[1].1.as_f64() - w[0].1.as_f64()))).collect()
            }
            Aggregator::Div(d) => points.iter().map(|&(t, v)| (t, Value::Double(v.as_f64() / *d))).collect(),
            Aggregator::Scale(f) => points.iter().map(|&(t, v)| (t, Value::Double(v.as_f64() * *f))).collect(),
            // GUESS: pairs with equal timestamps are skipped (no infinite rates).
            Aggregator::Rate(per) => points
                .windows(2)
                .filter(|w| w[1].0 != w[0].0)
                .map(|w| {
                    let dv = w[1].1.as_f64() - w[0].1.as_f64();
                    (w[1].0, Value::Double(dv / (w[1].0 - w[0].0) as f64 * *per))
                })
                .collect(),
            Aggregator::Sampler(per) => points
                .windows(2)
                .filter(|w| w[1].0 != w[0].0)
                .map(|w| (w[1].0, Value::Double(w[1].1.as_f64() * *per / (w[1].0 - w[0].0) as f64)))
                .collect(),
        }
    }
}

fn range(
    points: &[(i64, Value)],
    kind: RangeKind,
    b: &Buckets,
    align_start: bool,
    align_end: bool,
) -> Vec<(i64, Value)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < points.len() {
        let (b_start, b_end) = b.bucket(points[i].0);
        let from = i;
        while i < points.len() && points[i].0 < b_end {
            i += 1;
        }
        let bucket = &points[from..i];
        let ts = if align_start {
            b_start
        } else if align_end {
            b_end
        } else if kind == RangeKind::Last {
            bucket[bucket.len() - 1].0
        } else {
            bucket[0].0
        };
        reduce(bucket, kind, ts, &mut out);
    }
    out
}

fn reduce(bucket: &[(i64, Value)], kind: RangeKind, ts: i64, out: &mut Vec<(i64, Value)>) {
    let vals = || bucket.iter().map(|p| p.1.as_f64());
    let n = bucket.len() as f64;
    let v = match kind {
        RangeKind::Sum => Value::Double(vals().sum()),
        RangeKind::Avg => Value::Double(vals().sum::<f64>() / n),
        RangeKind::Min => Value::Double(vals().fold(f64::INFINITY, f64::min)),
        RangeKind::Max => Value::Double(vals().fold(f64::NEG_INFINITY, f64::max)),
        RangeKind::Count => Value::Long(bucket.len() as i64),
        RangeKind::First => bucket[0].1,
        RangeKind::Last => bucket[bucket.len() - 1].1,
        // Sample standard deviation (Welford). GUESS: 0 for a single point.
        RangeKind::Dev => {
            let (mut mean, mut m2, mut k) = (0.0f64, 0.0f64, 0.0f64);
            for x in vals() {
                k += 1.0;
                let d = x - mean;
                mean += d / k;
                m2 += d * (x - mean);
            }
            Value::Double(if k > 1.0 { (m2 / (k - 1.0)).sqrt() } else { 0.0 })
        }
        RangeKind::Percentile(p) => {
            let mut v: Vec<f64> = vals().collect();
            v.sort_by(f64::total_cmp);
            Value::Double(percentile(&v, p))
        }
        RangeKind::LeastSquares => {
            if bucket.len() == 1 {
                out.push((bucket[0].0, Value::Double(bucket[0].1.as_f64())));
                return;
            }
            let r = Regression::fit(bucket);
            let (first, last) = (bucket[0].0, bucket[bucket.len() - 1].0);
            out.push((first, Value::Double(r.predict(first))));
            if last != first {
                out.push((last, Value::Double(r.predict(last))));
            }
            return;
        }
    };
    out.push((ts, v));
}

/// Ordinary least squares with the same update formulas as Apache Commons
/// Math `SimpleRegression` (used by KairosDB), on raw millisecond
/// timestamps, so results match KairosDB to the last bits.
struct Regression {
    n: f64,
    sum_x: f64,
    sum_y: f64,
    sum_xx: f64,
    sum_xy: f64,
}

impl Regression {
    fn fit(points: &[(i64, Value)]) -> Regression {
        let mut r = Regression { n: 0.0, sum_x: 0.0, sum_y: 0.0, sum_xx: 0.0, sum_xy: 0.0 };
        let (mut xbar, mut ybar) = (0.0f64, 0.0f64);
        for &(t, v) in points {
            let (x, y) = (t as f64, v.as_f64());
            if r.n == 0.0 {
                xbar = x;
                ybar = y;
            } else {
                let fact1 = 1.0 + r.n;
                let fact2 = r.n / (1.0 + r.n);
                let dx = x - xbar;
                let dy = y - ybar;
                r.sum_xx += dx * dx * fact2;
                r.sum_xy += dx * dy * fact2;
                xbar += dx / fact1;
                ybar += dy / fact1;
            }
            r.sum_x += x;
            r.sum_y += y;
            r.n += 1.0;
        }
        r
    }

    fn slope(&self) -> f64 {
        if self.n < 2.0 || self.sum_xx.abs() < 10.0 * f64::MIN_POSITIVE { f64::NAN } else { self.sum_xy / self.sum_xx }
    }

    fn predict(&self, t: i64) -> f64 {
        let b1 = self.slope();
        let b0 = (self.sum_y - b1 * self.sum_x) / self.n;
        b0 + b1 * t as f64
    }
}

/// Percentile of sorted values with linear interpolation between ranks, as
/// KairosDB (Codahale `Snapshot.getValue`). Exact; KairosDB samples above
/// 1,028 points (see docs/plan.md open questions).
pub fn percentile(sorted: &[f64], p: f64) -> f64 {
    let n = sorted.len();
    if n == 0 {
        return f64::NAN;
    }
    let pos = p * (n as f64 + 1.0);
    if pos < 1.0 {
        return sorted[0];
    }
    if pos >= n as f64 {
        return sorted[n - 1];
    }
    let lower = sorted[pos as usize - 1];
    let upper = sorted[pos as usize];
    lower + (pos - pos.floor()) * (upper - lower)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn agg(spec: serde_json::Value) -> Aggregator {
        let s: AggregatorSpec = serde_json::from_value(spec).unwrap();
        Aggregator::parse(&s, &Tz::utc()).unwrap()
    }

    fn l(t: i64, v: i64) -> (i64, Value) {
        (t, Value::Long(v))
    }

    fn d(t: i64, v: f64) -> (i64, Value) {
        (t, Value::Double(v))
    }

    #[test]
    fn default_sampling_merges_equal_timestamps() {
        let pts = [l(1, 1), l(1, 2), l(2, 5)];
        assert_eq!(agg(json!({"name": "sum"})).apply(&pts, 0), vec![d(1, 3.0), d(2, 5.0)]);
    }

    #[test]
    fn range_kinds() {
        let pts =
            [l(0, 2), l(10_000, 4), l(20_000, 4), l(30_000, 4), l(40_000, 5), l(50_000, 5), l(60_000, 7), l(70_000, 9)];
        let one = |name: &str, extra: serde_json::Value| {
            let mut s = json!({"name": name, "sampling": {"value": 1, "unit": "minutes"}});
            s.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            agg(s).apply(&pts, 0)
        };
        assert_eq!(one("count", json!({})), vec![l(0, 6), l(60_000, 2)]);
        assert_eq!(one("first", json!({})), vec![l(0, 2), l(60_000, 7)]);
        assert_eq!(one("last", json!({})), vec![l(50_000, 5), l(70_000, 9)], "last is stamped with the last point");
        assert_eq!(one("avg", json!({}))[0], d(0, 4.0));
        let dev = one("dev", json!({}));
        assert!((dev[0].1.as_f64() - 1.0954451150103321).abs() < 1e-12, "{dev:?}");
        assert_eq!(one("percentile", json!({"percentile": 0.5}))[0], d(0, 4.0));
        assert_eq!(one("percentile", json!({"percentile": 1.0}))[0], d(0, 5.0));
    }

    #[test]
    fn percentile_interpolates() {
        let v = [1.0, 2.0, 3.0, 4.0];
        assert_eq!(percentile(&v, 0.5), 2.5);
        assert_eq!(percentile(&v, 0.1), 1.0);
        assert_eq!(percentile(&v, 0.75), 3.75);
        assert_eq!(percentile(&[7.0], 0.99), 7.0);
    }

    #[test]
    fn least_squares_fits_a_line() {
        let pts = [l(0, 1), l(10, 3), l(20, 5)];
        let out = agg(json!({"name": "least_squares", "sampling": {"value": 1, "unit": "minutes"}})).apply(&pts, 0);
        assert_eq!(out, vec![d(0, 1.0), d(20, 5.0)]);
    }

    #[test]
    fn align_options() {
        let pts = [l(65_000, 1), l(70_000, 2)];
        let s = |extra: serde_json::Value| {
            let mut v = json!({"name": "sum", "sampling": {"value": 1, "unit": "minutes"}});
            v.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            agg(v).apply(&pts, 30_000)[0].0
        };
        assert_eq!(s(json!({})), 65_000, "first point in bucket");
        assert_eq!(s(json!({"align_start_time": true})), 60_000, "buckets count from the start of the day");
        assert_eq!(s(json!({"align_sampling": true, "align_start_time": true})), 60_000);
        assert_eq!(s(json!({"align_sampling": true, "align_end_time": true})), 120_000);
    }

    #[test]
    fn point_aggregators() {
        let pts = [l(0, 10), l(1000, 30), l(3000, 30)];
        assert_eq!(agg(json!({"name": "diff"})).apply(&pts, 0), vec![d(1000, 20.0), d(3000, 0.0)]);
        assert_eq!(agg(json!({"name": "scale", "factor": 2})).apply(&pts[..1], 0), vec![d(0, 20.0)]);
        assert_eq!(agg(json!({"name": "div", "divisor": 4})).apply(&pts[..1], 0), vec![d(0, 2.5)]);
        let rate = agg(json!({"name": "rate", "unit": "seconds"})).apply(&pts, 0);
        assert_eq!(rate, vec![d(1000, 20.0), d(3000, 0.0)]);
        let sampler = agg(json!({"name": "sampler", "unit": "seconds"})).apply(&pts, 0);
        assert_eq!(sampler, vec![d(1000, 30.0), d(3000, 15.0)]);
    }

    #[test]
    fn validation() {
        let bad = |v: serde_json::Value| {
            let s: AggregatorSpec = serde_json::from_value(v).unwrap();
            Aggregator::parse(&s, &Tz::utc()).unwrap_err()
        };
        assert!(bad(json!({"name": "nope"})).contains("invalid aggregator"));
        assert!(bad(json!({"name": "percentile", "percentile": 1.5})).contains("percentile"));
        assert!(bad(json!({"name": "div", "divisor": 0})).contains("zero"));
        assert!(bad(json!({"name": "scale"})).contains("factor"));
        assert!(bad(json!({"name": "sum", "sampling": {"value": 0, "unit": "hours"}})).contains("greater than 0"));
        assert!(bad(json!({"name": "sum", "time_zone": "Nowhere/City"})).contains("time zone"));
        assert_eq!(NAMES.len(), 15);
    }
}

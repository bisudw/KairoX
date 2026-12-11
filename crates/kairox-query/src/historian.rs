//! Historian aggregates (KairoX extensions; KairosDB has none of these).
//!
//! | Name                | Output per `sampling` bucket                                           |
//! |---------------------|------------------------------------------------------------------------|
//! | `twa`               | Time-weighted average over the part of the bucket the data covers       |
//! | `interpolate`       | The value at the bucket start, interpolated between the points around it |
//! | `at_time`           | The value at the bucket start: the last point at or before it (sample and hold); any type |
//! | `duration_in_state` | How long the value equalled `state` (a number, boolean or string) in the bucket, in `unit` (default ms) |
//!
//! `twa` and `interpolate` interpolate linearly by default; with
//! `"interpolation": "step"` a value holds until the next point (right for
//! set points, counters of discrete events and on/off signals).
//! `duration_in_state` always holds each value until the next point; the
//! last point holds until the query end.
//!
//! Nothing is extrapolated: a bucket start before the first point or after
//! the last one gets no value from `interpolate`, and `at_time` only holds
//! values forward. Only points inside the query range are used, so start
//! the query a little before the first bucket when the value just before it
//! matters. Points with bad quality are left out before these run, like for
//! every aggregator; the remaining points are joined across the gap.
//!
//! Bucket output timestamps are bucket starts, the buckets are those of the
//! range aggregators (counted from the query start's day, week, month or
//! year in the query time zone).

use crate::time::Buckets;
use kairox_core::Value;

/// How a value moves between two points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Interp {
    Linear,
    Step,
}

/// The value at `t`; `None` outside `[first, last]` (and before the first
/// point for step).
pub fn value_at(points: &[(i64, Value)], t: i64, how: Interp) -> Option<f64> {
    let i = points.partition_point(|p| p.0 <= t);
    if i == 0 {
        return None;
    }
    let (t0, v0) = (points[i - 1].0, points[i - 1].1.as_f64());
    if t0 == t || how == Interp::Step {
        return Some(v0);
    }
    let (t1, v1) = (*points.get(i).map(|p| &p.0)?, points[i].1.as_f64());
    Some(v0 + (v1 - v0) * ((t - t0) as f64 / (t1 - t0) as f64))
}

/// Bucket starts from the bucket holding `from` through the one holding `to`.
fn starts(b: &Buckets, from: i64, to: i64) -> impl Iterator<Item = (i64, i64)> + '_ {
    let mut cur = Some(b.bucket(from));
    std::iter::from_fn(move || {
        let (s, e) = cur?;
        cur = (e <= to && e > s).then(|| b.bucket(e));
        Some((s, e))
    })
}

pub fn interpolate(points: &[(i64, Value)], b: &Buckets, how: Interp, query_end: i64) -> Vec<(i64, Value)> {
    let Some(first) = points.first() else { return Vec::new() };
    // Step holds the last value to the query end; linear stops at the last point.
    let to = if how == Interp::Step { query_end } else { points[points.len() - 1].0 };
    starts(b, first.0, to)
        .filter(|&(s, _)| s <= to)
        .filter_map(|(s, _)| value_at(points, s, how).map(|v| (s, Value::Double(v))))
        .collect()
}

/// The last value at or before each bucket start, up to the query end:
/// sample and hold for values of any type.
pub fn at_time(points: &[(i64, Value)], b: &Buckets, query_end: i64) -> Vec<(i64, Value)> {
    let Some(first) = points.first() else { return Vec::new() };
    starts(b, first.0, query_end)
        .filter(|&(s, _)| s <= query_end)
        .filter_map(|(s, _)| {
            let i = points.partition_point(|p| p.0 <= s);
            (i > 0).then(|| (s, points[i - 1].1.clone()))
        })
        .collect()
}

/// `state` matches text by its string and numbers or booleans by number.
fn same_state(v: &Value, state: &Value) -> bool {
    match (v, state) {
        (Value::Text(a), Value::Text(b)) => a == b,
        (Value::Text(_), _) | (_, Value::Text(_)) => false,
        _ => v.as_f64() == state.as_f64(),
    }
}

/// Integral of the value over `[lo, hi]` (inside the data range).
fn integral(points: &[(i64, Value)], lo: i64, hi: i64, how: Interp) -> f64 {
    let mut area = 0.0;
    let (mut t, mut v) = (lo, value_at(points, lo, how).unwrap_or(0.0));
    let from = points.partition_point(|p| p.0 <= lo);
    for p in points[from..].iter().take_while(|p| p.0 < hi) {
        let pv = p.1.as_f64();
        area += match how {
            Interp::Linear => (v + pv) / 2.0,
            Interp::Step => v,
        } * (p.0 - t) as f64;
        (t, v) = (p.0, pv);
    }
    let hv = value_at(points, hi, how).unwrap_or(v);
    area += match how {
        Interp::Linear => (v + hv) / 2.0,
        Interp::Step => v,
    } * (hi - t) as f64;
    area
}

pub fn twa(points: &[(i64, Value)], b: &Buckets, how: Interp) -> Vec<(i64, Value)> {
    let (Some(first), Some(last)) = (points.first(), points.last()) else { return Vec::new() };
    let mut out = Vec::new();
    for (s, e) in starts(b, first.0, last.0) {
        let (lo, hi) = (s.max(first.0), e.min(last.0));
        if hi > lo {
            out.push((s, Value::Double(integral(points, lo, hi, how) / (hi - lo) as f64)));
        } else if lo == hi && first.0 >= s && first.0 < e {
            // A bucket holding only one instant of data (a single point, or
            // the last point exactly at its start): that value.
            if let Some(v) = value_at(points, lo, how) {
                out.push((s, Value::Double(v)));
            }
        }
    }
    out
}

pub fn duration_in_state(
    points: &[(i64, Value)],
    b: &Buckets,
    state: &Value,
    per: f64,
    query_end: i64,
) -> Vec<(i64, Value)> {
    let Some(first) = points.first() else { return Vec::new() };
    let end = query_end.max(points[points.len() - 1].0);
    let mut out = Vec::new();
    for (s, e) in starts(b, first.0, end) {
        if s > end {
            break;
        }
        let mut ms = 0i64;
        let from = points.partition_point(|p| p.0 < s).saturating_sub(1);
        for (i, p) in points.iter().enumerate().skip(from) {
            if p.0 >= e {
                break;
            }
            let next = points.get(i + 1).map_or(end, |q| q.0);
            if same_state(&p.1, state) {
                ms += next.min(e).min(end) - p.0.max(s);
            }
        }
        out.push((s, Value::Double(ms.max(0) as f64 / per)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time::Step;

    fn pts(v: &[(i64, f64)]) -> Vec<(i64, Value)> {
        v.iter().map(|&(t, x)| (t, Value::Double(x))).collect()
    }
    fn b(w: i64) -> Buckets {
        Buckets::new(Step::Fixed(w), 0)
    }
    fn vals(v: &[(i64, Value)]) -> Vec<(i64, f64)> {
        v.iter().map(|p| (p.0, p.1.as_f64())).collect()
    }

    #[test]
    fn value_at_interpolates_inside_the_data_only() {
        let p = pts(&[(10, 0.0), (20, 10.0), (40, 0.0)]);
        assert_eq!(value_at(&p, 15, Interp::Linear), Some(5.0));
        assert_eq!(value_at(&p, 30, Interp::Linear), Some(5.0));
        assert_eq!(value_at(&p, 20, Interp::Linear), Some(10.0));
        assert_eq!(value_at(&p, 40, Interp::Linear), Some(0.0));
        assert_eq!(value_at(&p, 41, Interp::Linear), None, "no extrapolation");
        assert_eq!(value_at(&p, 9, Interp::Linear), None);
        assert_eq!(value_at(&p, 35, Interp::Step), Some(10.0));
        assert_eq!(value_at(&p, 99, Interp::Step), Some(0.0), "step holds forward");
        assert_eq!(value_at(&p, 9, Interp::Step), None);
    }

    #[test]
    fn interpolate_and_at_time() {
        let p = pts(&[(5, 0.0), (25, 20.0)]);
        assert_eq!(vals(&interpolate(&p, &b(10), Interp::Linear, 100)), vec![(10, 5.0), (20, 15.0)]);
        // at_time: sample and hold up to the query end.
        assert_eq!(
            vals(&interpolate(&p, &b(10), Interp::Step, 45)),
            vec![(10, 0.0), (20, 0.0), (30, 20.0), (40, 20.0)]
        );
        assert!(interpolate(&[], &b(10), Interp::Linear, 100).is_empty());
    }

    #[test]
    fn twa_weights_by_time() {
        // 0 for 9 s then 100 for 1 s: plain avg says 50, the time-weighted
        // average over the 10 s with step interpolation is 0*9/10 + ... = 0
        // until the jump; linear ramps 0 -> 100 over the last second.
        let p = pts(&[(0, 0.0), (9_000, 0.0), (10_000, 100.0), (20_000, 100.0)]);
        let step = twa(&p, &b(10_000), Interp::Step);
        assert_eq!(vals(&step), vec![(0, 0.0), (10_000, 100.0)]);
        let lin = twa(&p, &b(10_000), Interp::Linear);
        assert_eq!(vals(&lin), vec![(0, 5.0), (10_000, 100.0)]);
        // A bucket boundary between two points uses the interpolated value there.
        let r = pts(&[(0, 0.0), (20, 20.0)]);
        assert_eq!(vals(&twa(&r, &b(10), Interp::Linear)), vec![(0, 5.0), (10, 15.0)]);
        // Partly covered buckets average over the covered part only.
        let part = pts(&[(5, 10.0), (15, 30.0)]);
        assert_eq!(vals(&twa(&part, &b(10), Interp::Linear)), vec![(0, 15.0), (10, 25.0)]);
        // A single point.
        assert_eq!(vals(&twa(&pts(&[(7, 3.0)]), &b(10), Interp::Linear)), vec![(0, 3.0)]);
        // Uneven spacing: 1 s at 10, then 9 s at 0 (step) -> 1.
        let u = pts(&[(0, 10.0), (1_000, 0.0), (10_000, 0.0)]);
        assert_eq!(vals(&twa(&u, &b(10_000), Interp::Step)), vec![(0, 1.0)]);
    }

    #[test]
    fn duration_in_state_holds_values_until_the_next_point() {
        // Running (1) 0-30, stopped (0) 30-50, running 50 to the query end 100.
        let p = pts(&[(0, 1.0), (30, 0.0), (50, 1.0)]);
        let d = duration_in_state(&p, &b(40), &Value::Long(1), 1.0, 100);
        assert_eq!(vals(&d), vec![(0, 30.0), (40, 30.0), (80, 20.0)]);
        let stopped = duration_in_state(&p, &b(40), &Value::Bool(false), 1.0, 100);
        assert_eq!(vals(&stopped), vec![(0, 10.0), (40, 10.0), (80, 0.0)]);
        // In seconds.
        let s = duration_in_state(&pts(&[(0, 2.0)]), &b(60_000), &Value::Double(2.0), 1000.0, 59_999);
        assert_eq!(vals(&s), vec![(0, 59.999)]);
        // Named states.
        let t = vec![(0, Value::text("RUN")), (10, Value::text("STOP")), (25, Value::text("RUN"))];
        let run = duration_in_state(&t, &b(100), &Value::text("RUN"), 1.0, 39);
        assert_eq!(vals(&run), vec![(0, 24.0)]);
        let held = at_time(&t, &b(10), 39);
        assert_eq!(
            held.iter().map(|p| p.1.clone()).collect::<Vec<_>>(),
            vec![Value::text("RUN"), Value::text("STOP"), Value::text("STOP"), Value::text("RUN")]
        );
    }
}

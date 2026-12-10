//! `cargo bench -p kairox-benches --bench query`

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use kairox_core::Value;
use kairox_query::agg::{Aggregator, AggregatorSpec};
use serde_json::json;
use std::hint::black_box;

fn aggregators(c: &mut Criterion) {
    // 100k points, one per second.
    let pts: Vec<(i64, Value)> =
        (0..100_000).map(|i| (1_700_000_000_000 + i * 1000, Value::Double(i as f64))).collect();
    let mut g = c.benchmark_group("query");
    g.throughput(Throughput::Elements(pts.len() as u64));
    for (name, spec) in [
        ("sum_1m", json!({"name": "sum", "sampling": {"value": 1, "unit": "minutes"}})),
        (
            "avg_1month_tz",
            json!({"name": "avg", "sampling": {"value": 1, "unit": "months"}, "time_zone": "Europe/Berlin"}),
        ),
        ("percentile_1h", json!({"name": "percentile", "percentile": 0.95, "sampling": {"value": 1, "unit": "hours"}})),
        ("rate", json!({"name": "rate", "unit": "seconds"})),
    ] {
        let s: AggregatorSpec = serde_json::from_value(spec).unwrap();
        let a = Aggregator::parse(&s, &kairox_query::time::Tz::utc()).unwrap();
        g.bench_function(name, |b| b.iter(|| a.apply(black_box(&pts), 1_700_000_000_000, 1_700_099_999_000)));
    }
    g.finish();
}

criterion_group!(benches, aggregators);
criterion_main!(benches);

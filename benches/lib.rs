//! Benchmark fixtures shared by the benches in this package.

use serde_json::{Value, json};

/// A KairosDB write body with `series` series of `points` points each.
pub fn write_body(series: usize, points: usize) -> Value {
    Value::Array(
        (0..series)
            .map(|s| {
                let dps: Vec<Value> =
                    (0..points).map(|i| json!([1_700_000_000_000i64 + i as i64 * 1000, i as f64 * 0.5])).collect();
                json!({"name": "bench.metric", "tags": {"host": format!("h{s}"), "dc": "x"}, "datapoints": dps})
            })
            .collect(),
    )
}

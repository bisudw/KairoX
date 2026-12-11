//! Prometheus text exposition for `GET /metrics`, without a metrics library:
//! a handful of atomics plus whatever the storage backend reports.

use std::fmt::Write as _;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering::Relaxed};

/// Counters and gauges kept by the HTTP API.
#[derive(Debug, Default)]
pub struct Metrics {
    pub write_requests: AtomicU64,
    pub write_rejected: AtomicU64,
    pub write_unavailable: AtomicU64,
    pub points_received: AtomicU64,
    pub queries: AtomicU64,
    pub query_errors: AtomicU64,
    pub queries_rejected: AtomicU64,
    pub queries_in_flight: AtomicI64,
    pub query_micros: AtomicU64,
    pub future_points: AtomicU64,
    /// Largest lead over the server clock seen in a write, in ms.
    pub max_future_ms: AtomicI64,
}

pub(crate) fn sample(out: &mut String, name: &str, help: &str, counter: bool, value: f64) {
    let kind = if counter { "counter" } else { "gauge" };
    let _ = writeln!(out, "# HELP {name} {help}\n# TYPE {name} {kind}\n{name} {value}");
}

impl Metrics {
    /// Render the API's own metrics followed by the backend's.
    pub fn render(&self, backend: &[kairox_storage::Metric]) -> String {
        let mut out = String::with_capacity(2048);
        let _ = writeln!(
            out,
            "# HELP kairox_build_info KairoX version\n# TYPE kairox_build_info gauge\nkairox_build_info{{version=\"{}\"}} 1",
            env!("CARGO_PKG_VERSION")
        );
        let c = |a: &AtomicU64| a.load(Relaxed) as f64;
        let rows: [(&str, &str, bool, f64); 11] = [
            ("kairox_write_requests_total", "POST /api/v1/datapoints requests", true, c(&self.write_requests)),
            ("kairox_write_rejected_total", "Write requests rejected as invalid (400)", true, c(&self.write_rejected)),
            (
                "kairox_write_unavailable_total",
                "Write requests refused because the WAL is full or storage is down (503)",
                true,
                c(&self.write_unavailable),
            ),
            ("kairox_points_received_total", "Points accepted on ingest", true, c(&self.points_received)),
            ("kairox_queries_total", "Queries run", true, c(&self.queries)),
            ("kairox_query_errors_total", "Queries that failed", true, c(&self.query_errors)),
            (
                "kairox_queries_rejected_total",
                "Queries refused because too many were already running (503)",
                true,
                c(&self.queries_rejected),
            ),
            ("kairox_queries_in_flight", "Queries running now", false, self.queries_in_flight.load(Relaxed) as f64),
            ("kairox_query_seconds_total", "Time spent running queries", true, c(&self.query_micros) / 1e6),
            (
                "kairox_future_points_total",
                "Points timestamped further ahead of the server clock than max_clock_drift",
                true,
                c(&self.future_points),
            ),
            (
                "kairox_max_future_seconds",
                "Largest lead over the server clock seen in a write",
                false,
                self.max_future_ms.load(Relaxed) as f64 / 1000.0,
            ),
        ];
        for (name, help, counter, v) in rows {
            sample(&mut out, name, help, counter, v);
        }
        for m in backend {
            sample(&mut out, m.name, m.help, m.counter, m.value);
        }
        out
    }
}

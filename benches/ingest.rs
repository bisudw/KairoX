//! `cargo bench -p kairox-benches`

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use std::hint::black_box;

fn json_parse(c: &mut Criterion) {
    let body = kairox_benches::write_body(100, 100);
    let mut g = c.benchmark_group("ingest");
    g.throughput(Throughput::Elements(100 * 100));
    g.bench_function("json_parse_10k_points", |b| b.iter(|| kairox_ingest::json::parse(black_box(&body)).unwrap()));
    g.finish();
}

criterion_group!(benches, json_parse);
criterion_main!(benches);

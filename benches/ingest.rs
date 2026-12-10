//! `cargo bench -p kairox-benches`

use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use std::hint::black_box;

fn json_parse(c: &mut Criterion) {
    let body = kairox_benches::write_body(100, 100);
    let mut g = c.benchmark_group("ingest");
    g.throughput(Throughput::Elements(100 * 100));
    g.bench_function("json_parse_10k_points", |b| b.iter(|| kairox_ingest::json::parse(black_box(&body)).unwrap()));
    let line = "put bench.metric 1700000000 42.5 host=h1 dc=x";
    g.throughput(Throughput::Elements(1));
    g.bench_function("telnet_put_line", |b| b.iter(|| kairox_ingest::telnet::parse_line(black_box(line)).unwrap()));
    g.finish();
}

criterion_group!(benches, json_parse);
criterion_main!(benches);

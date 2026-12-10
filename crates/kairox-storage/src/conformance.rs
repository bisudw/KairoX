//! Backend conformance suite. Every backend runs [`run_all`] against a fresh,
//! empty store in its own tests; a backend is complete when it passes.
//! Panics on the first failure (call it from a `#[test]`).

use crate::Storage;
use kairox_core::{Tags, Value, WriteBatch};

fn tags(pairs: &[(&str, &str)]) -> Tags {
    pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

pub async fn run_all<S: Storage + ?Sized>(s: &S) {
    write_then_scan(s).await;
    overwrite_same_timestamp(s).await;
    tag_filter_and_range(s).await;
    s.health().await.expect("health");
}

async fn write_then_scan<S: Storage + ?Sized>(s: &S) {
    s.write(vec![WriteBatch {
        name: "conf.cpu".into(),
        tags: tags(&[("host", "a")]),
        points: vec![(1000, Value::Long(1)), (2000, Value::Double(2.5))],
    }])
    .await
    .expect("write");
    let names = s.metric_names().await.expect("metric_names");
    assert!(names.contains(&"conf.cpu".to_string()), "metric name listed");
    let got = s.scan("conf.cpu", 0, 10_000, &|_| true).await.expect("scan");
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].points, vec![(1000, Value::Long(1)), (2000, Value::Double(2.5))]);
}

async fn overwrite_same_timestamp<S: Storage + ?Sized>(s: &S) {
    let t = tags(&[("host", "ow")]);
    for v in [1, 2] {
        s.write(vec![WriteBatch { name: "conf.ow".into(), tags: t.clone(), points: vec![(5, Value::Long(v))] }])
            .await
            .expect("write");
    }
    let got = s.scan("conf.ow", 0, 10, &|_| true).await.expect("scan");
    assert_eq!(got[0].points, vec![(5, Value::Long(2))], "same series + timestamp overwrites");
}

async fn tag_filter_and_range<S: Storage + ?Sized>(s: &S) {
    s.write(vec![
        WriteBatch {
            name: "conf.f".into(),
            tags: tags(&[("dc", "x")]),
            points: vec![(1, Value::Long(1)), (9, Value::Long(9))],
        },
        WriteBatch { name: "conf.f".into(), tags: tags(&[("dc", "y")]), points: vec![(1, Value::Long(2))] },
    ])
    .await
    .expect("write");
    let got = s.scan("conf.f", 0, 5, &|t| t.get("dc").map(String::as_str) == Some("x")).await.expect("scan");
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].points, vec![(1, Value::Long(1))], "range is inclusive and filtered");
    assert!(s.scan("conf.missing", 0, 5, &|_| true).await.expect("scan").is_empty());
}

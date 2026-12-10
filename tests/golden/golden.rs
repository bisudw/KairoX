//! Golden tests: every case recorded from a real KairosDB 1.3 by
//! `tests/golden/record.py` is replayed against KairoX and the JSON
//! responses must match (numbers to 1e-9 relative).

use kairox_api::router;
use kairox_integration_tests::post_json;
use kairox_storage::memory::MemoryStore;
use serde_json::Value;
use std::path::Path;
use std::sync::Arc;

/// Known, accepted differences: case name -> reason.
const ACCEPTED: &[(&str, &str)] = &[];

fn diff(path: &str, want: &Value, got: &Value, out: &mut Vec<String>) {
    match (want, got) {
        (Value::Number(a), Value::Number(b)) => {
            let (a, b) = (a.as_f64().unwrap(), b.as_f64().unwrap());
            if (a - b).abs() > 1e-9 * a.abs().max(b.abs()).max(1.0) {
                out.push(format!("{path}: want {a}, got {b}"));
            }
        }
        (Value::Array(a), Value::Array(b)) => {
            if a.len() != b.len() {
                out.push(format!("{path}: want {} items, got {}", a.len(), b.len()));
            }
            for (i, (x, y)) in a.iter().zip(b).enumerate() {
                diff(&format!("{path}[{i}]"), x, y, out);
            }
        }
        (Value::Object(a), Value::Object(b)) => {
            for (k, x) in a {
                match b.get(k) {
                    Some(y) => diff(&format!("{path}.{k}"), x, y, out),
                    None => out.push(format!("{path}.{k}: missing")),
                }
            }
            for k in b.keys().filter(|k| !a.contains_key(*k)) {
                out.push(format!("{path}.{k}: unexpected"));
            }
        }
        _ if want == got => {}
        _ => out.push(format!("{path}: want {want}, got {got}")),
    }
}

/// KairosDB merges series through a heap, so points of different series
/// with the same timestamp come back in no defined order. Sort them by value
/// inside every `values` array before comparing.
///
/// Tag values come back as a set: KairosDB lists them sorted for tag groups
/// but in Java hash order for time, value and bin groups. Sort them too.
fn normalize_ties(v: &mut Value) {
    match v {
        Value::Object(m) => {
            for (k, x) in m.iter_mut() {
                if k == "tags"
                    && let Value::Object(tags) = x
                {
                    for vals in tags.values_mut() {
                        if let Value::Array(a) = vals {
                            a.sort_by_key(|p| p.to_string());
                        }
                    }
                } else if k == "values"
                    && let Value::Array(points) = x
                {
                    points.sort_by(|a, b| {
                        let key = |p: &Value| (p[0].as_i64().unwrap_or(0), p[1].as_f64().unwrap_or(f64::NAN));
                        let (ta, va) = key(a);
                        let (tb, vb) = key(b);
                        ta.cmp(&tb).then(va.total_cmp(&vb))
                    });
                } else {
                    normalize_ties(x);
                }
            }
        }
        Value::Array(a) => a.iter_mut().for_each(normalize_ties),
        _ => {}
    }
}

#[tokio::test]
async fn golden_cases_match_kairosdb() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("golden/cases");
    let mut names: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| n.ends_with(".json") && !n.starts_with('_'))
        .collect();
    names.sort();
    assert!(names.len() >= 30, "golden cases present");

    let mut failures = Vec::new();
    for file in &names {
        let name = file.trim_end_matches(".json");
        let case: Value = serde_json::from_str(&std::fs::read_to_string(dir.join(file)).unwrap()).unwrap();
        let data_file = dir.join(format!("_data_{}.json", case["data"].as_str().unwrap()));
        let data: Value = serde_json::from_str(&std::fs::read_to_string(data_file).unwrap()).unwrap();
        let app = router(Arc::new(MemoryStore::new()));
        assert_eq!(post_json(&app, "/api/v1/datapoints", data).await.0, 204);
        let path = case["path"].as_str().unwrap_or("/api/v1/datapoints/query");
        let (status, mut got) = post_json(&app, path, case["query"].clone()).await;
        let mut d = Vec::new();
        if status as u64 != case["status"].as_u64().unwrap() {
            d.push(format!("status: want {}, got {status}", case["status"]));
        }
        // KAIROX_GOLDEN_DUMP=<dir> writes KairoX's answers there, to compare by hand.
        if let Ok(d) = std::env::var("KAIROX_GOLDEN_DUMP") {
            let _ = std::fs::write(Path::new(&d).join(file), serde_json::to_string_pretty(&got).unwrap());
        }
        let mut want = case["response"].clone();
        normalize_ties(&mut want);
        normalize_ties(&mut got);
        diff("", &want, &got, &mut d);
        if !d.is_empty() {
            if let Some((_, why)) = ACCEPTED.iter().find(|(n, _)| *n == name) {
                eprintln!("{name}: accepted difference ({why})");
                continue;
            }
            d.truncate(8);
            failures.push(format!("{name}:\n    {}", d.join("\n    ")));
        }
    }
    assert!(failures.is_empty(), "{} of {} golden cases differ:\n{}", failures.len(), names.len(), failures.join("\n"));
}

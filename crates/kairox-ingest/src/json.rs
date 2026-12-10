//! Parsing of the KairosDB `POST /api/v1/datapoints` body.
//!
//! Accepted shapes (per metric object, body may be one object or an array):
//!   {"name": "m", "datapoints": [[ts, value], ...], "tags": {"k": "v"}}
//!   {"name": "m", "timestamp": ts, "value": v, "tags": {...}}
//! Both may appear in one object. `type` is accepted and ignored.

use kairox_core::{Tags, Value, WriteBatch};
use serde_json::Value as J;

pub fn parse(body: &J) -> Result<Vec<WriteBatch>, Vec<String>> {
    let items: Vec<&J> = match body {
        J::Array(a) => a.iter().collect(),
        J::Object(_) => vec![body],
        _ => return Err(vec!["Invalid json. Expected an array or object of metrics.".into()]),
    };
    let mut errors = Vec::new();
    let mut out = Vec::new();
    for (i, m) in items.iter().enumerate() {
        let ctx = format!("metric[{i}]");
        let Some(obj) = m.as_object() else {
            errors.push(format!("{ctx} must be an object"));
            continue;
        };
        let name = obj.get("name").and_then(J::as_str).unwrap_or("");
        if name.is_empty() {
            errors.push(format!("{ctx}.name may not be empty."));
            continue;
        }
        if let Err(e) = crate::check_len("name", name) {
            errors.push(format!("{ctx}.{e}"));
            continue;
        }
        let ctx = format!("{ctx}(name={name})");

        let mut tags = Tags::new();
        if let Some(t) = obj.get("tags") {
            match t.as_object() {
                Some(t) => {
                    for (k, v) in t {
                        let v = match v {
                            J::String(s) => s.clone(),
                            J::Number(n) => n.to_string(),
                            J::Bool(b) => b.to_string(),
                            _ => {
                                errors.push(format!("{ctx}.tag[{k}].value must be a string."));
                                continue;
                            }
                        };
                        if k.is_empty() {
                            errors.push(format!("{ctx}.tag[{k}].name may not be empty."));
                        } else if v.is_empty() {
                            errors.push(format!("{ctx}.tag[{k}].value may not be empty."));
                        } else if let Err(e) = crate::check_len("name", k).and_then(|_| crate::check_len("value", &v)) {
                            errors.push(format!("{ctx}.tag.{e}"));
                        } else {
                            tags.insert(k.clone(), v);
                        }
                    }
                }
                None => errors.push(format!("{ctx}.tags must be an object.")),
            }
        }
        // KairosDB 1.x rejects metrics without any tag.
        if tags.is_empty() {
            errors.push(format!("{ctx}.tags count must be greater than or equal to 1."));
            continue;
        }
        if tags.len() > crate::MAX_TAGS {
            errors.push(format!("{ctx}.tags count must be at most {}.", crate::MAX_TAGS));
            continue;
        }

        let mut points = Vec::new();
        if let Some(dps) = obj.get("datapoints") {
            match dps.as_array() {
                Some(arr) => {
                    for (j, dp) in arr.iter().enumerate() {
                        match dp.as_array().map(|a| a.as_slice()) {
                            Some([ts, v]) => match (ts.as_i64(), num(v)) {
                                (Some(ts), Some(v)) => points.push((ts, v)),
                                (None, _) => errors.push(format!("{ctx}.datapoints[{j}].timestamp must be a long.")),
                                (_, None) => errors.push(format!("{ctx}.datapoints[{j}].value must be a number.")),
                            },
                            _ => errors.push(format!("{ctx}.datapoints[{j}] must be [timestamp, value].")),
                        }
                    }
                }
                None => errors.push(format!("{ctx}.datapoints must be an array.")),
            }
        }
        if let Some(ts) = obj.get("timestamp") {
            match (ts.as_i64(), obj.get("value").and_then(num)) {
                (Some(ts), Some(v)) => points.push((ts, v)),
                (None, _) => errors.push(format!("{ctx}.timestamp must be a long.")),
                (_, None) => errors.push(format!("{ctx}.value must be a number.")),
            }
        } else if obj.contains_key("value") {
            errors.push(format!("{ctx}.timestamp may not be null."));
        }
        if !points.is_empty() {
            out.push(WriteBatch { name: name.to_string(), tags, points });
        }
    }
    if errors.is_empty() { Ok(out) } else { Err(errors) }
}

pub(crate) fn num(v: &J) -> Option<Value> {
    match v {
        J::Number(n) => n.as_i64().map(Value::Long).or_else(|| n.as_f64().map(Value::Double)),
        // KairosDB clients sometimes send numbers as strings.
        J::String(s) => crate::parse_number(s),
        _ => None,
    }
}

#[cfg(test)]
mod limit_tests {
    use serde_json::json;

    #[test]
    fn rejects_nan_strings_and_oversized_names() {
        assert!(super::parse(&json!({"name": "m", "tags": {"h": "a"}, "datapoints": [[1, "NaN"]]})).is_err());
        let long = "x".repeat(crate::MAX_NAME_BYTES + 1);
        assert!(super::parse(&json!({"name": long, "tags": {"h": "a"}, "datapoints": [[1, 1]]})).is_err());
        assert!(super::parse(&json!({"name": "m", "tags": {"h": long}, "datapoints": [[1, 1]]})).is_err());
        assert!(super::parse(&json!({"name": "m", "tags": {"h": "a"}, "datapoints": [[1, "2.5"]]})).is_ok());
    }
}

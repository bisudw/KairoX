//! KairosDB telnet protocol, one command per line:
//!
//! ```text
//! put  <metric> <timestamp> <value> <tag>=<value> [<tag>=<value> ...]
//! putm <metric> <timestamp_ms> <value> <tag>=<value> [...]
//! ```
//!
//! The TCP listener (with `version`, `exit`, `auth` and backpressure) is
//! `kairox_api::telnet`. NaN and infinite values are rejected, as in
//! KairosDB 1.3.

use kairox_core::{Tags, WriteBatch};

/// Like KairosDB's PutCommand, a `put` timestamp below this is in seconds
/// and is multiplied by 1000 (checked against KairosDB 1.3.0: 2999999999 is
/// seconds, 3000000001 is milliseconds).
const SECONDS_CUTOFF: i64 = 3_000_000_000;

/// Parse one line. `Ok(None)` for a blank line.
pub fn parse_line(line: &str) -> Result<Option<WriteBatch>, String> {
    let mut parts = line.split_ascii_whitespace();
    let Some(cmd) = parts.next() else { return Ok(None) };
    let millis = match cmd {
        "put" => false,
        "putm" => true,
        other => return Err(format!("unknown command: {other}")),
    };
    let name = parts.next().ok_or("metric name missing")?;
    crate::check_len("metric name", name)?;
    let ts: i64 = parts.next().ok_or("timestamp missing")?.parse().map_err(|_| "timestamp must be a long")?;
    let ts = if !millis && ts < SECONDS_CUTOFF { ts * 1000 } else { ts };
    let raw = parts.next().ok_or("value missing")?;
    let value = crate::parse_number(raw).ok_or_else(|| format!("value is not a finite number: {raw}"))?;
    let mut tags = Tags::new();
    for t in parts {
        let (k, v) = t.split_once('=').ok_or_else(|| format!("tag must be name=value: {t}"))?;
        if k.is_empty() || v.is_empty() {
            return Err(format!("tag name and value may not be empty: {t}"));
        }
        crate::check_len("tag name", k)?;
        crate::check_len("tag value", v)?;
        tags.insert(k.to_string(), v.to_string());
    }
    if tags.is_empty() {
        return Err("tags count must be greater than or equal to 1".into());
    }
    if tags.len() > crate::MAX_TAGS {
        return Err(format!("tags count must be at most {}", crate::MAX_TAGS));
    }
    Ok(Some(WriteBatch { name: name.to_string(), tags, points: vec![(ts, value)] }))
}

#[cfg(test)]
mod tests {
    #[test]
    fn rejects_non_finite_and_oversized() {
        for v in ["NaN", "nan", "Infinity", "inf", "-inf"] {
            assert!(super::parse_line(&format!("put m 1 {v} h=a")).is_err(), "{v}");
        }
        let long = "x".repeat(crate::MAX_NAME_BYTES + 1);
        assert!(super::parse_line(&format!("put {long} 1 1 h=a")).is_err());
        assert!(super::parse_line(&format!("put m 1 1 h={long}")).is_err());
        assert!(super::parse_line("put m 2999999999 1 h=a").unwrap().unwrap().points[0].0 == 2_999_999_999_000);
        assert!(super::parse_line("put m 3000000001 1 h=a").unwrap().unwrap().points[0].0 == 3_000_000_001);
    }

    use super::*;
    use kairox_core::Value;

    #[test]
    fn put_seconds_and_putm() {
        let b = parse_line("put cpu 1700000000 1.5 host=a dc=x").unwrap().unwrap();
        assert_eq!(b.points, vec![(1_700_000_000_000, Value::Double(1.5))]);
        assert_eq!(b.tags.len(), 2);
        let b = parse_line("putm cpu 1700000000123 7 host=a").unwrap().unwrap();
        assert_eq!(b.points, vec![(1_700_000_000_123, Value::Long(7))]);
    }

    #[test]
    fn errors() {
        assert!(parse_line("").unwrap().is_none());
        assert!(parse_line("put cpu 1 1").is_err(), "needs a tag");
        assert!(parse_line("put cpu x 1 a=b").is_err());
        assert!(parse_line("get cpu").is_err());
    }
}

//! KairosDB telnet protocol, one command per line:
//!
//! ```text
//! put  <metric> <timestamp> <value> <tag>=<value> [<tag>=<value> ...]
//! putm <metric> <timestamp_ms> <value> <tag>=<value> [...]
//! ```
//!
//! The TCP listener (with `version`, `exit` and backpressure) is
//! `kairox_api::telnet`. TODO(phase 1): `auth <key>` first line (ADR 0006).

use kairox_core::{Tags, Value, WriteBatch};

/// GUESS: like KairosDB's PutCommand, a `put` timestamp below this is in
/// seconds and is multiplied by 1000. Verify with the golden tests.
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
    let ts: i64 = parts.next().ok_or("timestamp missing")?.parse().map_err(|_| "timestamp must be a long")?;
    let ts = if !millis && ts < SECONDS_CUTOFF { ts * 1000 } else { ts };
    let raw = parts.next().ok_or("value missing")?;
    let value = raw
        .parse::<i64>()
        .map(Value::Long)
        .or_else(|_| raw.parse::<f64>().map(Value::Double))
        .map_err(|_| format!("value is not a number: {raw}"))?;
    let mut tags = Tags::new();
    for t in parts {
        let (k, v) = t.split_once('=').ok_or_else(|| format!("tag must be name=value: {t}"))?;
        if k.is_empty() || v.is_empty() {
            return Err(format!("tag name and value may not be empty: {t}"));
        }
        tags.insert(k.to_string(), v.to_string());
    }
    if tags.is_empty() {
        return Err("tags count must be greater than or equal to 1".into());
    }
    Ok(Some(WriteBatch { name: name.to_string(), tags, points: vec![(ts, value)] }))
}

#[cfg(test)]
mod tests {
    use super::*;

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

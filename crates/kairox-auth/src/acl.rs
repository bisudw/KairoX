//! ACL rules: principal + metric pattern + permission.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Permission {
    Read,
    Write,
    ReadWrite,
}

impl Permission {
    pub fn allows(self, wanted: Permission) -> bool {
        self == Permission::ReadWrite || self == wanted
    }
}

/// `cpu.load` (exact), `app.payments.*` (prefix) or `*.latency` (glob, `*`
/// matches any run of characters including dots).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetricPattern(String);

impl MetricPattern {
    pub fn new(p: impl Into<String>) -> Self {
        MetricPattern(p.into())
    }

    pub fn matches(&self, metric: &str) -> bool {
        glob(self.0.as_bytes(), metric.as_bytes())
    }
}

/// Iterative `*` glob match, linear in practice, no regex dependency.
fn glob(p: &[u8], s: &[u8]) -> bool {
    let (mut pi, mut si) = (0, 0);
    let (mut star, mut mark) = (None, 0);
    while si < s.len() {
        if pi < p.len() && p[pi] != b'*' && p[pi] == s[si] {
            pi += 1;
            si += 1;
        } else if pi < p.len() && p[pi] == b'*' {
            star = Some(pi);
            mark = si;
            pi += 1;
        } else if let Some(st) = star {
            pi = st + 1;
            mark += 1;
            si = mark;
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|&c| c == b'*')
}

#[derive(Debug, Clone)]
pub struct AclRule {
    /// User name, API key id or group name.
    pub principal: String,
    pub pattern: MetricPattern,
    pub permission: Permission,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns() {
        assert!(MetricPattern::new("cpu.load").matches("cpu.load"));
        assert!(!MetricPattern::new("cpu.load").matches("cpu.load2"));
        assert!(MetricPattern::new("app.payments.*").matches("app.payments.latency.p99"));
        assert!(!MetricPattern::new("app.payments.*").matches("app.orders.count"));
        assert!(MetricPattern::new("*.latency").matches("svc.api.latency"));
        assert!(!MetricPattern::new("*.latency").matches("svc.latency.p99"));
        assert!(MetricPattern::new("*").matches("anything"));
    }

    #[test]
    fn permissions() {
        assert!(Permission::ReadWrite.allows(Permission::Write));
        assert!(!Permission::Read.allows(Permission::Write));
    }
}

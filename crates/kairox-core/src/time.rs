//! KairosDB relative time units.

use serde::Deserialize;

#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum TimeUnit {
    Milliseconds,
    Seconds,
    Minutes,
    Hours,
    Days,
    Weeks,
    Months,
    Years,
}

impl TimeUnit {
    /// GUESS: months and years are fixed lengths (30 and 365 days). KairosDB
    /// uses calendar arithmetic in the query time zone for these; phase 1
    /// must match it (see docs/features.md, "Shared bucketing rules").
    pub fn millis(self) -> i64 {
        match self {
            TimeUnit::Milliseconds => 1,
            TimeUnit::Seconds => 1_000,
            TimeUnit::Minutes => 60_000,
            TimeUnit::Hours => 3_600_000,
            TimeUnit::Days => 86_400_000,
            TimeUnit::Weeks => 7 * 86_400_000,
            TimeUnit::Months => 30 * 86_400_000,
            TimeUnit::Years => 365 * 86_400_000,
        }
    }
}

/// `{"value": 1, "unit": "hours"}` in KairosDB query JSON.
#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct RelTime {
    pub value: i64,
    pub unit: TimeUnit,
}

impl RelTime {
    pub fn millis(self) -> i64 {
        self.value.saturating_mul(self.unit.millis())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rel_time_millis() {
        assert_eq!(RelTime { value: 2, unit: TimeUnit::Minutes }.millis(), 120_000);
        assert_eq!(RelTime { value: i64::MAX, unit: TimeUnit::Years }.millis(), i64::MAX);
    }
}

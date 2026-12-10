//! Time arithmetic shared by queries and aggregators: relative times and
//! sampling buckets, with calendar units in the query's time zone.
//!
//! Milliseconds to hours are fixed widths. Days and weeks are fixed in UTC
//! and calendar-based (DST-aware) in other zones. Months and years are
//! always calendar-based: a 1-month bucket starting on 31 January ends on
//! 28/29 February, like Joda-Time in KairosDB.

use chrono::{DateTime, Datelike, Duration, Months, NaiveDate, NaiveDateTime, TimeZone, Utc};
use chrono_tz::Tz;
use kairox_core::{RelTime, TimeUnit};

/// Parse a query `time_zone` (IANA name). `None` means UTC.
pub fn parse_tz(name: Option<&str>) -> Result<Tz, String> {
    match name {
        None | Some("") => Ok(Tz::UTC),
        Some(n) => n.parse::<Tz>().map_err(|_| format!("invalid time zone '{n}'")),
    }
}

fn to_local(tz: Tz, ms: i64) -> NaiveDateTime {
    match Utc.timestamp_millis_opt(ms).single() {
        Some(t) => t.with_timezone(&tz).naive_local(),
        None => DateTime::<Utc>::MIN_UTC.naive_utc(),
    }
}

/// Local time back to epoch ms. Inside a DST gap the time is moved forward
/// by the gap; in an overlap the earlier instant wins.
fn from_local(tz: Tz, t: NaiveDateTime) -> i64 {
    let mut t = t;
    for _ in 0..4 {
        if let Some(dt) = tz.from_local_datetime(&t).earliest() {
            return dt.timestamp_millis();
        }
        t += Duration::minutes(30);
    }
    tz.from_utc_datetime(&t).timestamp_millis()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CalUnit {
    Day,
    Week,
    Month,
    Year,
}

impl CalUnit {
    fn approx_ms(self) -> i64 {
        match self {
            CalUnit::Day => 86_400_000,
            CalUnit::Week => 7 * 86_400_000,
            CalUnit::Month => 2_629_746_000,
            CalUnit::Year => 31_556_952_000,
        }
    }
}

/// `value` × `unit` as a step through time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Step {
    Fixed(i64),
    Calendar { unit: CalUnit, n: i64, tz: Tz },
}

impl Step {
    pub fn new(rel: RelTime, tz: Tz) -> Result<Step, String> {
        if rel.value <= 0 {
            return Err("sampling value must be greater than 0".into());
        }
        let cal = |unit| Step::Calendar { unit, n: rel.value, tz };
        Ok(match rel.unit {
            TimeUnit::Days if tz != Tz::UTC => cal(CalUnit::Day),
            TimeUnit::Weeks if tz != Tz::UTC => cal(CalUnit::Week),
            TimeUnit::Months => cal(CalUnit::Month),
            TimeUnit::Years => cal(CalUnit::Year),
            _ => Step::Fixed(rel.millis()),
        })
    }

    /// Approximate length in ms (exact for fixed steps).
    pub fn approx_ms(&self) -> i64 {
        match *self {
            Step::Fixed(w) => w,
            Step::Calendar { unit, n, .. } => unit.approx_ms().saturating_mul(n),
        }
    }

    /// `t` moved by `k` steps (k may be negative).
    pub fn add(&self, t: i64, k: i64) -> i64 {
        match *self {
            Step::Fixed(w) => t.saturating_add(w.saturating_mul(k)),
            Step::Calendar { unit, n, tz } => {
                let local = to_local(tz, t);
                let total = n.saturating_mul(k);
                let moved = match unit {
                    CalUnit::Day => local.checked_add_signed(Duration::days(total)),
                    CalUnit::Week => local.checked_add_signed(Duration::weeks(total)),
                    CalUnit::Month | CalUnit::Year => {
                        let months = if unit == CalUnit::Year { total.saturating_mul(12) } else { total };
                        let m = Months::new(months.unsigned_abs().min(u32::MAX as u64) as u32);
                        if months >= 0 { local.checked_add_months(m) } else { local.checked_sub_months(m) }
                    }
                };
                moved.map_or(if k >= 0 { i64::MAX / 2 } else { i64::MIN / 2 }, |m| from_local(tz, m))
            }
        }
    }

    /// Start of the step unit containing `t`: a multiple of the width since
    /// the epoch for fixed steps, else the start of the day / ISO week
    /// (Monday) / month / year in the time zone.
    pub fn align(&self, t: i64) -> i64 {
        match *self {
            Step::Fixed(w) => t - t.rem_euclid(w),
            Step::Calendar { unit, tz, .. } => floor_to(unit, tz, t),
        }
    }
}

/// The calendar unit KairosDB 1.3 anchors range buckets to: buckets start
/// at the beginning of the query start's day for sampling units up to days,
/// its week (Monday) for weeks, its month or its year. Confirmed against
/// KairosDB 1.3.0 by the golden tests.
pub fn anchor_unit(unit: TimeUnit) -> CalUnit {
    match unit {
        TimeUnit::Weeks => CalUnit::Week,
        TimeUnit::Months => CalUnit::Month,
        TimeUnit::Years => CalUnit::Year,
        _ => CalUnit::Day,
    }
}

/// Start of the day / ISO week (Monday) / month / year holding `t`, in `tz`.
pub fn floor_to(unit: CalUnit, tz: Tz, t: i64) -> i64 {
    let d = to_local(tz, t).date();
    let start: NaiveDate = match unit {
        CalUnit::Day => d,
        CalUnit::Week => d - Duration::days(d.weekday().num_days_from_monday() as i64),
        CalUnit::Month => d.with_day(1).expect("day 1"),
        CalUnit::Year => d.with_day(1).and_then(|d| d.with_month(1)).expect("jan 1"),
    };
    from_local(tz, start.and_hms_opt(0, 0, 0).expect("midnight"))
}

/// `now` minus a relative time (calendar-aware for months and years).
pub fn relative(now: i64, rel: RelTime, tz: Tz) -> i64 {
    match Step::new(RelTime { value: rel.value.max(1), unit: rel.unit }, tz) {
        Ok(step) if rel.value > 0 => step.add(now, -1),
        _ => now - rel.millis(),
    }
}

/// Splits a sorted point stream into consecutive buckets of one step.
pub struct Buckets {
    step: Step,
    origin: i64,
}

impl Buckets {
    pub fn new(step: Step, origin: i64) -> Self {
        Buckets { step, origin }
    }

    /// `[start, end)` of the bucket holding `ts`.
    pub fn bucket(&self, ts: i64) -> (i64, i64) {
        match self.step {
            Step::Fixed(w) => {
                let k = (ts - self.origin).div_euclid(w);
                let s = self.origin + k * w;
                (s, s.saturating_add(w))
            }
            Step::Calendar { .. } => {
                let mut k = (ts - self.origin).div_euclid(self.step.approx_ms().max(1));
                while self.step.add(self.origin, k) > ts {
                    k -= 1;
                }
                while self.step.add(self.origin, k + 1) <= ts {
                    k += 1;
                }
                (self.step.add(self.origin, k), self.step.add(self.origin, k + 1))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(s: &str) -> i64 {
        DateTime::parse_from_rfc3339(s).unwrap().timestamp_millis()
    }

    fn rel(value: i64, unit: TimeUnit) -> RelTime {
        RelTime { value, unit }
    }

    #[test]
    fn fixed_buckets() {
        let b = Buckets::new(Step::new(rel(1, TimeUnit::Minutes), Tz::UTC).unwrap(), 30_000);
        assert_eq!(b.bucket(30_000), (30_000, 90_000));
        assert_eq!(b.bucket(89_999), (30_000, 90_000));
        assert_eq!(b.bucket(10_000), (-30_000, 30_000));
    }

    #[test]
    fn month_buckets_are_calendar_months() {
        let step = Step::new(rel(1, TimeUnit::Months), Tz::UTC).unwrap();
        let origin = step.align(ms("2024-01-15T10:00:00Z"));
        assert_eq!(origin, ms("2024-01-01T00:00:00Z"));
        let b = Buckets::new(step, origin);
        assert_eq!(b.bucket(ms("2024-02-29T23:59:59Z")), (ms("2024-02-01T00:00:00Z"), ms("2024-03-01T00:00:00Z")));
        assert_eq!(b.bucket(ms("2025-12-31T00:00:00Z")).0, ms("2025-12-01T00:00:00Z"));
    }

    #[test]
    fn days_follow_dst_in_time_zone() {
        let tz = parse_tz(Some("Europe/Berlin")).unwrap();
        let step = Step::new(rel(1, TimeUnit::Days), tz).unwrap();
        // DST starts 2024-03-31 in Berlin: that day is 23 hours long.
        let origin = step.align(ms("2024-03-31T12:00:00+02:00"));
        assert_eq!(origin, ms("2024-03-31T00:00:00+01:00"));
        let (s, e) = Buckets::new(step, origin).bucket(ms("2024-03-31T20:00:00+02:00"));
        assert_eq!(e - s, 23 * 3_600_000);
    }

    #[test]
    fn weeks_start_monday_and_years() {
        let tz = parse_tz(Some("Asia/Kolkata")).unwrap();
        let w = Step::new(rel(1, TimeUnit::Weeks), tz).unwrap();
        assert_eq!(w.align(ms("2024-05-09T12:00:00+05:30")), ms("2024-05-06T00:00:00+05:30"));
        let y = Step::new(rel(1, TimeUnit::Years), Tz::UTC).unwrap();
        assert_eq!(y.align(ms("2024-05-09T12:00:00Z")), ms("2024-01-01T00:00:00Z"));
        assert!(parse_tz(Some("Mars/Base")).is_err());
    }

    #[test]
    fn relative_months() {
        let now = ms("2024-03-31T00:00:00Z");
        assert_eq!(relative(now, rel(1, TimeUnit::Months), Tz::UTC), ms("2024-02-29T00:00:00Z"));
        assert_eq!(relative(now, rel(2, TimeUnit::Hours), Tz::UTC), now - 7_200_000);
    }
}

---
title: Aggregators
description: The aggregators KairoX supports, their parameters and bucketing rules.
---

Aggregators turn raw points into the numbers you want: averages per
15 minutes, daily totals, rates of change. A metric's `aggregators` array is a
**chain**: each aggregator runs on the output of the one before it.

```json
"aggregators": [
  { "name": "rate", "unit": "seconds" },
  { "name": "avg", "sampling": { "value": 5, "unit": "minutes" } }
]
```

KairoX implements **15 of KairosDB 1.3's 23 aggregators** today. The rest
arrive in [phase 2](../../project/roadmap/).

## Summary

| Aggregator | Kind | Parameters | Output |
|---|---|---|---|
| `avg` | range | `sampling` | Mean of the bucket |
| `count` | range | `sampling` | Number of points in the bucket (a long) |
| `dev` | range | `sampling` | Sample standard deviation (0 for a single point) |
| `first` | range | `sampling` | First value in the bucket |
| `last` | range | `sampling` | Last value in the bucket |
| `least_squares` | range | `sampling` | Two points on the fitted line: at the bucket's first and last timestamps |
| `max` | range | `sampling` | Largest value |
| `min` | range | `sampling` | Smallest value |
| `percentile` | range | `sampling`, `percentile` (0 < p ≤ 1) | Value at the percentile, interpolated between ranks |
| `sum` | range | `sampling` | Sum of the bucket |
| `diff` | point | | Difference from the previous point |
| `div` | point | `divisor` (not 0) | Each value divided by `divisor` |
| `scale` | point | `factor` | Each value multiplied by `factor` |
| `rate` | point | `unit` or `sampling` | Change per unit of time between consecutive points |
| `sampler` | point | `unit` or `sampling` | Value scaled to a per-unit amount over the gap since the previous point |

## Range aggregators

Range aggregators cut a series into buckets of width `sampling` and reduce
each bucket to one value (two for `least_squares`).

| Parameter | Default | Meaning |
|---|---|---|
| `sampling` | `{ "value": 1, "unit": "milliseconds" }` | Bucket width. Without it, only points with the same timestamp are merged, as in KairosDB. |
| `align_start_time` | `false` | Stamp each output point with its bucket's start |
| `align_end_time` | `false` | Stamp each output point with its bucket's end |
| `align_sampling` | `false` | Accepted; buckets are always aligned (see below) |
| `time_zone` | the query's `time_zone`, else UTC | Zone used for calendar buckets |

### Bucketing rules

These match KairosDB 1.3.0 and are verified by the golden tests:

- Buckets are counted from the **start of the query start's** day (for
  sampling up to days), week (Monday), month or year, in the bucket time
  zone, whether or not `align_sampling` is set.
- `days`, `weeks`, `months` and `years` are calendar units: a month bucket
  runs from the first of one month to the first of the next, and days follow
  daylight-saving changes.
- Without `align_start_time` or `align_end_time`, each output point carries
  the timestamp of the bucket's first point (`last`: the bucket's last point).
- Empty buckets produce no output.

### Example: hourly maximum in local time

```json
{
  "start_relative": { "value": 7, "unit": "days" },
  "time_zone": "Asia/Kolkata",
  "metrics": [{
    "name": "feeder.current",
    "aggregators": [{ "name": "max", "sampling": { "value": 1, "unit": "hours" }, "align_start_time": true }]
  }]
}
```

### Percentile

`percentile` is exact: values in the bucket are sorted and the result is
interpolated linearly between ranks, as KairosDB does for small buckets.
KairosDB samples buckets above 1,028 points; KairoX computes them exactly.
For very large buckets a t-digest is under consideration.

```json
{ "name": "percentile", "percentile": 0.95, "sampling": { "value": 1, "unit": "days" } }
```

### Least squares

`least_squares` fits a straight line to each bucket with the same formulas as
Apache Commons `SimpleRegression` (which KairosDB uses), so results match to
the last bits. A bucket with one point returns that point.

## Point aggregators

Point aggregators transform each point (or each pair of consecutive points)
and ignore `sampling` buckets.

| Aggregator | Formula |
|---|---|
| `diff` | `v[i] - v[i-1]`, stamped at `t[i]` |
| `div` | `v / divisor` |
| `scale` | `v * factor` |
| `rate` | `(v[i] - v[i-1]) / (t[i] - t[i-1]) * unit_ms` |
| `sampler` | `v[i] * unit_ms / (t[i] - t[i-1])` |

For `rate` and `sampler`, `unit` (for example `"seconds"`) sets the time
unit; if it is absent, `sampling` is used; the default is per millisecond.
Pairs with the same timestamp are skipped.

```json
{ "name": "rate", "unit": "minutes" }
```

## Coming in phase 2

- The remaining 8 KairosDB aggregators, for full parity
- Historian aggregates: time-weighted average (`twa`), `interpolate`,
  `at_time` and `duration_in_state`, for process data where the time a value
  was held matters more than how many samples were taken
- Aggregators for string, boolean and state values

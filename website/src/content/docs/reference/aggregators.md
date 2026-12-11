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

KairoX implements **all 21 aggregators of KairosDB 1.3** (the list its
`/api/v1/features/aggregators` returns). 64 golden tests recorded from a
real KairosDB 1.3.0 check that the answers match.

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
| `filter` | point | `filter_op`, `threshold` | Drops the points for which the comparison is true |
| `score` | point | `thresholds`, `order` | How many thresholds each value is above |
| `sma` | point | `size` | Simple moving average of the last `size` points |
| `trim` | point | `trim` | Drops the first, last or both points |
| `gaps` | other | `sampling`, `trim` | Points unchanged, plus a `null` at the start of each empty bucket |
| `save_as` | other | `metric_name`, `tags`, `add_saved_from` | Points unchanged; also writes them to another metric |
| `twa` | historian | `sampling`, `interpolation` | Time-weighted average of the bucket |
| `interpolate` | historian | `sampling`, `interpolation` | The value at each bucket start |
| `at_time` | historian | `sampling` | The last value at or before each bucket start |
| `duration_in_state` | historian | `sampling`, `state`, `unit` | Time the value equalled `state` in the bucket |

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

### filter

Drops every point for which `value <op> threshold` is true, so
`{"filter_op": "gt", "threshold": 100}` keeps values up to 100. `filter_op`
is `lt`, `lte`, `gt`, `gte`, `equal` (default) or `ne`. Longs stay longs.

```json
{ "name": "filter", "filter_op": "lt", "threshold": 0 }
```

KairoX also accepts a numeric string as `threshold` (`"0"`) and compares it
as a number.

### score

Each value becomes the number of thresholds it is above (a double). A
threshold with `"boundary": "superior"` (default) counts when the value is
greater than it; `"inferior"` counts when the value is greater than or
equal. With `"order": "descending"` the score counts down instead
(thresholds minus score).

```json
{ "name": "score", "thresholds": [{ "value": 60 }, { "value": 80, "boundary": "inferior" }] }
```

### sma

Simple moving average over the last `size` points (at least 1). The first
output point is the `size`-th input point.

### trim

`"trim": "first"`, `"last"` or `"both"` drops that many points from the
series. Without `trim` nothing is dropped.

## gaps

`gaps` makes missing data visible on charts. Points pass through unchanged,
and every empty `sampling` bucket from the query start to the query end gets
a `null` value at the bucket start. Buckets follow the range aggregator
rules above. With `"trim": true`, empty buckets before the first point and
after the last one are left out.

```json
{ "name": "gaps", "sampling": { "value": 1, "unit": "minutes" } }
```

Put `gaps` last in the chain. A query that would answer with more than a
million `null` points is refused; use a larger `sampling`.

## save_as

`save_as` returns the points unchanged and writes them to the metric
`metric_name`, so a query can store its own result (a downsampled copy,
for example). It needs write access. The saved series get:

- the `group_by` tag values of the result,
- the `tags` you give (`{"site": "plant1"}`),
- `saved_from` set to the source metric, unless `"add_saved_from": false`.

KairosDB stores nothing when the saved series would have no tag; KairoX
refuses such a query with a `400` instead. `ttl` is accepted and ignored:
data is kept according to the keyspace retention.

```json
{ "name": "save_as", "metric_name": "boiler.temp.hourly" }
```

## Historian aggregates (KairoX)

For process data, the time a value was held matters more than how many
samples were taken: a sensor that reports every second while a pump runs
and every minute while it is idle makes `avg` lean toward the running
value. These four weigh by time instead. All need a `sampling`; results
are stamped with the bucket start, and buckets follow the same rules as
the range aggregators.

| Aggregator | Result per bucket |
|---|---|
| `twa` | Area under the line divided by the time the data covers in the bucket. A bucket edge between two points uses the value interpolated there |
| `interpolate` | The value at the bucket start, from the points before and after it |
| `at_time` | The value at the bucket start, holding the last point at or before it; keeps the value's type, so it works for states |
| `duration_in_state` | How long the value equalled `state` (a number, boolean or state name) in the bucket, in `unit` (default milliseconds). Each value holds until the next point; the last one until the query end |

`interpolation` is `linear` (default) or `step` (a value holds until the
next point: right for set points and on/off signals).

Nothing is extrapolated, and only points inside the query range are used:
start the query a little earlier when the value just before the first
bucket matters. Points with bad quality are left out first, as for every
aggregator.

```json
{ "name": "duration_in_state", "state": 1, "unit": "minutes",
  "sampling": { "value": 1, "unit": "days" } }
```

## Strings, booleans and states

Numeric aggregators count booleans as 0 and 1 and skip text values.
`count`, `first`, `last`, `gaps`, `trim`, `save_as`, `at_time` and
`duration_in_state` take text as it is; `duration_in_state` matches
`"state": "RUNNING"` against text and `"state": true` against booleans.

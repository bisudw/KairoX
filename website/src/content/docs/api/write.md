---
title: Writing data
description: Push data points with POST /api/v1/datapoints.
---

```http
POST /api/v1/datapoints
Content-Type: application/json
```

The body is an array of metric objects, or a single metric object.

## Many points per series

```json
[
  {
    "name": "boiler.temp",
    "tags": { "site": "north", "unit": "b1" },
    "datapoints": [
      [1700000000000, 482.6],
      [1700000060000, 483.1]
    ]
  }
]
```

## One point

```json
{
  "name": "boiler.pressure",
  "timestamp": 1700000000000,
  "value": 12.4,
  "tags": { "site": "north", "unit": "b1" }
}
```

## Rules

| Field | Rule |
|---|---|
| `name` | Required, not empty, at most 4,096 bytes |
| `tags` | Required, at least 1 and at most 256 tags; names and values are non-empty strings of at most 4,096 bytes |
| timestamps | Milliseconds since the Unix epoch (a JSON integer) |
| values | Integers are stored as longs, other numbers as doubles. NaN and infinities are rejected. |

A series is the metric name plus its full set of tags. Writing the same
series and timestamp again overwrites the value.

## Data quality

KairoX stores a quality with every value: `good`, `uncertain` or `bad`
(the OPC UA severities). Values are good unless you say otherwise. Add the
quality as a third element of a data point, or as a `quality` field next
to `value`:

```json
[
  {"name": "boiler.temp", "tags": {"site": "plant1"},
   "datapoints": [[1700000000000, 81.2], [1700000001000, 0, "bad"]]},
  {"name": "boiler.flow", "tags": {"site": "plant1"},
   "timestamp": 1700000000000, "value": 3.4, "quality": "uncertain"}
]
```

A number is read as an OPC UA StatusCode: its top two bits give the
severity (`0x80340000` is bad). KairosDB clients that never send a quality
keep working unchanged.

## Compression

Send `Content-Encoding: gzip` with a gzipped body:

```sh
gzip -c points.json | curl -X POST localhost:8080/api/v1/datapoints \
  -H 'Content-Encoding: gzip' -H 'Content-Type: application/json' --data-binary @-
```

## Responses

- `204 No Content`: the batch is in the write-ahead log (after the group
  commit's fsync with the default `sync = "fsync"`). It becomes visible to
  queries once flushed to the backend, normally within milliseconds.
- `400 Bad Request`: the whole batch is rejected and nothing is written. The
  `errors` array names each problem, for example
  `metric[0](name=boiler.temp).datapoints[3].value must be a number.`
- `503 Service Unavailable`: the WAL disk budget is full (Cassandra has been
  down for a long time). Retry with backoff; nothing was written.

## With an API key

```sh
curl -X POST https://historian.example.com:8080/api/v1/datapoints \
  -H "Authorization: Bearer $KAIROX_KEY" -d @points.json
```

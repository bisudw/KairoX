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
| values | Integers are stored as longs, other numbers as doubles. NaN and infinities are rejected. `true` and `false` are booleans; other strings are text (see below) |

A series is the metric name plus its full set of tags. Writing the same
series and timestamp again overwrites the value.

## Source and server timestamps

Plant data often carries two times: when the device measured the value
(the source timestamp) and when a server, such as an OPC UA server or a
gateway, received it (the server timestamp). The point's timestamp is
always the source timestamp: series are ordered, bucketed and queried by
it. The server timestamp is kept next to the value, as a fourth element
or a `server_timestamp` key; quality may be `null` there.

```json
{ "name": "opc.temp", "tags": { "node": "ns=2;s=T1" },
  "datapoints": [[1700000000000, 20.5, "good", 1700000000012], [1700000001000, 20.6, null, 1700000001009]] }
```

Set `stamp_server_time = true` in `[http]` to give every value written
without one the time KairoX received it (8 more bytes per stored value).
Read them back with `"include_server_time": true` on a raw query; the
difference between the two shows how late data arrives. Exports keep
server timestamps (a fourth element in JSON Lines, a `server_timestamp`
column in CSV and Parquet).

## Strings, booleans and states

Besides numbers, a value can be a boolean or text: a string value or a
named state such as a pump's `"RUNNING"`, a batch ID or an alarm text.

```json
[
  { "name": "valve.open", "tags": { "valve": "V12" }, "datapoints": [[1700000000000, true]] },
  { "name": "pump.state", "tags": { "pump": "P3" }, "datapoints": [[1700000000000, "RUNNING"]] },
  { "name": "batch.id", "type": "string", "tags": { "line": "2" }, "datapoints": [[1700000000000, "0042"]] }
]
```

A string that reads as a number is stored as that number, because many
KairosDB clients send numbers as strings. To keep such values as text
(IDs with leading zeros, codes), give the metric `"type": "string"`.
`"type": "boolean"` also accepts `0`, `1`, `"true"` and `"false"`;
`"type": "long"` or `"double"` refuses text. Text is at most 65,536 bytes.

Queries return each value with its type. Numeric aggregators count
booleans as 0 and 1 (so `avg` of a boolean is the fraction of points that
were true) and skip text; `count`, `first`, `last`, `gaps`, `trim`,
`save_as`, `at_time` and `duration_in_state` take text as it is. See
[historian aggregates](/reference/aggregators/#historian-aggregates-kairox)
for time spent in a state. The Explorer plots booleans as 0 and 1 and
states as steps.

Exports keep the type: JSON Lines and Parquet (columns `value_bool` and
`value_text`) bring it back on import. CSV holds plain text, so on import
`true`/`false` become booleans and numeric text becomes a number again.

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

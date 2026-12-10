---
title: Metadata and deletes
description: Metric and tag listings, query/tags, deletes, version and health endpoints.
---

## Metric, tag names and values

```sh
curl localhost:8080/api/v1/metricnames
curl 'localhost:8080/api/v1/metricnames?prefix=boiler.'
curl localhost:8080/api/v1/tagnames
curl localhost:8080/api/v1/tagvalues
```

Each returns `{"results": ["...", "..."]}`.

## Query tags

`POST /api/v1/datapoints/query/tags` takes the same body as a
[query](../../api/query/) and returns the tags of the matching series,
without values. Aggregators and `group_by` are ignored.

```json
{
  "queries": [
    { "results": [{ "name": "boiler.temp", "tags": { "site": ["north", "south"], "unit": ["b1"] }, "values": [] }] }
  ]
}
```

## Delete data points

`POST /api/v1/datapoints/delete` takes a query body and deletes every point
it matches: the metric, the tag filter and the time range. Aggregators,
`group_by` and `limit` are ignored, as in KairosDB. Answers `204`.

```json
{
  "start_absolute": 1700000000000,
  "end_absolute": 1700086400000,
  "metrics": [{ "name": "boiler.temp", "tags": { "unit": "b1" } }]
}
```

## Delete a metric

```sh
curl -X DELETE localhost:8080/api/v1/metric/boiler.temp
```

Removes the metric, all its series and points. Answers `204`.

## Version

```sh
curl localhost:8080/api/v1/version
# {"version":"KairoX 0.1.0"}
```

## Health

- `GET /api/v1/health/check` answers `204` when the node can reach its
  storage backend and `503` when it cannot. Use it for load balancer and
  Kubernetes probes.
- `GET /api/v1/health/status` returns a JSON object with details about the
  node and its backend.

Both work without credentials in every access mode.

---
title: Monitoring
description: Prometheus metrics, health checks, query slots and clock drift warnings.
---

## Health

| Endpoint | Answer |
|---|---|
| `GET /api/v1/health/check` | 204 when storage accepts reads and writes, else 503 |
| `GET /api/v1/health/status` | JSON list of status lines, including the WAL backlog |

Both work without credentials in every access mode.

## Load history (KairoX extension)

`GET /api/v1/stats?range=1h` feeds the web UI's Overview page. Every 10 seconds the node records its ingest rate
(points per second), query rate, mean query time and the host's CPU and memory use. It keeps 7 days in memory, so the
history starts again when the node restarts. `range` is `15m`, `1h`, `6h`, `24h` or `7d` (any number of `m`, `h` or
`d`, up to 7 days); the history comes back averaged into at most 120 buckets.

```json
{
  "interval_secs": 10,
  "host": { "cpus": 8, "cpu": 12.5, "memory_used": 3000000000, "memory_total": 8000000000,
            "disk_used": 17000000000, "disk_total": 28000000000, "uptime_secs": 86400 },
  "samples": [{ "t": 1796918400000, "ingest": 1200.0, "queries": 0.5, "latency_ms": 40.0, "cpu": 12.5, "memory": 37.5 }]
}
```

`disk_*` is the disk that holds the data directory. It needs read access, like the data API.

## Prometheus metrics

`GET /metrics` returns the Prometheus text format. It needs read access:
in `authenticated` mode give Prometheus an API key with read permission.

```yaml
scrape_configs:
  - job_name: kairox
    authorization:
      credentials: kx_your_read_key
    static_configs:
      - targets: ["kairox-1:8080"]
```

| Metric | Type | Meaning |
|---|---|---|
| `kairox_write_requests_total` | counter | `POST /api/v1/datapoints` requests |
| `kairox_write_rejected_total` | counter | Writes rejected as invalid (400) |
| `kairox_write_unavailable_total` | counter | Writes refused because the WAL is full (503) |
| `kairox_points_received_total` | counter | Points accepted |
| `kairox_queries_total` | counter | Queries run |
| `kairox_query_errors_total` | counter | Queries that failed |
| `kairox_queries_rejected_total` | counter | Queries refused because every query slot was busy (503) |
| `kairox_queries_in_flight` | gauge | Queries running now |
| `kairox_query_seconds_total` | counter | Time spent running queries |
| `kairox_query_cache_hits_total` | counter | Metric reads answered from the query cache (`cache_time`) |
| `kairox_query_cache_misses_total` | counter | Metric reads with `cache_time` that read storage |
| `kairox_query_cache_points` | gauge | Points held in the query cache |
| `kairox_future_points_total` | counter | Points timestamped further ahead than `max_clock_drift_secs` |
| `kairox_max_future_seconds` | gauge | Largest lead over the server clock seen |
| `kairox_wal_backlog_records` | gauge | WAL records not yet written to Cassandra |
| `kairox_wal_bytes` | gauge | WAL size on disk |
| `kairox_backend_up` | gauge | 1 when Cassandra accepts writes |
| `kairox_flushed_points_total` | counter | Points written from the WAL to Cassandra |
| `kairox_dead_letter_records_total` | counter | WAL records set aside because Cassandra kept rejecting them |

Alerts worth having: `kairox_backend_up == 0`, a growing
`kairox_wal_backlog_records`, any increase in
`kairox_dead_letter_records_total` or `kairox_queries_rejected_total`.

## Queries never hold up writes

Writes, queries and the web UI share port 8080 by default. Queries run in
a fixed number of slots (`max_concurrent_queries`, default 2 × CPUs). When
every slot is busy, a query waits up to `query_queue_timeout_secs` and then
gets 503 with a message to retry. Writes do not use slots, so a burst of
heavy dashboard queries cannot slow ingestion down.

To keep the web UI and the login and API key endpoints off the data port,
set `admin_listen`, for example to `127.0.0.1:8081`. Port 8080 then serves
only the data API and `/metrics`.

## Running queries and kill query (KairoX extension)

An administrator can list the queries running on a node and stop one.
KairosDB 1.3 has no equivalent.

```
GET /api/v1/queries
{"queries": [{"id": 7, "kind": "query", "metrics": ["energy.meter.voltage"],
              "principal": "api_key:3f2a", "started": 1796918400000}]}

DELETE /api/v1/queries/7     → 204; the query's client gets 409 "query cancelled"
```

`kind` is `query`, `query_tags` or `delete`. Cancelling stops the query's
storage reads at once. A client that disconnects cancels its query the same
way. Ids count up from 1 on each node and restart when it restarts.

A query reads at most 16 of its metrics at once, so one very large query
cannot flood the storage.

## Clock drift

A sender whose clock runs ahead writes points that queries for "now" miss.
KairoX stores such points but counts them in `kairox_future_points_total`
and logs a warning, at most once a minute, naming the metric and how far
ahead it is. The threshold is `max_clock_drift_secs` (default 300).

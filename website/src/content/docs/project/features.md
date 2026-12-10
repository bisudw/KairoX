---
title: Feature status
description: Every planned KairoX feature with its phase and current status.
---

<span class="kx-ok">Done</span> built and tested ·
<span class="kx-wip">In progress</span> partly built ·
<span class="kx-plan">Planned</span> not started

## KairosDB compatibility

| Feature | Phase | Status |
|---|---|---|
| `POST /api/v1/datapoints` (JSON, gzip, array or single object) | 0 | <span class="kx-ok">Done</span> |
| `POST /api/v1/datapoints/query` with tag filters | 0 | <span class="kx-ok">Done</span> |
| `metricnames` (with `?prefix=`), `tagnames`, `tagvalues`, `version`, `health/check`, `health/status` | 0–1 | <span class="kx-ok">Done</span> |
| Telnet ingest | — | Removed (use REST) |
| `POST /api/v1/datapoints/query/tags` | 1 | <span class="kx-ok">Done</span> |
| Delete data points and metrics | 1 | <span class="kx-ok">Done</span> |
| Group by tag | 0 | <span class="kx-ok">Done</span> |
| 15 aggregators | 1 | <span class="kx-ok">Done</span> |
| Exact KairosDB bucketing, calendar units, `time_zone` | 1 | <span class="kx-ok">Done</span> |
| Golden tests against KairosDB 1.3.0 (43 cases) | 0 | <span class="kx-ok">Done</span> |
| Group by time, value, bin | 2 | <span class="kx-ok">Done</span> |
| `filter`, `gaps`, `save_as`, `score`, `sma`, `trim` (all 21 of KairosDB 1.3) | 2 | <span class="kx-ok">Done</span> |
| Rollups (API and UI) | 2 | <span class="kx-plan">Planned</span> |
| Metadata, features and admin APIs | 2 | <span class="kx-plan">Planned</span> |
| Query cache, kill query | 2 | <span class="kx-plan">Planned</span> |
| Import from an existing KairosDB keyspace | 2 | <span class="kx-plan">Planned</span> |
| Export to JSON lines (KairosDB export format), CSV or Parquet as a background job | 2 | <span class="kx-ok">Done</span> |
| Import KairoX and KairosDB export files, write bodies, CSV and Parquet, with dry run | 2 | <span class="kx-ok">Done</span> |
| Graphite ingest | — | Dropped |

## Storage

| Feature | Phase | Status |
|---|---|---|
| Storage traits and conformance suite | 0 | <span class="kx-ok">Done</span> |
| In-memory backend persisted with the binary WAL | 0 | <span class="kx-ok">Done</span> |
| Cassandra 5.0.7+ backend with roaring-bitmap tag index | 1 | <span class="kx-ok">Done</span> |
| Binary WAL: CRC, group commit, circuit breaker, replay, backpressure | 1 | <span class="kx-ok">Done</span> |
| Compressed point blocks (Gorilla) | 1 | <span class="kx-plan">Planned</span> |
| Separate `dc_write` / `dc_read` datacenters | 3 | <span class="kx-plan">Planned</span> |
| Postgres backend | 4 | <span class="kx-plan">Planned</span> |

## Web UI

| Feature | Phase | Status |
|---|---|---|
| App shell (React, Vite, Tabler, light and dark) | 0 | <span class="kx-wip">In progress</span> |
| Query explorer | 1 | <span class="kx-ok">Done</span> |
| Setup, login, API key and password pages | 1 | <span class="kx-ok">Done</span> |
| Jobs page: export, import, backup, progress, downloads | 2 | <span class="kx-ok">Done</span> |
| Rollups pages | 2 | <span class="kx-plan">Planned</span> |
| Settings and connectors pages | 2 | <span class="kx-plan">Planned</span> |
| Cluster page (nodes, shards, buffers) | 3 | <span class="kx-plan">Planned</span> |

## Security

| Feature | Phase | Status |
|---|---|---|
| Access modes: passwordless, mixed, authenticated | 1 | <span class="kx-ok">Done</span> |
| Mandatory admin password (Argon2id), setup token | 1 | <span class="kx-ok">Done</span> |
| API keys (Bearer or Basic on REST) | 1 | <span class="kx-ok">Done</span> |
| HTTPS, Cassandra TLS with optional client certificate | 1 | <span class="kx-ok">Done</span> |
| Users, groups, per-metric ACL | 2 | <span class="kx-wip">In progress</span> (pattern matcher) |
| Audit log | 2 | <span class="kx-plan">Planned</span> |
| Node-to-node mTLS, client-certificate login | 3–4 | <span class="kx-plan">Planned</span> |

## Cluster

| Feature | Phase | Status |
|---|---|---|
| Node roles | 3 | <span class="kx-wip">In progress</span> (config only) |
| Discovery: seeds, DNS, Kubernetes, mDNS, Cassandra registry | 3 | <span class="kx-plan">Planned</span> |
| Gossip membership | 3 | <span class="kx-plan">Planned</span> |
| 4,096 virtual shards, rendezvous hashing, gRPC forwarding | 3 | <span class="kx-plan">Planned</span> |
| Optional Kafka / Redpanda tier | 3 | <span class="kx-plan">Planned</span> |
| WAL replication to a peer | 4 | <span class="kx-plan">Planned</span> |

## Industrial historian

| Feature | Phase | Status |
|---|---|---|
| Data quality per value (OPC UA severities) | 1–2 | <span class="kx-ok">Done</span> (stored, returned on raw queries, bad values left out of aggregates) |
| Source and server timestamps | 2 | <span class="kx-plan">Planned</span> |
| Corrections that keep originals | 2 | <span class="kx-plan">Planned</span> |
| Annotations | 2 | <span class="kx-plan">Planned</span> |
| Historian aggregates: `twa`, `interpolate`, `at_time`, `duration_in_state` | 2 | <span class="kx-plan">Planned</span> |
| String, boolean and state values | 2 | <span class="kx-plan">Planned</span> |
| Connector gRPC interface and SDK | 2 | <span class="kx-wip">In progress</span> (types only) |
| Deadband and swinging-door compression | 3 | <span class="kx-plan">Planned</span> |
| ISA-95 asset hierarchy | 3 | <span class="kx-plan">Planned</span> |
| Clock drift warnings | 1 | <span class="kx-ok">Done</span> |

## Operations

| Feature | Phase | Status |
|---|---|---|
| Docker image (Debian slim, non-root, tini) | 0 | <span class="kx-ok">Done</span> |
| systemd unit with hardening | 0 | <span class="kx-ok">Done</span> |
| TOML config with environment overrides | 0 | <span class="kx-ok">Done</span> |
| Graceful shutdown on SIGTERM, TLS reload on SIGHUP | 0–1 | <span class="kx-ok">Done</span> |
| Prometheus metrics endpoint (`GET /metrics`) | 1 | <span class="kx-ok">Done</span> |
| Query slots so heavy queries never hold up writes; optional separate UI/admin port | 1 | <span class="kx-ok">Done</span> |
| Encrypted configuration and security backup, with preview and restore | 2 | <span class="kx-ok">Done</span> |
| Scheduled exports and backups | 2 | <span class="kx-ok">Done</span> |
| Job files in S3, Azure or GCS | 2 | <span class="kx-plan">Planned</span> |
| Cassandra snapshot backup and restore from the UI | 3 | <span class="kx-plan">Planned</span> |
| Helm chart | 3 | <span class="kx-plan">Planned</span> |

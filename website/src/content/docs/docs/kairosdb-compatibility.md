---
title: Coming from KairosDB
description: What KairoX keeps from KairosDB 1.3, what it changes and what it drops.
---

KairoX aims to be a drop-in replacement for KairosDB 1.3. Clients that use the
public REST API should work unchanged. Clients that write over KairosDB's
telnet protocol need to switch to REST (see below).

## What stays the same

| Area | Notes |
|---|---|
| `POST /api/v1/datapoints` | JSON array or single object, gzip bodies, `datapoints` pairs or `timestamp`/`value` |
| `POST /api/v1/datapoints/query` | Same query JSON: absolute and relative times, tag filters, `group_by`, aggregator chains, `limit`, `order`, `time_zone` |
| `POST /api/v1/datapoints/query/tags` | Same response shape |
| `POST /api/v1/datapoints/delete`, `DELETE /api/v1/metric/{name}` | Same semantics |
| `GET /api/v1/metricnames`, `tagnames`, `tagvalues`, `version`, `health/check`, `health/status` | Same paths; `metricnames` supports `?prefix=` |
| Aggregator bucketing | Buckets count from the start of the query start's day, week, month or year in the query time zone |

Behaviour is checked by golden tests: 43 request and response pairs recorded
from KairosDB 1.3.0 and replayed on every test run.

## What changes

- **Storage schema.** KairoX uses a new Cassandra schema with a real tag
  index. It cannot read an existing KairosDB keyspace directly; an import
  tool is planned for phase 2.
- **Security.** An admin password is always required for admin pages and
  APIs. Data access stays open in `passwordless` mode, which matches KairosDB.
  See [Security model](../../security/overview/).
- **Durability.** Writes are acknowledged after a local fsync and buffered
  while Cassandra is down. When the buffer is full, KairoX answers `503`
  instead of dropping data.
- **Validation.** NaN and infinite values are rejected (as in KairosDB 1.3).
  Metric names, tag names and tag values are limited to 4,096 bytes, and a
  series may have at most 256 tags.
- **UI.** The web UI is a new React application with a query explorer and
  security pages.

## What is not there yet

These KairosDB features are planned for [phase 2](../../project/roadmap/):

- The remaining 8 aggregators (15 of 23 are implemented)
- `group_by` time, value and bin (tag grouping works today)
- Rollups, metadata API, features API and admin APIs
- Query cache and kill query

## What is dropped

- **Telnet ingest** (`put` and `putm` on port 4242). Send data with
  [`POST /api/v1/datapoints`](../../api/write/) instead; batch many points
  per request and use gzip for high rates.
- **Graphite ingest** (the kairos-carbon plugin). Use REST or a connector
  instead. See [ADR 0003](../../architecture/decisions/).

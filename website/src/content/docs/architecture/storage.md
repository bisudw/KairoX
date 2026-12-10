---
title: Storage
description: Storage traits, the Cassandra schema and the in-memory backend.
---

## Storage traits

All storage access goes through three async traits in `kairox-storage`:

| Trait | Responsibility |
|---|---|
| `SeriesIndex` | Series lookup and the tag index |
| `PointStore` | Writing, scanning and deleting points |
| `MetaStore` | Metadata, leases and settings |

Every backend must pass the shared conformance suite
(`kairox_storage::conformance::run_all`), which defines "done" for a backend.
Ingest, query and UI code never mention Cassandra, so a Postgres backend can
follow in phase 4.

## Cassandra schema

| Table | Purpose |
|---|---|
| `series` | One row per series: metric name and tags |
| `tag_index` | Tag name and value to series, as roaring bitmaps |
| `series_rows` | Which time rows exist for a series |
| `points` | One row per point, partitioned in rows of three weeks per series |
| `string_index` | Metric names, tag names and tag values for listings |
| `metadata` | The KairosDB metadata store: service, service key, key, value |
| `jobs` | Background job records (export, import, backup), one JSON document per job |

A series ID is the XXH3-64 hash of the metric name and tags. Compressed point
blocks (Gorilla encoding) are the next storage optimisation and will also let
query nodes merge unflushed tails from ingest nodes.

The schema is new, so KairoX cannot read a KairosDB keyspace directly. An
import tool is planned for phase 2.

## In-memory backend

For development and demos: points live in memory and persist through the
same binary WAL, so a restart replays them. It is not meant for production
volumes.

## Data model

| Concept | Notes |
|---|---|
| Metric | A name such as `boiler.temp` |
| Tags | At least one `name=value` pair, at most 256 |
| Series | Metric + full tag set |
| Value | Long or double today. String, boolean and state values come in phase 2. |
| Quality | An OPC UA-style quality code per value is planned (type exists today) |
| Timestamps | Milliseconds since the epoch. Separate source and server timestamps come in phase 2. |

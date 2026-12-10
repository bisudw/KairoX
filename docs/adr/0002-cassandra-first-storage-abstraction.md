# 0002. Cassandra 5.0.7+ first, behind storage traits

- Status: Accepted
- Date: 2026-12-10

## Context

KairosDB runs on Cassandra and existing users know how to operate it. Some
sites would prefer Postgres. KairosDB's layout (one cell per point, tag search
by scanning row keys) limits throughput at scale.

## Decision

- All storage access goes through three traits in `kairox-storage`:
  `SeriesIndex`, `PointStore`, `MetaStore`. They are async (`async-trait`).
- Phase 1 implements only Cassandra (`kairox-storage-cassandra`, `scylla`
  driver), targeting Apache Cassandra 5.0.7 or later (fixes CVE-2026-27314).
- New schema: compressed blocks (Gorilla-style) per series and day, plus a
  real tag index. Existing KairosDB data comes in through an import tool.
- A shared conformance suite (`kairox_storage::conformance`) defines "done"
  for every backend. Postgres follows in phase 4.

## Consequences

- Ingest, query and UI code never mention Cassandra.
- Not wire-compatible with an existing KairosDB keyspace; import needed.
- Trait design must avoid Cassandra-only assumptions (e.g. LWT leases go
  behind `MetaStore`).

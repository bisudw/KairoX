# 0007. Gossip discovery, local WAL, split read/write clusters

- Status: Accepted
- Date: 2026-12-10

## Context

Target: 1 billion points per hour (about 280,000/s) with 10x headroom, no
data loss when Cassandra is unavailable, and dashboards that never slow ingest.

## Decision

- Discovery by seed list, DNS, Kubernetes or mDNS, with a Cassandra
  registry table as fallback; membership and failure detection by gossip
  (`chitchat`).
- Every ingest node has a write-ahead log (`kairox-wal`): CRC per record,
  group commit, circuit breaker when Cassandra fails, capped-rate replay,
  disk budget with 503 backpressure instead of silent drops.
- One Cassandra cluster with two datacenters: `dc_write` for ingest at
  LOCAL_QUORUM, `dc_read` for queries. Query nodes also read unflushed tails
  from ingest nodes to hide replication lag.
- 4,096 virtual shards over ingest nodes by rendezvous hashing; forwarding
  over gRPC. Optional Kafka / Redpanda tier above about 10 million points/s.

## Consequences

More moving parts than KairosDB; the cluster page must make them visible
(buffer depth, oldest unflushed point, replay rate, shard ownership).
A WAL does not survive a dead disk: use Kafka or WAL peer replication (phase 4).

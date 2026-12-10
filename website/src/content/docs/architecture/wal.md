---
title: Write-ahead log
description: How KairoX acknowledges, buffers and replays writes.
---

Every node that accepts writes keeps a binary write-ahead log (WAL) on local
disk. It is why KairoX can promise not to drop data when Cassandra is slow or
unavailable.

## Format

- Segment files of 64 MiB (`[wal] segment_bytes`)
- A CRC32 on every record; a torn tail after a crash is detected and
  repaired on start
- A checkpoint records what has reached the backend; finished segments are
  deleted

## Acknowledgement

Writers are grouped: many concurrent requests share one fsync (group commit),
so durability costs little throughput. With `sync = "fsync"` (the default) a
client's `204` means the data is on disk. `sync = "os"` acknowledges after the
write reaches the OS, which is faster but can lose the last moments on power
loss.

## Flushing

A background flusher tails the WAL and writes to the backend in batches of up
to 20,000 points.

## When Cassandra is down

1. Writes fail, and a **circuit breaker** backs off (up to 10 seconds between
   attempts) instead of hammering the cluster.
2. The WAL keeps accepting writes up to `max_bytes` (10 GiB by default).
3. When the budget is used up, the node answers **`503`** on REST and pauses
   reading telnet connections. Clients slow down; nothing is silently dropped.
4. When Cassandra returns, the WAL is **replayed oldest first**, optionally
   capped by `replay_points_per_sec` so catch-up does not overload the
   cluster.

## Dead letters

A batch that the backend keeps rejecting while otherwise healthy (for example
a value it cannot store) is moved to `<wal dir>/dead-letter/` so it does not
stall everything behind it.

## Sizing

Budget for the longest Cassandra outage you want to ride out:

```
max_bytes ≈ points per second × bytes per point × outage seconds
```

The WAL must be on a local disk, not NFS. It does not survive the loss of
that disk; for that, use the optional Kafka tier (phase 3) or WAL replication
to a peer (phase 4).

# Cassandra tuning on the test server

Measured on 2026-12-10 on 172.16.0.11 (8 vCPU KVM guest, 8 GB RAM, HDD,
~24 MiB of Cassandra data, all of it in page cache). KairoX and KairosDB 1.3
share the one Cassandra 5.0.7 node.

## Where the time goes

A Cassandra read of one partition runs on one `ReadStage` thread. A traced
read of one KairoX `points` partition (26,865 rows) took ~97 ms of server
time on a single thread. A one-metric, one-month query touches two
partitions (rows are 3 weeks wide), so it can only ever use about two
cores, whatever `concurrent_reads` or the thread pools are set to. The
benchmark sends one query at a time, so it measures exactly this.

Cassandra is not the limit under concurrency. With N clients each looping
"Raw, 1 metric, month" on different metrics (`cass_load.py sweep`):

| clients | KairoX q/s | Cassandra cores | host busy cores |
|--------:|-----------:|----------------:|----------------:|
| 1  | 3.9-5.9 | 1.5-1.6 | 1.9-2.1 |
| 4  | 15.5-16.5 | 4.3-4.4 | 5.7-5.9 |
| 8  | 27 | 5.0 | 6.9 |
| 16 | 28-29 | 5.2 | 7.3 |

From 8 clients on, the host is saturated (Cassandra ~5 cores, KairoX or
KairosDB, and the load generator the rest), at ~1.2 M points/s.

Splitting one query's time range into parallel pieces (`cass_load.py split`,
one month as K parallel HTTP requests) cut a one-metric month from
~350 ms to 70-145 ms with 4-8 slices. That is the change that puts more
cores on a single query, and it belongs in KairoX's read path (split each
partition's `ts` range into a few slices and read them concurrently), not
in Cassandra's config.

## Settings applied (Dockerfile.cassandra)

| setting | stock | now | why |
|---|---|---|---|
| file_cache_enabled / file_cache_size | off | on, 256 MiB | skip LZ4 decompression on hot reads (hit rate 99.4% after) |
| memtable_allocation_type | heap_buffers | offheap_objects | less garbage on the 2 GB heap |
| memtable default | skiplist | trie | cheaper memtable reads and writes |
| concurrent_compactors | 2 (auto) | 4 | ingest bursts |
| compaction_throughput | 64 MiB/s | 128 MiB/s | ingest bursts |

Left alone, with reasons: `concurrent_reads` (32) and native transport
threads (128) are already above 8 cores and never queued; heap stays 2 GB
G1 (two JVMs plus KairoX share 8 GB, and ZGC spends more CPU on a host that
is already CPU-bound under load); HDD read-ahead (data is in page cache);
BTI sstables and `storage_compatibility_mode: NONE` (not reversible to
Cassandra 4 compatibility); per-table compression chunk size (schema owned
by KairoX).

Result: within run-to-run noise on the benchmark (medians move by up to
2x between identical runs on this VM), throughput ceiling unchanged
(~1.2 M points/s), Cassandra cores under load 5.0 -> 5.2, max young GC
pause 94 ms -> 67 ms. The settings are safe defaults for this box but do
not by themselves make queries faster.

## Host

The VM's CPU model is "QEMU Virtual CPU version 2.5+": no AVX/AVX2, and
the JVM runs with `UseAVX=0`. Setting the hypervisor CPU type to `host`
(or x86-64-v3) would speed up both JVMs and KairoX with no config change.

## Undo

In docker-compose.yml put back `image: cassandra:5.0.7` for the cassandra
service (drop `build:`), then `docker compose up -d cassandra`. The stock
config captured before the change is in `~/cassandra-baseline` on the
server.

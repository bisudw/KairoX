# Golden tests against KairosDB 1.3

Phase 0 deliverable. The same request is sent to a real KairosDB 1.3 (in
Docker, on Cassandra) and to KairoX, and the JSON responses must match.
This is how KairoX proves it is a drop-in replacement, especially for the
aggregator bucketing rules (see `docs/features.md`).

Planned layout:

```
golden/
  docker-compose.kairosdb.yml   # KairosDB 1.3 + Cassandra, for recording
  cases/<name>/write.json       # data to load
  cases/<name>/query.json       # query to run
  cases/<name>/expected.json    # response recorded from KairosDB
```

Expected files are recorded once from KairosDB and committed, so CI does
not need a KairosDB instance.

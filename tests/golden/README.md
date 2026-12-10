# Golden tests against KairosDB 1.3

The same requests are sent to a real KairosDB 1.3.0 and to KairoX, and the
JSON responses must match. This is how KairoX proves it is a drop-in
replacement, especially for the aggregator bucketing rules.

```
golden/
  record.py              # defines the cases and records them from KairosDB
  golden.rs              # replays every case against KairoX (cargo test)
  cases/_data_<set>.json # data written before the cases that use it
  cases/<name>.json      # {data, path, query, status, response}
```

Expected responses are recorded once and committed, so CI needs no KairosDB.

## Re-recording

Run KairosDB 1.3.0 with its default H2 datastore (Java 8), on port 18080:

```sh
tar xzf kairosdb-1.3.0-1.tar.gz && cd kairosdb
sed -i 's/port: 8080/port: 18080/; s/port: 4242/port: 14242/' conf/kairosdb.conf  # KairosDB's own telnet port, unused
JAVA_HOME=/path/to/jdk8 bin/kairosdb.sh run
python3 tests/golden/record.py http://127.0.0.1:18080
```

## What the cases established (KairosDB 1.3.0)

- Range buckets count from the start of the query start's **day** (sampling
  in ms, seconds, minutes, hours or days), **week** (Monday), **month** or
  **year**, in the query time zone. `align_sampling` makes no difference.
- Output timestamps: bucket start with `align_start_time`, bucket end with
  `align_end_time`, else the first point in the bucket (`last`: the last point).
- Without `sampling`, range aggregators use 1 ms buckets.
- `sample_size` counts points after `limit`.
- An unknown metric returns one result with empty `tags` and `values` and no `group_by`.
- `least_squares` matches Apache Commons Math `SimpleRegression` on raw timestamps.
- Points of different series with the same timestamp come back in no defined
  order (heap merge); the test compares them as a set.

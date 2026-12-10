"""Side-by-side ingest and query timing for KairoX and KairosDB 1.3 (same Cassandra).

Run it on the test server (deploy/test-server), where both store in the
same Cassandra. BENCH_PREFIX (default "bench.") names the metrics, so a
rerun can load into fresh ones.
usage: python3 compare_kairosdb.py <import.csv> [--skip-ingest] [--split]
--split also times KairoX with "split_reads": true (as "KairoX split") and
forces it off for plain "KairoX".
The CSV comes from tests/sample-data/energy_meter.py.
Writes the month to metrics named <BENCH_PREFIX><metric> on both, then times queries.
"""

import csv
import gzip
import json
import os
import statistics
import sys
import time
import urllib.request

SYSTEMS = {"KairoX": "http://127.0.0.1:8080", "KairosDB": "http://127.0.0.1:18080"}
PREFIX = os.environ.get("BENCH_PREFIX", "bench.")
START = 1793471400000  # 2026-11-01 00:00 IST
END = START + 30 * 86400000
DAY15 = START + 14 * 86400000
BATCH = 10000
WARMUP, RUNS = 3, 30


def post(url, body, gz=False):
    data = json.dumps(body).encode()
    headers = {"Content-Type": "application/json"}
    if gz:
        data = gzip.compress(data)
        headers["Content-Encoding"] = "gzip"
    req = urllib.request.Request(url, data=data, headers=headers)
    with urllib.request.urlopen(req, timeout=300) as r:
        raw = r.read()
        return json.loads(raw) if raw else None


def load(path):
    series = {}
    with open(path, newline="") as f:
        for row in csv.DictReader(f):
            key = (row["metric"], row["tags"])
            series.setdefault(key, []).append([int(row["timestamp"]), float(row["value"])])
    batches, cur, n = [], [], 0
    for (metric, tags), pts in series.items():
        for i in range(0, len(pts), BATCH):
            chunk = pts[i : i + BATCH]
            cur.append({"name": PREFIX + metric, "tags": json.loads(tags), "datapoints": chunk})
            n += len(chunk)
            if sum(len(c["datapoints"]) for c in cur) >= BATCH:
                batches.append(cur)
                cur = []
    if cur:
        batches.append(cur)
    return sorted({PREFIX + m for m, _ in series}), batches, n


def count(base, metrics):
    q = {
        "start_absolute": START,
        "end_absolute": END,
        "metrics": [{"name": m, "aggregators": [{"name": "count", "sampling": {"value": 100, "unit": "days"}}]} for m in metrics],
    }
    out = post(base + "/api/v1/datapoints/query", q)
    return int(sum(v[1] for qq in out["queries"] for r in qq["results"] for v in r["values"]))


def ingest(name, base, metrics, batches, n):
    t0 = time.perf_counter()
    for b in batches:
        post(base + "/api/v1/datapoints", b, gz=True)
    accepted = time.perf_counter() - t0
    while True:
        c = count(base, metrics)
        if c >= n:
            break
        if time.perf_counter() - t0 > 600:
            print(f"{name}: only {c} of {n} points readable after 10 minutes")
            break
        time.sleep(0.25)
    readable = time.perf_counter() - t0
    return accepted, readable


def m(name, aggs=None, **extra):
    d = {"name": PREFIX + "energy.meter." + name}
    if aggs:
        d["aggregators"] = aggs
    d.update(extra)
    return d


def agg(name, value, unit, **extra):
    return {"name": name, "sampling": {"value": value, "unit": unit}, "align_sampling": True, **extra}


MONTH = {"start_absolute": START, "end_absolute": END - 1}
QUERIES = [
    ("Raw, 1 metric, 1 day", {"start_absolute": DAY15, "end_absolute": DAY15 + 86400000 - 1, "metrics": [m("active_power")]}),
    ("Raw, 1 metric, month", {**MONTH, "metrics": [m("active_power")]}),
    ("Raw, 10 metrics, month", {**MONTH, "metrics": [m(p) for p in (
        "voltage", "current", "active_power", "reactive_power", "apparent_power",
        "power_factor", "frequency", "energy_import", "thd_voltage", "temperature")]}),
    ("Avg 1 h, month", {**MONTH, "metrics": [m("active_power", [agg("avg", 1, "hours")])]}),
    ("Daily max of 15-min demand", {**MONTH, "metrics": [m("active_power", [agg("avg", 15, "minutes"), agg("max", 1, "days")])]}),
    ("Avg 1 h, 5 metrics", {**MONTH, "metrics": [m(p, [agg("avg", 1, "hours")]) for p in (
        "voltage", "current", "active_power", "power_factor", "frequency")]}),
    ("Group by tag + avg 1 day", {**MONTH, "metrics": [m("current", [agg("avg", 1, "days")],
        tags={"site": ["plant1"]}, group_by=[{"name": "tag", "tags": ["meter", "feeder"]}])]}),
    ("P95 per day", {**MONTH, "metrics": [m("voltage", [agg("percentile", 1, "days", percentile=0.95)])]}),
]


def timed(base, q):
    t0 = time.perf_counter()
    out = post(base + "/api/v1/datapoints/query", q)
    ms = (time.perf_counter() - t0) * 1000
    pts = sum(len(r["values"]) for qq in out["queries"] for r in qq["results"])
    first = next((r["values"][0][1] for qq in out["queries"] for r in qq["results"] if r["values"]), None)
    return ms, pts, first


def p95(xs):
    xs = sorted(xs)
    return xs[min(len(xs) - 1, round(0.95 * (len(xs) - 1)))]


def main():
    metrics, batches, n = load(sys.argv[1])
    report = {"points": n, "requests": len(batches), "ingest": {}, "queries": []}
    if "--skip-ingest" not in sys.argv:
        for name, base in SYSTEMS.items():
            a, r = ingest(name, base, metrics, batches, n)
            report["ingest"][name] = {"accepted_s": round(a, 2), "readable_s": round(r, 2)}
            print(name, "ingest", report["ingest"][name], flush=True)
    # name -> (base URL, extra query fields)
    timed_systems = {name: (base, {}) for name, base in SYSTEMS.items()}
    if "--split" in sys.argv:
        timed_systems["KairoX"] = (SYSTEMS["KairoX"], {"split_reads": False})
        timed_systems["KairoX split"] = (SYSTEMS["KairoX"], {"split_reads": True})
    for label, q in QUERIES:
        row = {"query": label}
        for base, extra in timed_systems.values():
            for _ in range(WARMUP):
                timed(base, {**q, **extra})
        # Alternate the systems run by run, so none gets a quieter moment.
        runs = {name: [] for name in timed_systems}
        for _ in range(RUNS):
            for name, (base, extra) in timed_systems.items():
                runs[name].append(timed(base, {**q, **extra}))
        for name, rs in runs.items():
            ms = [r[0] for r in rs]
            first = rs[0]
            row[name] = {"median_ms": round(statistics.median(ms), 1), "p95_ms": round(p95(ms), 1),
                         "points": first[1], "first": first[2]}
        report["queries"].append(row)
        print(json.dumps(row), flush=True)
    with open("bench-result.json", "w") as f:
        json.dump(report, f, indent=1)


if __name__ == "__main__":
    main()

"""Cassandra headroom tests for the shared test server (run on 172.16.0.11).

1. Concurrency sweep: N clients each looping "Raw, 1 metric, month" (different
   metrics so they hit different partitions) for a fixed time, against KairoX
   and KairosDB. Reports queries/s, median latency and Cassandra CPU (cores).
2. Split test: one month query issued as one request vs as K parallel
   sub-range requests, to estimate what client-side read splitting would buy.
usage: python3 cass_load.py sweep|split
"""

import json
import statistics
import subprocess
import sys
import threading
import time
import urllib.request

SYSTEMS = {"KairoX": "http://127.0.0.1:8080", "KairosDB": "http://127.0.0.1:18080"}
START = 1793471400000
END = START + 30 * 86400000 - 1
P = ["voltage", "current", "active_power", "reactive_power", "apparent_power",
     "power_factor", "frequency", "energy_import", "thd_voltage", "temperature"]
PREFIXES = ["bench.", "bench2.", ""]
METRICS = [x + "energy.meter." + p for x in PREFIXES for p in P]
DURATION = 20


def post(base, q):
    req = urllib.request.Request(base + "/api/v1/datapoints/query", data=json.dumps(q).encode(),
                                 headers={"Content-Type": "application/json"})
    with urllib.request.urlopen(req, timeout=600) as r:
        return json.loads(r.read())


def npoints(out):
    return sum(len(r["values"]) for qq in out["queries"] for r in qq["results"])


def cass_pid():
    return subprocess.check_output(["sudo", "docker", "inspect", "-f", "{{.State.Pid}}", "cassandra"]).decode().strip()


def cpu_ticks(pid):
    with open(f"/proc/{pid}/stat") as f:
        parts = f.read().rsplit(")", 1)[1].split()
    return int(parts[11]) + int(parts[12])  # utime + stime


def total_busy():
    with open("/proc/stat") as f:
        v = list(map(int, f.readline().split()[1:]))
    return sum(v) - v[3] - v[4], sum(v)


def sweep():
    pid = cass_pid()
    hz = 100
    for name, base in SYSTEMS.items():
        for n in (1, 2, 4, 8, 16, 32):
            lat, pts, stop = [], [], time.perf_counter() + DURATION
            lock = threading.Lock()

            def worker(i):
                q = {"start_absolute": START, "end_absolute": END, "metrics": [{"name": METRICS[i % len(METRICS)]}]}
                while time.perf_counter() < stop:
                    t = time.perf_counter()
                    p = npoints(post(base, q))
                    with lock:
                        lat.append((time.perf_counter() - t) * 1000)
                        pts.append(p)

            c0, (b0, t0), w0 = cpu_ticks(pid), total_busy(), time.perf_counter()
            ts = [threading.Thread(target=worker, args=(i,)) for i in range(n)]
            for t in ts:
                t.start()
            for t in ts:
                t.join()
            c1, (b1, t1), w1 = cpu_ticks(pid), total_busy(), time.perf_counter()
            wall = w1 - w0
            row = {"system": name, "clients": n, "qps": round(len(lat) / wall, 1),
                   "median_ms": round(statistics.median(lat), 1),
                   "points_per_s": int(sum(pts) / wall),
                   "cassandra_cores": round((c1 - c0) / hz / wall, 2),
                   "host_busy_cores": round((b1 - b0) / (t1 - t0) * 8, 2)}
            print(json.dumps(row), flush=True)


def split():
    m = "bench.energy.meter.active_power"
    for name, base in SYSTEMS.items():
        for k in (1, 2, 4, 8, 16):
            step = (END - START + 1) // k
            qs = [{"start_absolute": START + i * step,
                   "end_absolute": END if i == k - 1 else START + (i + 1) * step - 1,
                   "metrics": [{"name": m}]} for i in range(k)]
            times, total = [], 0
            for r in range(3 + 15):
                res = [None] * k
                t = time.perf_counter()
                th = [threading.Thread(target=lambda i=i: res.__setitem__(i, npoints(post(base, qs[i])))) for i in range(k)]
                for x in th:
                    x.start()
                for x in th:
                    x.join()
                if r >= 3:
                    times.append((time.perf_counter() - t) * 1000)
                total = sum(res)
            print(json.dumps({"system": name, "parallel_slices": k, "median_ms": round(statistics.median(times), 1),
                              "points": total}), flush=True)


if __name__ == "__main__":
    {"sweep": sweep, "split": split}[sys.argv[1]]()

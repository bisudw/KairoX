#!/usr/bin/env python3
"""Record golden responses from a real KairosDB 1.3.

    python3 tests/golden/record.py http://127.0.0.1:18080 [case ...]

Writes tests/golden/cases/<name>.json, each naming its data set
(cases/_data_<set>.json), the request sent and the response KairoX must
reproduce. The cases are defined
here so they can be re-recorded at any time. Standard library only.
"""

import json
import sys
import time
import urllib.request
from pathlib import Path

BASE = 1_704_067_200_000  # 2024-01-01T00:00:00Z
MIN = 60_000
HOUR = 3_600_000
DAY = 86_400_000


def series_data(metric):
    """Three series with irregular timestamps, longs and doubles, shared timestamps."""
    a = [[BASE + i * 17_000, i % 7] for i in range(400)]                      # longs, every 17 s
    b = [[BASE + i * 30_000, round(i * 0.75 - 20, 3)] for i in range(250)]    # doubles, every 30 s
    c = [[BASE + i * 17_000, 100 - i] for i in range(0, 400, 3)]              # shares timestamps with a
    return [
        {"name": metric, "tags": {"host": "a", "dc": "x"}, "datapoints": a},
        {"name": metric, "tags": {"host": "b", "dc": "x"}, "datapoints": b},
        {"name": metric, "tags": {"host": "c", "dc": "y"}, "datapoints": c},
    ]


def monthly_data(metric):
    # One point every 6 hours for ~5 months, crossing month ends in UTC and +05:30.
    return [{"name": metric, "tags": {"host": "m"},
             "datapoints": [[BASE + i * 6 * HOUR + 1_800_000, i] for i in range(4 * 150)]}]


def q(metric, aggs=None, start=BASE, end=BASE + 3 * HOUR, **extra):
    m = {"name": metric}
    if aggs is not None:
        m["aggregators"] = aggs
    m.update(extra)
    return {"start_absolute": start, "end_absolute": end, "metrics": [m]}


def samp(v, unit):
    return {"value": v, "unit": unit}


def cases():
    out = {}
    m = "golden.main"
    out["raw"] = (series_data, q(m))
    out["tag_filter"] = (series_data, q(m, tags={"dc": ["x"], "host": "b"}))
    out["group_by_tag"] = (series_data, q(m, [{"name": "sum", "sampling": samp(10, "minutes")}],
                                            group_by=[{"name": "tag", "tags": ["dc"]}]))
    out["limit_desc"] = (series_data, q(m, tags={"host": "a"}, limit=5, order="desc"))
    out["limit_asc"] = (series_data, q(m, tags={"host": "a"}, limit=5))
    for name in ["sum", "avg", "min", "max", "count", "dev"]:
        out[f"{name}_10m"] = (series_data, q(m, [{"name": name, "sampling": samp(10, "minutes")}]))
    # first, last and least_squares on one series: KairosDB orders points of
    # different series with equal timestamps arbitrarily.
    for name, host in [("first", "b"), ("last", "a"), ("least_squares", "b")]:
        out[f"{name}_10m"] = (series_data, q(m, [{"name": name, "sampling": samp(10, "minutes")}], tags={"host": host}))
    out["last_align_start"] = (series_data, q(m, [{"name": "last", "sampling": samp(10, "minutes"),
                                                  "align_start_time": True}], tags={"host": "a"}))
    out["first_align_end"] = (series_data, q(m, [{"name": "first", "sampling": samp(10, "minutes"),
                                                 "align_end_time": True}], start=BASE + 5000, tags={"host": "a"}))
    # Bucket origin: start of the query start's day, week or month.
    out["count_7m_offset"] = (series_data, q(m, [{"name": "count", "sampling": samp(7, "minutes")}],
                                             start=BASE + 77 * MIN + 5000, tags={"host": "a"}))
    out["count_13s_offset"] = (series_data, q(m, [{"name": "count", "sampling": samp(13, "seconds"),
                                                  "align_start_time": True}],
                                              start=BASE + 51 * MIN + 35000, tags={"host": "a"}))
    out["count_25m_align"] = (series_data, q(m, [{"name": "count", "sampling": samp(25, "minutes"),
                                                 "align_sampling": True, "align_start_time": True}],
                                             start=BASE + 77 * MIN + 5000))
    out["query_tags"] = (series_data, dict(q(m, tags={"dc": "x"}), _path="/api/v1/datapoints/query/tags"))
    out["sum_default_sampling"] = (series_data, q(m, [{"name": "sum"}]))
    out["count_align_sampling"] = (series_data, q(m, [{"name": "count", "sampling": samp(7, "minutes"),
                                                      "align_sampling": True}], start=BASE + 95_000))
    out["count_align_start"] = (series_data, q(m, [{"name": "count", "sampling": samp(7, "minutes"),
                                                   "align_start_time": True}], start=BASE + 95_000))
    out["count_align_end"] = (series_data, q(m, [{"name": "count", "sampling": samp(7, "minutes"),
                                                 "align_end_time": True}], start=BASE + 95_000))
    out["avg_align_sampling_start"] = (series_data, q(m, [{"name": "avg", "sampling": samp(1, "hours"),
                                                          "align_sampling": True, "align_start_time": True}],
                                                      start=BASE + 20 * MIN))
    out["percentile_95"] = (series_data, q(m, [{"name": "percentile", "percentile": 0.95,
                                               "sampling": samp(15, "minutes")}]))
    out["percentile_50"] = (series_data, q(m, [{"name": "percentile", "percentile": 0.5,
                                               "sampling": samp(15, "minutes")}], tags={"host": "a"}))
    out["diff"] = (series_data, q(m, [{"name": "diff"}], tags={"host": "b"}))
    out["div"] = (series_data, q(m, [{"name": "div", "divisor": 4}], tags={"host": "a"}))
    out["scale"] = (series_data, q(m, [{"name": "scale", "factor": -2.5}], tags={"host": "b"}))
    out["rate_seconds"] = (series_data, q(m, [{"name": "rate", "unit": "seconds",
                                              "sampling": samp(1, "seconds")}], tags={"host": "b"}))
    out["rate_minutes"] = (series_data, q(m, [{"name": "rate", "unit": "minutes",
                                              "sampling": samp(1, "minutes")}], tags={"host": "a"}))
    out["sampler_minutes"] = (series_data, q(m, [{"name": "sampler", "unit": "minutes"}], tags={"host": "b"}))
    out["chain_sum_rate"] = (series_data, q(m, [{"name": "sum", "sampling": samp(5, "minutes")},
                                                {"name": "diff"}, {"name": "scale", "factor": 2}]))
    out["unknown_metric"] = (series_data, q("golden.does_not_exist"))

    # Phase 2: the other six aggregators.
    out["filter_gt"] = (series_data, q(m, [{"name": "filter", "filter_op": "gt", "threshold": 3}], tags={"host": "a"}))
    out["filter_lte_doubles"] = (series_data, q(m, [{"name": "filter", "filter_op": "lte", "threshold": -10.5}],
                                                tags={"host": "b"}))
    out["filter_ne_after_sum"] = (series_data, q(m, [{"name": "count", "sampling": samp(5, "minutes")},
                                                     {"name": "filter", "filter_op": "ne", "threshold": 18}],
                                                 tags={"host": "a"}))
    out["gaps_20s"] = (series_data, q(m, [{"name": "gaps", "sampling": samp(20, "seconds")}],
                                      start=BASE - 60_000, end=BASE + 100_000, tags={"host": "b"}))
    out["gaps_trim"] = (series_data, q(m, [{"name": "gaps", "sampling": samp(20, "seconds"), "trim": True}],
                                       start=BASE - 60_000, end=BASE + 100_000, tags={"host": "b"}))
    out["gaps_1m_end"] = (series_data, q(m, [{"name": "gaps", "sampling": samp(1, "minutes")}],
                                         start=BASE + 6700_000, end=BASE + 7200_000, tags={"host": "a"}))
    out["sum_then_gaps"] = (series_data, q(m, [{"name": "sum", "sampling": samp(1, "minutes")},
                                               {"name": "gaps", "sampling": samp(30, "seconds")}],
                                           end=BASE + 20 * MIN, tags={"host": "b"}))
    for how in ["first", "last", "both"]:
        out[f"trim_{how}"] = (series_data, q(m, [{"name": "trim", "trim": how}], end=BASE + 10 * MIN,
                                             tags={"host": "b"}))
    out["sma_3"] = (series_data, q(m, [{"name": "sma", "size": 3}], tags={"host": "a"}))
    out["sma_5_doubles"] = (series_data, q(m, [{"name": "sma", "size": 5}], tags={"host": "b"}))
    out["score_ascending"] = (series_data, q(m, [{"name": "score", "order": "ascending", "thresholds": [
        {"value": 4}, {"value": 1, "boundary": "inferior"}]}], tags={"host": "a"}))
    out["score_descending"] = (series_data, q(m, [{"name": "score", "order": "descending", "thresholds": [
        {"value": 3, "boundary": "inferior"}, {"value": 5}]}], tags={"host": "a"}))
    out["save_as_group"] = (series_data, q(m, [{"name": "sum", "sampling": samp(10, "minutes")},
                                               {"name": "save_as", "metric_name": "golden.saved"}],
                                           group_by=[{"name": "tag", "tags": ["dc"]}]))

    # Phase 2: group by value, time and bin.
    out["group_value"] = (series_data, q(m, group_by=[{"name": "value", "range_size": 10}], end=BASE + 10 * MIN,
                                         tags={"host": "b"}))
    out["group_value_sum"] = (series_data, q(m, [{"name": "sum", "sampling": samp(1, "minutes")}],
                                             group_by=[{"name": "value", "range_size": 3}], end=BASE + 10 * MIN,
                                             tags={"host": "a"}))
    out["group_time"] = (series_data, q(m, group_by=[{"name": "time", "range_size": samp(1, "minutes"),
                                                      "group_count": 3}],
                                        start=BASE + 30_000, end=BASE + 10 * MIN, tags={"host": "a"}))
    out["group_bin"] = (series_data, q(m, group_by=[{"name": "bin", "bins": [2, 4.5]}], end=BASE + 10 * MIN,
                                       tags={"host": "a"}))
    out["group_time_bin"] = (series_data, q(m, group_by=[{"name": "time", "range_size": samp(1, "minutes"),
                                                          "group_count": 2}, {"name": "bin", "bins": [3]}],
                                            end=BASE + 5 * MIN, tags={"host": "a"}))
    out["group_tag_value"] = (series_data, q(m, group_by=[{"name": "tag", "tags": ["host"]},
                                                         {"name": "value", "range_size": 3}],
                                             end=BASE + 5 * MIN, tags={"host": ["a", "b"]}))

    mm = "golden.monthly"
    end = BASE + 150 * DAY
    out["count_months_utc"] = (monthly_data, q(mm, [{"name": "count", "sampling": samp(1, "months"),
                                                     "align_sampling": True, "align_start_time": True}],
                                               start=BASE, end=end))
    tzq = q(mm, [{"name": "count", "sampling": samp(1, "months"), "align_sampling": True,
                  "align_start_time": True}], start=BASE, end=end)
    tzq["time_zone"] = "Asia/Kolkata"
    out["count_months_kolkata"] = (monthly_data, tzq)
    out["sum_weeks_utc"] = (monthly_data, q(mm, [{"name": "sum", "sampling": samp(1, "weeks"),
                                                 "align_sampling": True}], start=BASE, end=BASE + 60 * DAY))
    for label, start, unit, v in [("7h", BASE + 10 * DAY + 5 * HOUR + 7 * MIN + 3000, "hours", 7),
                                  ("5d", BASE + 40 * DAY + 17 * HOUR, "days", 5),
                                  ("weeks", BASE + 10 * DAY + 5 * HOUR, "weeks", 1),
                                  ("months", BASE + 40 * DAY + 17 * HOUR, "months", 1)]:
        out[f"count_{label}_offset"] = (monthly_data, q(mm, [{"name": "count", "sampling": samp(v, unit),
                                                             "align_start_time": True}],
                                                        start=start, end=start + 60 * DAY))
    out["sum_days_berlin"] = (monthly_data, dict(q(mm, [{"name": "sum", "sampling": samp(1, "days"),
                                                         "align_sampling": True, "align_start_time": True}],
                                                   start=BASE + 80 * DAY, end=BASE + 95 * DAY),
                                                 time_zone="Europe/Berlin"))
    return out


def post(base, path, body):
    req = urllib.request.Request(base + path, data=json.dumps(body).encode(),
                                 headers={"Content-Type": "application/json"}, method="POST")
    try:
        with urllib.request.urlopen(req, timeout=60) as r:
            data = r.read()
            return r.status, (json.loads(data) if data else None)
    except urllib.error.HTTPError as e:
        return e.code, json.loads(e.read() or b"null")


def main():
    base = sys.argv[1].rstrip("/") if len(sys.argv) > 1 else "http://127.0.0.1:18080"
    out_dir = Path(__file__).parent / "cases"
    out_dir.mkdir(exist_ok=True)
    only = set(sys.argv[2:])
    written = set()
    for name, (data_fn, query) in cases().items():
        if only and name not in only:
            continue
        metric = data_fn.__name__
        data = data_fn("golden.main" if data_fn is series_data else "golden.monthly")
        if metric not in written:
            s, r = post(base, "/api/v1/datapoints", data)
            assert s == 204, (s, r)
            written.add(metric)
            (out_dir / f"_data_{metric}.json").write_text(json.dumps(data) + "\n")
            time.sleep(3)  # KairosDB writes asynchronously
        path = query.pop("_path", "/api/v1/datapoints/query")
        s, resp = post(base, path, query)
        case = {"data": metric, "path": path, "query": query, "status": s, "response": resp}
        (out_dir / f"{name}.json").write_text(json.dumps(case, indent=1, sort_keys=True) + "\n")
        print(f"{name}: {s}")


if __name__ == "__main__":
    main()

"""One month of per-minute readings from a 3-phase energy meter.

    python3 energy_meter.py <folder> [--meters N]

With --meters N (2 to 99), writes energy_meter_nov2026_<N>m_import.csv with
meters EM-01..EM-NN on two sites and three feeders, each with its own size
and noise (EM-01 is the same as the one-meter file); no wide file.

Writes two files to the folder given as the first argument:
  energy_meter_nov2026_wide.csv   one row per minute, one column per parameter (for Excel)
  energy_meter_nov2026_import.csv KairoX import layout: metric,timestamp,value,quality,tags

Shape: a factory on Asia/Kolkata time. Two shifts on weekdays (06:00 to 22:00),
a light load at night and on Sundays, lower on Saturdays. Two outages with
no readings, and a few minutes flagged "uncertain" after each restart.
"""

import csv
import json
import math
import os
import random
import sys
from datetime import datetime, timedelta, timezone

IST = timezone(timedelta(hours=5, minutes=30))
START = datetime(2026, 11, 1, tzinfo=IST)
END = datetime(2026, 12, 1, tzinfo=IST)
TAGS = {"meter": "EM-01", "site": "plant1", "feeder": "main-incomer"}
# Outages: no readings at all.
OUTAGES = [
    (datetime(2026, 11, 12, 14, 20, tzinfo=IST), datetime(2026, 11, 12, 14, 55, tzinfo=IST)),
    (datetime(2026, 11, 23, 3, 0, tzinfo=IST), datetime(2026, 11, 23, 5, 10, tzinfo=IST)),
]

PARAMS = [
    ("voltage", "V", "Average phase-to-neutral voltage"),
    ("current", "A", "Average phase current"),
    ("active_power", "kW", "Total active power"),
    ("reactive_power", "kvar", "Total reactive power"),
    ("apparent_power", "kVA", "Total apparent power"),
    ("power_factor", "", "Total power factor"),
    ("frequency", "Hz", "Grid frequency"),
    ("energy_import", "kWh", "Active energy imported (counter)"),
    ("thd_voltage", "%", "Voltage total harmonic distortion"),
    ("temperature", "degC", "Meter panel temperature"),
]
METRIC = "energy.meter."


def load_kw(t: datetime) -> float:
    """Typical active power for this minute, before noise."""
    h = t.hour + t.minute / 60
    wd = t.weekday()  # Monday 0
    base = 45.0  # night and Sunday: lighting, compressors, HVAC
    if wd == 6:
        shift = 0.0
    else:
        shift = 260.0 if wd < 5 else 150.0
    # Ramp up 06:00-07:00, lunch dip 13:00-14:00, ramp down 21:00-22:00.
    if 6 <= h < 7:
        f = h - 6
    elif 7 <= h < 21:
        f = 1.0 - (0.35 if 13 <= h < 14 else 0.0)
    elif 21 <= h < 22:
        f = 22 - h
    else:
        f = 0.0
    return base + shift * f


def meter_tags(i: int, meters: int) -> dict:
    """EM-01..: first half on plant1, the rest on plant2; feeders rotate."""
    if meters == 1:
        return TAGS
    feeders = ["main-incomer", "line-a", "line-b"]
    site = "plant1" if i <= (meters + 1) // 2 else "plant2"
    return {"meter": f"EM-{i:02d}", "site": site, "feeder": feeders[(i - 1) % 3]}


def readings(rng: random.Random, scale: float, outages):
    """(time, quality, rounded values) for every minute of the month."""
    energy = 125_000.0 * scale  # kWh on the counter at the start of the month
    temp = 30.0
    t = START
    uncertain_until = None
    while t < END:
        if any(a <= t < b for a, b in outages):
            uncertain_until = next(b for a, b in outages if a <= t < b) + timedelta(minutes=5)
            t += timedelta(minutes=1)
            continue
        kw = max(5.0, scale * load_kw(t) * rng.gauss(1.0, 0.04) + rng.gauss(0, 3))
        # Occasional motor starts: short spikes.
        if rng.random() < 0.004:
            kw *= rng.uniform(1.3, 1.6)
        pf = min(0.99, max(0.70, 0.93 - (0.08 if kw < 80 * scale else 0.0) + rng.gauss(0, 0.012)))
        kva = kw / pf
        kvar = math.sqrt(max(kva * kva - kw * kw, 0.0))
        v = 230.0 - 0.012 * kw + 2.0 * math.sin(2 * math.pi * (t.hour * 60 + t.minute) / 1440) + rng.gauss(0, 0.8)
        amps = kva * 1000 / (3 * v)
        hz = 50.0 + rng.gauss(0, 0.03)
        thd = 2.0 + kw / 120 + rng.gauss(0, 0.25)
        ambient = 27 + 4 * math.sin(2 * math.pi * ((t.hour - 9) % 24) / 24)
        temp += (ambient + kw / 40 - temp) * 0.05 + rng.gauss(0, 0.05)
        energy += kw / 60
        quality = "uncertain" if uncertain_until and t < uncertain_until else "good"
        yield t, quality, [round(x, 3) for x in [v, amps, kw, kvar, kva, pf, hz, energy, thd, temp]]
        t += timedelta(minutes=1)


def main(out: str, meters: int = 1) -> None:
    os.makedirs(out, exist_ok=True)
    name = "energy_meter_nov2026_import.csv" if meters == 1 else f"energy_meter_nov2026_{meters}m_import.csv"
    longf = open(os.path.join(out, name), "w", newline="", encoding="utf-8")
    lw = csv.writer(longf)
    lw.writerow(["metric", "timestamp", "value", "quality", "tags"])
    w = None
    if meters == 1:
        wide = open(os.path.join(out, "energy_meter_nov2026_wide.csv"), "w", newline="", encoding="utf-8")
        w = csv.writer(wide)
        w.writerow(["timestamp_ms", "time_ist", "quality"] + [f"{n} ({u})" if u else n for n, u, _ in PARAMS])
    points = 0
    for i in range(1, meters + 1):
        # EM-01 keeps the original seed, size and outages; the others differ.
        rng = random.Random(42 if i == 1 else 42 + 1000 * i)
        scale = 1.0 if i == 1 else round(0.4 + 0.15 * ((i * 7) % 10), 2)
        tags = json.dumps(meter_tags(i, meters), separators=(",", ":"))
        for t, quality, rounded in readings(rng, scale, OUTAGES if i == 1 else []):
            ms = int(t.timestamp() * 1000)
            if w is not None:
                w.writerow([ms, t.strftime("%Y-%m-%d %H:%M"), quality] + rounded)
            for (pname, _, _), x in zip(PARAMS, rounded):
                lw.writerow([METRIC + pname, ms, x, "" if quality == "good" else quality, tags])
            points += len(PARAMS)
    longf.close()
    if w is not None:
        wide.close()
    print(f"{meters} meter(s), {points} points -> {name}")


if __name__ == "__main__":
    n = int(sys.argv[sys.argv.index("--meters") + 1]) if "--meters" in sys.argv else 1
    main(sys.argv[1], n)

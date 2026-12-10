"""One month of per-minute readings from a 3-phase energy meter.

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

random.seed(42)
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


def main(out: str) -> None:
    os.makedirs(out, exist_ok=True)
    wide = open(os.path.join(out, "energy_meter_nov2026_wide.csv"), "w", newline="", encoding="utf-8")
    longf = open(os.path.join(out, "energy_meter_nov2026_import.csv"), "w", newline="", encoding="utf-8")
    w = csv.writer(wide)
    lw = csv.writer(longf)
    w.writerow(["timestamp_ms", "time_ist", "quality"] + [f"{n} ({u})" if u else n for n, u, _ in PARAMS])
    lw.writerow(["metric", "timestamp", "value", "quality", "tags"])
    tags = json.dumps(TAGS, separators=(",", ":"))

    energy = 125_000.0  # kWh on the counter at the start of the month
    temp = 30.0
    t = START
    uncertain_until = None
    rows = 0
    while t < END:
        if any(a <= t < b for a, b in OUTAGES):
            uncertain_until = next(b for a, b in OUTAGES if a <= t < b) + timedelta(minutes=5)
            t += timedelta(minutes=1)
            continue
        kw = max(5.0, load_kw(t) * random.gauss(1.0, 0.04) + random.gauss(0, 3))
        # Occasional motor starts: short spikes.
        if random.random() < 0.004:
            kw *= random.uniform(1.3, 1.6)
        pf = min(0.99, max(0.70, 0.93 - (0.08 if kw < 80 else 0.0) + random.gauss(0, 0.012)))
        kva = kw / pf
        kvar = math.sqrt(max(kva * kva - kw * kw, 0.0))
        v = 230.0 - 0.012 * kw + 2.0 * math.sin(2 * math.pi * (t.hour * 60 + t.minute) / 1440) + random.gauss(0, 0.8)
        amps = kva * 1000 / (3 * v)
        hz = 50.0 + random.gauss(0, 0.03)
        thd = 2.0 + kw / 120 + random.gauss(0, 0.25)
        ambient = 27 + 4 * math.sin(2 * math.pi * ((t.hour - 9) % 24) / 24)
        temp += (ambient + kw / 40 - temp) * 0.05 + random.gauss(0, 0.05)
        energy += kw / 60

        quality = "uncertain" if uncertain_until and t < uncertain_until else "good"
        values = [v, amps, kw, kvar, kva, pf, hz, energy, thd, temp]
        rounded = [round(x, 3) for x in values]
        ms = int(t.timestamp() * 1000)
        w.writerow([ms, t.strftime("%Y-%m-%d %H:%M"), quality] + rounded)
        for (name, _, _), x in zip(PARAMS, rounded):
            lw.writerow([METRIC + name, ms, x, "" if quality == "good" else quality, tags])
        rows += 1
        t += timedelta(minutes=1)
    wide.close()
    longf.close()
    print(f"{rows} minutes, {rows * len(PARAMS)} points, final counter {energy:.1f} kWh")


if __name__ == "__main__":
    main(sys.argv[1])

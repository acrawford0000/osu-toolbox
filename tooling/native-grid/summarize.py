"""Analyze paired surface calls and host resource samples, not scanout."""
import csv
import json
import math
import statistics
import sys
from pathlib import Path


def metrics(values):
    values = sorted(values)
    return dict(p50=statistics.median(values), p99=values[math.ceil(.99 * len(values))-1],
                worst=max(values), over16=sum(v > 1000/60 for v in values))


def gaps(stamps):
    return metrics([(b-a)/1000 for a, b in zip(stamps, stamps[1:])])


def summary(prefix):
    def rows(suffix, reader=csv.reader):
        with Path(prefix+suffix).open(encoding="utf-8-sig", newline="") as f:
            return list(reader(f))
    frames = [r for r in rows('.csv') if r]
    calls = [list(map(int, r[3:])) for r in frames if r[0] == "gpu"]
    times = [float(r[2]) for r in frames if r[0] == "gpu"]
    completed = {int(r[1]):int(r[2]) for r in frames if r[0] == "complete"}
    if len(calls)<2 or set(completed)!=set(range(len(calls))) or any(r[0]!="gpu" and r[0]!="complete" for r in frames):
        raise ValueError("Missing callback, fallback, or unpaired frame")
    proc = rows('.process.csv', csv.DictReader)
    info = dict(count=len(calls), fallback=any(r[0]=="cpu" for r in frames),
                spanMs=[times[0], times[-1]], fps=(len(times)-1)*1000/(times[-1]-times[0]),
                main=gaps([r[-2] for r in calls]), grid=gaps([r[-1] for r in calls]),
                encodeMs=metrics([(r[1]-r[0])/1000 for r in calls]),
                presentSkewMs=metrics([(r[-1]-r[-2])/1000 for r in calls]),
                callbacks=len(completed), callbackGaps=gaps([completed[i] for i in range(len(calls))]), cpuSeconds=float(proc[-1]["cpuMs"])/1000,
                peakMiB=max(int(r["peak"]) for r in proc)/1048576)
    if Path(prefix+".adapter.csv").exists():
        samples = [r for r in rows(".adapter.csv") if len(r)==3]
        if samples:
            info["adapterMeanPercent"]=statistics.mean(float(r[1]) for r in samples)
            info["adapterPeakMiB"]=max(int(r[2]) for r in samples)
    return info


if __name__ == '__main__':
    for name in sys.argv[1:]:
        print(json.dumps(summary(name)))

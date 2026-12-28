"""Offline Markdown comparison of tooling/slint-viewer.ps1 runs (Python 3.10+)."""

import argparse
import csv
import json
import math
import re
from dataclasses import dataclass
from pathlib import Path

# Match native probe.rs and the playback ranges in slint-viewer.ps1.
TARGETS = {
    "mayday": (211000, 213300, 214000, 226959, 230662, 239950),
    "serious": (43500, 55000, 64000),
}
BEGIN = {"mayday": 210000, "serious": 43500}


@dataclass(frozen=True, slots=True)
class Frame:
    number: int
    chart: float
    submit: int
    main: int
    grid: int

    @property
    def last(self):
        return max(self.main, self.grid)

    @property
    def draw(self):
        return self.last - self.submit


@dataclass(frozen=True, slots=True)
class Interval:
    trial: int
    before: Frame
    end: Frame

    @property
    def gap(self):
        return self.end.last - self.before.last

    @property
    def main(self):
        return self.end.main - self.before.main

    @property
    def grid(self):
        return self.end.grid - self.before.grid

    @property
    def wait(self):
        return self.end.submit - self.before.last


def encoding(path):
    # Windows PowerShell redirection can produce UTF-16 with a BOM.
    with path.open("rb") as stream:
        return "utf-16" if stream.read(2) in (b"\xff\xfe", b"\xfe\xff") else "utf-8-sig"


def read_trial(path, trial, linked, begin):
    seek = None
    playback = []
    with path.open(encoding=encoding(path), newline="") as stream:
        for index, row in enumerate(csv.DictReader(stream)):
            frame = Frame(int(row["frame"]), float(row["chart_ms"]), int(row["submitted_us"]),
                          int(row["main_after_render_us"]), int(row["grid_after_render_us"]))
            if frame.number != index or not math.isfinite(frame.chart):
                raise ValueError
            if playback and frame.chart < playback[-1].chart:
                raise ValueError
            if frame.chart < begin:
                continue
            if (int(row["views"]) != (5 if linked else 1)
                    or not 0 < frame.submit <= frame.main
                    or (frame.grid < frame.submit if linked else frame.grid != 0)
                    or (playback and frame.submit < playback[-1].last)):
                raise ValueError
            if frame.chart == begin:
                seek = frame
            else:
                playback.append(frame)
    if len(playback) < 2:
        raise ValueError
    pairs = [Interval(trial, a, b) for a, b in zip(playback, playback[1:])]
    if any(p.gap <= 0 for p in pairs):
        raise ValueError
    return seek, playback[0], pairs


def ms(us):
    return f"{us / 1000:.3f}"


def percentiles(samples, *levels):
    values = sorted(samples)
    return "/".join(ms(values[math.ceil(len(values) * level / 100) - 1]) for level in levels)


def misses(values):
    return "/".join(str(sum(v * hz > 1_000_000 for v in values)) for hz in (143, 144))


def line(*cells):
    return "| " + " | ".join(map(str, cells)) + " |"


def table(title, headings, rows):
    print(f"\n### {title}\n")
    print(line(*headings))
    print(line(*(["---"] * len(headings))))
    print("\n".join(rows))


def summary(label, pairs, linked):
    if not pairs:
        return line(label, 0, *(["-"] * 10))
    gaps = [p.gap for p in pairs]
    main = [p.main for p in pairs]
    grid = [p.grid for p in pairs]
    skew = [abs(p.end.main - p.end.grid) for p in pairs]
    rate = len(gaps) * 1_000_000 / sum(gaps)
    return line(label, len(gaps), f"{rate:.2f}", percentiles(gaps, 50, 95, 99, 100),
                percentiles((abs(g - 1_000_000 / 144) for g in gaps), 95),
                misses(gaps), misses(main), misses(grid) if linked else "-",
                percentiles(main, 95, 99, 100),
                percentiles(grid, 95, 99, 100) if linked else "-",
                percentiles(skew, 95, 100) if linked else "-",
                percentiles((p.end.draw for p in pairs), 95, 99) + " + "
                + percentiles((p.wait for p in pairs), 95, 99))


def spike(label, p):
    end = p.end
    return line(label, f"{p.trial}/{end.number}", f"{p.before.chart:.2f}-{end.chart:.2f}",
                ms(p.gap), ms(end.draw), ms(p.wait), ms(end.main - p.before.main),
                ms(end.grid - p.before.grid) if end.grid else "-",
                ms(abs(end.grid - end.main)) if end.grid else "-")


def report(folder, number, args, comparison):
    files = {}
    for path in folder.glob("*.csv"):
        match = re.fullmatch(r"(\d+)-(solo|grid)\.csv", path.name)
        if match:
            files[int(match[1]), match[2]] = path
    if not files:
        raise ValueError
    metadata = folder / "run.json"
    if metadata.exists():
        run = json.loads(metadata.read_text(encoding=encoding(metadata)))
        scenario = run["scenario"]
        if args.case and scenario != args.case:
            raise ValueError
    else:
        scenario = args.case or "mayday"
    begin = BEGIN[scenario]
    startup, trials, pooled, spikes, windows = [], [], [], [], []
    for layout in ("solo", "grid"):
        linked = layout == "grid"
        phases = {"raw": [], "trim": [], "steady": []}
        for (trial, mode), path in sorted(files.items()):
            if mode != layout:
                continue
            label = f"{layout} {trial}"
            seek, first, raw = read_trial(path, trial, linked, begin)
            repeats = [p.end.number for p in raw if p.end.chart == p.before.chart]
            stop = len(raw)
            while stop and raw[stop - 1].before.chart == raw[-1].end.chart:
                stop -= 1
            trimmed = raw[:stop]
            steady = [p for p in trimmed if p.before.chart >= begin + args.steady_ms]
            startup.append(line(label, ms(seek.draw) if seek else "-", ms(first.submit),
                                ms(first.last), ms(first.draw),
                                ms(abs(first.main - first.grid)) if linked else "-",
                                f"{first.chart - begin:.2f}",
                                f"{raw[-1].end.chart:.2f}", len(raw) + 1, len(repeats),
                                len(raw) - stop, ", ".join(map(str, repeats[:6])) or "-"))
            trials.append(summary(label, steady, linked))
            phases["raw"].extend(raw)
            phases["trim"].extend(trimmed)
            phases["steady"].extend(steady)
        if not phases["raw"]:
            continue
        for phase, pairs in phases.items():
            pooled.append(summary(f"{layout} {phase}", pairs, linked))
        comparison.append(summary(f"F{number} {scenario} {layout}", phases["steady"], linked))
        pairs = phases["trim"]
        for p in sorted(pairs, key=lambda p: -max(p.main, p.grid))[:args.top]:
            spikes.append(spike(layout, p))
        for target in TARGETS[scenario]:
            near = [p for p in pairs if abs(p.end.chart - target) <= args.radius_ms]
            label = f"{layout} {target}"
            if near:
                worst = max(near, key=lambda p: p.gap)
                windows.append(line(label, len(near), percentiles((p.gap for p in near), 95),
                                    ms(worst.gap), f"{worst.trial}/{worst.end.chart:.2f}",
                                    ms(worst.end.draw), ms(worst.wait)))
            else:
                windows.append(line(label, 0, "-", "-", "-", "-", "-"))

    print(f"\n## F{number} - {scenario}" + ("" if metadata.exists() else " (no run metadata)"))
    table("Startup and playback rows",
          ["Trial", "Seek draw", "First submit", "First last", "First draw", "First skew", "Chart +",
           "End chart", "Rows", "Repeats", "Tail removed", "First 6 repeat frames"], startup)
    columns = ["Sample", "N", "Hz", "Gap 50/95/99/max", "Jitter 95", "Last >",
               "Main >", "Grid >", "Main 95/99/max", "Grid 95/99/max", "Skew 95/max", "Draw + wait 95/99"]
    table("Pooled intervals", columns, pooled)
    table("Steady by trial", columns, trials)
    table(f"Targets +/-{args.radius_ms} chart ms",
          ["Layout / target", "N", "Gap 95", "Max", "Trial/end chart", "Draw", "Wait"], windows)
    if spikes:
        table("Worst trimmed intervals by either window",
              ["Layout", "Trial/frame", "Chart range", "Gap", "Draw", "Wait", "Main", "Grid", "Skew"],
              spikes)
    return columns


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("folders", nargs="+", type=Path)
    parser.add_argument("--case", choices=TARGETS, help="For missing run.json (default mayday)")
    parser.add_argument("--steady-ms", type=int, default=250)
    parser.add_argument("--radius-ms", type=int, default=250)
    parser.add_argument("--top", type=int, default=3, help="Spikes per layout")
    args = parser.parse_args()
    if min(args.steady_ms, args.radius_ms, args.top) < 0:
        parser.error("Use nonnegative parameters")
    print("# Slint AfterRendering - ms\n")
    print("Folders in argument order. One shared grid callback. No display or GPU fence. "
          "First submit and last are trace-relative. Seek draw uses the exact start row. "
          "Raw starts after seek. Trim removes only trailing equal chart times. "
          f"Steady uses trimmed pairs starting >={args.steady_ms} chart ms after seek.\n")
    print("N counts within-trial intervals. Hz = N / summed seconds. Last = later callback. "
          "Gap = wait from previous last to submit + draw from submit to last. "
          "Percentiles use nearest ranks independently. Jitter = absolute error vs 144 Hz. "
          "> columns count gaps over 143/144 Hz budgets. Skew = absolute window difference. "
          "Targets use trimmed interval endpoints. Dashes mean unavailable.")
    comparison = []
    for number, folder in enumerate(args.folders, 1):
        try:
            columns = report(folder, number, args, comparison)
        except (OSError, ValueError, TypeError, KeyError, csv.Error, OverflowError):
            parser.exit(1, f"F{number}: missing or invalid run metadata, trace or callback timing\n")

    if len(args.folders) > 1:
        table("Steady comparison", columns, comparison)


if __name__ == "__main__":
    main()

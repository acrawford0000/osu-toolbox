"""Benchmark synchronized offscreen replay views. Private manifests stay outside Git."""
import argparse
import csv
import hashlib
import json
import math
from pathlib import Path
import re
import subprocess


def percentile(values):
    return sorted(values)[math.ceil(len(values) * 0.99) - 1]


def measure(probe, case, name, skins, trial, out):
    base = out / f"{name}-{trial}"
    cmd = [probe, "--gpu-stages", "--tiles", str(case["begin"]), str(case["end"]),
           case["chart"], case["replay"], *skins]
    log = base.with_suffix(".log")
    raw = base.with_suffix(".csv")
    with raw.open("wb") as trace, log.open("wb") as diagnostics:
        result = subprocess.run(cmd, stdout=trace, stderr=diagnostics, timeout=90)
    if result.returncode:
        raise RuntimeError(f"{name} failed ({result.returncode}), see {log}")
    text = log.read_text(encoding="utf-8")
    mode, mods = map(int, re.search(r"mode=(\d+) mods=(\d+)", text).groups())
    rate = float(re.search(r"rate=([\d.]+)", text)[1])
    views, frames, elapsed = map(int, re.search(r"views=(\d+) frames=(\d+) elapsed_us=(\d+)", text).groups())
    if mode != {"taiko": 1, "catch": 2, "mania": 3}[name.split("-")[0]] or mods != case["mods"]:
        raise ValueError(f"Unexpected recording in {log}")
    if views != len(skins) or elapsed <= 0 or re.search(r"rejected=[1-9]", text):
        raise ValueError(f"Invalid skin or timing evidence in {log}")
    with raw.open(encoding="utf-8") as stream:
        rows = list(csv.DictReader(stream))
    if len(rows) != frames or frames != math.ceil((case["end"] - case["begin"]) * 144 / (1000 * rate)):
        raise ValueError(f"Missing frame in {raw}")
    gpu, cpu = [], []
    labels = "abcdefgh"[:views]
    for i, row in enumerate(rows):
        clock = case["begin"] + i * rate * 1000 / 144
        total = float(row["gpu_total_us"])
        passes = sum(float(row[f"gpu_{label}_us"]) for label in labels)
        if (int(row["frame"]) != i or abs(float(row["chart_ms"]) - clock) > 0.00001
                or not (total > 0 and abs(total - passes) < 0.01)):
            raise ValueError(f"Invalid sample {i} in {raw}")
        gpu.append(total)
        cpu.append(sum(float(row[f"cpu_{label}_us"]) for label in labels))
    return dict(case=name, trial=trial, views=views, frames=frames, rate=rate,
                batches_s=round(frames * 1e6 / elapsed, 1), gpu_p99_us=percentile(gpu),
                gpu_worst_us=max(gpu), gpu_over_144hz=sum(t > 1e6 / 144 for t in gpu),
                encode_p99_us=round(percentile(cpu), 2),
                atlas_bytes=int(re.search(r"atlas_bytes=(\d+)", text)[1]))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("manifest", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--probe", type=Path, default=Path("target/release/replay-probe.exe"))
    parser.add_argument("--trials", type=int, default=3, choices=range(1, 11))
    args = parser.parse_args()
    probe = args.probe.resolve(strict=True)
    cases = json.loads(args.manifest.read_text(encoding="utf-8-sig"))
    runs = []
    for mode, count in (("taiko", 8), ("catch", 8), ("mania", 4)):
        case = cases[mode]
        skins = case["skins"]
        hashes = {hashlib.sha256(Path(p).read_bytes()).digest() for p in skins}
        if len(skins) != count or len(hashes) != (1 if mode == "taiko" else count):
            raise ValueError(f"Unexpected {mode} skin roster")
        runs.append((case, mode + "-4", skins[:4]))
        if mode == "catch":
            runs.append((case, "catch-4b", skins[4:]))
        if count == 8:
            runs.append((case, mode + "-8", skins))
    args.output.mkdir(parents=True, exist_ok=False)
    inputs = [probe, args.manifest]
    for case in cases.values():
        inputs.extend(Path(p) for p in [case["chart"], case["replay"], *case["skins"]])
    hashes = [hashlib.sha256(path.read_bytes()).hexdigest() for path in inputs]
    (args.output / "inputs.sha256").write_text("\n".join(hashes) + "\n", encoding="ascii")
    with (args.output / "summary.csv").open("w", newline="", encoding="utf-8") as stream:
        writer = None
        for trial in range(1, args.trials + 1):
            for case, name, skins in runs:
                row = measure(probe, case, name, skins, trial, args.output)
                if writer is None:
                    writer = csv.DictWriter(stream, fieldnames=list(row))
                    writer.writeheader()
                writer.writerow(row)
                stream.flush()
            runs.reverse()
    print(f"Completed {len(runs) * args.trials} runs in {args.output}")


if __name__ == "__main__":
    main()

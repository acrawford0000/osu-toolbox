"""Report local usage without exposing messages or thread IDs."""
import argparse
import csv
import json
import os
import statistics
import sys
from collections import Counter, defaultdict
from datetime import datetime, timezone
from pathlib import Path

from usage import FIELDS, ROOT, collection, index_sessions, records

METRICS = ("uncached_input", "cached_input", "output_tokens", "reported_total",
           "tool_results", "tool_result_chars")


def aggregate(rows, group, tasks=None):
    buckets = defaultdict(Counter)
    for row in rows:
        label = row["label"]
        if group == "day":
            label = row["start_utc"][:10]
        elif group == "task":
            label = tasks.get(row["turn"], label + " " + row["start_utc"][:19])
        elif group == "model":
            label = row["model"] + " " + row["effort"]
        values = buckets[label]
        values.update({key: int(row[key]) for key in METRICS})
        values["turns"] += 1
        values["partial"] += int(row["status"] == "partial")
    return buckets


def task_labels(directory, rows):
    # Match a child to its actual parent, including later calls to a reused agent.
    registry = json.loads((directory / "tracked.json").read_text("utf-8-sig"))
    logs = index_sessions(Path(os.getenv("CODEX_HOME") or Path.home() / ".codex") / "sessions")
    saved = {r["turn"]: r for r in rows}
    by_thread = {}
    for key, (_, label) in registry.items():
        if key in logs:
            by_thread[key] = [saved[r["turn"]] for r in records(logs[key][0], label)
                              if r["turn"] in saved]
    labels = {}
    for key, batch in by_thread.items():
        root = key
        visited = set()
        while root in by_thread and logs[root][1] in by_thread and root not in visited:
            visited.add(root)
            root = logs[root][1]
        for row in batch:
            anchor = next((r for r in reversed(by_thread[root])
                           if r["start_utc"] <= row["start_utc"]), row)
            labels[row["turn"]] = anchor["label"] + " " + anchor["start_utc"][:19]
    return labels


def report(rows, group, limit, tasks=None):
    buckets = aggregate(rows, group, tasks)
    total = sum(buckets.values(), Counter())
    lines = ["| Group | Turns | Uncached | Cached | Output | Total | Tools | Tool chars |",
             "|---|---:|---:|---:|---:|---:|---:|---:|"]
    def add(label, values):
        safe = " ".join(label.split()).replace("|", "/")
        lines.append("| " + safe + " | " + " | ".join(
            f"{values[k]:,}" for k in ("turns", *METRICS)) + " |")
    for label, values in sorted(buckets.items(), key=lambda p: -p[1]["reported_total"])[:limit]:
        add(label, values)
    add("All groups", total)
    inputs = total["cached_input"] + total["uncached_input"]
    lines.append(f"\nInput cache rate {total['cached_input']/max(inputs,1):.2%} · "
                 f"{total['partial']} unfinished turns · totals include all groups.")
    if group == "task":
        lines.append("Task groups use the start time of the latest parent turn. Missing logs fall back to individual turns.")
    complete = [r for r in rows if r["status"] == "task_complete"]
    if len(complete) >= 3:
        median = statistics.median(int(r["tool_result_chars"]) for r in complete)
        heavy = sorted((r for r in complete if int(r["tool_result_chars"]) > max(3 * median, 10000)),
                       key=lambda r: -int(r["tool_result_chars"]))
        if heavy:
            lines.append("\nLarge tool outputs by turn (over 3× median and 10,000 characters)")
            for row in heavy[:3]:
                lines.append(f"- {row['label']} · {row['start_utc'][:19]} · {int(row['tool_result_chars']):,} chars")
    return lines


def run():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--by", choices=["agent", "day", "task", "model"], default="agent")
    parser.add_argument("--limit", default=15, type=int, choices=range(1, 101), metavar="1..100")
    parser.add_argument("--since", type=datetime.fromisoformat, help="UTC date")
    parser.add_argument("--compare", action="store_true", help="Compare the last two recorded UTC days")
    parser.add_argument("--export", action="store_true", help="Write local aggregate Markdown")
    args = parser.parse_args()
    directory = collection()
    with (directory / "usage.csv").open(encoding="utf-8-sig", newline="") as src:
        reader = csv.DictReader(src)
        if reader.fieldnames != FIELDS:
            raise ValueError("Unexpected schema")
        rows = list(reader)
    tasks = task_labels(directory, rows) if args.by == "task" else None
    if args.since:
        rows = [r for r in rows if r["start_utc"][:10] >= args.since.date().isoformat()]
    if not rows:
        raise ValueError("No turns")
    lines = report(rows, args.by, args.limit, tasks)
    if args.compare:
        days = aggregate(rows, "day")
        if len(days) < 2:
            lines.append("Need two recorded days to compare.")
        else:
            a, b = sorted(days)[-2:]
            lines.append(f"\n{b} compared with {a} (UTC, includes partial turns)")
            for name in METRICS[:4]:
                lines.append(f"- {name} {days[b][name]-days[a][name]:+,}")
    print("\n".join(lines))
    if args.export:
        dest = ROOT / ".toolbox-work" / "reports"
        if dest.resolve() != dest:
            raise ValueError("Linked output")
        dest.mkdir(mode=0o700, parents=True, exist_ok=True)
        path = dest / datetime.now(timezone.utc).strftime("usage-%Y%m%d-%H%M%S-%f.md")
        with path.open("x", encoding="utf-8") as out:
            out.write("\n".join(lines) + "\n")
        print(path.relative_to(ROOT))


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    try:
        run()
    except (KeyError, TypeError, ValueError, OSError, csv.Error):
        raise SystemExit("Usage unavailable. Check local collection, dates and session logs.") from None

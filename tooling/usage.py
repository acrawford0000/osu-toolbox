"""Local Codex turn counters for the shared benchmark ledger. Python 3.11+."""
import argparse
import csv
import json
import os
import re
import tempfile
from collections import Counter
from contextlib import contextmanager
from datetime import datetime
from pathlib import Path
from uuid import UUID

FIELDS = ("label turn start_utc status model effort seconds input_tokens cached_input "
          "uncached_input output_tokens reasoning_in_output reported_total updates "
          "tool_results tool_result_chars").split()
ROOT = Path(__file__).resolve().parents[1]


def identifier(value):
    if not isinstance(value, str) or str(UUID(value)) != value:
        raise ValueError("Invalid identifier")
    return value


def collection():
    base = Path.home() / "Documents" / "Codex"
    pointer = base / ".osu-toolbox-usage"
    value = os.getenv("OSU_TOOLBOX_USAGE_DIR")
    if not value and pointer.is_file():
        value = pointer.read_text(encoding="utf-8-sig").strip()
    path = Path(value) if value else base / "Codex-usage"
    if not path.is_absolute() or path.resolve().is_relative_to(ROOT):
        raise ValueError("Choose an absolute collection outside the repository")
    return path.resolve()


@contextmanager
def locked(folder):
    folder.mkdir(parents=True, exist_ok=True)
    with (folder / ".toolbox.lock").open("a+b") as stream:
        if os.name == "nt":
            import msvcrt
            stream.seek(0)
            msvcrt.locking(stream.fileno(), msvcrt.LK_LOCK, 1)
        else:
            import fcntl
            fcntl.flock(stream, fcntl.LOCK_EX)
        yield


def replace(path, write):
    with tempfile.NamedTemporaryFile("w", dir=path.parent, delete=False,
                                     encoding="utf-8", newline="") as out:
        temp = Path(out.name)
        try:
            write(out)
            out.close()
            temp.replace(path)
        finally:
            out.close()
            temp.unlink(missing_ok=True)


def index_sessions(sessions):
    # Only read the metadata header for discovery. Never select by cwd or name.
    index = {}
    for path in sessions.rglob("rollout-*.jsonl"):
        try:
            with path.open("rb") as src:
                event = json.loads(src.readline())
            if event["type"] != "session_meta":
                continue
            meta = event["payload"]
            source = meta.get("source")
            spawn = (source.get("subagent", {}).get("thread_spawn", {})
                     if isinstance(source, dict) and isinstance(source.get("subagent"), dict) else {})
            key = identifier(meta["id"])
            # Internal approval reviews and ordinary forks can also have a
            # parent_thread_id. Only explicit agent spawns belong to the team.
            if not spawn and meta.get("thread_source") != "subagent" and meta.get("parent_thread_id"):
                continue
            parent = spawn.get("parent_thread_id") or meta.get("parent_thread_id")
            role = (spawn.get("agent_path") or meta.get("agent_path") or "agent").split("/")[-1]
            if not re.fullmatch(r"[A-Za-z0-9_-]{1,60}", role):
                role = "agent"
            index[key] = path, parent, role
        except (OSError, ValueError, KeyError, TypeError):
            continue
    return index


def records(path, label):
    total = Counter()
    row = None
    with path.open("rb") as src:
        for line in src:
            if not line.endswith(b"\n"):
                break
            if not any(t in line[:200] for t in (b'"event_msg"', b'"turn_context"',
                                                b'"response_item"')):
                continue
            event = json.loads(line)
            data, ts = event["payload"], event["timestamp"]
            kind = "turn_context" if event["type"] == "turn_context" else data.get("type")
            if kind == "task_started":
                if row:
                    yield row
                row = dict.fromkeys(FIELDS, 0)
                row.update(label=label, turn=identifier(data["turn_id"]), start_utc=ts,
                           status="partial", model="", effort="")
            elif kind == "token_count" and data.get("info"):
                new = Counter(data["info"]["total_token_usage"])
                delta = new.copy()
                delta.subtract(total)
                total = new
                if delta["total_tokens"] < 0:
                    raise ValueError("Usage counter reset")
                if row and delta["total_tokens"]:
                    row["updates"] += 1
                    row["input_tokens"] += delta["input_tokens"]
                    row["cached_input"] += delta["cached_input_tokens"]
                    row["uncached_input"] += delta["input_tokens"] - delta["cached_input_tokens"]
                    row["output_tokens"] += delta["output_tokens"]
                    row["reasoning_in_output"] += delta["reasoning_output_tokens"]
                    row["reported_total"] += delta["total_tokens"]
            elif row and kind == "turn_context":
                row.update(model=data.get("model", ""), effort=data.get("effort", ""))
            elif row and kind in ("function_call_output", "custom_tool_call_output"):
                row["tool_results"] += 1
                row["tool_result_chars"] += len(str(data.get("output", "")))
            elif row and kind in ("task_complete", "turn_aborted"):
                row["status"] = kind
            elif kind != "token_count":
                continue
            if row:
                elapsed = datetime.fromisoformat(ts) - datetime.fromisoformat(row["start_utc"])
                row["seconds"] = round(elapsed.total_seconds(), 1)
    if row:
        yield row


def sync(folder, sessions, thread, backfill=False):
    index = index_sessions(sessions)
    if thread not in index or index[thread][1]:
        raise ValueError("Run from the main thread")
    ledger, registry = folder / "usage.csv", folder / "tracked.json"
    with locked(folder):
        tracked = json.loads(registry.read_text("utf-8-sig")) if registry.exists() else {}
        if not isinstance(tracked, dict):
            raise ValueError("Invalid registry")
        for key, entry in tracked.items():
            identifier(key)
            if not isinstance(entry, list) or len(entry) != 2 or not isinstance(entry[1], str):
                raise ValueError("Invalid registration")
            identifier(entry[0])
        rows = {}
        if ledger.exists():
            with ledger.open(encoding="utf-8-sig", newline="") as src:
                reader = csv.DictReader(src)
                if reader.fieldnames != FIELDS:
                    raise ValueError("Unknown ledger format")
                for item in reader:
                    key = identifier(item["turn"])
                    if key in rows or None in item or None in item.values():
                        raise ValueError("Invalid ledger")
                    rows[key] = item
        # Revisit previously registered sessions so the last answer is included
        # even when the next Toolbox task starts in a different chat.
        selected = {thread}
        while True:
            more = {k for k, (_, parent, _) in index.items() if parent in selected} - selected
            if not more:
                break
            selected.update(more)
        main = list(records(index[thread][0], "Toolbox main"))
        if not main:
            raise ValueError("No turn recorded")
        start = main[0 if backfill else -1]["start_utc"]
        partial_labels = {r["label"] for r in rows.values() if r["status"] == "partial"}
        count = 0
        for key in selected | set(tracked):
            if key not in index:
                continue
            path, parent, role = index[key]
            label = "Toolbox " + (role if parent else "main")
            if key in tracked:
                _, label = tracked[key]
                if key not in selected and label not in partial_labels:
                    continue
            batch = main if key == thread else records(path, label)
            for row in batch:
                turn = row["turn"]
                old = rows.get(turn)
                active = key in selected and row["start_utc"] >= start
                if not active and not (old and old["status"] == "partial"):
                    continue
                if old and int(old["reported_total"]) > row["reported_total"]:
                    raise ValueError("Counters moved backwards")
                row["label"] = old["label"] if old else label
                tracked.setdefault(key, [turn, label])
                rows[turn] = row
                count += int(active)

        def write_csv(out):
            out.write("\ufeff")
            writer = csv.DictWriter(out, fieldnames=FIELDS)
            writer.writeheader()
            writer.writerows(sorted(rows.values(), key=lambda r: r["start_utc"]))
        replace(registry, lambda out: json.dump(tracked, out, indent=2))
        replace(ledger, write_csv)
        return count, len(rows)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--backfill", action="store_true", help="Include this entire Toolbox chat")
    args = parser.parse_args()
    try:
        home = Path(os.getenv("CODEX_HOME") or Path.home() / ".codex")
        active, total = sync(collection(), home / "sessions",
                             identifier(os.environ["CODEX_THREAD_ID"]), args.backfill)
        print(f"Usage synced: {active} turn(s) in scope, {total} in shared ledger.")
    except (OSError, ValueError, KeyError, TypeError, csv.Error) as exc:
        raise SystemExit(f"Usage unavailable ({type(exc).__name__}). Check thread, session logs and ledger.") from None

"""Offline fixtures for the private Codex usage collector."""
import csv
import json
import tempfile
import unittest
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from uuid import uuid4

from usage import sync


def uid():
    return str(uuid4())


class UsageTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.logs = Path(temp.name) / "sessions"
        self.logs.mkdir()
        self.folder = Path(temp.name) / "collection"
        self.main = self.session()

    def event(self, thread, second, kind, **fields):
        data = dict(type=kind, **fields)
        record = dict(timestamp=f"2026-01-01T00:00:{second:02d}Z", type="event_msg", payload=data)
        if kind == "session_meta":
            record["type"] = kind
        with (self.logs / f"rollout-{thread}.jsonl").open("a") as out:
            out.write(json.dumps(record) + "\n")

    def session(self, parent=None, guardian=False):
        thread = uid()
        source = "vscode"
        if parent:
            spawn = dict(parent_thread_id=parent, agent_path="/root/review")
            source = dict(subagent={"other": "guardian"} if guardian else {"thread_spawn": spawn})
        self.event(thread, 0, "session_meta", id=thread, source=source, parent_thread_id=parent)
        return thread

    def start(self, thread, second):
        turn = uid()
        self.event(thread, second, "task_started", turn_id=turn)
        return turn

    def count(self, thread, second, n):
        usage = dict(input_tokens=10*n, cached_input_tokens=6*n, output_tokens=3*n,
                     reasoning_output_tokens=n, total_tokens=13*n)
        self.event(thread, second, "token_count", info=dict(total_token_usage=usage))

    def rows(self):
        with (self.folder / "usage.csv").open(encoding="utf-8-sig") as src:
            items = list(csv.DictReader(src))
        result = {r["turn"]: r for r in items}
        self.assertEqual(len(result), len(items))
        return result

    def test_reuse_privacy_and_late_counts(self):
        self.start(self.main, 1)  # Earlier unrelated work.
        self.count(self.main, 2, 5)
        current = self.start(self.main, 3)
        self.count(self.main, 4, 6)
        self.event(self.main, 5, "function_call_output", output="PRIVATE_CANARY")
        child = self.session(self.main)
        review = self.start(child, 6)
        self.count(child, 7, 1)
        self.start(self.session(), 7)
        self.start(self.session(self.main, guardian=True), 7)
        sync(self.folder, self.logs, self.main)
        sync(self.folder, self.logs, self.main)
        rows = self.rows()
        self.assertEqual(set(rows), {current, review})
        self.assertEqual(rows[current]["uncached_input"], "4")
        self.assertEqual(rows[current]["reported_total"], "13")
        self.assertNotIn(b"PRIVATE_CANARY", (self.folder / "usage.csv").read_bytes())
        self.count(self.main, 8, 8)
        self.event(self.main, 9, "task_complete")
        new = self.start(self.main, 10)
        followup = self.start(child, 11)
        self.count(child, 12, 3)
        sync(self.folder, self.logs, self.main)
        rows = self.rows()
        self.assertEqual(set(rows), {current, review, new, followup})
        self.assertEqual(rows[current]["reported_total"], "39")
        self.assertEqual(rows[followup]["reported_total"], "26")
        self.assertEqual(rows[current]["status"], "task_complete")

    def test_parallel_chats_reconcile_and_preserve_history(self):
        other = self.session()
        first, second = self.start(self.main, 1), self.start(other, 2)
        with ThreadPoolExecutor(2) as pool:
            list(pool.map(lambda t: sync(self.folder, self.logs, t), [self.main, other] * 2))
        self.assertEqual(set(self.rows()), {first, second})
        self.count(self.main, 3, 7)
        self.event(self.main, 4, "task_complete")
        sync(self.folder, self.logs, other)
        self.assertEqual(self.rows()[first]["reported_total"], "91")

    def test_invalid_ledger_is_untouched(self):
        self.folder.mkdir()
        ledger = self.folder / "usage.csv"
        ledger.write_bytes(b"unknown\n")
        self.start(self.main, 1)
        with self.assertRaises(ValueError):
            sync(self.folder, self.logs, self.main)
        self.assertEqual(ledger.read_bytes(), b"unknown\n")


if __name__ == "__main__":
    unittest.main()

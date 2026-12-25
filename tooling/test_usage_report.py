import unittest
from usage_report import METRICS, report, aggregate


class UsageReportTest(unittest.TestCase):
    def test_groups(self):
        row = dict.fromkeys(METRICS, '10')
        rows = [dict(row, label=name, turn=name, status='partial', start_utc='2026-12-01T00:00:00Z') for name in ('one', 'two')]
        text = '\n'.join(report(rows, 'agent', 1))
        self.assertIn('All groups | 2 | 20', text)
        self.assertNotIn('| two |', text)
        self.assertIn('2 unfinished', text)
        self.assertEqual(aggregate(rows, 'day')['2026-12-01']['turns'], 2)
        self.assertEqual(aggregate(rows, 'task', dict.fromkeys(['one','two'], 'combined'))['combined']['turns'], 2)

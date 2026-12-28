"""Exercise the monthly count that runs before the site checks out any code."""
from contextlib import redirect_stdout
from datetime import date, timedelta
import io
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import textwrap
import unittest
from unittest.mock import patch
import urllib.error
from urllib.parse import parse_qs, urlsplit


WORKFLOW = (Path(__file__).resolve().parents[1] / ".github/workflows/to-test-auto-30.yml").read_text()
SCRIPT = textwrap.dedent(WORKFLOW.split("used=\"$(MONTH_START=\"$month_start\" python3 - <<'PY'\n", 1)[1]
                         .split("\n          PY\n", 1)[0])
SITE, PROMOTION = "to-test-auto-30.yml", "to-prod-auto-6h.yml"


class Month(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.path = Path(folder.name) / "site-publishes.json"
        self.start = date(2026, 12, 1)
        self.runs = {}
        self.jobs = {}
        self.broken = set()
        self.remaining = 5000
        self.pages = 0
        self.read = []
        self.fail_list = False
        self.truncate = False

    def add(self, number, result, *, day=1, flow=SITE, attempt=1):
        self.runs[number] = (flow, self.start + timedelta(days=day - 1), attempt)
        name = "publish" if flow == SITE else "deploy / publish"
        self.jobs[number] = [{"name": "gate", "conclusion": "success"},
                             {"name": name, "conclusion": result}]

    def request(self, req, timeout):
        url = urlsplit(req.full_url)
        parts = url.path.split("/")
        query = parse_qs(url.query)
        if parts[-1] == "jobs":
            run = int(parts[-2])
            self.read.append(run)
            if run in self.broken:
                raise TimeoutError()
            body = dict(jobs=self.jobs[run], total_count=len(self.jobs[run]))
        else:
            self.pages += 1
            self.assertEqual(query["status"], ["success"])
            if self.fail_list or parts[-2] in ("promote-site.yml", "publish-site.yml"):
                raise urllib.error.HTTPError(req.full_url, 503 if self.fail_list else 404, "", {}, None)
            start, _, end = query["created"][0].lstrip(">=").partition("..")
            records = [dict(id=n, run_attempt=attempt) for n, (flow, day, attempt) in self.runs.items()
                       if flow == parts[-2] and start <= day.isoformat() <= (end or "9999")]
            pos = (int(query["page"][0]) - 1) * 100
            # A filtered Actions search can report every match but stop returning rows at 1,000.
            batch = records[:1000][pos:pos + 100]
            if self.truncate and pos > 0:
                batch = []
            body = dict(total_count=len(records), workflow_runs=batch)
        stream = io.BytesIO(json.dumps(body).encode())
        stream.headers = {"X-RateLimit-Remaining": str(self.remaining)}
        return stream

    def count(self):
        env = dict(GITHUB_REPOSITORY="o/r", GH_TOKEN="test", MONTH_START=self.start.isoformat(),
                   PUBLISH_COUNTS=str(self.path))
        self.read.clear()
        self.pages = 0
        with patch.dict(os.environ, env), patch("urllib.request.urlopen", side_effect=self.request), \
                redirect_stdout(io.StringIO()) as printed:
            exec(compile(SCRIPT, str(self.path), "exec"), {})
        return int(printed.getvalue().strip())

    def test_the_first_five_days_do_not_fall_out_after_one_thousand_scheduled_runs(self):
        for i in range(1238):
            self.add(i + 1, "success" if i % 3 == 1 else "skipped", day=28 - i // 46)
        self.add(1300, "success", flow=PROMOTION)
        self.add(1301, "skipped", flow=PROMOTION)
        self.assertEqual(self.count(), 414)
        self.assertEqual(set(self.read), set(self.runs))
        self.assertEqual(len(self.read), len(self.runs))
        self.assertEqual(self.count(), 414)
        self.assertEqual(self.read, [])
        self.assertLess(self.pages, 30)

    def test_only_a_changed_attempt_or_new_run_needs_another_read(self):
        self.add(1, "skipped")
        self.add(2, "success")
        self.assertEqual(self.count(), 1)
        self.add(1, "success", attempt=2)
        self.add(3, "success")
        self.assertEqual(self.count(), 3)
        self.assertCountEqual(self.read, [1, 3])
        del self.runs[1]
        self.assertEqual(self.count(), 2)
        self.assertEqual(self.read, [])
        self.assertEqual(json.loads(self.path.read_bytes()), {"2/1": True, "3/1": True})

    def test_a_failed_job_lookup_counts_as_spent_until_proved_otherwise(self):
        self.add(1, "skipped")
        self.add(2, "skipped")
        self.broken.add(1)
        self.assertEqual(self.count(), 1)
        self.broken.clear()
        self.assertEqual(self.count(), 0)
        self.assertEqual(self.read, [1])

    def test_an_unreadable_cache_can_only_cost_more_lookups(self):
        self.add(1, "success")
        for value in ("partial", "[]", '{"1/1": 0}'):
            self.path.write_text(value)
            self.assertEqual(self.count(), 1)
            self.assertEqual(self.read, [1])

    def test_an_attempt_with_missing_job_conclusions_is_checked_again(self):
        self.add(1, None)
        self.assertEqual(self.count(), 1)
        self.add(1, "skipped")
        self.assertEqual(self.count(), 0)
        self.assertEqual(self.read, [1])

    def test_the_last_day_of_a_leap_month_does_not_spend_the_next_month(self):
        self.start = date(2028, 2, 1)
        self.add(1, "success", day=29)
        self.add(2, "success", day=30)
        self.assertEqual(self.count(), 1)
        self.assertEqual(self.read, [1])
        self.start = date(2028, 3, 1)
        self.assertEqual(self.count(), 1)
        self.assertEqual(self.read, [2])

    def test_missing_pages_do_not_open_the_gate(self):
        for n in range(1, 103):
            self.add(n, "success")
        self.truncate = True
        with self.assertRaises(ValueError):
            self.count()
        self.assertEqual(self.read, [])
        self.fail_list = True
        with self.assertRaises(urllib.error.HTTPError):
            self.count()

    def test_a_small_api_quota_does_not_erase_earlier_checks(self):
        self.add(1, "skipped")
        self.assertEqual(self.count(), 0)
        self.remaining = 1
        self.add(2, "skipped")
        self.assertEqual(self.count(), 1)
        self.assertEqual(self.read, [])
        self.remaining = 5000
        self.assertEqual(self.count(), 0)
        self.assertEqual(self.read, [2])

    @unittest.skipUnless(shutil.which("bash"), "needs the gate shell")
    def test_the_full_gate_parses_including_both_embedded_scripts(self):
        gate = WORKFLOW.split("Is a scheduled deploy worth it?", 1)[1].split("\n  publish:\n", 1)[0]
        script = textwrap.dedent(gate.split("        run: |\n", 1)[1])
        subprocess.run(["bash", "-n"], input=script, text=True, check=True)

    def test_only_the_scheduled_gate_uses_these_records(self):
        gate = WORKFLOW.split("\n  gate:\n", 1)[1].split("\n  publish:", 1)[0]
        self.assertIn("if: github.event_name == 'schedule' && !inputs.promotion\n"
                      "        uses: actions/cache@v4", gate)
        self.assertIn("path: site-publishes.json", gate)
        self.assertIn("PUBLISH_COUNTS: site-publishes.json", gate)
        self.assertIn("key: site-publishes-v1-" + "$" + "{{ github.run_id }}-" + "$" + "{{ github.run_attempt }}", gate)
        self.assertIn("restore-keys: site-publishes-v1-", gate)


if __name__ == "__main__":
    unittest.main()

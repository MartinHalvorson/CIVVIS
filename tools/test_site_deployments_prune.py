#!/usr/bin/env python3
"""Old site deployments are deleted, and the ones in use never are.

No network: Cloudflare is a table in memory that answers the three calls the
tool makes.
"""

from __future__ import annotations

import contextlib
import io
import os
import sys
import unittest
from datetime import datetime, timedelta, timezone
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import site_deployments_prune as prune  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
WORKFLOW = ROOT / ".github" / "workflows" / "site-prune-auto-daily.yml"
START = datetime(2026, 12, 1, tzinfo=timezone.utc)


class Cloudflare:
    """`count` deployments an hour apart; d0 is the oldest."""

    def __init__(self, count: int, *, canonical: int = -1, refuses=(), broken_page: int = 0):
        self.rows = [{"id": f"d{n}", "created_on": (START + timedelta(hours=n)).isoformat().replace("+00:00", "Z")}
                     for n in range(count)]
        self.canonical = self.rows[canonical]["id"] if count else None
        self.refuses = {f"d{n}" for n in refuses}
        self.broken_page = broken_page
        self.deleted = []
        self.calls = []

    def __call__(self, method: str, path: str):
        self.calls.append((method, path))
        if method == "GET" and "/deployments?" in path:
            page = int(path.split("page=")[1].split("&")[0])
            if page == self.broken_page:
                return 500, {}
            newest_first = self.rows[::-1]
            rows = newest_first[(page - 1) * prune.PAGE: page * prune.PAGE]
            return 200, {"success": True, "result": rows, "result_info": {"total_count": len(self.rows)}}
        if method == "GET":
            return 200, {"success": True, "result": {
                "canonical_deployment": {"id": self.canonical}, "latest_deployment": {"id": self.rows[-1]["id"]}}}
        if method == "DELETE":
            name = path.rsplit("/", 1)[1]
            if name in self.refuses:
                return 409, {"success": False, "errors": [{"message": "in use"}]}
            self.deleted.append(name)
            self.rows = [row for row in self.rows if row["id"] != name]
            return 200, {"success": True, "result": None}
        raise AssertionError(path)

    def left(self):
        return [row["id"] for row in self.rows]


def run(api, **options):
    said = []
    settings = dict(keep=20, before=None, dry_run=False, limit=1500, pause=0, say=said.append)
    settings.update(options)
    return prune.prune(api, "acct", **settings), said


class WhatGoesAndWhatStays(unittest.TestCase):
    def test_the_newest_are_kept_and_the_rest_go_oldest_first(self):
        api = Cloudflare(60)
        code, said = run(api, keep=20)
        self.assertEqual(code, 0)
        self.assertEqual(api.left(), [f"d{n}" for n in range(40, 60)])
        self.assertEqual(api.deleted, [f"d{n}" for n in range(40)])
        self.assertIn("deleted 40, refused 0", said[-1])

    def test_every_page_is_read_before_anything_is_deleted(self):
        api = Cloudflare(60)
        run(api, keep=20)
        first_delete = next(i for i, call in enumerate(api.calls) if call[0] == "DELETE")
        self.assertTrue(all(call[0] == "GET" for call in api.calls[:first_delete]))
        self.assertEqual(sum("/deployments?" in call[1] for call in api.calls), 3)

    def test_a_cutoff_reaches_into_the_newest(self):
        api = Cloudflare(30)
        run(api, keep=20, before=START + timedelta(hours=25))
        self.assertEqual(api.left(), [f"d{n}" for n in range(25, 30)])

    def test_the_newest_one_stays_whatever_is_asked(self):
        api = Cloudflare(5)
        run(api, keep=0, before=START + timedelta(days=400))
        self.assertEqual(api.left(), ["d4"])

    def test_the_one_being_served_stays_however_old(self):
        """After a rollback in the dashboard the site is an old deployment."""
        api = Cloudflare(40, canonical=3)
        run(api, keep=5)
        self.assertEqual(api.left(), ["d3"] + [f"d{n}" for n in range(35, 40)])

    def test_a_dry_run_counts_and_deletes_nothing(self):
        api = Cloudflare(40)
        code, said = run(api, keep=5, dry_run=True)
        self.assertEqual((code, len(api.left()), api.deleted), (0, 40, []))
        self.assertIn("35 to delete", said[0])
        self.assertIn("dry run", said[-1])

    def test_dry_run_distinguishes_builds_from_idle_and_unknown_stages_across_pages(self):
        api = Cloudflare(30)
        api.rows[0]["stages"] = [{"name": "build", "started_on": START.isoformat(), "status": "failure"}]
        api.rows[1]["stages"] = [{"name": "deploy", "status": "success"}]
        api.rows[2]["stages"] = None
        api.rows[3]["stages"] = [None, {"name": "build", "status": "unknown"}]
        api.rows[-1]["stages"] = [{"name": "build", "status": "idle", "started_on": None},
                                  {"name": "deploy", "status": "success", "started_on": START.isoformat()}]
        code, said = run(api, dry_run=True)
        self.assertEqual(code, 0)
        self.assertIn("30 retained deployments (1 started, 1 idle, 28 unknown)", " ".join(said))
        self.assertTrue(all(method == "GET" for method, _ in api.calls))

    def test_a_refusal_is_counted_and_the_rest_still_go(self):
        api = Cloudflare(10, refuses=(2, 4))
        code, said = run(api, keep=3)
        self.assertEqual(code, 0)
        self.assertEqual(api.left(), ["d2", "d4", "d7", "d8", "d9"])
        self.assertIn("deleted 5, refused 2", said[-1])
        self.assertEqual(sum("::warning::" in line for line in said), 2)

    def test_a_run_stops_at_its_limit_and_says_what_is_left(self):
        api = Cloudflare(30)
        _, said = run(api, keep=5, limit=10)
        self.assertEqual(len(api.deleted), 10)
        self.assertIn("15 left for the next run", said[-1])

    def test_a_list_that_cannot_be_read_whole_deletes_nothing(self):
        """Half a list would make an old deployment look like the newest."""
        api = Cloudflare(60, broken_page=2)
        code, said = run(api, keep=5)
        self.assertEqual((code, api.deleted), (1, []))
        self.assertIn("::error::", said[-1])

    def test_a_deployment_with_no_readable_time_is_kept(self):
        rows = [{"id": "odd", "created_on": "sometime"}, {"id": "new", "created_on": "2026-12-12T00:00:00Z"},
                {"id": "old", "created_on": "2026-12-01T00:00:00Z"}]
        newest_first = sorted(rows, key=prune.made, reverse=True)
        self.assertEqual(newest_first[0]["id"], "odd")
        going = prune.doomed(newest_first, keep=1, before=prune.moment("2027-01-01"), protected=set())
        self.assertEqual([row["id"] for row in going], ["old", "new"])

    def test_no_secrets_is_a_notice_not_a_failure(self):
        out = io.StringIO()
        with mock.patch.dict(os.environ, {"CLOUDFLARE_API_TOKEN": "", "CLOUDFLARE_ACCOUNT_ID": ""}), \
                contextlib.redirect_stdout(out):
            self.assertEqual(prune.main(["--keep", "20"]), 0)
        self.assertIn("nothing deleted", out.getvalue())


class AWorkflowRunsIt(unittest.TestCase):
    def setUp(self):
        self.source = WORKFLOW.read_text(encoding="utf-8")
        self.steps = "\n".join(line.partition("#")[0] for line in self.source.splitlines())

    def test_it_runs_on_a_clock_with_the_sites_secrets(self):
        self.assertRegex(self.steps, r"schedule:\s*\n\s*- cron:")
        self.assertIn("python3 tools/site_deployments_prune.py", self.steps)
        for secret in ("CLOUDFLARE_API_TOKEN", "CLOUDFLARE_ACCOUNT_ID"):
            self.assertIn(f"{secret}: ${{{{ secrets.{secret} }}}}", self.steps)

    def test_a_person_pressing_run_deletes_nothing_until_they_say_so(self):
        dry = self.steps.split("dry_run:", 1)[1].split("permissions:", 1)[0]
        self.assertIn("default: true", dry)
        self.assertIn("github.event_name == 'workflow_dispatch' && inputs.dry_run && '--dry-run'", self.steps)

    def test_it_can_do_nothing_to_the_repository(self):
        permissions = self.steps.split("permissions:", 1)[1].split("concurrency:", 1)[0].split()
        self.assertEqual(permissions, ["contents:", "read"])


if __name__ == "__main__":
    unittest.main()

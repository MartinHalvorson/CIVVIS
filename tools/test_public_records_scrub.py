#!/usr/bin/env python3
"""Closed pull requests, closed issues and their comments are rewritten so
that they name nobody, and nothing else about them changes.

No network: the records are a list in memory and the edits are collected.
"""

from __future__ import annotations

import subprocess
import sys
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import public_records_scrub as scrub  # noqa: E402
import test_no_personal_information as rules  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
WORKFLOW = ROOT / ".github" / "workflows" / "records-scrub-auto-6h.yml"
SLUG = rules.GIVEN + rules.FAMILY + "/CIVVIS"
HOME = "/Users/" + rules.GIVEN + "/CIVVIS"
MACHINE = rules.GIVEN + "s-m4-air"


def refused(text: str) -> bool:
    return any(True for _ in rules.findings(text.encode()))


class Edits:
    def __init__(self, fails=()):
        self.made = []
        self.fails = set(fails)

    def __call__(self, kind, number, fields):
        if number in self.fails:
            raise subprocess.CalledProcessError(1, "gh")
        self.made.append((kind, number, fields))


def run(records, edits=None, **options):
    said = []
    edits = edits if edits is not None else Edits()
    settings = dict(slug=SLUG, dry_run=False, limit=600, pause=0, say=said.append)
    settings.update(options)
    return scrub.scrub(records, edits, **settings), edits, said


class WhatAReaderIsShown(unittest.TestCase):
    def test_a_link_to_this_repository_goes_through_the_site(self):
        text = f"See https://github.com/{SLUG}/actions/runs/12 and https://github.com/{SLUG}."
        shown = scrub.public(text, SLUG)
        self.assertEqual(shown, "See https://civvis.ai/github/actions/runs/12 and https://civvis.ai/github.")

    def test_another_repository_whose_name_starts_the_same_is_not_ours(self):
        text = f"https://github.com/{SLUG}-fork/pull/1"
        self.assertNotIn("civvis.ai/github-fork", scrub.public(text, SLUG))

    def test_what_is_left_names_nobody(self):
        text = f"- Machine ID: `{MACHINE}`\n- ran in {HOME}\n- https://github.com/{SLUG}/pull/3"
        self.assertTrue(refused(text))
        shown = scrub.public(text, SLUG)
        self.assertFalse(refused(shown), shown)
        self.assertEqual(len(shown.splitlines()), 3)
        self.assertIn("https://civvis.ai/github/pull/3", shown)

    def test_the_rewrite_makes_no_mention_of_its_own(self):
        """A stand-in can be somebody's account, who would then be notified."""
        handle = rules.GIVEN + rules.FAMILY
        shown = scrub.public(f"thanks @{handle} and @someone-else, see `@{handle}`", SLUG)
        self.assertFalse(refused(shown), shown)
        mentions = scrub._MENTION.findall(shown)
        self.assertEqual(mentions, ["someone-else"])

    def test_text_that_names_nobody_comes_back_as_it_was(self):
        text = "- Machine ID: `mbp-m5-max-128`\n- see @someone and https://github.com/other/repo/pull/3\n"
        self.assertEqual(scrub.public(text, SLUG), text)


class WhichRecordsAreEdited(unittest.TestCase):
    def records(self):
        return [
            ("pull request", 1, {"title": "A clean title", "body": "nothing here"}),
            ("pull request", 2, {"title": "A clean title", "body": f"- Machine ID: `{MACHINE}`"}),
            ("pull request", 3, {"title": f"Fix {MACHINE} paths", "body": "clean"}),
            ("issue", 4, {"title": "Report", "body": f"ran in {HOME}"}),
            ("comment", 5001, {"body": f"https://github.com/{SLUG}/actions/runs/9"}),
            ("comment", 5002, {"body": "fine"}),
        ]

    def test_only_what_the_check_refuses_and_only_the_field_that_changed(self):
        counts, edits, _ = run(self.records())
        self.assertEqual([(kind, number, sorted(fields)) for kind, number, fields in edits.made],
                         [("pull request", 2, ["body"]), ("pull request", 3, ["title"]),
                          ("issue", 4, ["body"]), ("comment", 5001, ["body"])])
        for _, _, fields in edits.made:
            self.assertFalse(refused("\n".join(fields.values())))
        self.assertEqual(counts["pull request"]["read"], 3)
        self.assertEqual(counts["pull request"]["rewritten"], 2)
        self.assertEqual(counts["comment"]["named"], 1)

    def test_a_second_pass_edits_nothing(self):
        _, edits, _ = run(self.records())
        after = {(kind, number): fields for kind, number, fields in edits.made}
        again = [(kind, number, {**fields, **after.get((kind, number), {})})
                 for kind, number, fields in self.records()]
        _, second, _ = run(again)
        self.assertEqual(second.made, [])

    def test_a_dry_run_counts_and_edits_nothing(self):
        counts, edits, said = run(self.records(), dry_run=True)
        self.assertEqual(edits.made, [])
        self.assertEqual(counts["pull request"]["rewritten"], 2)
        self.assertIn("dry run", said[-1])

    def test_a_run_stops_at_its_limit_and_says_what_is_left(self):
        counts, edits, said = run(self.records(), limit=2)
        self.assertEqual(len(edits.made), 2)
        self.assertEqual(counts["issue"]["left for the next run"], 1)
        self.assertEqual(counts["comment"]["left for the next run"], 1)
        self.assertTrue(any("left for the next run" in line for line in said))

    def test_an_edit_github_refuses_is_counted_and_the_rest_still_go(self):
        counts, edits, _ = run(self.records(), Edits(fails={2}))
        self.assertEqual([number for _, number, _ in edits.made], [3, 4, 5001])
        self.assertEqual(counts["pull request"]["refused by GitHub"], 1)

    def test_a_name_the_rewrite_does_not_know_is_counted_not_edited(self):
        """Editing would leave it refused and spend an edit on every run."""
        body = f"- Machine ID: `{MACHINE}`"
        with mock.patch.object(scrub._common, "public_text", side_effect=lambda text: text):
            counts, edits, _ = run([("comment", 7, {"body": body})])
        self.assertEqual(edits.made, [])
        self.assertEqual(counts["comment"]["still named"], 1)
        # Half a rewrite is not one either: the record would stay refused.
        with mock.patch.object(scrub._common, "public_text", side_effect=lambda text: text + " (seen)"):
            counts, edits, _ = run([("comment", 7, {"body": body})])
        self.assertEqual(edits.made, [])
        self.assertEqual(counts["comment"]["still named"], 1)

    def test_what_it_prints_is_counts(self):
        _, _, said = run(self.records())
        self.assertFalse(refused("\n".join(said)), said)
        self.assertTrue(said[0].startswith("pull requests: 3 read, 2 named, 2 rewritten"))


class AWorkflowRunsIt(unittest.TestCase):
    def setUp(self):
        self.steps = "\n".join(line.partition("#")[0] for line in WORKFLOW.read_text(encoding="utf-8").splitlines())

    def test_it_runs_on_a_clock_with_the_workflows_own_token(self):
        """An account's token would start two checks with every edit."""
        self.assertRegex(self.steps, r"schedule:\s*\n\s*- cron:")
        self.assertIn("python3 tools/public_records_scrub.py", self.steps)
        self.assertIn("GH_TOKEN: ${{ github.token }}", self.steps)
        self.assertNotIn("secrets.", self.steps)

    def test_it_may_edit_records_and_nothing_else(self):
        permissions = self.steps.split("permissions:", 1)[1].split("concurrency:", 1)[0].split()
        self.assertEqual(permissions, ["contents:", "read", "pull-requests:", "write", "issues:", "write"])

    def test_a_person_pressing_run_edits_nothing_until_they_say_so(self):
        dry = self.steps.split("dry_run:", 1)[1].split("permissions:", 1)[0]
        self.assertIn("default: true", dry)
        self.assertIn("github.event_name == 'workflow_dispatch' && inputs.dry_run && '--dry-run'", self.steps)

    def test_the_tool_only_reads_what_is_closed(self):
        self.assertIn("states: [CLOSED, MERGED]", scrub.PULL_REQUESTS)
        self.assertIn("states: [CLOSED]", scrub.ISSUES)


if __name__ == "__main__":
    unittest.main()

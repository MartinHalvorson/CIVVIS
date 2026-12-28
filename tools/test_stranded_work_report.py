#!/usr/bin/env python3
"""The stranded-work report has to be short enough to act on.

Its rescue-snapshot section listed every snapshot the worktree audit had ever
preserved — 151 of them on 2026-08-18 — in one undifferentiated wall, and the
wall is why the section was never drained. The overwhelming majority are the
preserved history of work that DID land, and nothing distinguished them from the
few that hold something nobody merged. Resolving each snapshot's branch against
GitHub's merged pull requests cut the same day's list from 151 to 26.
"""

from __future__ import annotations

import datetime
import os
import re
import sys
import time
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))

import stranded_work_report as report  # noqa: E402


SNAPSHOTS = "\n".join(
    [
        "refs/civvis/wip/agent/a/landed\t2026-08-05T10:00:00+00:00\twip snapshot of landed",
        "refs/civvis/wip/agent/a/stranded\t2026-08-05T11:00:00+00:00\twip snapshot of stranded",
        "refs/civvis/wip/agent/b/also-landed\t2026-08-06T09:00:00+00:00\twip snapshot of also-landed",
    ]
)


def pull(state: str, comments: int = 0) -> dict:
    return {"number": 1, "state": state, "comments": {"totalCount": comments}}


def fake_git(*args: str) -> str:
    if args[0] == "for-each-ref":
        return SNAPSHOTS
    if args[0] == "diff":
        return " 1 file changed, 5 insertions(+)"
    return ""


class TheSnapshotSectionIsAQueue(unittest.TestCase):
    def setUp(self):
        patch = mock.patch.object(report, "git", fake_git)
        patch.start()
        self.addCleanup(patch.stop)

    def rows(self, merged, **others):
        known = {**{branch: [pull("MERGED")] for branch in merged}, **others}
        with mock.patch.object(report, "pulls_of",
                               lambda branches: {b: known.get(b, []) for b in branches}):
            return report.rescue_refs()

    def test_a_snapshot_whose_branch_merged_is_not_listed(self):
        rows = self.rows({"agent/a/landed", "agent/b/also-landed"})
        listed = [r for r in rows if r.startswith("- ")]
        self.assertEqual(len(listed), 1, rows)
        self.assertIn("agent/a/stranded", listed[0])

    def test_the_work_that_landed_is_counted_not_hidden(self):
        rows = self.rows({"agent/a/landed", "agent/b/also-landed"})
        tail = rows[-1]
        self.assertIn("2 further snapshot(s)", tail)
        self.assertIn("merged", tail)

    def test_nothing_merged_means_everything_is_still_listed(self):
        rows = self.rows(set())
        listed = [r for r in rows if r.startswith("- ")]
        self.assertEqual(len(listed), 3)
        self.assertFalse(
            any("further snapshot" in r for r in rows),
            "there is nothing to count when nothing landed",
        )

    def test_a_pull_request_closed_with_a_reason_settles_its_snapshot(self):
        rows = self.rows(set(), **{"agent/a/landed": [pull("CLOSED", comments=1)],
                                   "agent/a/stranded": [pull("CLOSED")]})
        listed = [r for r in rows if r.startswith("- ")]
        self.assertEqual(len(listed), 2, rows)
        self.assertNotIn("agent/a/landed", "".join(listed))
        self.assertIn("closed with a reason (1)", rows[-1])

    def test_the_list_stops_at_a_length_a_person_reads_and_says_what_it_left_out(self):
        """851 rows on 2026-12-24, in an issue GitHub cuts off at 262,144
        characters."""
        many = "\n".join(f"refs/civvis/wip/agent/a/t{n}\t2026-08-05T10:00:00+00:00\twip" for n in range(100))
        asked = []

        def git(*args):
            asked.append(args)
            return many if args[0] == "for-each-ref" else fake_git(*args)

        with mock.patch.object(report, "git", git):
            rows = self.rows({"agent/a/t0"})
        listed = [r for r in rows if r.startswith("- ")]
        self.assertEqual(len(listed), report.RESCUE_ROWS)
        self.assertIn("agent/a/t1`", listed[0])
        self.assertTrue(any(f"{99 - report.RESCUE_ROWS} older snapshot(s) are not listed" in r for r in rows), rows[-2:])
        self.assertTrue(any("--sort=-committerdate" in args for args in asked), "newest first")
        self.assertEqual(sum(args[0] == "diff" for args in asked), report.RESCUE_ROWS)

    def test_github_being_unreachable_still_produces_a_report(self):
        """A report that cannot reach GitHub reports everything, not nothing.

        The section's value is the short list, but degrading to the old wall is
        strictly better than a scheduled job that throws and posts no report at
        all — the failure would look exactly like "nothing is stranded".
        """
        def explode(branches):
            raise RuntimeError("GitHub is down")

        with mock.patch.object(report, "pulls_of", explode):
            rows = report.rescue_refs()
        listed = [r for r in rows if r.startswith("- ")]
        self.assertEqual(len(listed), 3)
        self.assertIn("GitHub did not say which of these branches merged", rows[-1])


class ARunThatNeverEndsIsStrandedWork(unittest.TestCase):
    """`release.yml` run 31116714949, as a test.

    A re-run of the `v0.6.1` tag build sat `queued` with zero jobs allocated
    from 2026-08-06 to 2026-08-22 — 390 hours. `timeout-minutes` cannot bound
    that (its clock starts when a runner claims a job, and this run had none),
    so the only thing that would ever have surfaced it is a report that asks.
    """

    NOW = datetime.datetime(2026, 8, 23, 0, 0, 0)

    def payloads(self, runs):
        def fake_api(path, *args, **kwargs):
            status = "queued" if "status=queued" in path else "in_progress"
            return {"workflow_runs": [r for r in runs if r["_status"] == status]}
        return mock.patch.object(report, "api", fake_api)

    def run_row(self, **over):
        row = {"_status": "queued", "id": 31116714949, "name": "release",
               "html_url": "https://example.invalid/31116714949",
               "head_branch": "v0.6.1", "event": "push",
               "display_title": "Publish a lane whose revision predates assets",
               "created_at": "2026-08-06T15:37:40Z",
               "run_started_at": "2026-08-06T20:12:32Z"}
        row.update(over)
        return row

    def test_the_390_hour_run_is_reported(self):
        with self.payloads([self.run_row()]):
            rows = report.stuck_runs(self.NOW)
        self.assertEqual(len(rows), 1, rows)
        self.assertIn("31116714949", rows[0])
        self.assertIn("queued", rows[0])
        self.assertIn("16.2d", rows[0])

    def test_a_run_is_linked_through_the_site_not_by_the_owners_address(self):
        """The report is a public issue, and `html_url` spells the owner."""
        slug = report._common.repository_slug() or "someone/CIVVIS"
        row = self.run_row(html_url=f"https://github.com/{slug}/actions/runs/31116714949")
        with mock.patch.object(report._common, "repository_slug", return_value=slug), \
                self.payloads([row]):
            rows = report.stuck_runs(self.NOW)
        self.assertIn("(https://civvis.ai/github/actions/runs/31116714949)", rows[0])
        self.assertNotIn("github.com", rows[0])

    def test_a_branch_is_linked_through_the_site(self):
        self.assertEqual(report.github_url("tree", "agent/m4-air/some task"),
                         "https://civvis.ai/github/tree/agent/m4-air/some%20task")

    def test_a_run_inside_the_window_is_not_reported(self):
        fresh = self.run_row(run_started_at="2026-08-22T23:00:00Z")
        with self.payloads([fresh]):
            self.assertEqual(report.stuck_runs(self.NOW), [])

    def test_a_long_in_progress_run_is_reported_too(self):
        """The other non-terminal state; a wedged job hangs the same way."""
        stuck = self.run_row(_status="in_progress", id=7,
                             run_started_at="2026-08-20T00:00:00Z")
        with self.payloads([stuck]):
            rows = report.stuck_runs(self.NOW)
        self.assertEqual(len(rows), 1, rows)
        self.assertIn("in_progress", rows[0])

    def test_a_stuck_run_alone_reopens_the_issue(self):
        """It is actionable, so it must not be a footnote like a snapshot is.

        `upsert` reopens a closed report only when `actionable` is true. A
        stuck run that could not set it would be written into an issue nobody
        gets notified about — which is how this one lasted 390 hours.
        """
        with mock.patch.object(report, "commentless_closes", lambda now: []), \
             mock.patch.object(report, "idle_branches", lambda now: []), \
             mock.patch.object(report, "rescue_refs", lambda: []), \
             mock.patch.object(report, "stuck_runs", lambda now: ["- a stuck run"]):
            body, actionable = report.compose(self.NOW)
        self.assertTrue(actionable)
        self.assertIn("Workflow runs that never ended", body)
        self.assertIn("- a stuck run", body)

    def test_a_record_older_than_any_run_can_be_asks_for_nothing(self):
        """GitHub ends a run after 35 days, and refuses to cancel these records.

        Six from July to September kept the issue open in December, with a
        remedy (`gh run cancel`) that GitHub answered with an error.
        """
        ancient = self.run_row(id=30107494667, run_started_at="2026-07-10T15:58:08Z")
        with mock.patch.object(report, "commentless_closes", lambda now: []), \
             mock.patch.object(report, "idle_branches", lambda now: []), \
             mock.patch.object(report, "rescue_refs", lambda: []):
            with self.payloads([ancient]):
                body, actionable = report.compose(self.NOW)
            self.assertFalse(actionable)
            self.assertIn("1 older record(s) still say queued", body)
            self.assertNotIn("30107494667", body)
            self.assertNotIn("gh run cancel", body)
            # Beside a run that can still be ended, the note is only a note.
            with self.payloads([ancient, self.run_row()]):
                body, actionable = report.compose(self.NOW)
        self.assertTrue(actionable)
        self.assertIn("31116714949", body)
        self.assertIn("1 older record(s) still say queued", body)
        self.assertIn("gh run cancel", body)

    def test_a_quoted_commit_subject_is_published_without_the_name_in_it(self):
        """A row quotes a branch tip's subject, and an old subject can spell a
        machine ID that was built from a person's name. The issue is public."""
        import test_no_personal_information as rules

        row = (f"- [agent/m4-air/x](https://civvis.ai/github/tree/agent/m4-air/x) idle 30h, "
               f"ahead 2 — Merge branch 'agent/{rules.FLEET}-mbp-m5-max-128/claude-04/rival-war-pace'")
        with mock.patch.object(report, "commentless_closes", lambda now: []), \
             mock.patch.object(report, "idle_branches", lambda now: [row]), \
             mock.patch.object(report, "rescue_refs", lambda: []), \
             mock.patch.object(report, "stuck_runs", lambda now: []):
            body, actionable = report.compose(self.NOW)
        self.assertTrue(actionable)
        self.assertFalse(list(rules.findings(body.encode())), body)
        self.assertIn("(https://civvis.ai/github/tree/agent/m4-air/x) idle 30h", body)
        self.assertIn("-mbp-m5-max-128/claude-04/rival-war-pace'", body)

    def test_an_empty_run_list_leaves_the_report_quiet(self):
        with mock.patch.object(report, "commentless_closes", lambda now: []), \
             mock.patch.object(report, "idle_branches", lambda now: []), \
             mock.patch.object(report, "rescue_refs", lambda: []), \
             mock.patch.object(report, "stuck_runs", lambda now: []):
            body, actionable = report.compose(self.NOW)
        self.assertFalse(actionable)
        self.assertIn("Nothing stranded here today.", body)

    def test_github_losing_the_actions_api_still_produces_a_report(self):
        def boom(path, *args, **kwargs):
            raise RuntimeError("actions API unavailable")
        with mock.patch.object(report, "api", boom):
            self.assertEqual(report.stuck_runs(self.NOW), [])


class ItDoesNotJudgeBySquashedDiff(unittest.TestCase):
    """A snapshot of work that landed still shows its whole diff against main.

    The fleet squash-merges, so the merge-base diff of a snapshot never empties
    just because the work landed — measured 2026-08-18, 150 of 151 snapshots
    still carried a diff, including the 125 whose pull requests had merged.
    Judging by that diff would call almost everything stranded, which is as
    useless as calling nothing stranded.
    """

    def test_the_reporter_asks_github_rather_than_diffing_against_main(self):
        source = Path(report.__file__).read_text(encoding="utf-8")
        self.assertIn("def pulls_of", source)
        # Scoped to `rescue_refs`. `idle_branches` legitimately diffs a branch
        # against main — it is asking how much work a branch holds, not whether
        # that work landed, and those are different questions.
        body = source.split("def rescue_refs")[1].split("\ndef ")[0]
        self.assertNotIn(
            "origin/main...",
            body,
            "rescue_refs judges a snapshot by its branch's pull request, not by "
            "a diff that a squash merge never empties",
        )


class GitHubIsAskedAboutTheRowsAndNotAboutItsHistory(unittest.TestCase):
    """Each lookup here read the newest N closed pull requests and looked for
    its answer among them. That was weeks of them in August, and in December
    four days of them (a thousand) or half a day (a hundred): the report went
    on being published, and what was older than that was simply wrong in it.
    """

    NOW = datetime.datetime(2026, 12, 25, 2, 30)

    def asked(self, answer):
        questions = []

        def fake_api(path, method="GET", data=None):
            self.assertEqual((path, method), ("/graphql", "POST"))
            questions.append(data["query"])
            return answer(data["query"])

        return questions, mock.patch.object(report, "api", fake_api)

    def test_851_snapshots_are_eighteen_questions(self):
        branches = [f"agent/a/t{n}" for n in range(851)]

        def answer(query):
            fields = re.findall(r'(b\d+): pullRequests\(headRefName: "([^"]+)"', query)
            return {"data": {"repository": {
                field: {"nodes": [pull("MERGED")] if branch.endswith("7") else []}
                for field, branch in fields}}}

        questions, patched = self.asked(answer)
        with patched:
            found = report.pulls_of(branches)
        self.assertEqual(len(questions), 18)
        self.assertEqual(list(found), branches)
        self.assertEqual({b for b in branches if report.settled(found[b]) == "merged"},
                         {b for b in branches if b.endswith("7")})

    def test_silent_closes_are_what_is_searched_for(self):
        row = {"number": 8745, "title": "Recorded History", "closedAt": "2026-12-23T10:51:26Z",
               "headRefName": "agent/a/history", "changedFiles": 2, "comments": {"totalCount": 0}}
        questions, patched = self.asked(
            lambda query: {"data": {"search": {"issueCount": 103, "nodes": [row]}}})
        with patched:
            rows = report.commentless_closes(self.NOW)
        self.assertEqual(len(questions), 1)
        for term in ("is:pr", "is:closed", "is:unmerged", "comments:0", "closed:>=2026-12-18T02:30:00Z"):
            self.assertIn(term, questions[0])
        self.assertIn("agent/a/history closed 2026-12-23T10:51 with no stated reason", rows[0])
        self.assertIn("102 more are not listed", rows[-1])
        self.assertIn("comments { totalCount }", questions[0])

    def test_a_close_that_was_explained_since_the_search_index_was_made_is_no_row(self):
        """GitHub's index still said "no comments" of 20 closes an hour after
        each had been given its reason."""
        def node(number, comments):
            return {"number": number, "title": "T", "closedAt": "2026-12-23T10:51:26Z",
                    "headRefName": f"agent/a/b{number}", "changedFiles": 1,
                    "comments": {"totalCount": comments}}

        _, patched = self.asked(
            lambda query: {"data": {"search": {"issueCount": 2, "nodes": [node(1, 1), node(2, 0)]}}})
        with patched:
            rows = report.commentless_closes(self.NOW)
        self.assertEqual(len(rows), 1, rows)
        self.assertIn("agent/a/b2", rows[0])

    def test_a_claim_closed_with_no_file_in_it_is_no_row(self):
        """#11564, #11624 and #11648: measured, dropped, and nothing pushed."""
        def node(number, files):
            return {"number": number, "title": "T", "closedAt": "2026-12-23T10:51:26Z",
                    "headRefName": f"agent/a/b{number}", "changedFiles": files,
                    "comments": {"totalCount": 0}}

        questions, patched = self.asked(
            lambda query: {"data": {"search": {"issueCount": 2, "nodes": [node(1, 0), node(2, 1)]}}})
        with patched:
            rows = report.commentless_closes(self.NOW)
        self.assertIn("changedFiles", questions[0])
        self.assertEqual(len(rows), 1, rows)
        self.assertIn("agent/a/b2", rows[0])

    def test_an_answer_with_errors_is_not_an_empty_answer(self):
        _, patched = self.asked(lambda query: {"data": None, "errors": [{"message": "no access"}]})
        with patched, self.assertRaisesRegex(RuntimeError, "no access"):
            report.commentless_closes(self.NOW)


class AnIdleBranchIsStrandedUntilAPullRequestSettlesIt(unittest.TestCase):
    NOW = datetime.datetime(2026, 12, 25, 2, 30)

    @unittest.skipUnless(hasattr(time, "tzset"), "requires a selectable local time zone")
    def test_age_uses_the_reports_utc_clock_at_the_exact_idle_boundary(self):
        # The report passes UTC without a zone. Even in a west-of-UTC shell,
        # a tip one second short of the threshold is still active.
        boundary = self.NOW.replace(tzinfo=datetime.timezone.utc) - datetime.timedelta(
            hours=report.IDLE_HOURS)
        stamp = int(boundary.timestamp())

        def git(*args):
            if args[0] == "for-each-ref":
                return (f"origin/agent/a/active\t{stamp + 1}\twork\n"
                        f"origin/agent/a/idle\t{stamp}\twork")
            return {"rev-list": "1", "diff": "1 file changed"}.get(args[0], "")

        try:
            with mock.patch.dict(os.environ, {"TZ": "CST6"}), \
                 mock.patch.object(report, "git", git), \
                 mock.patch.object(report, "pulls_of", lambda branches: {b: [] for b in branches}):
                time.tzset()
                rows = report.idle_branches(self.NOW)
        finally:
            time.tzset()
        self.assertEqual(len(rows), 1, rows)
        self.assertIn("[agent/a/idle]", rows[0])

    def test_only_the_unsettled_are_listed_and_the_kept_are_counted(self):
        stamp = int(datetime.datetime(2026, 12, 13).timestamp())
        known = {"merged": [pull("MERGED")], "decided": [pull("CLOSED", 2)], "open": [pull("OPEN")],
                 "silent": [pull("CLOSED")], "never": []}

        def git(*args):
            if args[0] == "for-each-ref":
                return "\n".join(f"origin/agent/a/{name}\t{stamp}\twork" for name in known)
            return {"rev-list": "2\n", "diff": " 1 file changed"}.get(args[0], "")

        with mock.patch.object(report, "git", git), \
             mock.patch.object(report, "pulls_of",
                               lambda branches: {b: known[b.rsplit("/", 1)[1]] for b in branches}):
            rows = report.idle_branches(self.NOW)
        self.assertEqual([r.split("]")[0] for r in rows[:-1]],
                         ["- [agent/a/silent", "- [agent/a/never"])
        self.assertIn("_2 more idle branch(es) are kept", rows[-1])
        # Nothing stranded is an empty section, however many are kept.
        del known["silent"], known["never"]
        with mock.patch.object(report, "git", git), \
             mock.patch.object(report, "pulls_of",
                               lambda branches: {b: known[b.rsplit("/", 1)[1]] for b in branches}):
            self.assertEqual(report.idle_branches(self.NOW), [])


if __name__ == "__main__":
    unittest.main()

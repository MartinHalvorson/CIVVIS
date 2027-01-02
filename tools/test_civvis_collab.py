from pathlib import Path
from unittest import mock
import concurrent.futures
import ast
import contextlib
import datetime as dt
import io
import plistlib
import re
import json
import os
import shutil
import stat
import subprocess
import sys
import tempfile
import threading
import time
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))

import civvis_collab as collab
import civvis_push_guard as push_guard
import test_no_personal_information as check_names

# No test may ask GitHub who is signed in, or reach its merge call. The address
# a squash merge is authored with is "unknown" here, which is the plain merge
# every older test describes; `MergeAuthorTests` sets it where it is the subject.
collab._MERGE_AUTHOR_EMAIL = ""


def pr(branch, body, *, number=9, draft=True):
    return {
        "number": number,
        "headRefName": branch,
        "body": body,
        "isDraft": draft,
    }


def validation_block(checked=True):
    """The template's own validation list, ticked or not.

    Taken from `format_claim_body` rather than written out, so a fixture cannot
    quietly carry fewer items than the gate requires. That is the defect
    `validation_errors` exists for, and a fixture is exactly the place it would
    reappear: every one of these bodies used to carry a single checkbox, which
    is a body the required check would now refuse.
    """
    template = collab.format_claim_body(
        machine="m", agent="a", task="t", paths=["p"], coordinated=()
    )
    section = template.split("## Validation", 1)[1].split("\n## ", 1)[0]
    if checked:
        section = section.replace("- [ ]", "- [x]")
    return "## Validation" + section.rstrip() + "\n"


def body(
    machine="render-win-02",
    agent="codex-47",
    paths="`src/game.rs`, `data/**`",
    coordinated="none",
    checked=True,
):
    return f"""## Ownership claim

- Machine ID: `{machine}`
- Agent/session ID: `{agent}`
- Task: government cleanup
- Claimed paths: {paths}
- Coordinated with: {coordinated}

{validation_block(checked)}"""


class RegistryTurnTests(unittest.TestCase):
    now = collab.dt.datetime(2026, 11, 5, 10, tzinfo=collab.dt.timezone.utc)

    def candidate(self, number, **changes):
        row = dict(number=number, state="OPEN", isDraft=False,
                   updatedAt="2026-11-05T09:45:00Z",
                   files=[{"path": collab.REGISTRY_PATH}], statusCheckRollup=[])
        row.update(changes)
        return row

    def choose(self, rows, own=None):
        return collab.older_registry_turn(own or self.candidate(20), rows, now=self.now)

    def test_oldest_ready_registry_writer_gets_the_turn(self):
        self.assertEqual(self.choose([self.candidate(12), self.candidate(8),
                                      self.candidate(22)]), 8)

    def test_drafts_nonregistry_and_closed_prs_do_not_reserve_a_turn(self):
        self.assertIsNone(self.choose([self.candidate(8, isDraft=True),
                                      self.candidate(9, files=[{"path": "src/game.rs"}]),
                                      self.candidate(10, state="CLOSED")]))

    def test_failed_or_cancelled_ci_yields_but_pending_ci_keeps_its_turn(self):
        def check(conclusion):
            return [{"name": "cargo-test", "status": "COMPLETED",
                     "conclusion": conclusion}]
        self.assertEqual(self.choose([self.candidate(8, statusCheckRollup=check("FAILURE")),
                                      self.candidate(9, statusCheckRollup=check("CANCELLED")),
                                      self.candidate(10)]), 10)

    def test_inactive_or_unknown_age_prs_cannot_block_indefinitely(self):
        self.assertIsNone(self.choose([self.candidate(8, updatedAt="2026-11-05T09:14:59Z"),
                                      self.candidate(9, updatedAt="bad"),
                                      self.candidate(10, updatedAt="2026-11-05T09:45:00")]))
        self.assertEqual(self.choose([self.candidate(8, updatedAt="2026-11-05T09:15:00Z")]), 8)

    def test_nonregistry_ship_does_not_join_the_registry_queue(self):
        self.assertIsNone(self.choose([self.candidate(8)], self.candidate(20, files=[])))

    def test_registry_membership_and_remote_poll_are_cached(self):
        own = self.candidate(20, headRefOid="our-head")
        older = self.candidate(8, headRefOid="older-head")
        cache = {}
        with mock.patch.object(collab, "git", return_value=collab.REGISTRY_PATH) as git, \
                mock.patch.object(collab, "gh_json", side_effect=[
                    [older], {"files": older["files"], "statusCheckRollup": []}]) as gh, \
                mock.patch.object(collab, "ready_since", return_value=None) as readied, \
                mock.patch.object(collab.time, "monotonic", return_value=1), \
                mock.patch.object(collab.dt, "datetime", wraps=collab.dt.datetime) as clock:
            clock.now.return_value = self.now
            self.assertEqual(collab.registry_turn_blocker(Path("/repo"), own, cache), 8)
            self.assertEqual(collab.registry_turn_blocker(Path("/repo"), own, cache), 8)
            git.assert_called_once()
            self.assertEqual(gh.call_count, 2)
            # One poll asked when each of the two was marked ready, once.
            self.assertEqual([call.args[0] for call in readied.call_args_list], [8, 20])

    # --- A lower number is not an earlier turn (`ready_first`) ---

    def readied(self, number, at, **changes):
        return self.candidate(number, readySince=at, **changes)

    def test_an_older_number_marked_ready_later_does_not_take_the_turn(self):
        own = self.readied(20, "2026-11-05T09:30:00Z")
        self.assertIsNone(self.choose([self.readied(8, "2026-11-05T09:40:00Z")], own))
        self.assertEqual(self.choose([self.readied(8, "2026-11-05T09:20:00Z")], own), 8)
        # The oldest of those that were ready first, whatever else is open.
        self.assertEqual(self.choose([self.readied(8, "2026-11-05T09:40:00Z"),
                                      self.readied(12, "2026-11-05T09:10:00Z"),
                                      self.readied(15, "2026-11-05T09:20:00Z"),
                                      self.readied(22, "2026-11-05T09:00:00Z")], own), 12)

    def test_the_afternoon_it_was_measured_on(self):
        # #7378, ready at 14:55 and green at 15:10, merged at 16:33 behind these.
        own = self.readied(7378, "2026-12-13T14:55:37Z", updatedAt="2026-12-13T15:10:00Z")
        older = [self.readied(number, at, updatedAt="2026-12-13T16:00:00Z")
                 for number, at in (
            (7330, "2026-12-13T15:07:56Z"), (7331, "2026-12-13T15:10:02Z"),
            (7339, "2026-12-13T15:34:11Z"), (7352, "2026-12-13T15:29:40Z"),
            (7362, "2026-12-13T16:04:51Z"))]
        now = collab.dt.datetime(2026, 12, 13, 16, 5, tzinfo=collab.dt.timezone.utc)
        self.assertIsNone(collab.older_registry_turn(own, older, now=now))
        by_number = [dict(row, readySince=None) for row in older]
        self.assertEqual(collab.older_registry_turn(own, by_number, now=now), 7330)

    def test_a_time_that_is_not_known_leaves_the_number_to_decide(self):
        later = "2026-11-05T09:40:00Z"
        self.assertEqual(self.choose([self.readied(8, later)], self.readied(20, None)), 8)
        self.assertEqual(self.choose([self.readied(8, None)],
                                     self.readied(20, "2026-11-05T09:30:00Z")), 8)
        self.assertEqual(self.choose([self.readied(8, "")], self.readied(20, "")), 8)
        self.assertEqual(self.choose([self.readied(8, later)], self.readied(20, "")), 8)
        self.assertEqual(self.choose([self.candidate(8)], self.candidate(20)), 8)

    def test_two_marked_ready_in_the_same_second_go_by_number(self):
        at = "2026-11-05T09:30:00Z"
        self.assertEqual(self.choose([self.readied(8, at)], self.readied(20, at)), 8)
        self.assertIsNone(self.choose([self.readied(20, at)], self.readied(8, at)))

    def test_a_younger_number_is_never_waited_for_however_early_it_was_ready(self):
        self.assertIsNone(self.choose([self.readied(22, "2026-11-05T08:00:00Z")],
                                      self.readied(20, "2026-11-05T09:30:00Z")))

    def test_no_two_ships_wait_for_each_other_old_rule_or_new(self):
        times = (None, "2026-11-05T09:20:00Z", "2026-11-05T09:30:00Z", "2026-11-05T09:40:00Z")

        def waits(pr, other, knows_the_time):
            if not knows_the_time:      # A `ship` from before this rule.
                pr, other = dict(pr, readySince=None), dict(other, readySince=None)
            return self.choose([other], pr) is not None

        for mine in times:
            for theirs in times:
                a, b = self.readied(8, mine), self.readied(20, theirs)
                for a_new in (False, True):
                    for b_new in (False, True):
                        self.assertFalse(
                            waits(a, b, a_new) and waits(b, a, b_new),
                            (mine, theirs, a_new, b_new),
                        )
                # And somebody still goes second when both were ready in order.
                if mine and theirs and mine <= theirs:
                    self.assertTrue(waits(b, a, True))

    def poll(self, own, rows, readied, cache=None, at=1.0):
        """One `registry_turn_blocker` poll over `rows`; what it said."""
        cache = {} if cache is None else cache
        answers = [list(rows)] + [
            {"files": row["files"], "statusCheckRollup": row.get("statusCheckRollup") or []}
            for row in rows if int(row["number"]) < int(own["number"])]
        said = io.StringIO()
        with mock.patch.object(collab, "git", return_value=collab.REGISTRY_PATH), \
                mock.patch.object(collab, "gh_json", side_effect=answers), \
                mock.patch.object(collab, "ready_since", side_effect=readied) as asked, \
                mock.patch.object(collab.time, "monotonic", return_value=at), \
                mock.patch.object(collab.dt, "datetime", wraps=collab.dt.datetime) as clock, \
                contextlib.redirect_stdout(said):
            clock.now.return_value = self.now
            blocker = collab.registry_turn_blocker(Path("/repo"), own, cache)
        return blocker, said.getvalue(), [call.args[0] for call in asked.call_args_list], cache

    def test_ship_asks_when_each_was_ready_and_says_whom_it_does_not_wait_for(self):
        own = self.candidate(20, headRefOid="our-head")
        older = self.candidate(8, headRefOid="older-head")
        times = {8: "2026-11-05T09:40:00Z", 20: "2026-11-05T09:30:00Z"}
        blocker, said, asked, cache = self.poll(own, [older], lambda n, **_: times[n])
        self.assertIsNone(blocker)
        self.assertEqual(asked, [8, 20])
        self.assertIn("not waiting for registry PR #8", said)
        self.assertIn("2026-11-05T09:30:00Z", said)
        # The next poll, a minute on: nothing has changed, nothing is asked
        # or said again.
        blocker, said, asked, cache = self.poll(own, [older], lambda n, **_: times[n],
                                                cache, at=100.0)
        self.assertIsNone(blocker)
        self.assertEqual((said, asked), ("", []))

    def test_a_pull_request_that_changed_is_asked_about_again(self):
        own = self.candidate(20, headRefOid="our-head")
        older = self.candidate(8, headRefOid="older-head")
        times = {8: "2026-11-05T09:40:00Z", 20: "2026-11-05T09:30:00Z"}
        _, _, _, cache = self.poll(own, [older], lambda n, **_: times[n])
        # Back to draft and ready again would be one way; any change asks.
        times[8] = "2026-11-05T09:20:00Z"
        moved = dict(older, updatedAt="2026-11-05T09:50:00Z")
        blocker, said, asked, _ = self.poll(own, [moved], lambda n, **_: times[n],
                                            cache, at=100.0)
        self.assertEqual((blocker, asked, said), (8, [8], ""))

    def test_its_own_time_is_asked_for_until_it_is_known(self):
        own = self.candidate(20, headRefOid="our-head")
        older = self.candidate(8, headRefOid="older-head")
        times = {8: "2026-11-05T09:40:00Z", 20: None}
        blocker, said, asked, cache = self.poll(own, [older], lambda n, **_: times[n])
        self.assertEqual((blocker, asked, said), (8, [8, 20], ""))   # By number.
        times[20] = "2026-11-05T09:30:00Z"
        blocker, said, asked, cache = self.poll(own, [older], lambda n, **_: times[n],
                                                cache, at=100.0)
        self.assertIsNone(blocker)
        self.assertEqual(asked, [20])
        blocker, _, asked, _ = self.poll(own, [older], lambda n, **_: times[n],
                                         cache, at=200.0)
        self.assertEqual((blocker, asked), (None, []))

    def test_nothing_is_asked_when_no_older_registry_writer_is_open(self):
        own = self.candidate(20, headRefOid="our-head")
        younger = self.candidate(22, headRefOid="younger-head")
        blocker, said, asked, _ = self.poll(own, [younger], lambda n, **_: self.fail(n))
        self.assertEqual((blocker, said, asked), (None, "", []))

    def test_it_still_waits_and_says_nothing_when_another_was_ready_first(self):
        own = self.candidate(20, headRefOid="our-head")
        rows = [self.candidate(8, headRefOid="h8"), self.candidate(12, headRefOid="h12")]
        times = {8: "2026-11-05T09:40:00Z", 12: "2026-11-05T09:10:00Z",
                 20: "2026-11-05T09:30:00Z"}
        blocker, said, _, _ = self.poll(own, rows, lambda n, **_: times[n])
        self.assertEqual((blocker, said), (12, ""))

    def test_when_a_pull_request_was_marked_ready_is_one_read(self):
        def answer(nodes):
            return {"data": {"repository": {"pullRequest": {"timelineItems": {"nodes": nodes}}}}}
        with mock.patch.object(collab, "gh_json", return_value=answer(
                [{"createdAt": "2026-12-13T14:55:37Z"}])) as gh:
            self.assertEqual(collab.ready_since(7378, cwd=Path("/repo")),
                             "2026-12-13T14:55:37Z")
        args = gh.call_args.args[0]
        owner, name = collab.REPOSITORY.split("/")
        self.assertEqual(args[:2], ("api", "graphql"))
        self.assertIn("query=" + collab.READY_SINCE_QUERY, args)
        self.assertIn("owner=" + owner, args)
        self.assertIn("name=" + name, args)
        self.assertEqual(args[args.index("number=7378") - 1], "-F")   # A number, typed.
        self.assertIn("READY_FOR_REVIEW_EVENT", collab.READY_SINCE_QUERY)
        self.assertIn("last:1", collab.READY_SINCE_QUERY)
        self.assertEqual(gh.call_args.kwargs, {"cwd": Path("/repo")})

    def test_a_time_that_cannot_be_read_is_not_known(self):
        def answer(nodes):
            return {"data": {"repository": {"pullRequest": {"timelineItems": {"nodes": nodes}}}}}
        for said in (answer([]), answer([{}]), {"data": {"repository": {"pullRequest": None}}},
                     {"data": None}, None, []):
            with mock.patch.object(collab, "gh_json", return_value=said):
                self.assertIsNone(collab.ready_since(7), said)
        with mock.patch.object(collab, "gh_json", side_effect=collab.CommandError("HTTP 502")):
            self.assertIsNone(collab.ready_since(7))


class ShipResumeTests(unittest.TestCase):
    def run_ship(self, *, draft=False, remote_head="local-head", conflict=False,
                 stale=False, gate_state=None, rollups=None, expected_error=None,
                 rerun_ok=False, timeout_seconds=3600,
                 server_omits_local_gate=False, gate_name="cargo-test",
                 registry_turns=None, armed_auto_merge=False, disable_result=None,
                 keepable=None, merge_main=False, changed="", poll_seconds=20,
                 failed_before=False, layout=(), refused_first=None):
        branch = "agent/render-win-02/codex-47/resume-20260921T230000Z-abcd"
        ready = pr(branch, body() + "\n## What changed\nPreserve ready CI.\n",
                   draft=draft)
        ready.update(state="OPEN", headRefOid=remote_head,
                     mergeStateStatus="DIRTY" if conflict else "CLEAN")
        if armed_auto_merge:
            ready["autoMergeRequest"] = {"enabledAt": "2026-11-05T09:00:00Z"}
        merged = dict(ready, state="MERGED", isDraft=False,
                      headRefOid="local-head", mergeCommit={"oid": "merged-head"})

        def git_result(repo, *args, **kwargs):
            if args[:1] == ("symbolic-ref",):
                return branch
            if args == ("rev-parse", "HEAD"):
                return "local-head"
            if args[:1] == ("rev-list",):
                return str(collab.STALE_BASE_LIMIT if stale else 1)
            if args == ("diff", "--name-only", "-M", "origin/main...HEAD"):
                return changed        # What the branch changes, asked by `ship_policy_errors`.
            return ""

        merged_by_server = [False]

        def run_result(argv, **kwargs):
            # The task contains file changes. Every other command is a
            # successful fake; no GitHub calls, pushes or builds may escape.
            if (disable_result and argv[:3] == ("gh", "pr", "merge")
                    and "--disable-auto" in argv):
                merged_by_server[0] = disable_result == "merged"
                return subprocess.CompletedProcess(argv, 1, stdout="", stderr="")
            if (server_omits_local_gate and argv[:3] == ("gh", "pr", "merge")
                    and "--auto" in argv):
                merged_by_server[0] = True
            code = int(argv[0] == "git" and "--quiet" in argv)
            return subprocess.CompletedProcess(argv, code, stdout="", stderr="")

        clock = [0.0]
        # A `CommandError` among the rollups is a look GitHub refused.
        observed = ([refused_first] * bool(refused_first) + [ready] * 2 + [look for rows in rollups for look in (
                        [rows] if isinstance(rows, Exception)
                        else [dict(ready, statusCheckRollup=rows)] * 2)] + [merged]
                    if rollups is not None else None)
        patches = {
            "repo_root": mock.Mock(return_value=Path("/repo")),
            "git": mock.Mock(side_effect=git_result),
            "run": mock.Mock(side_effect=run_result),
            "install_push_guard": mock.Mock(),
            "fetch_main": mock.Mock(),
            "current_pr": mock.Mock(
                side_effect=(observed if rollups is not None else
                             [ready] * 4 + [merged] if gate_state == "pending" else None),
                return_value=ready),
            "merge_current_main": mock.Mock(return_value=False),
            "layout_errors": mock.Mock(return_value=layout),
            "what_github_knows": mock.Mock(return_value={}),
            "wait_for_pr_head": mock.Mock(
                return_value=ready,
                side_effect=(None if gate_state or rollups is not None else
                             [ready, merged] if conflict or stale else [merged])),
            "ref_contains": mock.Mock(return_value=False),
            "failed_on_older_main": mock.Mock(return_value=failed_before),
            "gh_api_write": mock.Mock(return_value=None),
            "rerun_required_check": mock.Mock(return_value=rerun_ok),
            "merge_pr_or_observe_auto_merge": mock.Mock(return_value="merged-head"),
            "finish_ship": mock.Mock(return_value=0),
            "explain_failed_checks": mock.Mock(),
        }
        if server_omits_local_gate:
            patches["current_pr"] = mock.Mock(
                side_effect=lambda repo: merged if merged_by_server[0] else ready)
        if gate_state:
            patches["required_check_state"] = mock.Mock(
                return_value=(gate_state, [gate_name]))
        if registry_turns is not None:
            patches["registry_turn_blocker"] = mock.Mock(side_effect=registry_turns)
        if keepable is not None:
            patches["keepable_gate"] = mock.Mock(return_value=keepable or None)
        args = collab.build_parser().parse_args(
            ["ship", "--poll-seconds", str(poll_seconds),
             "--timeout-seconds", str(timeout_seconds)]
            + (["--merge-main"] if merge_main else []))
        if gate_state == "failed":
            expected_error = "required checks failed"

        def advance(seconds):
            clock[0] += seconds

        with mock.patch.multiple(collab, **patches), \
                mock.patch.object(collab.shutil, "which", return_value="gh"), \
                mock.patch.object(collab.time, "monotonic", side_effect=lambda: clock[0]), \
                mock.patch.object(collab.time, "sleep", side_effect=advance):
            if expected_error:
                with self.assertRaisesRegex(collab.CommandError, expected_error):
                    collab.ship_task(args)
            else:
                self.assertEqual(collab.ship_task(args), 0)
        if expected_error:
            patches["finish_ship"].assert_not_called()
        else:
            patches["finish_ship"].assert_called_once()
        # The reason is printed exactly when the gate is said to have failed,
        # and never on the way to anything else.
        self.assertEqual(patches["explain_failed_checks"].call_count,
                         int("required checks failed" in (expected_error or "")))
        patches["elapsed"] = clock[0]
        return patches

    def test_what_the_overwrite_guard_would_refuse_stops_ship_before_anything_is_sent(self):
        refusal = "the overwrite guard refuses this: deletes 30 recent lines from #1109"
        with mock.patch.object(collab, "ship_overwrite_errors", return_value=[refusal]):
            calls = self.run_ship(draft=True, expected_error="deletes 30 recent lines from #1109")
        self.assertEqual(calls["elapsed"], 0)
        commands = [c.args[0] for c in calls["run"].call_args_list]
        self.assertFalse(any(c[:3] == ("gh", "pr", "ready") for c in commands), commands)
        self.assertFalse(any(c.args[1:2] == ("push",) for c in calls["git"].call_args_list))
        calls["merge_current_main"].assert_not_called()
        calls["wait_for_pr_head"].assert_not_called()

    def test_lines_rustfmt_would_change_stop_ship_before_anything_is_sent(self):
        calls = self.run_ship(draft=True, layout=["rust-quality would refuse the layout"],
                              expected_error="rust-quality would refuse the layout")
        self.assertEqual(calls["elapsed"], 0)
        self.assertFalse(any(c.args[1:2] == ("push",) for c in calls["git"].call_args_list))
        calls["merge_current_main"].assert_not_called()

    def test_what_the_required_check_would_refuse_stops_ship_before_anything_is_sent(self):
        """Not marked ready, not pushed, not merged with `main`: the check
        never runs on it, and the answer comes in the time it takes to ask."""
        for draft in (True, False):
            with self.subTest(draft=draft):
                calls = self.run_ship(
                    draft=draft, changed="src/game.rs\ntools/unclaimed.py",
                    expected_error="changed path is not claimed: tools/unclaimed.py")
                self.assertEqual(calls["elapsed"], 0)
                commands = [c.args[0] for c in calls["run"].call_args_list]
                self.assertFalse(any(c[:3] == ("gh", "pr", "ready") for c in commands), commands)
                self.assertFalse(any(c[:3] == ("gh", "pr", "merge") for c in commands), commands)
                self.assertFalse(any(c.args[1:2] == ("push",) for c in calls["git"].call_args_list))
                calls["merge_current_main"].assert_not_called()
                calls["wait_for_pr_head"].assert_not_called()
        # The same branch with its paths claimed goes through.
        self.run_ship(gate_state="pending", changed="src/game.rs\ndata/governments.json")

    def test_ready_same_head_resumes_without_merging_or_pushing(self):
        calls = self.run_ship(gate_state="pending")
        calls["merge_current_main"].assert_not_called()
        calls["required_check_state"].assert_called_once()
        self.assertFalse(any(c.args[1:2] == ("push",)
                             for c in calls["git"].call_args_list))

    def test_registry_wait_disarms_auto_merge_and_preserves_the_ready_head(self):
        calls = self.run_ship(gate_state="success", registry_turns=[3, None],
                              armed_auto_merge=True)
        commands = [c.args[0] for c in calls["run"].call_args_list]
        self.assertEqual(sum("--disable-auto" in c for c in commands), 1)
        self.assertEqual(sum("--auto" in c for c in commands), 1)
        self.assertLess(next(i for i, c in enumerate(commands) if "--disable-auto" in c),
                        next(i for i, c in enumerate(commands) if "--auto" in c))
        calls["merge_current_main"].assert_not_called()
        self.assertFalse(any(c.args[1:2] == ("push",) for c in calls["git"].call_args_list))
        self.assertEqual(calls["elapsed"], 20)

    def test_registry_wait_does_not_arm_auto_merge_while_ci_is_pending(self):
        calls = self.run_ship(gate_state="pending", registry_turns=[3],
                              armed_auto_merge=True)
        commands = [c.args[0] for c in calls["run"].call_args_list]
        self.assertTrue(any("--disable-auto" in c for c in commands))
        self.assertFalse(any("--auto" in c for c in commands))
        calls["merge_current_main"].assert_not_called()

    def test_registry_wait_does_not_repair_a_conflict_while_waiting(self):
        calls = self.run_ship(gate_state="pending", conflict=True, registry_turns=[3])
        calls["merge_current_main"].assert_not_called()
        calls["gh_api_write"].assert_not_called()

    def test_auto_merge_winning_the_suspend_race_is_a_success(self):
        calls = self.run_ship(gate_state="success", registry_turns=[3],
                              armed_auto_merge=True, server_omits_local_gate=True,
                              disable_result="merged")
        calls["merge_pr_or_observe_auto_merge"].assert_not_called()

    def test_suspend_failure_on_an_open_pr_stops_shipping(self):
        self.run_ship(gate_state="success", registry_turns=[3], armed_auto_merge=True,
                      server_omits_local_gate=True, disable_result="failed",
                      expected_error="could not suspend auto-merge")

    def test_pending_local_gate_cannot_be_bypassed_by_weaker_server_rules(self):
        calls = self.run_ship(
            gate_state="pending", gate_name="paired-cost",
            server_omits_local_gate=True, timeout_seconds=1,
            expected_error="timed out waiting for required checks")
        self.assertFalse(any("--auto" in call.args[0]
                             for call in calls["run"].call_args_list))

    def test_failed_local_gate_cannot_be_bypassed_by_weaker_server_rules(self):
        calls = self.run_ship(
            gate_state="failed", gate_name="paired-cost",
            server_omits_local_gate=True)
        self.assertFalse(any("--auto" in call.args[0]
                             for call in calls["run"].call_args_list))

    def test_successful_local_gates_still_allow_auto_merge(self):
        calls = self.run_ship(
            gate_state="success", gate_name="paired-cost",
            server_omits_local_gate=True)
        self.assertTrue(any("--auto" in call.args[0]
                            for call in calls["run"].call_args_list))

    def test_resumed_failed_required_check_still_blocks_shipping(self):
        calls = self.run_ship(gate_state="failed")
        calls["merge_current_main"].assert_not_called()
        calls["required_check_state"].assert_called_once()

    def test_a_failure_on_an_older_main_is_run_again_on_the_new_one(self):
        """#8682, 2026-12-23: the fix was on `main` and no retry ever took it."""
        calls = self.run_ship(gate_state="pending", failed_before=True)
        calls["merge_current_main"].assert_called_once()
        self.assertEqual(len(self.pushes(calls)), 1)
        self.assertEqual(self.marked_ready(calls), [])

    def test_only_a_failure_that_main_has_moved_past_is_run_again(self):
        def rows(conclusion):
            return {"statusCheckRollup": self.policy_rows(conclusion)}
        for contains, conclusion, expected in (
                (False, "FAILURE", True), (True, "FAILURE", False),
                (False, "SUCCESS", False), (False, "CANCELLED", False)):
            with self.subTest(contains=contains, conclusion=conclusion), \
                    mock.patch.object(collab, "ref_contains", return_value=contains) as asked:
                self.assertIs(collab.failed_on_older_main(Path("/repo"), rows(conclusion)),
                              expected)
                asked.assert_called_once_with(Path("/repo"), "origin/main")

    def test_draft_still_integrates_main_before_shipping(self):
        calls = self.run_ship(draft=True)
        calls["merge_current_main"].assert_called_once()
        self.assertTrue(any(c.args[1:2] == ("push",)
                            for c in calls["git"].call_args_list))

    def test_a_type_changed_under_the_green_run_is_tested_before_arming(self):
        reason = "Tile in src/tile.rs"
        with mock.patch.object(collab, "shared_rust_type", side_effect=[reason, None]):
            calls = self.run_ship(gate_state="success")
        calls["merge_current_main"].assert_called_once()
        self.assertEqual(len(self.pushes(calls)), 1)
        calls["merge_pr_or_observe_auto_merge"].assert_called_once()

    def test_a_type_change_leaves_running_checks_alone(self):
        with mock.patch.object(collab, "shared_rust_type") as check:
            calls = self.run_ship(gate_state="pending")
            check.assert_not_called()
            self.assertFalse(self.pushes(calls))
        busy = self.policy_rows("SUCCESS") + [{"name": "another", "status": "IN_PROGRESS"}]
        with mock.patch.object(collab, "shared_rust_type", return_value="Tile in src/tile.rs"):
            calls = self.run_ship(rollups=[busy])
        self.assertFalse(self.pushes(calls))
        calls["merge_pr_or_observe_auto_merge"].assert_not_called()

    KEPT = "its gate passed against main 2 commits ago"

    def pushes(self, calls):
        return [c for c in calls["git"].call_args_list if c.args[1:2] == ("push",)]

    def marked_ready(self, calls):
        return [c for c in calls["run"].call_args_list
                if c.args[0][:3] == ("gh", "pr", "ready")]

    def test_a_draft_whose_gate_is_worth_keeping_is_marked_ready_as_it_stands(self):
        calls = self.run_ship(draft=True, gate_state="pending", keepable=self.KEPT)
        calls["merge_current_main"].assert_not_called()
        self.assertEqual(self.pushes(calls), [])
        self.assertEqual(len(self.marked_ready(calls)), 1)
        # The policy run its own ready transition starts is still waited for.
        waited = calls["required_check_state"].call_args.kwargs["minimum_started"]
        self.assertIn("collaboration-policy", waited)
        (asked,) = calls["keepable_gate"].call_args_list
        self.assertEqual(asked.args[2], "local-head")

    def test_the_run_a_ready_transition_starts_is_told_by_github_s_clock(self):
        # Whatever this computer's says. The run that began two seconds after
        # the transition counts; the draft's, a minute before it, does not.
        for date, wanted in (("Date: Fri, 01 Jan 2027 06:44:16 GMT\r\n", "2027-01-01T06:44:11Z"),
                             ("", None), ("date: soon\n", None)):
            with self.subTest(date=date):
                answer = subprocess.CompletedProcess((), 0, stdout=f"HTTP/2.0 200 OK\n{date}\n{{}}", stderr="")
                real = collab.github_now
                with mock.patch.object(collab, "github_now", lambda root: self.with_answer(real, root, answer)):
                    calls = self.run_ship(draft=True, gate_state="pending", keepable=self.KEPT)
                after = calls["required_check_state"].call_args.kwargs["minimum_started"]["collaboration-policy"]
                if wanted is None:      # GitHub does not say: this computer's own.
                    self.assertLess(abs(dt.datetime.now(dt.timezone.utc) - dt.datetime.fromisoformat(
                        after.replace("Z", "+00:00"))), dt.timedelta(minutes=5))
                    continue
                self.assertEqual(after, wanted)
                row = {"name": "collaboration-policy", "status": "COMPLETED", "conclusion": "SUCCESS"}
                for began, state in (("2027-01-01T06:43:16Z", "pending"), ("2027-01-01T06:44:18Z", "success")):
                    self.assertEqual(collab.required_check_state(
                        [{**row, "startedAt": began}], required=["collaboration-policy"],
                        minimum_started={"collaboration-policy": after})[0], state)

    @staticmethod
    def with_answer(real, root, answer):
        with mock.patch.object(collab, "run", return_value=answer):
            return real(root)

    def test_a_draft_whose_gate_is_not_worth_keeping_takes_the_old_path(self):
        calls = self.run_ship(draft=True, gate_state="pending", keepable="")
        calls["keepable_gate"].assert_called_once()
        calls["merge_current_main"].assert_called_once()
        self.assertEqual(len(self.pushes(calls)), 1)
        self.assertEqual(len(self.marked_ready(calls)), 1)

    def test_merge_main_is_the_old_path_whatever_the_gate_says(self):
        calls = self.run_ship(draft=True, gate_state="pending", keepable=self.KEPT,
                              merge_main=True)
        calls["keepable_gate"].assert_not_called()
        calls["merge_current_main"].assert_called_once()
        self.assertEqual(len(self.pushes(calls)), 1)

    def test_merge_main_takes_main_into_a_ready_head_too(self):
        calls = self.run_ship(gate_state="pending", merge_main=True)
        calls["merge_current_main"].assert_called_once()
        self.assertEqual(len(self.pushes(calls)), 1)

    def test_a_ready_head_resumes_without_the_question_being_asked(self):
        calls = self.run_ship(gate_state="pending", keepable=self.KEPT)
        calls["keepable_gate"].assert_not_called()
        calls["merge_current_main"].assert_not_called()

    def test_a_gate_is_kept_once_and_a_conflict_after_that_is_merged(self):
        calls = self.run_ship(draft=True, conflict=True, keepable=self.KEPT)
        calls["keepable_gate"].assert_called_once()
        calls["merge_current_main"].assert_called_once()
        self.assertEqual(calls["wait_for_pr_head"].call_count, 2)
        self.assertEqual(len(self.pushes(calls)), 1)

    def test_a_kept_gate_that_fails_stops_the_ship(self):
        calls = self.run_ship(draft=True, gate_state="failed", keepable=self.KEPT)
        calls["merge_current_main"].assert_not_called()
        self.assertEqual(self.pushes(calls), [])

    def test_a_ready_pull_request_with_an_unpushed_commit_is_asked_and_answered_no(self):
        """The rule itself, not a stand-in: nothing unpushed is ever kept."""
        calls = self.run_ship(remote_head="older-remote-head")
        calls["merge_current_main"].assert_called_once()
        self.assertEqual(len(self.pushes(calls)), 1)

    def test_unpushed_local_commit_still_integrates_and_pushes(self):
        calls = self.run_ship(remote_head="older-remote-head")
        calls["merge_current_main"].assert_called_once()
        self.assertTrue(any(c.args[1:2] == ("push",)
                            for c in calls["git"].call_args_list))

    def test_resumed_real_conflict_still_returns_to_integration(self):
        calls = self.run_ship(conflict=True)
        calls["merge_current_main"].assert_called_once()
        self.assertEqual(calls["wait_for_pr_head"].call_count, 2)

    def test_resumed_stale_branch_still_uses_existing_update_path(self):
        calls = self.run_ship(stale=True)
        calls["gh_api_write"].assert_called_once()
        calls["merge_current_main"].assert_called_once()


    @staticmethod
    def policy_rows(conclusion="CANCELLED", *, replacement=None):
        rows = [{"name": name, "status": "COMPLETED", "conclusion": "SUCCESS",
                 "startedAt": "2026-09-22T01:18:13Z"}
                for name in collab.REQUIRED_CHECKS if name != "collaboration-policy"]
        rows.append({"name": "collaboration-policy", "status": "COMPLETED",
                     "conclusion": conclusion, "startedAt": "2026-09-22T01:18:13Z"})
        if replacement:
            rows.append({"name": "collaboration-policy",
                         "status": "IN_PROGRESS" if replacement == "pending" else "COMPLETED",
                         "conclusion": "" if replacement == "pending" else replacement,
                         "startedAt": "2026-09-22T01:18:25Z"})
        return rows

    def test_replacement_appears_after_cancelled_check_without_retry(self):
        calls = self.run_ship(rollups=[self.policy_rows(),
            self.policy_rows(replacement="pending"), self.policy_rows(replacement="SUCCESS")])
        calls["rerun_required_check"].assert_not_called()
        calls["merge_current_main"].assert_not_called()
        self.assertEqual(calls["elapsed"], 40)

    def test_missing_replacement_without_retry_url_stops_after_grace(self):
        calls = self.run_ship(rollups=[self.policy_rows()] * 4,
            expected_error="required checks cannot reach a verdict")
        calls["rerun_required_check"].assert_called_once()
        self.assertEqual(calls["elapsed"], 60)

    def test_retry_dispatch_gets_time_to_publish_before_retry_limit(self):
        calls = self.run_ship(rollups=[self.policy_rows()] * 10, rerun_ok=True,
            expected_error="re-run 2x already")
        self.assertEqual(calls["rerun_required_check"].call_count, 2)
        self.assertEqual(calls["elapsed"], 180)

    def test_a_cancelled_engine_build_is_run_again(self):
        """Not among `REQUIRED_CHECKS`, yet waited for where a change starts it."""
        build = lambda conclusion: {
            "name": "wasm-qualify", "status": "COMPLETED", "conclusion": conclusion,
            "startedAt": "2026-09-22T01:18:13Z"}
        good = self.policy_rows(replacement="SUCCESS")
        calls = self.run_ship(rollups=[good + [build("CANCELLED")]] * 4
            + [good + [build("SUCCESS")]], rerun_ok=True)
        calls["rerun_required_check"].assert_called_once()
        calls["merge_pr_or_observe_auto_merge"].assert_called_once()

    def test_retry_recovers_without_waiting_for_other_pending_workflow(self):
        rows = self.policy_rows()
        cargo = next(row for row in rows if row["name"] == "cargo-test")
        cargo.update(status="IN_PROGRESS", conclusion="")
        calls = self.run_ship(rollups=[rows] * 4 + [
            self.policy_rows(replacement="pending"), self.policy_rows(replacement="SUCCESS")],
            rerun_ok=True)
        calls["rerun_required_check"].assert_called_once()
        calls["merge_pr_or_observe_auto_merge"].assert_called_once()
        self.assertEqual(calls["elapsed"], 100)

    def test_real_failure_beside_cancelled_check_fails_without_grace(self):
        rows = self.policy_rows()
        next(row for row in rows if row["name"] == "cargo-test")["conclusion"] = "FAILURE"
        calls = self.run_ship(rollups=[rows], expected_error="required checks failed: cargo-test")
        calls["rerun_required_check"].assert_not_called()
        self.assertEqual(calls["elapsed"], 0)

    RUN = "https://github.test/o/r/actions/runs/{}/job/{}"

    def gate_at_work(self, job, conclusion, *, run=5):
        """Every required check green but a `cargo-test` still running, and
        one more job of some run of the gate."""
        rows = self.policy_rows("SUCCESS")
        cargo = next(row for row in rows if row["name"] == "cargo-test")
        cargo.update(status="IN_PROGRESS", conclusion="", detailsUrl=self.RUN.format(5, 1))
        rows.append({"name": job, "status": "COMPLETED", "conclusion": conclusion,
                     "startedAt": "2026-09-22T01:18:14Z",
                     "detailsUrl": self.RUN.format(run, 2)})
        return rows

    def test_a_failed_job_the_gate_reads_stops_the_ship_at_once(self):
        rows = self.gate_at_work("rust-warnings", "FAILURE")
        calls = self.run_ship(
            rollups=[rows] * 3,
            expected_error=r"required checks failed: cargo-test \(the rust-warnings job "
                           r"of its run has failed")
        self.assertEqual(calls["elapsed"], 0)
        calls["explain_failed_checks"].assert_called_once_with(rows)
        calls["rerun_required_check"].assert_not_called()
        self.assertFalse(any("--auto" in call.args[0]
                             for call in calls["run"].call_args_list))

    def cancelled_beside(self, status, *, run=5):
        """The gate with `cargo-test` cancelled and one of its jobs so."""
        rows = self.gate_at_work("rust-target-tests", "", run=run)
        next(row for row in rows if row["name"] == "cargo-test").update(
            status="COMPLETED", conclusion="CANCELLED")
        rows[-1].update(status=status, conclusion="SUCCESS" if status == "COMPLETED" else "")
        return rows

    def test_a_check_cancelled_beside_jobs_still_at_work_is_re_run_when_they_end(self):
        """`cargo-test` ran out of its 45 minutes waiting for two jobs that
        had waited for a runner (#8702, 2026-12-23)."""
        for status in ("QUEUED", "IN_PROGRESS"):
            with self.subTest(status=status):
                calls = self.run_ship(
                    rollups=[self.cancelled_beside(status)] * 9
                    + [self.cancelled_beside("COMPLETED")] * 3
                    + [self.policy_rows("SUCCESS")],
                    rerun_ok=True, timeout_seconds=90)
                calls["rerun_required_check"].assert_called_once()
                calls["merge_pr_or_observe_auto_merge"].assert_called_once()

    def test_another_runs_jobs_do_not_put_off_a_re_run(self):
        calls = self.run_ship(rollups=[self.cancelled_beside("IN_PROGRESS", run=6)] * 4
                              + [self.policy_rows("SUCCESS")], rerun_ok=True)
        calls["rerun_required_check"].assert_called_once()
        # Nor is a run that never ends waited for longer than `ship` watches.
        with mock.patch.object(collab, "SHIP_WATCH_LIMIT_SECONDS", 90):
            calls = self.run_ship(rollups=[self.cancelled_beside("QUEUED")] * 9,
                                  timeout_seconds=30, expected_error="timed out")
        calls["rerun_required_check"].assert_not_called()

    def test_a_job_that_reached_no_verdict_or_is_another_runs_is_waited_through(self):
        done = self.policy_rows("SUCCESS")
        for rows in (self.gate_at_work("rust-warnings", "CANCELLED"),
                     self.gate_at_work("rust-warnings", "FAILURE", run=4),
                     self.gate_at_work("published-build", "FAILURE")):
            with self.subTest(job=rows[-1]):
                calls = self.run_ship(rollups=[rows, done])
                calls["merge_pr_or_observe_auto_merge"].assert_called_once()
                self.assertEqual(calls["elapsed"], 20)

    def test_replacement_failure_is_not_retried(self):
        failed = self.policy_rows(replacement="FAILURE")
        calls = self.run_ship(rollups=[self.policy_rows(), failed],
            expected_error="required checks failed: collaboration-policy")
        calls["rerun_required_check"].assert_not_called()
        self.assertEqual(calls["elapsed"], 20)
        calls["explain_failed_checks"].assert_called_once_with(failed)

    def test_a_failure_seen_as_the_wait_runs_out_is_explained_too(self):
        waiting = self.gate_at_work("rust-warnings", "SUCCESS")
        failed = self.policy_rows("FAILURE")
        calls = self.run_ship(rollups=[waiting, failed], timeout_seconds=10,
            expected_error="required checks failed: collaboration-policy")
        calls["explain_failed_checks"].assert_called_once_with(failed)

    def test_a_wait_for_a_runner_does_not_use_up_the_budget(self):
        """10 of 17 green pull requests outlasted it on 2026-12-23."""
        for status in ("QUEUED", "IN_PROGRESS"):
            with self.subTest(status=status):
                waiting = self.gate_at_work("rust-warnings", "SUCCESS")
                next(row for row in waiting if row["name"] == "cargo-test")["status"] = status
                calls = self.run_ship(rollups=[waiting] * 5 + [self.policy_rows("SUCCESS")],
                                      timeout_seconds=30)
                self.assertEqual(calls["elapsed"], 100)
                calls["merge_pr_or_observe_auto_merge"].assert_called_once()

    def test_the_longer_a_wait_the_less_often_ship_asks(self):
        """Seven ships asking every ten seconds spent the account's hour."""
        self.assertEqual([collab.next_look(10, waited) for waited in (0, 100, 300, 600, 9000)],
                         [10, 10, 30, 60, 60])
        # A slower pace asked for is kept, and none at all never spins.
        self.assertEqual((collab.next_look(90, 9000), collab.next_look(0, 0)), (90, 0.1))
        waiting = self.gate_at_work("rust-warnings", "SUCCESS")
        looks = 65
        calls = self.run_ship(rollups=[waiting] * looks + [self.policy_rows("SUCCESS")],
                              poll_seconds=10)
        # 45 minutes in 65 looks: every ten seconds they were eleven minutes.
        self.assertGreater(calls["elapsed"], 45 * 60)
        calls["merge_pr_or_observe_auto_merge"].assert_called_once()

    def test_ship_asks_often_again_once_it_waits_for_something_else(self):
        waiting = self.gate_at_work("rust-warnings", "SUCCESS")
        other = [dict(row, status="QUEUED", conclusion="")
                 if row["name"] == "collaboration-policy" else row
                 for row in self.policy_rows("SUCCESS")]
        slow = self.run_ship(rollups=[waiting] * 41 + [self.policy_rows("SUCCESS")],
                             poll_seconds=10)["elapsed"]
        same = self.run_ship(rollups=[waiting] * 42 + [self.policy_rows("SUCCESS")],
                             poll_seconds=10)["elapsed"]
        turned = self.run_ship(rollups=[waiting] * 41 + [other, self.policy_rows("SUCCESS")],
                               poll_seconds=10)["elapsed"]
        self.assertEqual((same - slow, turned - slow), (60, 10))

    def test_a_used_up_limit_is_waited_out_and_not_charged_to_the_checks(self):
        waiting = self.gate_at_work("rust-warnings", "SUCCESS")
        refused = collab.CommandError(
            "gh pr view failed (1): GraphQL: API rate limit already exceeded for user ID 1.")
        calls = self.run_ship(
            rollups=[waiting, refused, refused, waiting, self.policy_rows("SUCCESS")],
            timeout_seconds=30)
        self.assertEqual(calls["elapsed"], 2 * collab.LIMIT_WAIT_SECONDS + 40)
        calls["merge_pr_or_observe_auto_merge"].assert_called_once()

    def test_a_limit_used_up_before_ship_begins_is_waited_out_too(self):
        refused = collab.CommandError("gh pr view failed (1): HTTP 403: API rate limit exceeded for user ID 1.")
        calls = self.run_ship(rollups=[self.policy_rows("SUCCESS")], refused_first=refused, timeout_seconds=30)
        self.assertEqual(calls["elapsed"], collab.LIMIT_WAIT_SECONDS)
        calls["merge_pr_or_observe_auto_merge"].assert_called_once()
        self.run_ship(rollups=[self.policy_rows("SUCCESS")],
                      refused_first=collab.CommandError("HTTP 401: Bad credentials"),
                      expected_error="Bad credentials")

    def test_any_other_refusal_still_stops_ship_at_once(self):
        waiting = self.gate_at_work("rust-warnings", "SUCCESS")
        calls = self.run_ship(rollups=[waiting, collab.CommandError("HTTP 404: Not Found")],
                              expected_error="HTTP 404")
        self.assertEqual(calls["elapsed"], 20)
        # Nor is a limit waited for past the longest `ship` watches anything.
        refused = collab.CommandError("You have exceeded a secondary rate limit")
        with mock.patch.object(collab, "SHIP_WATCH_LIMIT_SECONDS", 700):
            calls = self.run_ship(rollups=[waiting] + [refused] * 9, timeout_seconds=30,
                                  expected_error="secondary rate limit")
        self.assertEqual(calls["elapsed"], 20 + 2 * collab.LIMIT_WAIT_SECONDS)

    def test_a_check_nobody_started_still_uses_up_the_budget(self):
        absent = [row for row in self.policy_rows("SUCCESS") if row["name"] != "cargo-test"]
        calls = self.run_ship(rollups=[absent] * 4, timeout_seconds=30,
                              expected_error=r"timed out waiting for required checks \(cargo-test\)")
        self.assertEqual(calls["elapsed"], 40)

    def test_a_check_that_is_queued_for_ever_is_not_watched_for_ever(self):
        waiting = self.gate_at_work("rust-warnings", "SUCCESS")
        with mock.patch.object(collab, "SHIP_WATCH_LIMIT_SECONDS", 90):
            calls = self.run_ship(rollups=[waiting] * 7, timeout_seconds=30,
                                  expected_error="timed out waiting for required checks")
        self.assertEqual(calls["elapsed"], 100)

    def test_observation_timeout_does_not_dispatch_a_retry(self):
        calls = self.run_ship(rollups=[self.policy_rows()] * 2, timeout_seconds=10,
            expected_error="timed out")
        calls["rerun_required_check"].assert_not_called()
        self.assertEqual(calls["elapsed"], 20)


class BranchTests(unittest.TestCase):
    def test_launcher_and_push_guard_branch_formats_stay_in_sync(self):
        self.assertEqual(collab.BRANCH_RE.pattern, push_guard.BRANCH_RE.pattern)

    def test_fleet_branch_is_accepted(self):
        value = "agent/render-win-02/codex-47/government-cleanup-20260723T210500Z-a31f"
        self.assertIsNotNone(collab.BRANCH_RE.fullmatch(value))

    def test_ambiguous_legacy_branch_is_rejected(self):
        self.assertIsNone(collab.BRANCH_RE.fullmatch("agent/government-cleanup"))

    def test_data_branches_cover_the_push_guard_ledger(self):
        ledger = push_guard.LEDGER_REF.removeprefix("refs/heads/")
        self.assertIn(ledger, collab.DATA_BRANCHES)
        self.assertIsNone(collab.BRANCH_RE.fullmatch(ledger))

    def test_remote_heads_are_parsed_without_symbolic_refs(self):
        raw = (
            "abc123\trefs/heads/main\n"
            "def456\trefs/heads/agent/render-win-02/codex-47/task-20260723T210500Z-a31f\n"
            "999999\trefs/tags/v1\n"
        )
        self.assertEqual(
            collab.parse_remote_heads(raw),
            {
                "main": "abc123",
                "agent/render-win-02/codex-47/task-20260723T210500Z-a31f": "def456",
            },
        )

    def test_shared_push_guard_installs_and_audits_current(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            subprocess.run(("git", "init", str(root)), check=True, capture_output=True)
            tools = root / "tools"
            tools.mkdir()
            source = tools / "civvis_push_guard.py"
            source.write_text(
                f"#!/usr/bin/env python3\n# {collab.PUSH_GUARD_MARKER}\n",
                encoding="utf-8",
            )
            target = collab.install_push_guard(root)
            self.assertEqual(target.read_bytes(), source.read_bytes())
            self.assertIsNone(collab.push_guard_error(root))
            if os.name != "nt":
                self.assertTrue(os.access(target, os.X_OK))

    def test_installer_preserves_an_unmanaged_hook(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            subprocess.run(("git", "init", str(root)), check=True, capture_output=True)
            tools = root / "tools"
            tools.mkdir()
            (tools / "civvis_push_guard.py").write_text(
                f"# {collab.PUSH_GUARD_MARKER}\n", encoding="utf-8"
            )
            target = collab.common_git_dir(root) / "hooks" / "pre-push"
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_text("#!/bin/sh\nexit 0\n", encoding="utf-8")
            with self.assertRaises(collab.CommandError):
                collab.install_push_guard(root)
            self.assertEqual(target.read_text(encoding="utf-8"), "#!/bin/sh\nexit 0\n")

    def test_simultaneous_installers_leave_one_complete_guard(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            subprocess.run(("git", "init", str(root)), check=True, capture_output=True)
            tools = root / "tools"
            tools.mkdir()
            source = tools / "civvis_push_guard.py"
            source.write_text(
                f"#!/usr/bin/env python3\n# {collab.PUSH_GUARD_MARKER}\n",
                encoding="utf-8",
            )
            with concurrent.futures.ThreadPoolExecutor(max_workers=8) as pool:
                targets = list(pool.map(lambda _: collab.install_push_guard(root), range(24)))
            self.assertEqual(len(set(targets)), 1)
            self.assertEqual(targets[0].read_bytes(), source.read_bytes())
            self.assertEqual(list(targets[0].parent.glob(".pre-push.civvis-*")), [])


class FreshnessTests(unittest.TestCase):
    def test_paused_registry_claim_stops_before_worktree_but_validation_can_start(self):
        machine, agent = "mbp-m4-max-128-1", "antigravity-dominate"
        draft = pr(f"agent/{machine}/{agent}/prior", "", number=11604)
        args = ["start", "trial", "--machine", machine, "--agent", agent, "--dry-run", "--path"]
        with mock.patch.object(collab, "repo_root", return_value=Path("/repo")), \
                mock.patch.object(collab.shutil, "which", return_value="gh"), \
                mock.patch.object(collab, "require_sign_in"), \
                mock.patch.object(collab, "git", return_value=machine) as git, \
                mock.patch.object(collab, "existing_pr_claims", return_value=[draft]), \
                contextlib.redirect_stderr(io.StringIO()) as errors, \
                contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(collab.main(args + [collab.REGISTRY_PATH]), 2)
            self.assertIn("#11604", errors.getvalue())
            self.assertEqual(collab.main(args + ["docs/gene_screens/fires/test.json"]), 0)
            draft["isDraft"] = False
            self.assertEqual(collab.main(args + [collab.REGISTRY_PATH]), 0)
            self.assertFalse(any("worktree" in call.args for call in git.call_args_list))

    def test_start_identifies_a_sync_failure_only_before_creating_the_worktree(self):
        with tempfile.TemporaryDirectory() as directory, \
                mock.patch.object(collab, "repo_root", return_value=Path(directory)), \
                mock.patch.object(collab.shutil, "which", return_value="gh"), \
                mock.patch.object(collab, "run", return_value=subprocess.CompletedProcess((), 0, "", "")), \
                mock.patch.object(collab, "git", return_value="machine") as git, \
                mock.patch.object(collab, "existing_pr_claims", return_value=[]), \
                mock.patch.object(collab, "configure_clone"), \
                mock.patch.object(collab, "impersonal_identity", return_value=False), \
                mock.patch.object(collab, "install_push_guard"), \
                mock.patch.object(collab, "install_managed_services"), \
                mock.patch.object(collab, "refresh_repository") as refresh, \
                mock.patch.object(collab, "mend_cut_history") as mend, \
                mock.patch.object(sys, "stderr"):
            args = ["start", "publish-continuous-batch", "--machine", "machine",
                    "--agent", "publisher", "--parent", directory, "--path", "report.json"]
            refresh.return_value = {"fetch_error": "cannot lock ref"}
            self.assertEqual(collab.main(args), collab.StartSyncError.exit_code)
            self.assertFalse(any("worktree" in call.args for call in git.call_args_list))
            # A clone that could not be synchronized is not mended either:
            # which commits are `main`'s is what the fetch says.
            mend.assert_not_called()
            refresh.return_value = {}
            git.side_effect = ["machine", collab.CommandError("cannot lock ref")]
            self.assertEqual(collab.main(args), 2)
            self.assertEqual(git.call_args.args[1:3], ("worktree", "add"))
            # Mended once, in the clone, before the worktree is made from it.
            mend.assert_called_once_with(Path(directory))

    def git(self, repo, *args):
        return subprocess.run(
            ("git", "-C", str(repo), *args),
            check=True,
            capture_output=True,
            text=True,
        ).stdout.strip()

    def committed_repo(self, root):
        self.git(root.parent, "init", "--initial-branch=main", str(root))
        self.git(root, "config", "user.email", "freshness@example.invalid")
        self.git(root, "config", "user.name", "Freshness Test")
        Path(root, "tracked.txt").write_text("one\n", encoding="utf-8")
        self.git(root, "add", "tracked.txt")
        self.git(root, "commit", "-m", "one")

    @mock.patch.dict(os.environ, GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_COUNT="0")
    def test_fetch_options_require_blobless_origin_and_respect_configured_thresholds(self):
        with tempfile.TemporaryDirectory() as temporary:
            repo = Path(temporary)
            self.git(repo, "init", "--quiet")
            options = collab.partial_clone_fetch_options
            self.assertEqual(options(repo), ())
            self.git(repo, "config", "remote.origin.partialclonefilter", "blob:none")
            self.assertEqual(options(repo), ())
            self.git(repo, "config", "remote.origin.promisor", "false")
            self.assertEqual(options(repo), ())
            self.git(repo, "config", "remote.origin.promisor", "yes")
            self.git(repo, "config", "remote.origin.partialclonefilter", "blob:limit=64k")
            self.assertEqual(options(repo), ())
            self.git(repo, "config", "remote.origin.partialclonefilter", "blob:none")
            self.assertEqual(options(repo), ("-c", "core.bigFileThreshold=1m"))
            with mock.patch.dict(os.environ, GIT_CONFIG_COUNT="1",
                                 GIT_CONFIG_KEY_0="core.bigFileThreshold", GIT_CONFIG_VALUE_0="4m"):
                self.assertEqual(options(repo), ())
            self.git(repo, "config", "core.bigFileThreshold", "2m")
            self.assertEqual(options(repo), ())

    @mock.patch.dict(os.environ, GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_COUNT="0")
    def test_blobless_refresh_limits_only_its_fetch_and_advances_main(self):
        with tempfile.TemporaryDirectory() as temporary:
            base = Path(temporary).resolve()
            remote, clone = base / "remote.git", base / "blobless"
            seed, _ = self.guarded_clone(base, "v1")
            self.git(remote, "config", "uploadpack.allowFilter", "true")
            self.git(base, "clone", "--filter=blob:none", remote.as_uri(), str(clone))
            self.publish_guard(seed, "v2")
            new_head = self.git(seed, "rev-parse", "HEAD")
            with mock.patch.object(collab, "git", wraps=collab.git) as spy:
                report = collab.refresh_repository(clone)
            self.assertEqual(report["origin_main"], new_head)
            self.assertEqual(self.git(clone, "rev-parse", "HEAD"), new_head)
            self.assertEqual([call.args[1:] for call in spy.call_args_list
                              if "core.bigFileThreshold=1m" in call.args],
                             [("-c", "core.bigFileThreshold=1m", *collab.SYNC_FETCH_OPTIONS,
                               "fetch", "--prune", "origin")])
            self.assertEqual(collab.partial_clone_fetch_options(clone), ("-c", "core.bigFileThreshold=1m"))

    def ledger_commit(self, seed, branch, log: bytes, summary: str = "{}\n"):
        """An orphan `branch` in `seed` holding one run: a summary and a log."""
        self.git(seed, "checkout", "-q", "--orphan", branch)
        self.git(seed, "rm", "-rq", "--cached", ".")
        run = Path(seed, "runs", "civvis-1")
        run.mkdir(parents=True, exist_ok=True)
        (run / "summary.json").write_text(summary, encoding="utf-8")
        (run / "events.jsonl.gz").write_bytes(log)
        (Path(seed) / "results.jsonl").write_text(summary + "{}\n", encoding="utf-8")
        self.git(seed, "add", "runs", "results.jsonl")
        self.git(seed, "commit", "-q", "-m", "ledger: civvis-1")
        tip = self.git(seed, "rev-parse", "HEAD")
        blob = self.git(seed, "rev-parse", "HEAD:runs/civvis-1/events.jsonl.gz")
        self.git(seed, "checkout", "-q", "-f", "main")
        return tip, blob

    def missing(self, repo, rev):
        listing = self.git(repo, "rev-list", "--objects", "--missing=print", rev)
        return {line[1:].split()[0] for line in listing.splitlines() if line.startswith("?")}

    @mock.patch.dict(os.environ, GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_COUNT="0")
    def test_a_refresh_follows_a_ledger_whose_logs_were_rewritten_without_fetching_them(self):
        with tempfile.TemporaryDirectory() as temporary:
            base = Path(temporary).resolve()
            remote = base / "remote.git"
            seed, clone = self.guarded_clone(base, "v1")
            self.git(remote, "config", "uploadpack.allowFilter", "true")
            self.git(remote, "config", "uploadpack.allowAnySHA1InWant", "true")
            old_tip, old_log = self.ledger_commit(seed, "ledger", os.urandom(4000))
            self.git(seed, "push", "-q", "origin", "ledger")
            # The clone holds the ledger whole, as a fetch of everything brings it.
            self.git(clone, "fetch", "-q", "origin")
            self.assertEqual(self.git(clone, "rev-parse", "refs/remotes/origin/ledger"), old_tip)
            self.assertEqual(self.missing(clone, old_tip), set())
            # The branch is replaced: the same run, its log written again, on a
            # history that shares nothing with the old one.
            new_tip, new_log = self.ledger_commit(seed, "rewritten", os.urandom(4000), '{"written": "again"}\n')
            self.git(seed, "push", "-q", "--force", "origin", "rewritten:ledger")
            self.publish_guard(seed, "v2")

            report = collab.refresh_repository(clone)

            self.assertEqual(report["origin_main"], self.git(seed, "rev-parse", "main"))
            self.assertEqual(self.git(clone, "rev-parse", "refs/remotes/origin/ledger"), new_tip)
            # The rewritten log stayed behind; the old one is still here. The
            # run's summary, written again too, came: it is not a log.
            self.assertEqual(self.missing(clone, new_tip), {new_log})
            self.assertEqual(collab.ledger_small_files_missing(clone, "refs/remotes/origin/ledger"), [])
            self.assertEqual(self.git(clone, "cat-file", "-t", old_log), "blob")
            # ...and is read on demand, through the ledger's own remote.
            self.assertEqual(self.git(clone, "cat-file", "-s", new_log), "4000")
            name = "origin" + collab.LEDGER_REMOTE_SUFFIX
            self.assertEqual(self.git(clone, "config", "--get", f"remote.{name}.skipFetchAll"), "true")
            self.assertEqual(self.git(clone, "config", "--get", f"remote.{name}.url"),
                             self.git(clone, "config", "--get", "remote.origin.url"))
            # `origin` itself is not filtered: main still comes whole.
            listing = self.git(clone, "config", "--list", "--local")
            self.assertNotIn("remote.origin.promisor", listing)
            self.assertNotIn("remote.origin.partialclonefilter", listing)
            self.assertIn("remote.origin.fetch=^refs/heads/ledger", listing)
            self.assertEqual(self.missing(clone, "refs/remotes/origin/main"), set())
            # A plain fetch from a legacy job must be safe after the next rewrite.
            next_tip, _ = self.ledger_commit(seed, "third", os.urandom(4000))
            self.git(seed, "push", "-q", "--force", "origin", "third:ledger")
            self.git(clone, "fetch", "--prune", "origin")
            self.assertEqual(self.git(clone, "rev-parse", "origin/ledger"), new_tip)
            # The filtered refresh advances the ledger without adding another rule.
            collab.refresh_repository(clone)
            self.assertEqual(self.git(clone, "rev-parse", "origin/ledger"), next_tip)
            self.assertEqual(self.git(clone, "config", "--list", "--local"), listing)

    def test_failed_filtered_fetch_never_falls_back_to_downloading_the_ledger(self):
        import civvis_worktree_audit

        with tempfile.TemporaryDirectory() as temporary:
            seed, clone = self.guarded_clone(Path(temporary), "v1")
            _, log = self.ledger_commit(seed, "ledger", os.urandom(4000))
            self.git(seed, "push", "-q", "origin", "ledger")
            self.publish_guard(seed, "v2")
            self.git(seed, "push", "-q", "origin", "main:refs/heads/agent/other")
            with mock.patch.object(collab, "fetch_ledger_without_logs", return_value=False):
                result = collab.refresh_repository(clone)
                self.assertEqual(result["origin_main"], self.git(seed, "rev-parse", "main"))
                self.assertEqual(self.git(clone, "rev-parse", "origin/agent/other"), result["origin_main"])
                self.assertTrue(civvis_worktree_audit.fetch(str(clone)))
            self.assertNotIn("origin/ledger", self.git(clone, "branch", "-r"))
            self.assertNotEqual(subprocess.run(
                ["git", "-C", str(clone), "cat-file", "-e", log], capture_output=True,
                env={**os.environ, "GIT_NO_LAZY_FETCH": "1"}).returncode, 0)

    def test_a_single_branch_checkout_keeps_its_refspec(self):
        with tempfile.TemporaryDirectory() as temporary:
            seed, clone = self.guarded_clone(Path(temporary), "v1")
            spec = "+refs/heads/main:refs/remotes/origin/main"
            self.git(clone, "config", "remote.origin.fetch", spec)
            self.git(seed, "push", "-q", "origin", "main:refs/heads/agent/other")
            with mock.patch.object(collab, "fetch_ledger_without_logs", return_value=True):
                self.assertIn("origin_main", collab.refresh_repository(clone))
            self.assertEqual(self.git(clone, "config", "--get-all", "remote.origin.fetch"), spec)
            self.assertNotIn("agent/other", self.git(clone, "branch", "-r"))

    @mock.patch.dict(os.environ, GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_COUNT="0")
    def test_a_remote_with_no_ledger_is_left_with_no_ledger_remote(self):
        with tempfile.TemporaryDirectory() as temporary:
            base = Path(temporary).resolve()
            _, clone = self.guarded_clone(base, "v1")
            def remotes():
                return [line for line in self.git(clone, "config", "--list", "--local").splitlines()
                        if line.startswith("remote.")]

            before = remotes()
            self.assertFalse(collab.fetch_ledger_without_logs(clone))
            self.assertEqual(remotes(), before)
            collab.refresh_repository(clone)
            self.assertEqual(remotes(), before)

    @mock.patch.dict(os.environ, GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_COUNT="0")
    def test_a_clone_that_never_held_the_ledger_reads_its_small_files_on_demand(self):
        with tempfile.TemporaryDirectory() as temporary:
            base = Path(temporary).resolve()
            remote = base / "remote.git"
            seed, clone = self.guarded_clone(base, "v1")
            self.git(remote, "config", "uploadpack.allowFilter", "true")
            self.git(remote, "config", "uploadpack.allowAnySHA1InWant", "true")
            tip, log = self.ledger_commit(seed, "ledger", os.urandom(4000), '{"a": "summary"}\n')
            summary = self.git(seed, "rev-parse", f"{tip}:runs/civvis-1/summary.json")
            self.git(seed, "push", "-q", "origin", "ledger")
            # More missing than the limit: only the results table comes.
            with mock.patch.object(collab, "LEDGER_TOP_UP_LIMIT", 0):
                self.assertTrue(collab.fetch_ledger_without_logs(clone))
            self.assertEqual(self.missing(clone, tip), {log, summary})
            self.assertEqual(collab.ledger_small_files_missing(clone, "refs/remotes/origin/ledger"), [summary])
            # What the clone holds is listed once and the difference taken,
            # not asked a name at a time (2026-12-22: git looked through
            # 1,829 packs again after each of 2,333 misses, 9.5 s a scan).
            asked = []
            real = collab.subprocess.run

            def listening(argv, *args, **kwargs):
                asked.append(tuple(argv))
                return real(argv, *args, **kwargs)

            with mock.patch.object(collab.subprocess, "run", listening):
                self.assertEqual(collab.ledger_small_files_missing(clone, "refs/remotes/origin/ledger"), [summary])
            listings = [argv for argv in asked if "cat-file" in argv]
            self.assertEqual(len(listings), 1)
            self.assertIn("--batch-all-objects", listings[0])

            # A listing that fails calls nothing missing.
            def failing(argv, *args, **kwargs):
                done = real(argv, *args, **kwargs)
                if "cat-file" in argv:
                    done.returncode = 1
                return done

            with mock.patch.object(collab.subprocess, "run", failing):
                self.assertEqual(collab.ledger_small_files_missing(clone, "refs/remotes/origin/ledger"), [])
            # Within it: the summary comes, the log never does.
            self.assertTrue(collab.fetch_ledger_without_logs(clone))
            self.assertEqual(self.missing(clone, tip), {log})

    def test_the_ledger_remote_is_the_one_the_ladder_fetches_through(self):
        ladder = Path(collab.__file__).with_name("civ6_ladder.py").read_text(encoding="utf-8")
        self.assertIn(f'LEDGER_PROMISOR_SUFFIX = "{collab.LEDGER_REMOTE_SUFFIX}"', ladder)
        sync = Path(collab.__file__).with_name("civvis_sync.sh").read_text(encoding="utf-8")
        self.assertIn(f"remote.origin{collab.LEDGER_REMOTE_SUFFIX}.url", sync)
        self.assertIn(f"--filter=blob:none origin{collab.LEDGER_REMOTE_SUFFIX}", sync)
        self.assertIn("remote.origin.fetch=^refs/heads/ledger' fetch -q --prune origin", sync)
        self.assertLess(sync.index(f"--filter=blob:none origin{collab.LEDGER_REMOTE_SUFFIX}"),
                        sync.index("fetch -q --prune origin"))

    def test_refresh_updates_main_without_changing_a_development_worktree(self):
        with tempfile.TemporaryDirectory() as temporary:
            base = Path(temporary)
            remote = base / "remote.git"
            seed = base / "seed"
            clone = base / "clone"
            task = base / "task"
            self.git(base, "init", "--bare", str(remote))
            self.committed_repo(seed)
            self.git(seed, "remote", "add", "origin", str(remote))
            self.git(seed, "push", "-u", "origin", "main")
            # A bare repository created before the first push still points HEAD
            # at master. Set it explicitly so clone checks out main.
            self.git(remote, "symbolic-ref", "HEAD", "refs/heads/main")
            self.git(base, "clone", str(remote), str(clone))
            self.git(clone, "config", "user.email", "freshness@example.invalid")
            self.git(clone, "config", "user.name", "Freshness Test")
            self.git(clone, "worktree", "add", "-b", "local-task", str(task))
            Path(task, "tracked.txt").write_text("local dirty work\n", encoding="utf-8")
            task_head = self.git(task, "rev-parse", "HEAD")

            Path(seed, "upstream.txt").write_text("two\n", encoding="utf-8")
            self.git(seed, "add", "upstream.txt")
            self.git(seed, "commit", "-m", "two")
            upstream_head = self.git(seed, "rev-parse", "HEAD")
            self.git(seed, "push", "origin", "main")

            report = collab.refresh_repository(clone)

            self.assertEqual(report["origin_main"], upstream_head)
            self.assertEqual(
                report["main_update"]["mode"],
                "fast-forward",
            )
            self.assertEqual(self.git(clone, "rev-parse", "HEAD"), upstream_head)
            self.assertTrue(Path(clone, "upstream.txt").is_file())
            self.assertEqual(self.git(task, "rev-parse", "HEAD"), task_head)
            self.assertEqual(
                Path(task, "tracked.txt").read_text(encoding="utf-8"),
                "local dirty work\n",
            )
            self.assertFalse(Path(task, "upstream.txt").exists())
            rows = {row["branch"]: row for row in report["worktrees"]}
            self.assertEqual(rows["main"]["behind"], 0)
            self.assertFalse(rows["main"]["dirty"])
            self.assertTrue(rows["local-task"]["dirty"])
            self.assertEqual(rows["local-task"]["behind"], 1)

    def test_a_background_status_check_leaves_the_index_to_its_writer(self):
        with tempfile.TemporaryDirectory() as temporary:
            repo = Path(temporary).resolve() / "repo"
            self.committed_repo(repo)
            head = self.git(repo, "rev-parse", "HEAD")
            index = repo / ".git" / "index"
            before = index.read_bytes()
            # Same contents, different timestamp. An ordinary status refreshes
            # the index under index.lock, which a concurrent commit also needs.
            tracked = repo / "tracked.txt"
            earlier = tracked.stat().st_mtime - 60
            os.utime(tracked, (earlier, earlier))

            def dirty():
                row, = collab.worktree_freshness(repo, head)
                return row["dirty"]

            self.assertFalse(dirty())
            self.assertEqual(index.read_bytes(), before)
            new = repo / "new.txt"
            new.write_text("untracked\n", encoding="utf-8")
            self.assertTrue(dirty())
            self.git(repo, "add", new.name)
            staged = index.read_bytes()
            self.assertTrue(dirty())
            self.assertEqual(index.read_bytes(), staged)

    def test_every_worktree_is_read_with_one_walk_of_the_history(self):
        """Three questions for each of 97 worktrees held the refresh's lock
        for 57 seconds (2026-12-24)."""
        with tempfile.TemporaryDirectory() as temporary:
            base = Path(temporary).resolve()
            repo = base / "repo"
            self.committed_repo(repo)
            first = self.git(repo, "rev-parse", "HEAD")
            trees = {}
            for name, start in (("behind", first), ("level", "main"), ("ahead", "main")):
                if name == "level":
                    Path(repo, "tracked.txt").write_text("two\n", encoding="utf-8")
                    self.git(repo, "commit", "-am", "two")
                trees[name] = base / name
                self.git(repo, "worktree", "add", "-q", "-b", name, str(trees[name]), start)
            Path(trees["ahead"], "more.txt").write_text("x\n", encoding="utf-8")
            self.git(trees["ahead"], "add", "more.txt")
            self.git(trees["ahead"], "commit", "-m", "mine")
            Path(trees["level"], "tracked.txt").write_text("dirty\n", encoding="utf-8")
            self.git(repo, "worktree", "add", "-q", "--detach", str(base / "loose"), first)
            self.git(repo, "worktree", "add", "-q", "-b", "gone", str(base / "gone"), first)
            shutil.rmtree(base / "gone")
            origin_main = self.git(repo, "rev-parse", "main")

            asked, real = [], collab.run

            def counting(command, *args, **kwargs):
                asked.append([str(word) for word in command])
                return real(command, *args, **kwargs)

            with mock.patch.object(collab, "run", side_effect=counting):
                rows = collab.worktree_freshness(repo, origin_main)

            # In git's own order, whichever status came back first.
            self.assertEqual([row["path"] for row in rows],
                             [row["worktree"] for row in collab.parse_worktrees(
                                 self.git(repo, "worktree", "list", "--porcelain"))])
            said = {Path(row["path"]).name: (row["branch"], row.get("ahead"), row.get("behind"),
                                             row.get("dirty"), row.get("prunable", False)) for row in rows}
            self.assertEqual(said, {
                "repo": ("main", 0, 0, False, False),
                "behind": ("behind", 0, 1, False, False),
                "level": ("level", 0, 0, True, False),
                "ahead": ("ahead", 1, 0, False, False),
                "loose": ("detached", 0, 1, False, False),
                "gone": ("gone", None, None, None, True),
            })
            self.assertEqual({Path(row["path"]).name: row["head"] for row in rows if "head" in row},
                             {name: self.git(base / name, "rev-parse", "HEAD")
                              for name in ("repo", "behind", "level", "ahead", "loose")})
            statuses = [command for command in asked if "status" in command]
            self.assertEqual(len(statuses), 5)
            for command in statuses:
                self.assertIn("--no-optional-locks", command)
                self.assertIn("core.preloadIndex=false", command)
                self.assertIn("index.threads=1", command)
            # The detached worktree shares the walk with the rest.
            self.assertEqual(sum("rev-list" in command for command in asked), 0)
            self.assertEqual(sum("rev-parse" in command for command in asked), 0)
            self.assertEqual(sum("for-each-ref" in command for command in asked), 1)

            # Starting from a dirty feature tree still inspects that tree and
            # main. Other checkouts keep their distances without a file scan.
            asked.clear()
            with mock.patch.object(collab, "run", side_effect=counting):
                start = collab.worktree_freshness(trees["level"], origin_main, check_other_changes=False)
            self.assertEqual(sum("status" in command for command in asked), 2)
            expected = [row.copy() for row in rows]
            for row in expected:
                if row["branch"] not in ("main", "level"):
                    row.pop("dirty", None)
            self.assertEqual(start, expected)
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                collab.print_refresh_report({"worktrees": start})
            self.assertIn("behind: ahead 0, behind 1, files not checked", out.getvalue())
            self.assertIn("level: ahead 0, behind 0, dirty", out.getvalue())

            # A git that does not know the field: each is walked, same answer.
            with mock.patch.object(collab, "worktree_distances", return_value={}):
                self.assertEqual(collab.worktree_freshness(repo, origin_main), rows)
            old_git = subprocess.CompletedProcess([], 128, "", "fatal: unknown field name: ahead-behind")
            with mock.patch.object(collab, "run", return_value=old_git):
                self.assertEqual(collab.worktree_distances(repo, origin_main, [first]), {})

    def test_distances_use_the_listed_tips_when_branches_move(self):
        with tempfile.TemporaryDirectory() as temporary:
            base = Path(temporary).resolve()
            repo = base / "repo"
            self.committed_repo(repo)
            root = self.git(repo, "rev-parse", "HEAD")
            self.git(repo, "commit", "--allow-empty", "-m", "main only")
            pinned = self.git(repo, "rev-parse", "HEAD")
            self.git(repo, "update-ref", "refs/remotes/origin/main", pinned)
            self.git(repo, "worktree", "add", "-q", "--detach", str(base / "other"), root)
            for i in range(2):
                self.git(base / "other", "commit", "--allow-empty", "-m", f"other {i}")
            tip = self.git(base / "other", "rev-parse", "HEAD")
            self.git(repo, "commit", "--allow-empty", "-m", "local only")
            now = self.git(repo, "rev-parse", "HEAD")
            # Local main moved. The pinned remote still identifies the right row.
            heads = [now, root, tip, tip, pinned]
            self.assertEqual(collab.worktree_distances(repo, pinned, heads), {
                now: (1, 0), root: (0, 1), tip: (2, 1), pinned: (0, 0),
            })
            self.git(repo, "update-ref", "refs/remotes/origin/main", now)
            self.assertEqual(collab.worktree_distances(repo, pinned, heads), {})
            rows = collab.worktree_freshness(repo, pinned)
            self.assertEqual({r["head"]: (r["ahead"], r["behind"]) for r in rows},
                             {now: (1, 0), tip: (2, 1)})

    def test_distances_batch_distinct_commits_and_keep_valid_batches(self):
        main = "f" * 40
        heads = [f"{n:040x}" for n in range(513)]
        seen = []

        def query(repo, command, *args, check):
            self.assertEqual(command, "for-each-ref")
            self.assertFalse(check)
            fields = next(arg for arg in args if arg.startswith("--format=")).split()[1:]
            self.assertLessEqual(len(fields), 256)
            tips = [field.removeprefix("%(ahead-behind:").removesuffix(")") for field in fields]
            seen.extend(tips)
            if heads[300] in tips:
                return ""
            return main + "".join(f" 1 {int(tip, 16)}" for tip in tips)

        with mock.patch.object(collab, "git", side_effect=query):
            result = collab.worktree_distances(Path("."), main, reversed(heads + heads))
        self.assertEqual(seen, heads)
        self.assertEqual(result, {tip: (n, 1) for n, tip in enumerate(heads) if not 256 <= n < 512})

    def test_distances_reject_an_incomplete_or_misidentified_batch(self):
        pinned, other = "a" * 40, "b" * 40
        for line in (pinned + " 0 0", other + " 0 0 0 1", pinned + " 0 0 0 ?"):
            with mock.patch.object(collab, "git", return_value=line):
                self.assertEqual(collab.worktree_distances(Path("."), pinned, [pinned, other]), {})

    def test_refresh_preserves_divergent_main_before_forcing_remote_head(self):
        with tempfile.TemporaryDirectory() as temporary:
            base = Path(temporary)
            remote = base / "remote.git"
            seed = base / "seed"
            clone = base / "clone"
            self.git(base, "init", "--bare", str(remote))
            self.committed_repo(seed)
            self.git(seed, "remote", "add", "origin", str(remote))
            self.git(seed, "push", "-u", "origin", "main")
            self.git(remote, "symbolic-ref", "HEAD", "refs/heads/main")
            self.git(base, "clone", str(remote), str(clone))
            self.git(clone, "config", "user.email", "freshness@example.invalid")
            self.git(clone, "config", "user.name", "Freshness Test")

            Path(clone, "local.txt").write_text("preserve me\n", encoding="utf-8")
            self.git(clone, "add", "local.txt")
            self.git(clone, "commit", "-m", "local main commit")
            local_head = self.git(clone, "rev-parse", "HEAD")

            Path(seed, "upstream.txt").write_text("remote head\n", encoding="utf-8")
            self.git(seed, "add", "upstream.txt")
            self.git(seed, "commit", "-m", "remote main commit")
            upstream_head = self.git(seed, "rev-parse", "HEAD")
            self.git(seed, "push", "origin", "main")

            report = collab.refresh_repository(clone)

            update = report["main_update"]
            self.assertEqual(update["mode"], "forced")
            self.assertEqual(update["before"], local_head)
            self.assertEqual(update["after"], upstream_head)
            self.assertEqual(self.git(clone, "rev-parse", "HEAD"), upstream_head)
            self.assertEqual(
                self.git(clone, "rev-parse", update["recovery_ref"]),
                local_head,
            )
            self.assertFalse(Path(clone, "local.txt").exists())
            self.assertTrue(Path(clone, "upstream.txt").is_file())

    def half_updated_main(self, base):
        """A main checkout whose update was killed after some of the files were written."""
        root = base / "repo"
        self.committed_repo(root)
        for name, text in (("gone.txt", "old\n"), ("same.txt", "same\n")):
            Path(root, name).write_text(text, encoding="utf-8")
        self.git(root, "add", "--all")
        self.git(root, "commit", "-m", "before")
        before = self.git(root, "rev-parse", "HEAD")
        Path(root, "tracked.txt").write_text("two\n", encoding="utf-8")
        Path(root, "gone.txt").unlink()
        Path(root, "new.txt").write_text("new\n", encoding="utf-8")
        self.git(root, "add", "--all")
        self.git(root, "commit", "-m", "half way")
        Path(root, "new.txt").unlink()
        Path(root, "tracked.txt").write_text("three\n", encoding="utf-8")
        self.git(root, "commit", "-a", "-m", "after")
        after = self.git(root, "rev-parse", "HEAD")
        self.git(root, "reset", "--hard", before)
        Path(root, "tracked.txt").write_text("two\n", encoding="utf-8")
        Path(root, "gone.txt").unlink()
        Path(root, "new.txt").write_text("new\n", encoding="utf-8")
        return root, before, after

    def a_day_later(self):
        later = time.time() + collab.INTERRUPTED_UPDATE_SECONDS + 60
        return mock.patch.object(collab.time, "time", return_value=later)

    def test_an_update_that_was_killed_half_way_is_finished_a_day_later(self):
        with tempfile.TemporaryDirectory() as temporary:
            root, before, after = self.half_updated_main(Path(temporary))
            lock = root / ".git" / "index.lock"
            lock.touch()
            # The same day it could be somebody at work.
            with self.assertRaises(collab.CommandError):
                collab.force_update_main_worktree(root, after)
            self.assertTrue(lock.exists())
            with self.a_day_later(), mock.patch.object(collab, "pack_is_closed", return_value=True):
                done = collab.force_update_main_worktree(root, after)
            self.assertEqual((done["before"], done["after"], done["mode"]), (before, after, "fast-forward"))
            self.assertEqual(self.git(root, "status", "--porcelain"), "")
            self.assertEqual(Path(root, "tracked.txt").read_text(encoding="utf-8"), "three\n")
            self.assertFalse(Path(root, "new.txt").exists() or Path(root, "gone.txt").exists())
            # What was there is kept, whole.
            self.assertEqual(self.git(root, "show", done["recovery_ref"] + ":tracked.txt"), "two")
            self.assertEqual(self.git(root, "ls-tree", "--name-only", done["recovery_ref"]).split(),
                             ["new.txt", "same.txt", "tracked.txt"])

    def test_an_update_that_cannot_be_saved_is_left_to_try_again(self):
        with tempfile.TemporaryDirectory() as temporary:
            root, before, after = self.half_updated_main(Path(temporary))
            found = self.git(root, "status", "--porcelain")
            asked = collab.git

            def refuse(repo, *args, check=True):
                if args[0] == "commit-tree":
                    raise collab.CommandError("no name to commit under")
                return asked(repo, *args, check=check)

            with self.a_day_later():
                with mock.patch.object(collab, "git", side_effect=refuse), \
                        self.assertRaisesRegex(collab.CommandError, "no name"):
                    collab.force_update_main_worktree(root, after)
                self.assertEqual(self.git(root, "status", "--porcelain"), found)
                self.assertEqual(collab.force_update_main_worktree(root, after)["after"], after)

    def test_anything_main_never_had_keeps_the_checkout_as_it_is(self):
        def edited(root):
            Path(root, "tracked.txt").write_text("somebody's work\n", encoding="utf-8")

        def added(root):
            Path(root, "note.txt").write_text("somebody's note\n", encoding="utf-8")

        def staged(root):
            self.git(root, "add", "tracked.txt")

        def only_deleted(root):
            self.git(root, "checkout", "--", "tracked.txt")
            Path(root, "new.txt").unlink()

        for change in (edited, added, staged, only_deleted):
            with self.subTest(change=change.__name__), tempfile.TemporaryDirectory() as temporary:
                root, before, after = self.half_updated_main(Path(temporary))
                change(root)
                found = self.git(root, "status", "--porcelain")
                with self.a_day_later(), self.assertRaises(collab.DirtyMainError):
                    collab.force_update_main_worktree(root, after)
                self.assertEqual(self.git(root, "status", "--porcelain"), found)
                self.assertEqual(self.git(root, "rev-parse", "HEAD"), before)

    def test_an_index_lock_goes_only_when_it_is_old_and_open_nowhere(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "repo"
            self.committed_repo(root)
            lock = root / ".git" / "index.lock"
            self.assertFalse(collab.clear_dead_index_lock(root))
            lock.touch()
            with mock.patch.object(collab, "pack_is_closed", return_value=True):
                self.assertFalse(collab.clear_dead_index_lock(root))
            with self.a_day_later():
                with mock.patch.object(collab, "pack_is_closed", return_value=False):
                    self.assertFalse(collab.clear_dead_index_lock(root))
                self.assertTrue(lock.exists())
                with mock.patch.object(collab, "pack_is_closed", return_value=True):
                    self.assertTrue(collab.clear_dead_index_lock(root))
            self.assertFalse(lock.exists())

    def test_refresh_refuses_to_overwrite_dirty_main(self):
        with tempfile.TemporaryDirectory() as temporary:
            base = Path(temporary)
            remote = base / "remote.git"
            seed = base / "seed"
            clone = base / "clone"
            self.git(base, "init", "--bare", str(remote))
            self.committed_repo(seed)
            self.git(seed, "remote", "add", "origin", str(remote))
            self.git(seed, "push", "-u", "origin", "main")
            self.git(remote, "symbolic-ref", "HEAD", "refs/heads/main")
            self.git(base, "clone", str(remote), str(clone))
            local_head = self.git(clone, "rev-parse", "HEAD")
            Path(clone, "tracked.txt").write_text("dirty local work\n", encoding="utf-8")

            Path(seed, "upstream.txt").write_text("remote head\n", encoding="utf-8")
            self.git(seed, "add", "upstream.txt")
            self.git(seed, "commit", "-m", "remote main commit")
            upstream_head = self.git(seed, "rev-parse", "HEAD")
            self.git(seed, "push", "origin", "main")

            report = collab.refresh_repository(clone)

            self.assertIn("dirty main management worktree", report["main_update_error"])
            # Named apart from every other failed update: `start` goes past this one only.
            self.assertEqual(report["main_dirty"], {"path": str(clone.resolve()), "files": 1})
            self.assertEqual(self.git(clone, "rev-parse", "HEAD"), local_head)
            self.assertEqual(
                Path(clone, "tracked.txt").read_text(encoding="utf-8"),
                "dirty local work\n",
            )
            [row] = report["worktrees"]
            self.assertTrue(row["dirty"])
            self.assertEqual(row["behind"], 1)
            self.assertIn(
                "last automatic main update failed",
                collab.freshness_state_error(clone, upstream_head),
            )

    def test_main_update_fails_closed_when_status_cannot_be_read(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "repo"
            self.committed_repo(root)
            head = self.git(root, "rev-parse", "HEAD")
            original_git = collab.git
            mutating_commands = []

            def fail_status(repo, *args, check=True):
                if args and args[0] in {"merge", "reset", "update-ref"}:
                    mutating_commands.append(args[0])
                if args[:3] == (
                    "status",
                    "--porcelain=v1",
                    "--untracked-files=all",
                ):
                    if check:
                        raise collab.CommandError("simulated status read failure")
                    return ""
                return original_git(repo, *args, check=check)

            with patch.object(collab, "git", side_effect=fail_status):
                with self.assertRaisesRegex(
                    collab.CommandError,
                    "simulated status read failure",
                ):
                    collab.force_update_main_worktree(root, head)

            self.assertEqual(mutating_commands, [])
            self.assertEqual(self.git(root, "rev-parse", "HEAD"), head)

    def test_only_a_refresh_somebody_asked_for_scans_other_worktrees(self):
        for scheduled in (True, False):
            with self.subTest(scheduled=scheduled), \
                    mock.patch.object(collab, "repo_root", return_value=Path("/repo")), \
                    mock.patch.object(collab, "refresh_repository", return_value={"skipped": "x"}) as refresh, \
                    contextlib.redirect_stdout(io.StringIO()):
                collab.refresh_command(collab.argparse.Namespace(repo=None, scheduled=scheduled, json=False))
            self.assertIs(refresh.call_args.kwargs["scheduled"], scheduled)
            self.assertIs(refresh.call_args.kwargs["check_other_changes"], not scheduled)

    def test_macos_service_runs_the_automatic_main_refresh_command(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "repo"
            self.committed_repo(root)
            worker = root / ".git" / "managed.py"
            payload = collab.plistlib.loads(collab.macos_freshness_plist(root, worker))
            # The error check must accept exactly what the plist writes, or
            # every `start` on the fleet reports the service as outdated
            # forever.
            self.assertEqual(payload["ProgramArguments"],
                             collab.macos_freshness_command(root, worker))

        command = payload["ProgramArguments"]
        self.assertEqual(command[:2], ["/bin/sh", "-c"])
        script = command[2]
        for expected in ("refresh", "--scheduled", "--repo",
                         collab.shlex.quote(str(worker))):
            self.assertIn(expected, script)
        self.assertEqual(payload["StartInterval"], collab.FRESHNESS_INTERVAL_SECONDS)
        # Not `Background`: on Apple silicon that band all but stops a job
        # under load, and a refresh that outlives StartInterval holds the
        # refresh lock every `start` needs (mbp-m5-max-128, 2026-10-04).
        self.assertEqual(payload["ProcessType"], "Interactive")
        # ⚠ Nothing in the plist may name a path inside the clone: launchd
        # resolves these BEFORE spawning, and a job that cannot spawn once the
        # clone is deleted can never run its own self-cleanup.
        for spawn_time_key in ("WorkingDirectory", "StandardOutPath",
                               "StandardErrorPath"):
            self.assertNotIn(spawn_time_key, payload)

    def macos_freshness_script(self, base, root, worker):
        """The plist's shell script, with launchctl swapped for a recorder.

        `/bin/launchctl` is named absolutely in the script (launchd agents get
        a minimal PATH), so the test substitutes the one binary it must not
        actually call and runs everything else for real.
        """
        fake_home = base / "home"
        (fake_home / "Library" / "LaunchAgents").mkdir(parents=True, exist_ok=True)
        record = base / "launchctl-args.txt"
        launchctl = base / "launchctl"
        launchctl.write_text(
            f"#!/bin/sh\nprintf '%s\\n' \"$*\" > {collab.shlex.quote(str(record))}\n",
            encoding="utf-8",
        )
        launchctl.chmod(0o755)
        with patch.object(collab.Path, "home", return_value=fake_home):
            payload = collab.plistlib.loads(
                collab.macos_freshness_plist(root, worker)
            )
            plist_path = collab.macos_freshness_plist_path(root)
        plist_path.write_bytes(collab.plistlib.dumps(payload))
        script = payload["ProgramArguments"][2].replace(
            "/bin/launchctl", str(launchctl)
        )
        return script, plist_path, record

    def test_macos_service_removes_itself_when_its_clone_is_gone(self):
        """Six of this host's ten freshness agents pointed at deleted clones,
        each failing every five minutes forever. The job now cleans up: worker
        gone -> delete own plist, boot own label out."""
        with tempfile.TemporaryDirectory() as temporary:
            base = Path(temporary)
            root = base / "repo"
            self.committed_repo(root)
            worker = collab.freshness_worker_path(root)  # never written: "deleted"
            script, plist_path, record = self.macos_freshness_script(
                base, root, worker
            )
            label = collab.freshness_service_label(root)
            subprocess.run(("/bin/sh", "-c", script), check=False,
                           capture_output=True)
            self.assertFalse(
                plist_path.exists(),
                "the agent must delete its own definition when its clone is gone",
            )
            self.assertEqual(
                record.read_text(encoding="utf-8").strip(),
                f"bootout gui/{os.getuid()}/{label}",
                "the agent must boot its own label out of the gui domain",
            )

    def test_macos_service_leaves_itself_alone_while_its_clone_exists(self):
        with tempfile.TemporaryDirectory() as temporary:
            base = Path(temporary)
            root = base / "repo"
            self.committed_repo(root)
            worker = collab.freshness_worker_path(root)
            worker.parent.mkdir(parents=True)
            ran = base / "worker-argv.txt"
            worker.write_text(
                "import sys, pathlib\n"
                f"pathlib.Path({str(ran)!r}).write_text(' '.join(sys.argv[1:]))\n",
                encoding="utf-8",
            )
            script, plist_path, record = self.macos_freshness_script(
                base, root, worker
            )
            subprocess.run(("/bin/sh", "-c", script), check=True,
                           capture_output=True)
            self.assertTrue(plist_path.exists(),
                            "a live clone's agent must not remove itself")
            self.assertFalse(record.exists(), "and must not touch launchctl")
            self.assertEqual(
                ran.read_text(encoding="utf-8"),
                f"refresh --scheduled --repo {collab.main_worktree(root)}",
                "the guarded branch must still run the real refresh",
            )

    def test_windows_service_uses_a_hidden_wscript_launcher(self):
        with tempfile.TemporaryDirectory() as temporary:
            base = Path(temporary)
            root = base / "repo with spaces"
            worker = root / ".git" / "managed.py"
            launcher = root / ".git" / "run-hidden.vbs"

            with patch.object(collab, "main_worktree", return_value=root):
                launcher_data = collab.windows_freshness_launcher_data(root, worker)
            launcher_text = launcher_data.decode("utf-16")
            python_command = subprocess.list2cmdline(
                (
                    sys.executable,
                    str(worker),
                    "refresh",
                    "--scheduled",
                    "--repo",
                    str(root),
                )
            )
            self.assertIn(
                f'command = "{python_command.replace(chr(34), chr(34) * 2)}"',
                launcher_text,
            )
            self.assertIn("shell.Run(command, 0, True)", launcher_text)
            self.assertIn(collab.FRESHNESS_MARKER, launcher_text)

            with patch.object(
                collab.shutil,
                "which",
                return_value=r"C:\Windows\System32\wscript.exe",
            ):
                task_command = collab.windows_freshness_task_command(launcher)

        self.assertEqual(
            task_command,
            subprocess.list2cmdline(
                (
                    r"C:\Windows\System32\wscript.exe",
                    "//B",
                    str(launcher),
                )
            ),
        )

    def test_windows_service_fails_closed_without_wscript(self):
        with patch.object(collab.shutil, "which", return_value=None):
            with self.assertRaisesRegex(collab.CommandError, "wscript.exe is missing"):
                collab.windows_freshness_task_command(Path("run-hidden.vbs"))

    def test_utf16_scheduler_definition_is_recognized_as_managed(self):
        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary) / "run-hidden.vbs"
            content = f"' {collab.FRESHNESS_MARKER}\nmanaged\n".encode("utf-16")
            self.assertTrue(collab.write_managed_service(path, content))
            self.assertFalse(collab.write_managed_service(path, content))

    def test_existing_managed_worker_self_updates_from_remote_main(self):
        with tempfile.TemporaryDirectory() as temporary:
            base = Path(temporary)
            remote = base / "remote.git"
            seed = base / "seed"
            clone = base / "clone"
            self.git(base, "init", "--bare", str(remote))
            self.committed_repo(seed)
            tools = seed / "tools"
            tools.mkdir()
            source = tools / "civvis_collab.py"
            old_worker = f"# {collab.FRESHNESS_MARKER}\nold worker\n"
            source.write_text(old_worker, encoding="utf-8")
            self.git(seed, "add", "tools/civvis_collab.py")
            self.git(seed, "commit", "-m", "old worker")
            self.git(seed, "remote", "add", "origin", str(remote))
            self.git(seed, "push", "-u", "origin", "main")
            self.git(remote, "symbolic-ref", "HEAD", "refs/heads/main")
            self.git(base, "clone", str(remote), str(clone))

            target = collab.freshness_worker_path(clone)
            target.parent.mkdir(parents=True)
            target.write_text(old_worker, encoding="utf-8")
            new_worker = f"# {collab.FRESHNESS_MARKER}\nnew automatic sync worker\n"
            source.write_text(new_worker, encoding="utf-8")
            self.git(seed, "add", "tools/civvis_collab.py")
            self.git(seed, "commit", "-m", "new worker")
            self.git(seed, "push", "origin", "main")

            report = collab.refresh_repository(clone)

            self.assertNotIn("fetch_error", report)
            self.assertEqual(target.read_text(encoding="utf-8"), new_worker)

    def test_a_stale_or_wrong_revision_heartbeat_is_rejected(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "repo"
            self.committed_repo(root)
            old = collab.dt.datetime.now(collab.dt.timezone.utc) - collab.dt.timedelta(hours=1)
            collab.write_freshness_state(
                root,
                {
                    "schema": collab.FRESHNESS_SCHEMA,
                    "machine": "",
                    "fetched_at": old.isoformat(),
                    "origin_main": "old",
                },
            )
            self.assertIn("stale", collab.freshness_state_error(root, "new"))
            collab.write_freshness_state(
                root,
                {
                    "schema": collab.FRESHNESS_SCHEMA,
                    "machine": "",
                    "fetched_at": collab.utc_now(),
                    "origin_main": "old",
                },
            )
            self.assertIn(
                "current GitHub main",
                collab.freshness_state_error(root, "new"),
            )

    def test_an_unmanaged_scheduler_definition_is_preserved(self):
        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary) / "service.plist"
            path.write_text("owned by somebody else\n", encoding="utf-8")
            with self.assertRaises(collab.CommandError):
                collab.write_managed_service(path, b"replacement")
            self.assertEqual(
                path.read_text(encoding="utf-8"), "owned by somebody else\n"
            )

    def test_reinstalling_an_identical_scheduler_is_a_no_op(self):
        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary) / "service"
            content = f"# {collab.FRESHNESS_MARKER}\nmanaged\n".encode("utf-8")
            self.assertTrue(collab.write_managed_service(path, content))
            modified = path.stat().st_mtime_ns
            self.assertFalse(collab.write_managed_service(path, content))
            self.assertEqual(path.stat().st_mtime_ns, modified)

    def test_the_freshness_worker_runs_as_a_lone_copy(self):
        # launchd runs a COPY of this file from the clone's git directory, with
        # nothing beside it. A module-level `import commit_identity` killed
        # every scheduled refresh on import for days (2026-11-30..12-03), and
        # the worker could not repair itself.
        with tempfile.TemporaryDirectory() as temporary:
            worker = Path(temporary) / "civvis_collab.py"
            shutil.copyfile(Path(collab.__file__), worker)
            env = {k: v for k, v in os.environ.items() if k != "PYTHONPATH"}
            ran = subprocess.run((sys.executable, str(worker), "refresh", "--help"),
                                 cwd=temporary, env=env, capture_output=True, text=True)
            self.assertEqual(ran.returncode, 0, ran.stderr)

    @staticmethod
    def guard_text(version):
        return f"#!/usr/bin/env python3\n# {collab.PUSH_GUARD_MARKER}\n# {version}\n"

    def guarded_clone(self, base, version):
        """A remote whose main carries guard `version`, and a clone of it."""
        remote, seed, clone = base / "remote.git", base / "seed", base / "clone"
        self.git(base, "init", "--bare", str(remote))
        self.committed_repo(seed)
        self.publish_guard(seed, version, remote=remote)
        self.git(remote, "symbolic-ref", "HEAD", "refs/heads/main")
        self.git(base, "clone", str(remote), str(clone))
        self.git(clone, "config", "user.email", "freshness@example.invalid")
        self.git(clone, "config", "user.name", "Freshness Test")
        return seed, clone

    def publish_guard(self, seed, version, remote=None):
        Path(seed, "tools").mkdir(exist_ok=True)
        Path(seed, "tools", "civvis_push_guard.py").write_text(
            self.guard_text(version), encoding="utf-8")
        self.git(seed, "add", "tools/civvis_push_guard.py")
        self.git(seed, "commit", "-m", f"guard {version}")
        if remote is not None:
            self.git(seed, "remote", "add", "origin", str(remote))
            self.git(seed, "push", "-u", "origin", "main")
        else:
            self.git(seed, "push", "origin", "main")

    def hook(self, clone):
        return (collab.common_git_dir(clone) / "hooks" / "pre-push").read_text(
            encoding="utf-8")

    def test_an_old_checkout_installs_mains_guard_not_its_own(self):
        # 2026-12-03: a session starting from a checkout that predated #6259
        # put the old guard back over the new one within minutes.
        with tempfile.TemporaryDirectory() as temporary:
            _, clone = self.guarded_clone(Path(temporary), "v2")
            Path(clone, "tools", "civvis_push_guard.py").write_text(
                self.guard_text("v1"), encoding="utf-8")
            collab.install_push_guard(clone)
            self.assertIn("# v2", self.hook(clone))
            self.assertIsNone(collab.push_guard_error(clone))

    def test_scheduled_refresh_installs_the_newest_guard(self):
        with tempfile.TemporaryDirectory() as temporary:
            seed, clone = self.guarded_clone(Path(temporary), "v1")
            collab.install_push_guard(clone)
            self.publish_guard(seed, "v2")
            report = collab.refresh_repository(clone)
            self.assertNotIn("push_guard_error", report)
            self.assertIn("# v2", self.hook(clone))

    def test_refresh_reports_an_unmanaged_hook_and_carries_on(self):
        with tempfile.TemporaryDirectory() as temporary:
            seed, clone = self.guarded_clone(Path(temporary), "v1")
            hook = collab.common_git_dir(clone) / "hooks" / "pre-push"
            hook.parent.mkdir(parents=True, exist_ok=True)
            hook.write_text("#!/bin/sh\nexit 0\n", encoding="utf-8")
            self.publish_guard(seed, "v2")
            report = collab.refresh_repository(clone)
            self.assertIn("unmanaged pre-push hook", report["push_guard_error"])
            self.assertEqual(report["origin_main"], self.git(seed, "rev-parse", "HEAD"))
            self.assertEqual(hook.read_text(encoding="utf-8"), "#!/bin/sh\nexit 0\n")


class DownloadCleanupTests(unittest.TestCase):
    PACK = b"PACK\0\0\0\2" + bytes(12)

    def fragment(self, folder, name="tmp_pack_aA1234", content=PACK):
        path = folder / name
        path.write_bytes(content)
        old = time.time() - collab.PACK_GRACE_SECONDS - 5
        os.utime(path, (old, old))
        return path

    def test_cleanup_before_lock_and_fetch_under_disk_pressure(self):
        with tempfile.TemporaryDirectory() as temporary:
            repo = Path(temporary).resolve()
            subprocess.run(["git", "init", "-q", str(repo)], check=True)
            pack = repo / ".git" / "objects" / "pack"
            stale = self.fragment(pack)
            active = self.fragment(pack, "tmp_pack_XY0123")
            recent = self.fragment(pack, "tmp_pack_123456")
            os.utime(recent, None)
            self.fragment(pack, "pack-regular.pack")
            self.fragment(pack, "tmp_pack_too_long")
            self.fragment(pack, "tmp_pack_abc123", b"unrelated")
            linked = self.fragment(pack, "tmp_pack_Lk1234")
            os.link(linked, pack / "shared")
            if os.name != "nt":
                (pack / "tmp_pack_bb1234").symlink_to(linked)
            keep = set(pack.iterdir()) - {stale}
            with mock.patch.object(collab, "pack_is_closed", side_effect=lambda f: f != active), \
                    mock.patch.object(collab.shutil, "disk_usage",
                                      return_value=mock.Mock(free=collab.SYNC_RESERVE_BYTES - 1)), \
                    mock.patch.object(collab, "FreshnessLock", side_effect=AssertionError("disk full")), \
                    mock.patch.object(collab, "fetch_ledger_without_logs", side_effect=AssertionError("fetch")):
                result = collab.refresh_repository(repo, scheduled=True)
            self.assertEqual(result["reclaimed_pack_bytes"], len(self.PACK))
            self.assertIn("deferred", result["fetch_error"])
            self.assertEqual(set(pack.iterdir()), keep)

    @unittest.skipUnless(os.name == "nt" or shutil.which("lsof"), "needs an open-file probe")
    def test_an_old_but_open_file_is_kept(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary).resolve()
            folder = root / "objects" / "pack"
            folder.mkdir(parents=True)
            path = self.fragment(folder)
            with path.open("rb"):
                self.assertEqual(collab.clean_stale_packs(root), 0)
                self.assertTrue(path.exists())
            self.assertEqual(collab.clean_stale_packs(root), len(self.PACK))
            self.assertFalse(path.exists())

    @unittest.skipIf(os.name == "nt", "POSIX open-file probe")
    def test_unknown_open_state_does_not_authorize_removal(self):
        for code, stdout, stderr in [(1, b"", b"warning"), (2, b"", b""), (0, b"open", b"")]:
            with mock.patch.object(subprocess, "run", return_value=subprocess.CompletedProcess(
                    [], code, stdout, stderr)):
                self.assertFalse(collab.pack_is_closed(Path("tmp_pack_abc123")))
        with mock.patch.object(subprocess, "run", side_effect=FileNotFoundError):
            self.assertFalse(collab.pack_is_closed(Path("tmp_pack_abc123")))

    def packs(self, temporary: str, count: int) -> Path:
        """A repository with one pack for each of `count` commits."""
        repo = Path(temporary).resolve() / "repo"
        subprocess.run(["git", "init", "-q", str(repo)], check=True)
        # Git's own maintenance, started by a commit, would add packs meanwhile.
        for key, value in (("maintenance.auto", "false"), ("gc.auto", "0")):
            subprocess.run(["git", "-C", str(repo), "config", key, value], check=True)
        for number in range(count):
            self.commit_a_pack(repo, number)
        return repo / ".git"

    def commit_a_pack(self, repo: Path, number: int) -> None:
        (repo / "file").write_text(f"{number}\n", encoding="utf-8")
        for args in (("add", "file"),
                     ("-c", "user.name=t", "-c", "user.email=t@example.invalid",
                      "commit", "-q", "-m", str(number)),
                     ("repack", "-q", "-d")):
            subprocess.run(["git", "-C", str(repo), *args], check=True)

    def test_new_packs_get_one_combined_index(self):
        with tempfile.TemporaryDirectory() as temporary, \
                mock.patch.object(collab, "INDEX_AFTER_NEW_PACKS", 3):
            common = self.packs(temporary, 2)
            pack = common / "objects" / "pack"
            index = pack / "multi-pack-index"
            self.assertEqual(collab.index_packs(common), {})
            self.assertFalse(index.exists(), "two packs are not worth an index")
            self.commit_a_pack(common.parent, 2)
            before = {path.name for path in pack.glob("*.pack")}
            self.assertEqual(collab.index_packs(common), {"new_packs": 3})
            self.assertTrue(index.is_file())
            self.assertEqual({path.name for path in pack.glob("*.pack")}, before)
            subprocess.run(["git", "--git-dir", str(common), "multi-pack-index", "verify",
                            "--no-progress"], check=True)
            stamp = time.time() + 60
            os.utime(index, (stamp, stamp))
            self.assertEqual(collab.index_packs(common), {}, "covered packs do not count")
            # The weekly repack still works on an indexed store.
            subprocess.run(["git", "--git-dir", str(common), "repack", "-q", "-a", "-d"], check=True)
            subprocess.run(["git", "--git-dir", str(common), "fsck", "--strict"], check=True,
                           stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

    def test_a_refresh_switches_gits_own_maintenance_off(self):
        """Several at once filled a disk; `maintain` is the one that compacts."""
        def config(repo, *args):
            return subprocess.run(["git", "-C", str(repo), "config", "--local", *args],
                                  capture_output=True, text=True).stdout.strip()

        with tempfile.TemporaryDirectory() as temporary:
            repo = Path(temporary).resolve() / "repo"
            subprocess.run(["git", "init", "-q", str(repo)], check=True)
            self.commit_a_pack(repo, 0)
            # No remote, so the fetch fails: the settings are made all the same.
            self.assertIn("fetch_error", collab.refresh_repository(repo))
            self.assertEqual(config(repo, "--get", "maintenance.auto"), "false")
            self.assertEqual(config(repo, "--get", "gc.auto"), "0")
            # A worktree's commit reads the clone's settings.
            tree = repo.parent / "tree"
            subprocess.run(["git", "-C", str(repo), "worktree", "add", "-q", str(tree)], check=True)
            (tree / "file").write_text("changed\n", encoding="utf-8")
            traced = subprocess.run(
                ["git", "-C", str(tree), "-c", "user.name=t", "-c", "user.email=t@example.invalid",
                 "commit", "-q", "-a", "-m", "one"], check=True, capture_output=True, text=True,
                env={**os.environ, "GIT_TRACE": "1"}).stderr
            self.assertIn("commit", traced)
            self.assertNotRegex(traced, r"maintenance run|gc --auto")

            self.assertEqual(collab.switch_off_automatic_maintenance(repo / ".git"), [])
            config(repo, "gc.auto", "500")
            self.assertEqual(collab.switch_off_automatic_maintenance(repo / ".git"), [])
            self.assertEqual(config(repo, "--get", "gc.auto"), "500", "a chosen value stays")

    def test_a_config_nobody_can_write_stops_nothing(self):
        with mock.patch.object(collab, "run", side_effect=collab.CommandError("No space left on device")):
            self.assertEqual(collab.switch_off_automatic_maintenance(Path("nowhere")), [])

    def test_an_aborted_index_leaves_no_lock_and_is_tried_again(self):
        with tempfile.TemporaryDirectory() as temporary, \
                mock.patch.object(collab, "INDEX_AFTER_NEW_PACKS", 1):
            common = self.packs(temporary, 1)
            lock = common / "objects" / "pack" / "multi-pack-index.lock"
            real, calls = collab.run, []

            def aborts_once(args, **options):
                calls.append(args)
                if len(calls) == 1:
                    lock.write_bytes(b"partial")
                    raise collab.CommandError("BUG: midx-write.c:416: incorrect pack-file order")
                return real(args, **options)

            with mock.patch.object(collab, "run", side_effect=aborts_once):
                self.assertEqual(collab.index_packs(common), {"new_packs": 1})
            self.assertEqual(len(calls), 2)
            self.assertFalse(lock.exists())

    def test_the_commit_graph_is_written_once_an_hour(self):
        """`gc.auto` is off in these clones, so nothing else writes it."""
        with tempfile.TemporaryDirectory() as temporary:
            common = self.packs(temporary, 2)
            chain = common / "objects" / "info" / "commit-graphs" / "commit-graph-chain"
            self.assertFalse(chain.exists())
            self.assertEqual(collab.index_commits(common), {"written": True})
            self.assertTrue(chain.is_file())
            layers = len(chain.read_text().split())
            subprocess.run(["git", "--git-dir", str(common), "commit-graph", "verify", "--no-progress"], check=True)
            self.commit_a_pack(common.parent, 2)
            with mock.patch.object(collab, "run", side_effect=AssertionError("git was asked")):
                self.assertEqual(collab.index_commits(common), {}, "a fresh graph is left alone")
            def ages():
                old = time.time() - collab.GRAPH_AFTER_SECONDS - 60
                os.utime(chain, (old, old))
            ages()
            self.assertEqual(collab.index_commits(common), {"written": True})
            subprocess.run(["git", "--git-dir", str(common), "commit-graph", "verify", "--no-progress"], check=True)
            self.assertGreaterEqual(len(chain.read_text().split()), layers)
            # With no commit to add git writes nothing. The hour starts again
            # all the same, or every refresh after it would ask.
            ages()
            self.assertEqual(collab.index_commits(common), {"written": True})
            self.assertEqual(collab.index_commits(common), {})
            # One file from an older git counts as a graph too.
            shutil.rmtree(chain.parent)
            subprocess.run(["git", "--git-dir", str(common), "commit-graph", "write", "--reachable"], check=True)
            self.assertEqual(collab.index_commits(common), {})

    def test_writing_the_graph_downloads_nothing(self):
        """A branch's commits are pruned after its squash merge and stay in the
        graph's older layers. Git looks each of them up to merge the layers,
        and a clone with a promisor remote fetched each one: 1.9 GB a commit,
        84 GB in 11 minutes on 2026-12-27.
        """
        offline = {**os.environ, "GIT_NO_LAZY_FETCH": "1"}
        with tempfile.TemporaryDirectory() as temporary:
            source = self.packs(temporary, 1).parent
            for key in ("uploadpack.allowFilter", "uploadpack.allowAnySHA1InWant"):
                subprocess.run(["git", "-C", str(source), "config", key, "true"], check=True)
            clone = Path(temporary) / "clone"
            subprocess.run(["git", "clone", "-q", "--filter=blob:none", source.as_uri(), str(clone)], check=True)
            common, git = clone / ".git", ["git", "-C", str(clone), "-c", "user.name=T", "-c", "user.email=t@t"]
            home = subprocess.run([*git, "branch", "--show-current"], check=True, text=True, capture_output=True).stdout.strip()
            subprocess.run([*git, "switch", "-q", "-c", "merged"], check=True)
            subprocess.run([*git, "commit", "-q", "--allow-empty", "-m", "the branch's own"], check=True)
            pruned = subprocess.run([*git, "rev-parse", "HEAD"], check=True, text=True, capture_output=True).stdout.strip()
            subprocess.run([*git, "push", "-q", "origin", "merged"], check=True)
            self.assertEqual(collab.index_commits(common), {"written": True})
            subprocess.run([*git, "switch", "-q", home], check=True)
            subprocess.run([*git, "branch", "-q", "-D", "merged"], check=True)
            subprocess.run([*git, "update-ref", "-d", "refs/remotes/origin/merged"], check=True)
            subprocess.run([*git, "reflog", "expire", "--expire=now", "--all"], check=True)
            subprocess.run([*git, "prune", "--expire=now"], check=True)
            subprocess.run([*git, "commit", "-q", "--allow-empty", "-m", "since"], check=True)

            def held():
                return subprocess.run([*git, "cat-file", "-e", pruned], env=offline, stderr=subprocess.DEVNULL).returncode == 0

            self.assertFalse(held(), "the branch's commit is pruned")
            chain = common / "objects" / "info" / "commit-graphs" / "commit-graph-chain"
            old = time.time() - collab.GRAPH_AFTER_SECONDS - 60
            os.utime(chain, (old, old))
            self.assertEqual(collab.index_commits(common), {"written": True})
            self.assertFalse(held(), "it was not fetched back")
            subprocess.run([*git, "commit-graph", "verify", "--no-progress"], check=True, env=offline)

    def test_a_graph_with_a_hole_in_it_is_written_anew(self):
        """A commit nothing reaches may be here still when its parent is pruned.
        Git aborts rather than merge a layer that names it."""
        with tempfile.TemporaryDirectory() as temporary:
            common = self.packs(temporary, 1)
            git = ["git", "-C", str(common.parent), "-c", "user.name=T", "-c", "user.email=t@t"]

            def said(*args):
                return subprocess.run([*git, *args], check=True, text=True, capture_output=True).stdout.strip()

            home = said("branch", "--show-current")
            said("switch", "-q", "-c", "merged")
            said("commit", "-q", "--allow-empty", "-m", "parent")
            parent = said("rev-parse", "HEAD")
            said("commit", "-q", "--allow-empty", "-m", "child")
            self.assertEqual(collab.index_commits(common), {"written": True})
            said("switch", "-q", home)
            said("branch", "-q", "-D", "merged")
            said("reflog", "expire", "--expire=now", "--all")
            (common / "objects" / parent[:2] / parent[2:]).unlink()
            for number in range(4):  # enough for git to merge the layer before
                said("commit", "-q", "--allow-empty", "-m", f"since {number}")
            chain = common / "objects" / "info" / "commit-graphs" / "commit-graph-chain"
            old = time.time() - collab.GRAPH_AFTER_SECONDS - 60
            os.utime(chain, (old, old))
            self.assertEqual(collab.index_commits(common), {"written": True})
            self.assertEqual(len(chain.read_text().split()), 1)
            self.assertFalse((chain.parent / "commit-graph-chain.lock").exists())
            said("commit-graph", "verify", "--no-progress")

    def test_a_graph_that_cannot_be_written_is_said_and_stops_nothing(self):
        with tempfile.TemporaryDirectory() as temporary:
            common = self.packs(temporary, 1)
            graphs = common / "objects" / "info" / "commit-graphs"
            graphs.mkdir(parents=True)
            lock = graphs / "commit-graph-chain.lock"
            lock.write_bytes(b"")
            self.assertIn("commit-graph", collab.index_commits(common)["error"])
            self.assertTrue(lock.exists(), "another writer may hold it")
            old = time.time() - collab.INDEX_LOCK_GRACE_SECONDS - 60
            os.utime(lock, (old, old))
            self.assertEqual(collab.index_commits(common), {"written": True})
            self.assertFalse(lock.exists())

    def test_another_writers_lock_is_kept_until_it_is_abandoned(self):
        with tempfile.TemporaryDirectory() as temporary, \
                mock.patch.object(collab, "INDEX_AFTER_NEW_PACKS", 1):
            common = self.packs(temporary, 1)
            lock = common / "objects" / "pack" / "multi-pack-index.lock"
            lock.write_bytes(b"")
            self.assertIn("File exists", collab.index_packs(common)["error"])
            self.assertTrue(lock.exists())
            old = time.time() - collab.INDEX_LOCK_GRACE_SECONDS - 60
            os.utime(lock, (old, old))
            self.assertEqual(collab.index_packs(common), {"new_packs": 1})
            self.assertFalse(lock.exists())

    def test_replaced_file_and_linked_object_store_are_left_alone(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary).resolve()
            folder = root / "objects" / "pack"
            folder.mkdir(parents=True)
            path = self.fragment(folder)

            def replace(candidate):
                candidate.rename(folder / "moved")
                self.fragment(folder)
                return True

            with mock.patch.object(collab, "pack_is_closed", side_effect=replace):
                self.assertEqual(collab.clean_stale_packs(root), 0)
                self.assertTrue(path.exists())
            if os.name != "nt":
                folder.rename(root / "elsewhere")
                folder.symlink_to(root / "elsewhere", target_is_directory=True)
                with mock.patch.object(collab, "pack_is_closed", return_value=True):
                    self.assertEqual(collab.clean_stale_packs(root), 0)
                    self.assertTrue(path.exists())


class FreshnessLockLivenessTests(unittest.TestCase):
    """A lock whose holder died must not outlive it by half an hour.

    Measured on 2026-08-23: a `refresh --scheduled` worker hung holding the
    lock, and every `civvis_collab.py start` on that machine failed with
    "another refresh is already running" until `FRESHNESS_LOCK_STALE_SECONDS`
    expired. The lock recorded the holder's PID the whole time.
    """

    def repo(self, base):
        """`freshness_dir` resolves through the repository's common git dir."""
        root = base / "clone"
        subprocess.run(
            ("git", "init", "--initial-branch=main", str(root)),
            check=True,
            capture_output=True,
        )
        return root

    def lock_written_by(self, root, pid):
        path = collab.freshness_dir(root) / "refresh.lock"
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(json.dumps({"pid": pid}), encoding="utf-8")
        return path

    def dead_pid(self):
        """A PID that is reliably not running: our own child, waited on.

        Spawning and reaping is the only portable way to name a PID that
        certainly existed and certainly does not now — an arbitrary large
        integer could belong to a live process on a busy machine.
        """
        child = subprocess.Popen((sys.executable, "-c", ""))
        child.wait()
        return child.pid

    def test_a_lock_naming_a_dead_process_is_released(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = self.repo(Path(temporary))
            path = self.lock_written_by(root, self.dead_pid())
            self.assertTrue(collab.lock_holder_is_gone(path))
            with collab.FreshnessLock(root) as acquired:
                self.assertTrue(acquired)

    def test_a_lock_naming_a_live_process_is_respected(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = self.repo(Path(temporary))
            path = self.lock_written_by(root, os.getpid())
            self.assertFalse(collab.lock_holder_is_gone(path))
            with collab.FreshnessLock(root) as acquired:
                self.assertFalse(acquired)

    @unittest.skipUnless(os.name == "nt", "Windows has no signal 0")
    def test_windows_asks_for_the_process_and_sends_no_ctrl_c(self):
        child = subprocess.Popen((sys.executable, "-c", "input()"), stdin=subprocess.PIPE)
        with tempfile.TemporaryDirectory() as temporary, patch.object(
                collab.os, "kill", side_effect=AssertionError("a console Ctrl-C")):
            path = self.lock_written_by(self.repo(Path(temporary)), child.pid)
            self.assertFalse(collab.lock_holder_is_gone(path))
            child.communicate(b"\n")
            # `child` still holds the handle, so its PID cannot be given away.
            self.assertTrue(collab.lock_holder_is_gone(path))

    def test_an_unreadable_lock_is_assumed_live(self):
        """The file is created O_EXCL and written after, so an empty or
        malformed one is a holder mid-write, not an orphan. Releasing it would
        hand two workers the same lock; the age check is the backstop."""
        with tempfile.TemporaryDirectory() as temporary:
            root = self.repo(Path(temporary))
            for content in ("", "{", '{"pid": "not a number"}', "{}", '{"pid": 0}'):
                path = collab.freshness_dir(root) / "refresh.lock"
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(content, encoding="utf-8")
                self.assertFalse(collab.lock_holder_is_gone(path), content)
            path.unlink()
            self.assertFalse(collab.lock_holder_is_gone(path))

    def test_the_age_backstop_still_releases_a_lock_it_cannot_judge(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = self.repo(Path(temporary))
            path = self.lock_written_by(root, os.getpid())
            stale = time.time() - collab.FRESHNESS_LOCK_STALE_SECONDS - 1
            os.utime(path, (stale, stale))
            with collab.FreshnessLock(root) as acquired:
                self.assertTrue(acquired)


class ClaimTests(unittest.TestCase):
    def test_claims_are_parsed_from_the_pr_contract(self):
        parsed = collab.parse_claims(body())
        self.assertEqual(parsed["machine"], "render-win-02")
        self.assertEqual(parsed["agent"], "codex-47")
        self.assertEqual(collab.split_paths(parsed["paths"]), ["src/game.rs", "data/**"])

    def test_glob_and_prefix_claims_overlap(self):
        self.assertTrue(collab.claim_patterns_overlap("data/**", "data/units.json"))
        self.assertFalse(collab.claim_patterns_overlap("data/**", "web/index.html"))

    def test_root_wide_and_parent_traversal_claims_are_rejected(self):
        self.assertFalse(collab.valid_claim_pattern("**"))
        self.assertFalse(collab.valid_claim_pattern("../src/game.rs"))


def rules_pin_patch(*entry: str, before: str = "2166dbf6d5089b81", after: str = "5e21a49fbcb4ee38",
                    start: int = 380) -> str:
    """The hunk a change to the rules data makes in `src/rules/tests.rs`, as
    GitHub serves it: its entry above the assertion, and the value moved."""
    lines = [
        f"@@ -{start},9 +{start},{9 + len(entry)} @@ fn shipped_ruleset_fingerprint_tracks_the_audited_firaxis_rows() {{",
        "     // The nine worship buildings drop purchase_only: no shipped",
        "     // Buildings.xml row sets MustPurchase on one, so a city may build them",
        "     // with Production as well as buy them with Faith.",
        *(f"+    // {line}" for line in entry),
        "     assert_eq!(",
        "         Rules::shipped().source_fingerprint(),",
        f'-        "fnv1a64:{before}"',
        f'+        "fnv1a64:{after}"',
        "     );",
        " }",
        " ",
    ]
    return "\n".join(lines)


A_NEW_TEST = "@@ -900,3 +902,9 @@ fn older()\n ctx\n+#[test]\n+fn newer() {\n+    check();\n+}\n ctx\n ctx"


class RulesPinCollisionTests(unittest.TestCase):
    """Two changes to the rules data both move one pinned line. That is not
    two writers on the same work, and it is not reported as a collision."""

    FILE = collab.RULES_PIN_FILE

    def ranges(self, patch: str, path: str = FILE):
        rows = [{"filename": path, "patch": patch}]
        with mock.patch.object(collab, "github_json", return_value=rows):
            api = collab.pr_file_ranges("o/r", 7, "token")
        with mock.patch.object(collab, "gh_json", return_value=rows):
            cli = collab.gh_pr_file_ranges(7)
        self.assertEqual(api, cli)
        return api[path]

    def collide(self, mine: str, theirs: str) -> bool:
        return collab.file_edits_collide(self.ranges(mine), self.ranges(theirs))

    def test_two_re_pins_do_not_collide(self):
        mine = rules_pin_patch("Ilkum retires at Serfdom.", after="1111111111111111")
        theirs = rules_pin_patch("The Bireme replaces the Galley,", "as the installed rows say.",
                                 after="2222222222222222")
        self.assertEqual(self.ranges(mine), [collab.NO_LINES])
        self.assertFalse(self.collide(mine, theirs))

    def test_a_re_pin_with_no_entry_is_still_only_a_re_pin(self):
        self.assertEqual(self.ranges(rules_pin_patch()), [collab.NO_LINES])

    def test_a_re_pin_collides_with_no_other_edit_of_the_file(self):
        """Not with one at the top of the file, where a range of no lines
        would sit if it were compared like the others."""
        mine = rules_pin_patch("An entry.")
        for other in ("@@ -1,2 +1,3 @@\n ctx\n+new\n ctx", "@@ -0,0 +1,3 @@\n+a\n+b\n+c",
                      "@@ -384,3 +384,3 @@ fn shipped()\n ctx\n-x\n+y\n ctx"):
            with self.subTest(other=other):
                self.assertFalse(self.collide(mine, other))
                self.assertFalse(self.collide(other, mine))

    def test_a_patch_that_could_not_be_read_still_collides_with_a_re_pin(self):
        self.assertTrue(collab.file_edits_collide(self.ranges(rules_pin_patch("An entry.")), None))
        self.assertTrue(collab.file_edits_collide([], self.ranges(rules_pin_patch("An entry."))))

    def test_the_rest_of_the_file_is_compared_as_before(self):
        mine = rules_pin_patch("An entry.") + "\n" + A_NEW_TEST
        self.assertEqual(self.ranges(mine), [(900, 902)])
        self.assertTrue(self.collide(mine, "@@ -901,2 +901,2 @@ fn older()\n-a\n+b\n ctx"))
        self.assertFalse(self.collide(mine, rules_pin_patch("Another.")))
        # Whichever order the hunks come in.
        self.assertEqual(self.ranges(A_NEW_TEST.replace("-900,3 +902,9", "-20,3 +20,9") + "\n"
                                     + rules_pin_patch("An entry.")), [(20, 22)])

    def test_a_hunk_that_does_more_than_re_pin_still_collides(self):
        plain = rules_pin_patch("An entry.")
        for what, patch in (
            ("rewrites an older entry",
             plain.replace("     // with Production as well as buy them with Faith.",
                           "-    // with Production as well as buy them with Faith.\n"
                           "+    // with Production, or buy them with Faith.")),
            ("removes an older entry",
             plain.replace("     // with Production as well as buy them with Faith.",
                           "-    // with Production as well as buy them with Faith.")),
            ("adds code beside the entry", plain.replace("+    // An entry.", "+    let rules = Rules::shipped();")),
            ("adds a test after it", plain + "\n+#[test]\n+fn another() {}"),
            ("changes the assertion", plain.replace("     assert_eq!(", "-    assert_eq!(\n+    assert_ne!(")),
            ("pins two values", plain + '\n+        "fnv1a64:3333333333333333"'),
            ("removes a line below the value", plain[: plain.rindex("\n ")] + "\n-"),
            ("removes a line of code first", plain.replace(
                "     // The nine worship buildings drop purchase_only: no shipped",
                "-    let rules = Rules::shipped();", 1)),
            ("puts a value where there was none", plain.replace(
                '-        "fnv1a64:2166dbf6d5089b81"', "-        EXPECTED_FINGERPRINT")),
        ):
            with self.subTest(what=what):
                self.assertEqual(self.ranges(patch), [(380, 388)])
                self.assertTrue(self.collide(patch, rules_pin_patch("Another.") + "\n@@ -385 +386 @@\n-x\n+y"))

    def test_a_patch_of_the_file_with_no_hunk_in_it_is_still_unread(self):
        """Nothing was left out of it, so it is not given the range of no
        lines: a list of no ranges collides with everything, as before."""
        self.assertEqual(collab.file_base_ranges(self.FILE, "Binary files differ"), [])
        self.assertTrue(collab.file_edits_collide(collab.file_base_ranges(self.FILE, ""), [(900, 902)]))

    def test_a_value_moved_anywhere_else_is_not_the_pin(self):
        """Another ledger's fingerprint, in another assertion."""
        elsewhere = rules_pin_patch("An entry.").replace(
            "Rules::shipped().source_fingerprint(),", "ledger.source_fingerprint(),")
        self.assertEqual(self.ranges(elsewhere), [(380, 388)])
        moved_only = '@@ -50 +50 @@ fn other()\n-        "fnv1a64:2166dbf6d5089b81"\n+        "fnv1a64:5e21a49fbcb4ee38"'
        self.assertEqual(self.ranges(moved_only), [(50, 50)])

    def test_the_same_hunk_in_any_other_file_is_an_ordinary_edit(self):
        self.assertEqual(self.ranges(rules_pin_patch("An entry."), path="src/elo/tests.rs"), [(380, 388)])

    def test_through_the_policy_check_two_ready_re_pins_are_advice_not_a_refusal(self):
        mine = {self.FILE: self.ranges(rules_pin_patch("Mine.", after="1111111111111111"))}
        theirs = {self.FILE: self.ranges(rules_pin_patch("Theirs.", after="2222222222222222"))}

        def refusals(ours, others):
            advisories = []
            errors = collab.validate_pr(
                pr("agent/render-win-02/codex-47/re-pin-20261213T000000Z-abcd",
                   body(paths=f"`{self.FILE}`"), draft=False),
                files=[self.FILE], commit_subjects=["Re-pin"], ranges=ours,
                other_ranges={41: others}, advisories=advisories,
            )
            return [error for error in errors if "collide" in error], advisories

        errors, advisories = refusals(mine, theirs)
        self.assertEqual(errors, [])
        self.assertTrue(any("PR #41 edits the same file(s) in different places" in note
                            for note in advisories), advisories)
        # The same pair as ordinary edits of those lines is refused, so the
        # check above is the exemption's doing.
        plain = {self.FILE: collab.patch_base_ranges(rules_pin_patch("Mine."))}
        errors, _ = refusals(plain, plain)
        self.assertEqual(len(errors), 1)
        self.assertIn(f"edits collide with PR #41 on the same lines of {self.FILE}", errors[0])


class HunkTests(unittest.TestCase):
    def test_base_side_ranges_are_read_from_hunk_headers(self):
        patch = (
            "@@ -10,5 +10,7 @@ fn one()\n"
            " ctx\n-old\n+new\n"
            "@@ -200 +202 @@ fn two()\n"
            "-single\n+single\n"
        )
        self.assertEqual(collab.patch_base_ranges(patch), [(10, 14), (200, 200)])

    def test_a_pure_insertion_is_a_zero_width_range_at_the_seam(self):
        self.assertEqual(collab.patch_base_ranges("@@ -40,0 +41,3 @@\n"), [(40, 40)])

    def test_nearby_edits_touch_because_git_needs_context(self):
        self.assertTrue(collab.ranges_touch([(10, 20)], [(22, 30)]))
        self.assertFalse(collab.ranges_touch([(10, 20)], [(40, 50)]))

    def test_an_unreadable_patch_falls_back_to_whole_file(self):
        self.assertTrue(collab.file_edits_collide(None, [(1, 2)]))
        self.assertTrue(collab.file_edits_collide([(1, 2)], None))
        self.assertFalse(collab.file_edits_collide([(1, 2)], [(90, 95)]))

    def test_the_cli_range_reader_matches_the_api_reader(self):
        rows = [
            {"filename": "web/index.html", "patch": "@@ -12,4 +12,6 @@\n-a\n+b\n"},
            {"filename": "assets/logo.png"},
        ]
        with patch.object(collab, "gh_json", return_value=rows):
            ranges = collab.gh_pr_file_ranges(7)
        # A readable patch yields ranges; a binary file stays None so the
        # audit falls back to whole-file exactly like check-pr does.
        self.assertEqual(ranges["web/index.html"], [(12, 15)])
        self.assertIsNone(ranges["assets/logo.png"])

    def test_only_genuinely_colliding_paths_are_reported(self):
        mine = {"a.rs": [(1, 10)], "b.rs": [(1, 10)], "c.rs": [(1, 10)]}
        theirs = {"a.rs": [(5, 15)], "b.rs": [(500, 510)]}
        self.assertEqual(collab.colliding_paths(mine, theirs), ["a.rs"])


class EffectSizeEvidenceTests(unittest.TestCase):
    """The R3 gate: a number in a document must say where it came from.

    The case that motivates all of this is real. `docs/GENOME.md` carried
    "`strategic_deep` at +45 Elo" as a promoted gain; PR #482 measured -8
    (95% CI -27..+12) over 220 maps and *excluded* it, and that refutation
    reached a PR body and never reached the document.
    """

    #: The exact wrapping of the real defect. The figure ends one 80-column line
    #: and its unit begins the next, which is why the check joins before matching.
    BARE_CLAIM = [
        "evolution. Meanwhile every promoted gain in the repository has come from",
        "**giving the search more counterfactual rollout** — `strategic_deep` at +45",
        "Elo, warm branches at +37.",
    ]

    def test_the_real_bare_claim_is_rejected_even_though_it_wraps(self):
        problems = collab.unevidenced_effect_sizes({"docs/GENOME.md": self.BARE_CLAIM})

        self.assertEqual(len(problems), 1)
        self.assertIn("docs/GENOME.md", problems[0])
        self.assertIn("no evidence beside it", problems[0])

    def test_the_refutation_that_replaced_it_passes(self):
        problems = collab.unevidenced_effect_sizes(
            {
                "docs/GENOME.md": [
                    "It cited `strategic_deep` at +45 Elo and warm branches at +37.",
                    "**#482 excludes the +45**: pooled over 220 mirrored maps on two",
                    "disjoint seeds it measured Elo-equivalent **−8 (95% CI −27..+12)**.",
                ]
            }
        )

        self.assertEqual(problems, [])

    def test_a_seed_alone_is_enough_provenance(self):
        self.assertEqual(
            collab.unevidenced_effect_sizes(
                {"README.md": ["`advanced` measured +207 Elo-equivalent (seed 77200000)."]}
            ),
            [],
        )

    def test_an_explicit_discovery_estimate_marker_is_enough(self):
        self.assertEqual(
            collab.unevidenced_effect_sizes(
                {"docs/EVAL.md": ["gain of +114 Elo (DISCOVERY ESTIMATE, not yet confirmed)"]}
            ),
            [],
        )

    def test_only_prose_documents_are_gated(self):
        """Source and data carry Elo numbers for reasons a lint cannot judge."""
        for path in ("src/elo.rs", "data/elo_ratings.json", "tools/x.py"):
            self.assertEqual(
                collab.unevidenced_effect_sizes({path: ["let promoted = +45; // Elo"]}),
                [],
                path,
            )

    def test_prose_without_a_figure_is_untouched(self):
        self.assertEqual(
            collab.unevidenced_effect_sizes(
                {"docs/EVAL.md": ["Rollout search remains the best-supported lever."]}
            ),
            [],
        )

    def test_distant_evidence_does_not_launder_a_bare_claim(self):
        """A measurement elsewhere in the same hunk is not this number's source."""
        problems = collab.unevidenced_effect_sizes(
            {
                "docs/EVAL.md": [
                    "The prophet-first arm measured +12 over 120 maps on seed 4100.",
                    "x" * (collab.EVIDENCE_WINDOW_CHARS + 80),
                    "Search is worth +45 Elo.",
                ]
            }
        )

        self.assertEqual(len(problems), 1)
        self.assertIn("+45 Elo", problems[0])

    def test_added_lines_are_read_from_the_patch_without_the_file_header(self):
        patch = "@@ -1,2 +1,3 @@\n context\n-gone\n+kept\n+also kept\n"

        self.assertEqual(collab.patch_added_lines(patch), ["kept", "also kept"])
        self.assertEqual(
            collab.patch_added_lines("+++ b/docs/EVAL.md\n+real line\n"), ["real line"]
        )

    def test_the_gate_runs_inside_validate_pr(self):
        pr = {
            "number": 700,
            "headRefName": "agent/m1/a1/task-20260731T000000Z-abcd",
            "body": (
                "- Machine ID: `m1`\n- Agent/session ID: `a1`\n- Task: t\n"
                "- Claimed paths: `docs/GENOME.md`\n- Coordinated with: none\n"
            ),
            "isDraft": False,
        }

        errors = collab.validate_pr(
            pr,
            files=["docs/GENOME.md"],
            commit_subjects=["doc"],
            added_lines={"docs/GENOME.md": self.BARE_CLAIM},
        )

        self.assertTrue(any("no evidence beside it" in error for error in errors), errors)



def green_rows_for_unmentioned_required(rows):
    """Top up a fixture with a green row for every required check it omits.

    ⚠ Fixtures used to spell the required set out by hand, so adding a third
    required check broke six tests that were not about that check at all. The
    set is derived here for the same reason the production code has one tuple:
    a copy of a fact is a place for it to go stale.
    """
    named = {row.get("name") for row in rows}
    return list(rows) + [
        {"name": name, "startedAt": "2026-07-23T23:59:00Z",
         "status": "COMPLETED", "conclusion": "SUCCESS"}
        for name in collab.REQUIRED_CHECKS if name not in named
    ]

class PolicyTests(unittest.TestCase):
    branch = "agent/render-win-02/codex-47/government-cleanup-20260723T210500Z-a31f"

    def test_only_a_root_readme_edit_needs_the_owners_specific_request(self):
        claim = body(paths="`README.md`, `docs/README.md`")
        label = "- Owner's README request: "
        request = label + "Restore the owner's December 25 wording."

        def check(line="", *, path="README.md", draft=False):
            text = claim.replace("## Validation", line + "\n\n## Validation")
            return collab.validate_pr(pr(self.branch, text, draft=draft), files=[path], commit_subjects=[])

        self.assertEqual(check(path="docs/README.md"), [])
        self.assertEqual(check(request), [])
        for line in ("", "- Related issue/request: operator request", label + "TBD",
                     label + "none", label + "operator request", f"```\n{request}\n```",
                     "## Example\n" + request):
            with self.subTest(line=line):
                self.assertIn("Owner's README request", " ".join(check(line)))
        self.assertIn("Owner's README request", " ".join(check(draft=True)))
        claim = claim.removeprefix("## Ownership claim\n")
        self.assertIn("Owner's README request", " ".join(check(request)))

    def test_valid_draft_claim_passes(self):
        errors = collab.validate_pr(
            pr(self.branch, body()),
            files=["src/game.rs", "data/governments.json"],
            commit_subjects=["claim: government cleanup", "Fix government cleanup"],
        )
        self.assertEqual(errors, [])

    def test_branch_and_body_identity_must_match(self):
        errors = collab.validate_pr(
            pr(self.branch, body(machine="other-host")),
            files=["src/game.rs"],
            commit_subjects=[],
        )
        self.assertIn("Machine ID must match the branch machine component", errors)

    def test_a_description_that_names_somebody_is_refused(self):
        # Assembled from the check's own words: this file is public too.
        computer = f"{check_names.GIVEN.capitalize()}s-MacBook-Air"
        files = ["src/game.rs", "data/governments.json"]
        subjects = ["claim: government cleanup", "Fix government cleanup"]
        branch = "agent/m4-air/codex-47/government-cleanup-20261213T203022Z-a31f"
        clean = body(machine="m4-air")
        self.assertEqual(collab.validate_pr(pr(branch, clean), files=files, commit_subjects=subjects), [])
        # A line written in by hand, as the one on 2026-12-13 was.
        lines = clean.split("\n")
        lines.insert(4, f"- Computer: `{computer}`")
        errors = collab.validate_pr(pr(branch, "\n".join(lines)), files=files, commit_subjects=subjects)
        self.assertEqual(len(errors), 1, errors)
        self.assertIn("description line 5 (`Computer`)", errors[0])
        self.assertIn("this branch's is `m4-air`", errors[0])
        self.assertIn("Edit it", errors[0])
        self.assertNotIn(check_names.GIVEN, errors[0].lower())  # a public log does not repeat it
        # The title is asked too, and a home directory is the same kind of thing.
        named = dict(pr(branch, clean + f"\nLogs are in /Users/{check_names.GIVEN}/civvis-runs.\n"),
                     title=f"Fix what {check_names.GIVEN.capitalize()} reported")
        errors = collab.validate_pr(named, files=files, commit_subjects=subjects)
        self.assertEqual(len(errors), 1, errors)
        self.assertIn("the title", errors[0])
        self.assertIn("description line", errors[0])
        self.assertNotIn(check_names.GIVEN, errors[0].lower())
        # The machine ID where the computer is meant is what is asked for.
        lines[4] = "- Computer: `m4-air`"
        self.assertEqual(collab.validate_pr(pr(branch, "\n".join(lines)), files=files, commit_subjects=subjects), [])
        # A branch from before the rule is not asked.
        early = branch.replace("20261213T203022Z", "20261212T235959Z")
        lines[4] = f"- Computer: `{computer}`"
        self.assertEqual(collab.validate_pr(pr(early, "\n".join(lines)), files=files, commit_subjects=subjects), [])

    def test_a_branch_started_under_a_retired_machine_id_is_refused(self):
        # Assembled from the check's own words: this file is public too.
        retired = f"{check_names.GIVEN}s-m4-air"
        self.assertEqual(collab.retired_machine(retired), "m4-air")
        files = ["src/game.rs", "data/governments.json"]
        subjects = ["claim: government cleanup", "Fix government cleanup"]
        late = f"agent/{retired}/codex-47/government-cleanup-20261213T071236Z-a31f"
        errors = collab.validate_pr(pr(late, body(machine=retired)), files=files, commit_subjects=subjects)
        self.assertEqual(len(errors), 1, errors)
        self.assertIn("retired", errors[0])
        self.assertIn("the launcher then uses 'm4-air'", errors[0])
        self.assertIn("start the task again", errors[0])
        self.assertNotIn(retired, errors[0])  # a public log does not repeat it
        # Started before every checkout could have had the swap: accepted.
        early = late.replace("20261213T071236Z", "20261212T235959Z")
        self.assertEqual(collab.validate_pr(pr(early, body(machine=retired)), files=files, commit_subjects=subjects), [])
        # What the swap makes of it is accepted whenever it was started.
        swapped = late.replace(retired, "m4-air")
        self.assertEqual(collab.validate_pr(pr(swapped, body(machine="m4-air")), files=files, commit_subjects=subjects), [])
        # An ID that fitted several machines names no single one to use.
        shared = f"{check_names.FLEET}-mbp"
        self.assertEqual(collab.retired_machine(shared), "")
        errors = collab.validate_pr(pr(late.replace(retired, shared), body(machine=shared)),
                                    files=files, commit_subjects=subjects)
        self.assertEqual(len(errors), 1, errors)
        self.assertIn("this computer's ID from docs/MACHINES.md", errors[0])
        self.assertNotIn(shared, errors[0])

    def test_every_changed_file_must_be_claimed(self):
        errors = collab.validate_pr(
            pr(self.branch, body()),
            files=["web/index.html"],
            commit_subjects=[],
        )
        self.assertTrue(
            any("changed path is not claimed: web/index.html" in e for e in errors)
        )

    def test_autosync_commits_are_forbidden(self):
        errors = collab.validate_pr(
            pr(self.branch, body()),
            files=["src/game.rs"],
            commit_subjects=["autosync: workstation checkpoint"],
        )
        self.assertTrue(any("autosync commit" in error for error in errors))

    def test_unknown_patches_collide_conservatively_on_a_ready_pr(self):
        errors = collab.validate_pr(
            pr(self.branch, body(), draft=False),
            files=["src/game.rs"],
            commit_subjects=[],
            other_files={5: {"src/game.rs"}},
        )
        self.assertTrue(any("collide with PR #5" in error for error in errors))
        coordinated = collab.validate_pr(
            pr(self.branch, body(coordinated="#5"), draft=False),
            files=["src/game.rs"],
            commit_subjects=[],
            other_files={5: {"src/game.rs"}},
        )
        self.assertEqual(coordinated, [])

    def test_a_pin_only_collision_does_not_fail_a_ready_pr(self):
        """End-to-end: the exemption must be wired into validate_pr, not just exist.

        Two PRs both re-pinning ANCHOR_BEHAVIOUR_FNV collide on that
        one line by construction. Without the exemption this is a hard error on
        a ready PR and the author is told to coordinate — with a set that
        changes again on the next merge.
        """
        pin_only = [
            "/// #999 gates a thing. A compatibility re-pin.",
            "const ANCHOR_BEHAVIOUR_FNV: u64 = 0xdead_beef_dead_beef;",
        ]
        errors = collab.validate_pr(
            pr(self.branch, body(paths="`src/main.rs`"), draft=False),
            files=["src/main.rs"],
            commit_subjects=[],
            other_files={5: {"src/main.rs"}},
            added_lines={"src/main.rs": pin_only},
        )
        self.assertEqual(errors, [])

    def test_a_real_main_rs_collision_still_fails_a_ready_pr(self):
        """The exemption is for the pin line, not for src/main.rs generally."""
        errors = collab.validate_pr(
            pr(self.branch, body(paths="`src/main.rs`"), draft=False),
            files=["src/main.rs"],
            commit_subjects=[],
            other_files={5: {"src/main.rs"}},
            added_lines={
                "src/main.rs": [
                    "const ANCHOR_BEHAVIOUR_FNV: u64 = 0xdead_beef_dead_beef;",
                    "    let entrants = parse_tournament_entrants(spec)?;",
                ]
            },
        )
        self.assertTrue(any("collide with PR #5" in error for error in errors), errors)

    def test_a_live_game_pr_without_a_citation_gets_a_notice_not_an_error(self):
        advisories = []
        errors = collab.validate_pr(
            pr(self.branch, body(paths="`tools/civ6_control/mod/**`"), draft=False),
            files=["tools/civ6_control/mod/CivvisControl.lua"],
            commit_subjects=[],
            advisories=advisories,
        )
        self.assertEqual(errors, [])
        self.assertTrue(any("quotes no shipped source" in note for note in advisories), advisories)

    def test_a_citation_in_the_body_satisfies_the_live_game_rule(self):
        for citation in (
            "modelled on `Base/Assets/UI/DiplomacyActionView.lua:2545`",
            "bands from `GameplayDB.BarbarianAttackForces`",
            "read from Civ6.app/Contents/Assets",
        ):
            with self.subTest(citation=citation):
                advisories = []
                collab.validate_pr(
                    pr(self.branch, body(paths="`tools/civ6_control/mod/**`") + "\n" + citation),
                    files=["tools/civ6_control/mod/CivvisControl.lua"],
                    commit_subjects=[],
                    advisories=advisories,
                )
                self.assertFalse(any("quotes no shipped source" in note for note in advisories))

    def test_game_rs_counts_only_when_the_added_lines_touch_the_live_game_code(self):
        for line, expected in (
            ("    fn barbarian_raid_force_size(&self) -> usize {", True),
            ("    let offer = self.quick_deal_value(pid, other);", True),
            ("    let yields = self.city_yields(city);", False),
        ):
            with self.subTest(line=line):
                advisories = []
                collab.validate_pr(
                    pr(self.branch, body()),
                    files=["src/game.rs"],
                    commit_subjects=[],
                    advisories=advisories,
                    added_lines={"src/game.rs": [line]},
                )
                self.assertEqual(
                    any("quotes no shipped source" in note for note in advisories), expected)

    def test_a_draft_reports_collisions_without_failing(self):
        advisories = []
        errors = collab.validate_pr(
            pr(self.branch, body()),
            files=["src/game.rs"],
            commit_subjects=[],
            other_files={5: {"src/game.rs"}},
            advisories=advisories,
        )
        self.assertEqual(errors, [])
        self.assertTrue(any("collide with PR #5" in note for note in advisories))

    def test_disjoint_edits_to_one_file_never_gate_a_ready_pr(self):
        advisories = []
        errors = collab.validate_pr(
            pr(self.branch, body(), draft=False),
            files=["src/game.rs"],
            commit_subjects=[],
            ranges={"src/game.rs": [(10, 20)]},
            other_ranges={5: {"src/game.rs": [(900, 910)]}},
            advisories=advisories,
        )
        self.assertEqual(errors, [])
        self.assertTrue(any("different places" in note for note in advisories))

    def test_edits_to_the_same_lines_gate_a_ready_pr(self):
        errors = collab.validate_pr(
            pr(self.branch, body(), draft=False),
            files=["src/game.rs"],
            commit_subjects=[],
            ranges={"src/game.rs": [(100, 140)]},
            other_ranges={5: {"src/game.rs": [(130, 160)]}},
        )
        self.assertTrue(any("collide with PR #5" in error for error in errors))

    def test_a_declared_collision_is_accepted(self):
        errors = collab.validate_pr(
            pr(self.branch, body(coordinated="#5"), draft=False),
            files=["src/game.rs"],
            commit_subjects=[],
            ranges={"src/game.rs": [(100, 140)]},
            other_ranges={5: {"src/game.rs": [(130, 160)]}},
        )
        self.assertEqual(errors, [])

    def test_a_newer_prs_coordination_acknowledges_an_older_ready_pr(self):
        """A later task cannot be named by an older PR's already-ready body."""
        advisories = []
        errors = collab.validate_pr(
            pr(self.branch, body(), draft=False),
            files=["src/game.rs"],
            commit_subjects=[],
            ranges={"src/game.rs": [(100, 140)]},
            other_ranges={5: {"src/game.rs": [(130, 160)]}},
            other_coordination={5: {9}},
            advisories=advisories,
        )
        self.assertEqual(errors, [])
        self.assertTrue(
            any("PR #5 already declares coordination with PR #9" in note for note in advisories)
        )

    def test_ready_pr_must_complete_checkboxes(self):
        errors = collab.validate_pr(
            pr(self.branch, body(checked=False), draft=False),
            files=["src/game.rs"],
            commit_subjects=[],
        )
        self.assertTrue(
            any("must complete every validation checkbox" in e for e in errors)
        )

    def test_main_commit_requires_the_matching_merged_pr_commit(self):
        rows = [
            {"number": 12, "merged_at": "2026-07-23T22:00:00Z", "merge_commit_sha": "abc"},
            {"number": 13, "merged_at": None, "merge_commit_sha": "def"},
        ]
        self.assertEqual(collab.commit_is_pr_backed(rows, "abc"), 12)
        self.assertIsNone(collab.commit_is_pr_backed(rows, "def"))
        self.assertIsNone(collab.commit_is_pr_backed(rows, "missing"))

    def test_a_far_stale_merge_is_still_caught_after_the_fact(self):
        # An earlier version of this test called ANY behind-merge a violation,
        # on the stated premise that GitHub blocks such merges. It does not:
        # protection runs with `strict: false` on purpose, and `ship`
        # deliberately leaves the head alone while the gate runs — refreshing
        # it cancelled the in-flight run every time `main` advanced, which on
        # 2026-08-06 killed 44% of all cargo-test runs. The hard line that
        # remains is the one `base_staleness` draws pre-merge: a head at or
        # past STALE_BASE_LIMIT merged as a tree no CI run has approximated.
        views = {
            "pr": {
                "headRefOid": "head1234",
                "mergedAt": "2026-07-25T03:00:00Z",
            },
            "compare": {
                "status": "diverged",
                "behind_by": collab.STALE_BASE_LIMIT,
            },
            "checks": {"check_runs": []},
        }

        def fake_gh_json(args, *, cwd=None):
            joined = " ".join(args)
            if "compare" in joined:
                return views["compare"]
            if "check-runs" in joined:
                return views["checks"]
            return views["pr"]

        with patch.object(collab, "gh_json", side_effect=fake_gh_json):
            errors = collab.merged_pr_gate_errors(42, base_sha="base5678")
        self.assertTrue(
            any("behind main at merge" in error for error in errors),
            errors,
        )

    def test_a_mildly_stale_merge_is_the_designed_outcome(self):
        # Below the limit, a green run merging while the trunk moved on is how
        # this repository converges at all: the push-to-main gate tests the
        # actual squash result. The audit must not flag it, or the fleet
        # relearns to ignore red.
        views = {
            "pr": {
                "headRefOid": "head1234",
                "mergedAt": "2026-07-25T03:00:00Z",
            },
            "compare": {"status": "diverged", "behind_by": 3},
            "checks": {"check_runs": []},
        }

        def fake_gh_json(args, *, cwd=None):
            joined = " ".join(args)
            if "compare" in joined:
                return views["compare"]
            if "check-runs" in joined:
                return views["checks"]
            return views["pr"]

        with patch.object(collab, "gh_json", side_effect=fake_gh_json):
            errors = collab.merged_pr_gate_errors(42, base_sha="base5678")
        self.assertFalse(
            [error for error in errors if "behind main" in error],
            errors,
        )

    def test_a_rejected_write_can_fall_back_instead_of_raising(self):
        # ship updates a stale branch through GitHub, but a conflict GitHub
        # cannot resolve must hand back to the local merge path rather than
        # aborting the whole ship.
        rejected = subprocess.CompletedProcess([], 1, stdout="", stderr="merge conflict")
        with patch.object(subprocess, "run", return_value=rejected):
            self.assertIsNone(
                collab.gh_api_write("PUT", "/repos/x/y/pulls/1/update-branch", {}, check=False)
            )
        with patch.object(subprocess, "run", return_value=rejected):
            with self.assertRaises(collab.CommandError):
                collab.gh_api_write("PUT", "/repos/x/y/pulls/1/merge", {})

    def test_a_successful_write_still_returns_its_payload(self):
        ok = subprocess.CompletedProcess([], 0, stdout='{"merged": true}', stderr="")
        with patch.object(subprocess, "run", return_value=ok):
            self.assertEqual(
                collab.gh_api_write("PUT", "/repos/x/y/pulls/1/merge", {}, check=False),
                {"merged": True},
            )

    def test_only_ahead_or_identical_heads_include_current_main(self):
        self.assertTrue(collab.compare_status_is_current("ahead"))
        self.assertTrue(collab.compare_status_is_current("identical"))
        self.assertFalse(collab.compare_status_is_current("behind"))
        self.assertFalse(collab.compare_status_is_current("diverged"))

    def test_required_checks_must_finish_successfully_before_merge(self):
        merged_at = "2026-07-23T22:37:13Z"
        runs = [
            {
                "name": "cargo-test",
                "started_at": "2026-07-23T22:32:11Z",
                "completed_at": "2026-07-23T22:37:02Z",
                "conclusion": "success",
            },
            {
                "name": "collaboration-policy",
                "started_at": "2026-07-23T22:37:13Z",
                "completed_at": "2026-07-23T22:37:19Z",
                "conclusion": "failure",
            },
        ] + [
            {
                "name": name,
                "started_at": "2026-07-23T22:32:11Z",
                "completed_at": "2026-07-23T22:37:02Z",
                "conclusion": "success",
            }
            for name in collab.REQUIRED_CHECKS
            if name not in ("cargo-test", "collaboration-policy")
        ]
        self.assertEqual(
            collab.required_check_gate_errors(runs, merged_at),
            ["required check collaboration-policy was not green before merge"],
        )

    def test_successful_required_checks_before_merge_pass_the_gate(self):
        runs = [
            {
                "name": name,
                "started_at": "2026-07-23T22:30:00Z",
                "completed_at": "2026-07-23T22:35:00Z",
                "conclusion": "success",
            }
            for name in collab.REQUIRED_CHECKS
        ]
        self.assertEqual(
            collab.required_check_gate_errors(runs, "2026-07-23T22:36:00Z"), []
        )

    def test_personal_repository_protection_omits_organization_only_fields(self):
        payload = collab.personal_repository_protection_payload()
        reviews = payload["required_pull_request_reviews"]
        self.assertNotIn("bypass_pull_request_allowances", reviews)
        self.assertNotIn("dismissal_restrictions", reviews)
        self.assertNotIn("required_signatures", payload)
        self.assertEqual(reviews["required_approving_review_count"], 0)
        self.assertFalse(payload["allow_force_pushes"])

    def test_personal_repository_protection_cannot_hard_block_main(self):
        """The gate must fail open for admins and must not serialise the fleet.

        `strict` would invalidate every other open PR each time one lands, and
        `enforce_admins` left main unmergeable during the 2026-07-25 Actions
        billing outage, when no job could start at all. The required contexts
        still gate every PR; these two only decide who waits on whom.
        """
        payload = collab.personal_repository_protection_payload()
        self.assertFalse(payload["required_status_checks"]["strict"])
        self.assertFalse(payload["enforce_admins"])
        self.assertEqual(
            payload["required_status_checks"]["contexts"],
            ["cargo-test", "collaboration-policy"],
        )


class LiveBuildWaitTests(unittest.TestCase):
    """`ship` must not spend ten minutes polling a port with nothing behind it.

    The guard it had reads `local_deploy_root`, which only says this clone is a
    production host. All CIVVIS automation was deliberately stopped on
    2026-07-31 and the keeper LaunchAgent is not loaded, so on this machine
    every merge waited out the full `--live-timeout-seconds` and then warned
    about a service that was switched off on purpose.
    """

    @staticmethod
    def _clock():
        now = {"t": 0.0}
        return (lambda: now["t"]),\
               (lambda s: now.__setitem__("t", now["t"] + s)), now

    def _wait(self, *, answers, commits, timeout=600.0):
        monotonic, sleep, now = self._clock()
        with (
            patch.object(collab, "local_deploy_root", return_value=Path("/x")),
            patch.object(collab, "live_status_answers", side_effect=answers),
            patch.object(collab, "live_status_commit", side_effect=commits),
            patch.object(collab, "deployed_commit_covers",
                         side_effect=lambda _r, d, m: bool(d) and d == m),
            patch.object(collab, "fetch_main", return_value=None),
            patch.object(collab.time, "monotonic", monotonic),
            patch.object(collab.time, "sleep", sleep),
        ):
            got = collab.wait_for_local_live_build(
                Path("/repo"), "abc1234",
                url="http://127.0.0.1:8766/status",
                timeout_seconds=timeout, poll_seconds=10.0)
        return got, now["t"]

    def test_a_dead_port_gives_up_after_the_grace_not_the_whole_timeout(self):
        got, elapsed = self._wait(answers=[False] * 500, commits=[])
        self.assertFalse(got)
        self.assertLessEqual(
            elapsed, collab.LIVE_PRESENCE_GRACE_S + 2.0,
            "nothing listening must cost the grace, not --live-timeout-seconds")

    def test_ship_default_waits_through_a_safe_spectator_handoff(self):
        """A healthy 250-turn spectator must not be restarted to verify a ship."""
        args = collab.build_parser().parse_args(["ship"])
        self.assertEqual(
            args.live_timeout_seconds, collab.LIVE_BUILD_HANDOFF_TIMEOUT_S)
        self.assertEqual(args.live_timeout_seconds, 30 * 60.0)

    def test_a_spectator_that_is_merely_restarting_is_still_waited_for(self):
        """⚠ `ship` runs exactly when a spectator may be restarting.

        A refused connection in that instant is expected, so the early exit must
        not fire on the first probe — it comes back and then confirms.
        """
        answers = [False, False, True] + [True] * 50
        got, _ = self._wait(answers=answers, commits=["abc1234"])
        self.assertTrue(got)

    def test_a_live_but_stale_spectator_still_gets_the_full_timeout(self):
        """The case the timeout exists for must be untouched."""
        got, elapsed = self._wait(
            answers=[True] * 500, commits=["oldsha"] * 500, timeout=600.0)
        self.assertFalse(got)
        self.assertGreaterEqual(
            elapsed, 600.0,
            "a spectator that answers is still building; that wait is the point")

    def test_an_http_error_still_counts_as_something_being_there(self):
        """HTTPError subclasses URLError and OSError, so order matters.

        Caught in the wrong order, a live spectator returning 503 mid-restart
        reads as absent and the merge stops verifying.
        """
        err = collab.urllib.error.HTTPError("u", 503, "busy", None, None)
        with patch.object(collab.urllib.request, "urlopen", side_effect=err):
            self.assertTrue(collab.live_status_answers("http://x/status"))
        with patch.object(collab.urllib.request, "urlopen",
                          side_effect=ConnectionRefusedError()):
            self.assertFalse(collab.live_status_answers("http://x/status"))


def answered(stdout="", stderr="", code=0):
    return subprocess.CompletedProcess(["gh"], code, stdout=stdout, stderr=stderr)


#: What `gh` said on 2026-12-14 when a `ship` and then a `start` died of it
#: (addresses replaced), and what else a request that got no answer says.
ON_THE_WIRE = (
    'Post "https://api.github.com/graphql": read tcp 10.0.0.2:63903->192.0.2.7:443: '
    "read: connection reset by peer",
    "read tcp 10.0.0.2:64040->192.0.2.7:443: read: connection reset by peer",
    'Post "https://api.github.com/graphql": EOF',
    'Get "https://api.github.com/repos/o/r/pulls/1/files": unexpected EOF',
    "error connecting to api.github.com\ncheck your internet connection or https://githubstatus.com",
    'Get "https://api.github.com/repos/o/r": dial tcp: lookup api.github.com: no such host',
    'Post "https://api.github.com/graphql": dial tcp 192.0.2.7:443: connect: connection refused',
    'Post "https://api.github.com/graphql": dial tcp 192.0.2.7:443: i/o timeout',
    'Post "https://api.github.com/graphql": net/http: TLS handshake timeout',
    'Post "https://api.github.com/graphql": dial tcp 192.0.2.7:443: connect: network is unreachable',
    "HTTP 502: Bad Gateway (https://api.github.com/graphql)",
    "gh: Server Error (HTTP 500)",
    "HTTP 503: Service Unavailable (https://api.github.com/graphql)",
    "HTTP 504: Gateway Timeout (https://api.github.com/graphql)",
    "GraphQL: Something went wrong while executing your query. This may be the result of a timeout",
    'Post "https://api.github.com/graphql": http2: server sent GOAWAY and closed the connection',
    "no answer in 180 s; stopped",
)

#: A request that was answered, whatever the answer.
ANSWERED = (
    'no pull requests found for branch "agent/m/a/task-20260723T210500Z-a31f"',
    "gh: Not Found (HTTP 404)",
    "HTTP 403: API rate limit exceeded for user ID 1. (https://api.github.com/graphql)",
    "gh: You have exceeded a secondary rate limit. Please wait a few minutes before you "
    "try again. (HTTP 403)",
    "HTTP 429: Too Many Requests (https://api.github.com/graphql)",
    "GraphQL: Could not resolve to a PullRequest with the number of 99999. (repository.pullRequest)",
    "HTTP 401: Bad credentials (https://api.github.com/graphql)",
    "gh: Validation Failed (HTTP 422)",
    "To get started with GitHub CLI, please run:  gh auth login",
    "HTTP 5000 widgets were counted",
    "",
)


class AReadFromGitHubIsAskedAgain(unittest.TestCase):
    """`ship` reads the pull request for as long as the gate runs, and one read
    that got no answer used to end it with every check green."""

    def read(self, *results, args=("pr", "view", "7")):
        slept = []
        said = io.StringIO()
        with patch.object(collab, "run", side_effect=list(results)) as run, \
                patch.object(collab.time, "sleep", side_effect=slept.append), \
                contextlib.redirect_stderr(said):
            try:
                value = collab.gh_json(args, cwd=Path("/repo"))
            except collab.CommandError as refused:
                value = refused
        return value, run, slept, said.getvalue()

    def test_a_read_that_got_no_answer_is_asked_again_and_answers(self):
        for words in ON_THE_WIRE:
            with self.subTest(words=words):
                value, run, slept, said = self.read(
                    answered(stderr=words, code=1), answered(stdout='{"number": 7}'))
                self.assertEqual(value, {"number": 7})
                self.assertEqual(run.call_count, 2)
                self.assertEqual(slept, [collab.READ_RETRY_SECONDS[0]])
                # Said once, with what was asked and what came back, so a log
                # that paused has its reason in it.
                self.assertEqual(said.count("\n"), 1)
                self.assertIn("gh pr view", said)
                self.assertIn(words.strip().splitlines()[-1][:60], said)
                self.assertIn(f"asking again in {collab.READ_RETRY_SECONDS[0]} s", said)

    def test_the_same_command_is_sent_each_time_with_a_bound(self):
        _, run, _, _ = self.read(
            answered(stderr=ON_THE_WIRE[0], code=1),
            answered(stderr=ON_THE_WIRE[2], code=1),
            answered(stdout="[]"))
        self.assertEqual(run.call_count, 3)
        for call in run.call_args_list:
            self.assertEqual(call.args, (("gh", "pr", "view", "7"),))
            self.assertEqual(call.kwargs, {"cwd": Path("/repo"), "check": False,
                                           "timeout": collab.READ_SECONDS})

    def test_an_outage_is_a_failure_after_every_wait_and_says_the_last_words(self):
        tries = len(collab.READ_RETRY_SECONDS) + 1
        results = [answered(stderr=f"try {n}: {ON_THE_WIRE[0]}", code=1) for n in range(tries)]
        value, run, slept, said = self.read(*results)
        self.assertIsInstance(value, collab.CommandError)
        self.assertEqual(run.call_count, tries)
        self.assertEqual(slept, list(collab.READ_RETRY_SECONDS))
        self.assertEqual(said.count("asking again"), tries - 1)
        self.assertIn("gh pr view 7 failed (1): ", str(value))
        self.assertIn(f"try {tries - 1}: ", str(value))

    def test_an_answer_is_not_asked_again_whatever_it_says(self):
        for words in ANSWERED:
            with self.subTest(words=words):
                value, run, slept, said = self.read(answered(stderr=words, code=1))
                self.assertIsInstance(value, collab.CommandError)
                self.assertEqual(run.call_count, 1)
                self.assertEqual(slept, [])
                self.assertEqual(said, "")
                self.assertIn(f"failed (1): {words}".strip(), str(value))

    def test_a_read_that_answers_at_once_waits_for_nothing(self):
        value, run, slept, said = self.read(answered(stdout='[{"number": 1}]'))
        self.assertEqual(value, [{"number": 1}])
        self.assertEqual((run.call_count, slept, said), (1, [], ""))
        self.assertIsNone(self.read(answered(stdout=""))[0])

    def test_the_output_is_never_read_for_the_words(self):
        """The output of a read is the text of pull requests, and this
        change's own description quotes the failure it is about."""
        quoted = json.dumps({"body": ON_THE_WIRE[0] + " and HTTP 502: Bad Gateway"})
        value, run, slept, _ = self.read(answered(stdout=quoted))
        self.assertEqual(value["body"][:4], "Post")
        self.assertEqual((run.call_count, slept), (1, []))
        # A failure that says so on its output only was answered: a program
        # that got no answer has no output to show.
        value, run, slept, _ = self.read(answered(stdout=ON_THE_WIRE[0], code=1))
        self.assertIsInstance(value, collab.CommandError)
        self.assertEqual((run.call_count, slept), (1, []))
        self.assertIn(ON_THE_WIRE[0], str(value))
        value, run, slept, _ = self.read(
            answered(stdout=ON_THE_WIRE[0], stderr=ANSWERED[1], code=1))
        self.assertEqual((run.call_count, slept), (1, []))
        self.assertIn(ANSWERED[1], str(value))

    def test_a_success_is_never_a_failure_on_the_wire(self):
        self.assertFalse(collab.failed_on_the_wire(answered(stderr=ON_THE_WIRE[0])))
        for words in ON_THE_WIRE:
            self.assertTrue(collab.failed_on_the_wire(answered(stderr=words, code=1)), words)
        for words in ANSWERED:
            self.assertFalse(collab.failed_on_the_wire(answered(stderr=words, code=1)), words)

    def test_the_waits_outlast_a_dropped_connection_and_not_an_outage(self):
        waits = collab.READ_RETRY_SECONDS
        self.assertEqual(list(waits), sorted(waits))
        self.assertGreaterEqual(sum(waits), 60)
        self.assertLessEqual(sum(waits), 180)
        self.assertGreaterEqual(len(waits), 3)
        # A first wait a person does not notice, and a bound on one read that
        # the slowest read here is nowhere near.
        self.assertLessEqual(waits[0], 5)
        self.assertGreaterEqual(collab.READ_SECONDS, 60)
        self.assertLessEqual(collab.READ_SECONDS, 300)

    def test_what_died_on_2026_12_14_now_reads_the_pull_request(self):
        branch = "agent/m/a/task-20260723T210500Z-a31f"
        pr = {"number": 9, "state": "OPEN", "headRefOid": "abc"}
        with patch.object(collab, "git", return_value=branch), \
                patch.object(collab, "run", side_effect=[
                    answered(stderr=ON_THE_WIRE[0], code=1),
                    answered(stdout=json.dumps(pr))]) as run, \
                patch.object(collab.time, "sleep"), \
                contextlib.redirect_stderr(io.StringIO()):
            self.assertEqual(collab.current_pr(Path("/repo")), pr)
        self.assertEqual(run.call_count, 2)
        # And the one read `start` makes of the open pull requests.
        rows = [{"number": 3, "body": "", "headRefName": branch, "title": "t"}]
        with patch.object(collab, "run", side_effect=[
                answered(stderr=ON_THE_WIRE[1], code=1),
                answered(stdout=json.dumps(rows))]) as run, \
                patch.object(collab.time, "sleep"), \
                contextlib.redirect_stderr(io.StringIO()):
            claims = collab.existing_pr_claims(Path("/repo"))
        self.assertEqual(run.call_count, 2)
        self.assertEqual([claim["number"] for claim in claims], [3])
        asked = list(run.call_args.args[0])
        self.assertGreaterEqual(int(asked[asked.index("--limit") + 1]), 1000,
                                "`gh` cuts the list there and does not say so")

    def test_only_reads_go_through_the_helper_that_asks_again(self):
        """A request that changes something must not be sent twice by a helper
        that cannot know whether the first one arrived."""
        source = Path(collab.__file__).read_text(encoding="utf-8")
        calls = [node for node in ast.walk(ast.parse(source))
                 if isinstance(node, ast.Call) and isinstance(node.func, ast.Name)
                 and node.func.id == "gh_json"]
        self.assertGreaterEqual(len(calls), 10)
        reads = {("pr", "view"), ("pr", "list"), ("workflow", "list")}
        asked_in_graphql = 0
        for call in calls:
            words = [node.value for node in ast.walk(call.args[0])
                     if isinstance(node, ast.Constant) and isinstance(node.value, str)]
            with self.subTest(line=call.lineno, words=words[:3]):
                self.assertTrue(words[0] == "api" or tuple(words[:2]) in reads, words[:2])
                fields = ("-f", "-F", "--field", "--raw-field", "graphql")
                if words[:2] == ["api", "graphql"]:
                    # A field makes `gh api` a POST, and GraphQL is always
                    # one. It is a read when what it sends is a query, and
                    # the query is a constant of the module that says so.
                    asked_in_graphql += 1
                    queries = [getattr(collab, node.id) for node in ast.walk(call.args[0])
                               if isinstance(node, ast.Name) and node.id.endswith("_QUERY")]
                    self.assertEqual(len(queries), 1)
                    self.assertTrue(queries[0].startswith("query("), queries[0][:20])
                    self.assertNotIn("mutation", queries[0])
                    self.assertIn("query=", words)
                    fields = ()
                for word in words:
                    self.assertNotIn(word, ("--method", "-X", "--input", *fields))
        self.assertEqual(asked_in_graphql, 1)      # `ready_since`, and no other.

    def test_fetching_main_is_as_patient(self):
        slept = []
        refused = collab.CommandError("git fetch failed (128): " + ON_THE_WIRE[1])
        # A question that got no answer either is no reason to stay away.
        moved = patch.object(collab, "main_is_here", return_value=False)
        with moved, patch.object(collab, "git", side_effect=[refused, refused, ""]) as git, \
                patch.object(collab.time, "sleep", side_effect=slept.append):
            collab.fetch_main(Path("/repo"))
        self.assertEqual(git.call_count, 3)
        self.assertEqual(slept, list(collab.READ_RETRY_SECONDS[:2]))
        slept.clear()
        with moved, patch.object(collab, "git", side_effect=refused) as git, \
                patch.object(collab.time, "sleep", side_effect=slept.append):
            with self.assertRaises(collab.CommandError):
                collab.fetch_main(Path("/repo"))
        self.assertEqual(git.call_count, len(slept) + 1)
        self.assertGreaterEqual(sum(slept), 30)
        self.assertLessEqual(sum(slept), 120)

    def test_main_is_fetched_only_when_it_has_moved(self):
        """A waiting `ship` asks every ten seconds, and `main` moves in minutes."""
        with tempfile.TemporaryDirectory() as directory:
            origin, clone = Path(directory, "origin"), Path(directory, "clone")

            def git(where, *words):
                return subprocess.run(
                    ("git", "-C", str(where), "-c", "user.name=t", "-c", "user.email=t@example.com",
                     *words), check=True, capture_output=True, text=True).stdout.strip()

            def commit(message):
                git(origin, "commit", "-q", "--allow-empty", "--no-verify", "-m", message)
                return git(origin, "rev-parse", "HEAD")

            origin.mkdir()
            git(origin, "init", "-q", "-b", collab.DEFAULT_BRANCH)
            commit("one")
            git(directory, "clone", "-q", str(origin), str(clone))
            fetches = []
            asked = collab.git

            def counted(repo, *words, **options):
                fetches.extend(word for word in words if word == "fetch")
                return asked(repo, *words, **options)

            with patch.object(collab, "git", side_effect=counted):
                collab.fetch_main(clone)
                self.assertEqual(fetches, [])
                two = commit("two")
                collab.fetch_main(clone)
                self.assertEqual(git(clone, "rev-parse", "origin/main"), two)
                collab.fetch_main(clone)
                self.assertEqual(fetches, ["fetch"])
                git(clone, "update-ref", "-d", "refs/remotes/origin/main")
                collab.fetch_main(clone)
                self.assertEqual(git(clone, "rev-parse", "origin/main"), two)
            git(clone, "remote", "set-url", "origin", str(Path(directory, "gone")))
            self.assertFalse(collab.main_is_here(clone), "no answer is not a yes")


class ACommandWithABound(unittest.TestCase):
    def test_a_command_that_does_not_finish_is_stopped_and_is_a_failure(self):
        slow = (sys.executable, "-c", "import time; time.sleep(60)")
        began = time.monotonic()
        result = collab.run(slow, check=False, timeout=1)
        self.assertLess(time.monotonic() - began, 20)
        self.assertEqual(result.returncode, collab.NO_ANSWER_EXIT)
        self.assertEqual(result.stderr, "no answer in 1 s; stopped")
        self.assertTrue(collab.failed_on_the_wire(result))
        with self.assertRaises(collab.CommandError) as refused:
            collab.run(slow, timeout=1)
        self.assertIn("no answer in 1 s", str(refused.exception))
        self.assertIn(f"failed ({collab.NO_ANSWER_EXIT})", str(refused.exception))

    def test_a_command_inside_its_bound_is_as_it_was(self):
        quick = (sys.executable, "-c", "print('here')")
        self.assertEqual(collab.run(quick, timeout=60).stdout, "here\n")
        self.assertEqual(collab.run(quick).stdout, "here\n")


class ShipAsksWhatTheRequiredCheckAsks(unittest.TestCase):
    """`collaboration-policy` refused #7500's description 80 s after `ship`
    had marked it ready, and `ship` exited on the red check. What the check
    asks of a description, `ship` now asks first, with the check's function."""

    branch = "agent/m4-air/codex-47/government-cleanup-20261213T203022Z-a31f"
    finished = "\n## What changed\n\nThe cleanup is done.\n"

    def asked(self, text, *, changed=("src/game.rs", "data/governments.json"),
              subjects=("Fix government cleanup",), title="Fix the cleanup", draft=True, github=None):
        def git(repo, *args, **kwargs):
            if args[:1] == ("diff",):
                self.assertEqual(args, ("diff", "--name-only", "-M", "origin/main...HEAD"))
                return "\n".join(changed)
            self.assertEqual(args, ("log", "--format=%s", "origin/main..HEAD"))
            return "\n".join(subjects)

        request = dict(pr(self.branch, text, draft=draft), state="OPEN", title=title)
        before = dict(request)
        with patch.object(collab, "git", side_effect=git), \
                patch.object(collab, "what_github_knows", return_value=dict(github or {})):
            errors = collab.ship_errors(Path("/repo"), request, self.branch)
        self.assertEqual(request, before, "the pull request as read is not changed")
        return errors

    def test_a_finished_pull_request_is_taken(self):
        for draft in (True, False):
            self.assertEqual(self.asked(body(machine="m4-air") + self.finished, draft=draft), [])
        # Nothing changed and no commits is not this check's to refuse.
        self.assertEqual(self.asked(body(machine="m4-air") + self.finished,
                                    changed=(), subjects=()), [])

    def test_lines_another_open_pull_request_rewrites_are_refused_here(self):
        """On a draft too: it is asked as the finished one it is about to be."""
        shared = {"ranges": {"src/game.rs": [(10, 20)]},
                  "other_ranges": {8346: {"src/game.rs": [(18, 30)]}}, "other_coordination": {8346: set()}}
        errors = self.asked(body(machine="m4-air") + self.finished, github=shared)
        self.assertEqual(len(errors), 1, errors)
        self.assertIn("edits collide with PR #8346 on the same lines of src/game.rs", errors[0])
        self.assertIn("add '#8346' to the 'Coordinated with:' line", errors[0])
        for text, others in ((body(machine="m4-air", coordinated="#8346"), shared),
                             (body(machine="m4-air"), {**shared, "ranges": {"src/game.rs": [(90, 95)]}})):
            self.assertEqual(self.asked(text + self.finished, github=others), [])

    def test_a_changed_path_nobody_claimed_is_refused_here(self):
        errors = self.asked(body(machine="m4-air") + self.finished,
                            changed=("src/game.rs", "tools/unclaimed.py"))
        self.assertEqual(len(errors), 1, errors)
        self.assertIn("changed path is not claimed: tools/unclaimed.py", errors[0])
        self.assertIn("Claimed paths:", errors[0])

    def test_a_description_that_names_somebody_is_refused_here(self):
        # Assembled from the check's own words: this file is public too.
        lines = (body(machine="m4-air") + self.finished).split("\n")
        lines.insert(4, f"- Computer: `{check_names.GIVEN.capitalize()}s-MacBook-Air`")
        errors = self.asked("\n".join(lines))
        self.assertEqual(len(errors), 1, errors)
        self.assertIn("names somebody in description line 5 (`Computer`)", errors[0])
        self.assertNotIn(check_names.GIVEN, errors[0].lower())
        errors = self.asked(body(machine="m4-air") + self.finished,
                            title=f"Fix what {check_names.GIVEN.capitalize()} reported")
        self.assertEqual(len(errors), 1, errors)
        self.assertIn("the title", errors[0])

    def test_an_ownership_block_that_is_not_the_branchs_is_refused_here(self):
        errors = self.asked(body(machine="other-host") + self.finished)
        self.assertEqual(errors, ["Machine ID must match the branch machine component"])
        errors = self.asked(body(machine="m4-air", agent="somebody-else") + self.finished)
        self.assertEqual(errors, ["Agent/session ID must match the branch agent component"])
        errors = self.asked(body(machine="m4-air", coordinated="TODO") + self.finished)
        self.assertEqual(errors, ["PR body field 'Coordinated with' must be filled"])

    def test_a_commit_the_check_forbids_is_refused_here(self):
        errors = self.asked(body(machine="m4-air") + self.finished,
                            subjects=("Fix government cleanup", "autosync: 3 files"))
        self.assertEqual(errors, ["mutating autosync commit is forbidden: autosync: 3 files"])

    def test_it_is_asked_as_a_ready_pull_request_and_each_reason_is_said_once(self):
        """Still a draft when `ship` asks, and about to be made ready: a box
        left unticked is a refusal now, and both askers know it."""
        errors = self.asked(body(machine="m4-air", checked=False) + self.finished, draft=True)
        self.assertTrue(errors)
        self.assertTrue(all("checkbox" in error or "Validation" in error for error in errors),
                        errors)
        self.assertEqual(len(errors), len(set(errors)))
        self.assertEqual(errors, collab.validation_errors(
            body(machine="m4-air", checked=False) + self.finished))

    def test_the_summary_is_still_asked_for(self):
        errors = self.asked(body(machine="m4-air"))
        self.assertEqual(errors, ["replace the draft 'What changed' text with the finished summary"])

    def test_it_is_the_checks_own_function_with_this_worktrees_answers(self):
        request = dict(pr(self.branch, body(machine="m4-air") + self.finished, draft=True),
                       state="OPEN", title="t")
        with patch.object(collab, "git", side_effect=["a.rs\n\nb.rs", "one\ntwo"]), \
                patch.object(collab, "what_github_knows", return_value={"ranges": {"a.rs": None}}), \
                patch.object(collab, "validate_pr", return_value=["said"]) as check:
            self.assertEqual(collab.ship_policy_errors(Path("/repo"), request), ["said"])
        (given,), named = check.call_args
        self.assertEqual(given, dict(request, isDraft=False))
        self.assertEqual(named, {"files": ["a.rs", "b.rs"], "commit_subjects": ["one", "two"],
                                 "ranges": {"a.rs": None}})

    def test_every_refusal_the_check_can_make_from_a_description_is_made_here(self):
        """One body with everything wrong at once: what `ship` says is what the
        check says of the same pull request once it is ready."""
        lines = body(machine="other-host", agent="TBD", checked=False).split("\n")
        lines.insert(4, f"- Computer: `{check_names.GIVEN.capitalize()}s-MacBook-Air`")
        text = "\n".join(lines) + self.finished
        changed = ("src/game.rs", "tools/unclaimed.py")
        subjects = ("autosync: 3 files",)
        said = collab.validate_pr(pr(self.branch, text, draft=False), files=list(changed),
                                  commit_subjects=list(subjects))
        self.assertGreaterEqual(len(said), 6, said)
        self.assertEqual(sorted(self.asked(text, changed=changed, subjects=subjects)),
                         sorted(set(said)))


class WhatGitHubKnowsTests(unittest.TestCase):
    """This branch's lines and the other open pull requests', for `ship`."""

    def test_local_patch_keeps_every_hunk_and_stops_at_the_next_header(self):
        patch_text = (
            "@@ -2 +2 @@\n-old\n+diff --git a/fake b/fake\n"
            "@@ -200 +200 @@ fn two\n-@@ old\n+new\n\\ No newline at end of file"
        )
        diff = (
            "diff --git a/the file b/the file\nindex abc..def 100644\n"
            "--- a/the file\n+++ b/the file\n" + patch_text + "\n"
            "diff --git a/script b/script\nold mode 100644\nnew mode 100755"
        )
        with patch.object(collab, "git", return_value=diff) as read:
            self.assertEqual(collab.branch_file_rows(Path(".")), [
                {"filename": "the file", "patch": patch_text},
                {"filename": "script", "patch": None},
            ])
        self.assertIn("--full-index", read.call_args.args)

    def branch(self, directory):
        repo = Path(directory).resolve()

        def git(*args):
            subprocess.run(["git", "-C", str(repo), *args], check=True,
                           stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

        git("init", "-q", "-b", "main")
        git("config", "user.name", "Fixture")
        git("config", "user.email", "fixture@example.invalid")
        # What a person's own settings could do to the headers it reads.
        git("config", "diff.noprefix", "true")
        lines = [f"line {at}\n" for at in range(1, 41)]
        (repo / "a.rs").write_text("".join(lines))
        (repo / "gone.rs").write_text("one\n")
        (repo / "old.rs").write_text("".join(lines))
        (repo / "picture.png").write_bytes(b"\x89PNG\0one")
        git("add", ".")
        git("commit", "-q", "-m", "main")
        git("update-ref", "refs/remotes/origin/main", "HEAD")
        lines[19] = "diff --git a/no b/no\n"
        (repo / "a.rs").write_text("".join(lines))
        (repo / "gone.rs").unlink()
        git("mv", "old.rs", "new.rs")
        (repo / "picture.png").write_bytes(b"\x89PNG\0two")
        (repo / "caf\u00e9.md").write_text("new\n", encoding="utf-8")
        git("add", ".")
        git("commit", "-q", "-m", "the task")
        return repo

    def asked(self, repo, *, token="t0ken", theirs=(), others=({}, {})):
        note = io.StringIO()
        real = collab.run

        def run(args, **kwargs):
            if tuple(args) == ("gh", "auth", "token"):
                return subprocess.CompletedProcess(args, 0 if token else 1, stdout=token + "\n", stderr="")
            return real(args, **kwargs)

        with patch.object(collab, "run", side_effect=run), \
                patch.object(collab, "pr_file_rows", return_value=list(theirs)) as own, \
                patch.object(collab, "edits_of_other_prs", side_effect=[others]) as asked, \
                contextlib.redirect_stderr(note):
            known = collab.what_github_knows(repo, {"number": 9})
        return known, own, asked, note.getvalue()

    def test_the_branchs_files_are_read_as_github_lists_them(self):
        with tempfile.TemporaryDirectory() as directory:
            repo = self.branch(directory)
            known, own, asked, note = self.asked(repo, others=({7: {"a.rs": [(1, 2)]}}, {7: {9}}))
        self.assertEqual(note, "")
        # Three lines of context either side of line 20, as the check has it.
        self.assertEqual(known["ranges"], {
            "a.rs": [(17, 23)], "gone.rs": [(1, 1)], "new.rs": None, "picture.png": None,
            "caf\u00e9.md": [(0, 0)]})
        self.assertEqual(known["added_lines"]["a.rs"], ["diff --git a/no b/no"])
        self.assertEqual((known["other_ranges"], known["other_coordination"]),
                         ({7: {"a.rs": [(1, 2)]}}, {7: {9}}))
        asked.assert_called_once_with(collab.REPOSITORY, 9, sorted(known["ranges"]), "t0ken")
        own.assert_called_once_with(collab.REPOSITORY, 9, "t0ken")

    def test_a_patch_github_does_not_give_is_compared_whole(self):
        with tempfile.TemporaryDirectory() as directory:
            repo = self.branch(directory)
            known, *_ = self.asked(repo, theirs=[{"filename": "a.rs"}, {"filename": "not here any more"},
                                                 {"filename": "gone.rs", "patch": "@@ -1 +0,0 @@\n-one"}])
        self.assertIsNone(known["ranges"]["a.rs"])
        self.assertEqual(known["ranges"]["gone.rs"], [(1, 1)])
        self.assertNotIn("not here any more", known["ranges"])

    def test_when_github_cannot_be_asked_the_check_is_left_to_say_it(self):
        with tempfile.TemporaryDirectory() as directory:
            repo = self.branch(directory)
            self.assertEqual(self.asked(repo, token="")[0], {})
            known, _, _, note = self.asked(repo, others=collab.CommandError("GitHub API failed (403)"))
            self.assertEqual(known, {})
            self.assertIn("could not ask whose lines this task shares (GitHub API failed (403))", note)
            self.assertNotIn("t0ken", note)


class ShipAsksTheOverwriteGuard(unittest.TestCase):
    """The guard's check met 13 branches red in a day, each already marked
    ready. It reads only what the worktree has, so `ship` asks it first."""

    REFUSAL = ("::error title=overwrite-guard::deletes 30 recent lines from #1109 "
               "(Add the lens panel (#1109)). If replacing that work is intended, add "
               "'Supersedes: #1109' to the PR body; otherwise rebuild on top of it.")

    def asked(self, *, source=0, guard="GUARD = 1\n", verdict=0, said="", body_text="the description"):
        seen = {}

        def run(argv, **kwargs):
            if argv[0] == "git":
                seen["read"] = (tuple(argv), kwargs)
                return subprocess.CompletedProcess(argv, source, stdout=guard, stderr="")
            seen["ran"] = (tuple(argv), kwargs)
            tool, described = Path(argv[1]), Path(argv[argv.index("--body-file") + 1])
            seen["tool"] = tool.read_text(encoding="utf-8")
            seen["described"] = described.read_text(encoding="utf-8")
            seen["beside"] = tool.parent == described.parent
            seen["directory"] = tool.parent
            return subprocess.CompletedProcess(argv, verdict, stdout=said, stderr="")

        note = io.StringIO()
        with patch.object(collab, "run", side_effect=run), contextlib.redirect_stderr(note):
            errors = collab.ship_overwrite_errors(Path("/repo"), {"number": 9, "body": body_text})
        return errors, seen, note.getvalue()

    def test_mains_copy_of_the_guard_judges_this_branch_and_this_description(self):
        errors, seen, note = self.asked()
        self.assertEqual((errors, note), ([], ""))
        self.assertEqual(seen["read"], (
            ("git", "-C", "/repo", "show", "origin/main:tools/overwrite_guard.py"),
            {"check": False}))
        argv, kwargs = seen["ran"]
        self.assertEqual(argv[0], sys.executable)
        self.assertEqual(Path(argv[1]).name, "overwrite_guard.py")
        self.assertEqual(argv[2:7], ("--base", "origin/main", "--head", "HEAD", "--body-file"))
        self.assertEqual(kwargs, {"cwd": Path("/repo"), "check": False,
                                  "timeout": collab.OVERWRITE_SECONDS})
        # What ran is what `main` has, from a directory of its own that is
        # gone afterwards; the branch's copy is never the judge.
        self.assertEqual(seen["tool"], "GUARD = 1\n")
        self.assertEqual(seen["described"], "the description")
        self.assertTrue(seen["beside"])
        self.assertFalse(seen["directory"].exists())
        self.assertNotEqual(Path(argv[1]).resolve(),
                            (Path(collab.__file__).parent / "overwrite_guard.py").resolve())

    def test_a_refusal_is_said_in_the_guards_words_one_for_each(self):
        other = self.REFUSAL.replace("#1109", "#2200").replace("30", "41")
        errors, _, note = self.asked(verdict=1, said=f"base: origin/main\n{self.REFUSAL}\n{other}\n")
        self.assertEqual(note, "")
        self.assertEqual(len(errors), 2)
        self.assertEqual(errors[0], "the overwrite guard refuses this: "
                         + self.REFUSAL.split("::", 2)[2])
        self.assertIn("add 'Supersedes: #2200' to the PR body", errors[1])
        # A refusal in words this does not know is still a refusal.
        errors, _, _ = self.asked(verdict=1, said="something new\n")
        self.assertEqual(len(errors), 1)
        self.assertIn("the overwrite guard refuses this", errors[0])
        self.assertIn("tools/overwrite_guard.py", errors[0])

    def test_a_guard_that_cannot_judge_is_left_to_its_check(self):
        for code in (2, 124, -9):
            with self.subTest(code=code):
                errors, _, note = self.asked(verdict=code, said=self.REFUSAL)
                self.assertEqual(errors, [])
                self.assertIn(f"could not be asked here (exit {code})", note)
                self.assertEqual(note.count("\n"), 1)

    def test_a_guard_that_cannot_be_read_is_left_to_its_check(self):
        for changes in ({"source": 128}, {"guard": ""}, {"guard": "  \n"}):
            with self.subTest(**changes):
                errors, seen, note = self.asked(**changes)
                self.assertEqual((errors, note), ([], ""))
                self.assertNotIn("ran", seen)

    def test_a_description_with_nothing_in_it_is_an_empty_file(self):
        self.assertEqual(self.asked(body_text=None)[1]["described"], "")

    def test_ship_stops_on_it_and_says_every_reason_once(self):
        request = dict(pr("agent/m4-air/codex-47/government-cleanup-20261213T203022Z-a31f",
                          body(machine="m4-air") + "\n## What changed\n\nDone.\n"),
                       state="OPEN", title="t")
        refusal = "the overwrite guard refuses this: deletes 30 recent lines from #1109"
        with patch.object(collab, "what_github_knows", return_value={}), \
                patch.object(collab, "git", return_value=""), \
                patch.object(collab, "ship_overwrite_errors", return_value=[refusal, refusal]) as guard:
            errors = collab.ship_errors(Path("/repo"), request, request["headRefName"])
        self.assertEqual(errors, [refusal])
        guard.assert_called_once_with(Path("/repo"), request)

    @unittest.skipUnless(shutil.which("git"), "no git here")
    def test_the_real_guard_on_a_real_branch(self):
        """A repository made here: `main` gained forty lines in a pull request
        a moment ago, and this branch deletes them."""
        def git(*args):
            done = subprocess.run(
                ["git", "-C", str(tree), "-c", "user.name=CIVVIS", "-c",
                 "user.email=civvis@users.noreply.github.com", "-c", "commit.gpgsign=false",
                 *args], capture_output=True, text=True, timeout=60)
            self.assertEqual(done.returncode, 0, done.stderr)
            return done.stdout.strip()

        with tempfile.TemporaryDirectory() as raw:
            tree = Path(raw) / "tree"
            (tree / "tools").mkdir(parents=True)
            git("init", "-q", "-b", "main")
            shutil.copy(Path(collab.__file__).parent / "overwrite_guard.py", tree / "tools")
            (tree / "kept.txt").write_text("kept\n")
            git("add", "-A")
            git("commit", "-q", "-m", "Start")
            (tree / "lens.txt").write_text("".join(f"lens line {n}\n" for n in range(40)))
            git("add", "-A")
            git("commit", "-q", "-m", "Add the lens panel (#1109)")
            git("update-ref", "refs/remotes/origin/main", "HEAD")
            git("checkout", "-q", "-b", "task")
            (tree / "lens.txt").write_text("another design\n")
            git("commit", "-q", "-am", "Replace the lens panel")

            with contextlib.redirect_stderr(io.StringIO()) as note:
                errors = collab.ship_overwrite_errors(tree, {"body": "## What changed\n\nA new lens.\n"})
                self.assertEqual(len(errors), 1, errors)
                self.assertIn("deletes 40 recent lines from #1109", errors[0])
                self.assertIn("add 'Supersedes: #1109' to the PR body", errors[0])
                # Saying so is what the guard asks, and then it is taken.
                self.assertEqual(collab.ship_overwrite_errors(
                    tree, {"body": "## What changed\n\nA new lens.\n\nSupersedes: #1109\n"}), [])
                # A branch that deletes nothing young is taken as it is.
                git("checkout", "-q", "-b", "other", "origin/main")
                (tree / "kept.txt").write_text("kept\nand more\n")
                git("commit", "-q", "-am", "Add a line")
                self.assertEqual(collab.ship_overwrite_errors(tree, {"body": ""}), [])
            self.assertEqual(note.getvalue(), "")


@unittest.skipUnless(shutil.which("git"), "no git here")
class ACloneWhoseHistoryWasCut(unittest.TestCase):
    """One `git fetch --depth=1 origin <a commit already on main>` in a whole
    clone, as the gate's workflows do in theirs: made here for real."""

    def setUp(self):
        self.dir = tempfile.TemporaryDirectory(prefix="civvis-cut-")
        self.addCleanup(self.dir.cleanup)
        self.root = Path(self.dir.name)
        self.server = self.root / "server"
        self.server.mkdir()
        self.git(self.server, "init", "-q", "-b", "main")
        self.git(self.server, "config", "uploadpack.allowAnySHA1InWant", "true")
        for n in range(1, 9):
            (self.server / "engine.txt").open("a").write(f"line {n}\n")
            self.git(self.server, "add", "engine.txt")
            self.git(self.server, "commit", "-q", "-m", f"commit {n}")
        self.clone = self.root / "clone"
        self.git(self.root, "clone", "-q", f"file://{self.server}", str(self.clone))

    def git(self, where, *args, check=True):
        done = subprocess.run(
            ["git", "-C", str(where), "-c", "user.name=CIVVIS",
             "-c", "user.email=civvis@users.noreply.github.com", "-c", "commit.gpgsign=false",
             "-c", "protocol.file.allow=always", *args],
            capture_output=True, text=True, timeout=120)
        if check:
            self.assertEqual(done.returncode, 0, done.stderr)
        return done.stdout.strip()

    def cut_at(self, revision):
        # Named in the server: a commit behind an earlier cut has no name here.
        commit = self.git(self.server, "rev-parse", revision.replace("origin/", ""))
        self.git(self.clone, "fetch", "-q", "--no-tags", "--depth=1", "origin", commit)
        return commit

    def visible(self):
        return int(self.git(self.clone, "rev-list", "--count", "origin/main"))

    def mend(self, where=None):
        said = io.StringIO()
        with contextlib.redirect_stdout(said):
            removed = collab.mend_cut_history(where or self.clone)
        return removed, said.getvalue()

    def test_the_cut_is_what_one_depth_fetch_does(self):
        self.assertEqual(self.visible(), 8)
        self.cut_at("origin/main~3")
        self.assertEqual(self.visible(), 4, "the premise: history stops at the fetched commit")
        self.assertEqual(self.git(self.clone, "rev-parse", "--is-shallow-repository"), "true")

    def test_it_is_mended_and_nothing_is_fetched(self):
        self.cut_at("origin/main~3")
        self.cut_at("origin/main~5")      # Hidden behind the first until that one is gone.
        self.git(self.clone, "remote", "set-url", "origin", str(self.root / "nowhere"))
        removed, said = self.mend()
        self.assertEqual(removed, 2)
        self.assertEqual(self.visible(), 8)
        self.assertEqual(self.git(self.clone, "rev-parse", "--is-shallow-repository"), "false")
        self.assertFalse((self.clone / ".git" / "shallow").exists())
        self.assertFalse((self.clone / ".git" / "shallow.lock").exists())
        self.assertIn("was cut at 2 commits", said)
        self.assertIn("whole again: 8 commits", said)
        self.assertIn("Do not fetch with --depth", said)
        self.assertEqual(self.git(self.clone, "fsck", "--connectivity-only"), "")
        # Whole: nothing to do, nothing said, as in a clone that never was cut.
        self.assertEqual(self.mend(), (0, ""))

    def test_every_worktree_of_the_clone_is_mended_from_any_of_them(self):
        other = self.root / "worktree"
        self.git(self.clone, "worktree", "add", "-q", "-b", "task", str(other), "origin/main")
        self.cut_at("origin/main~2")
        self.assertEqual(int(self.git(other, "rev-list", "--count", "HEAD")), 3)
        removed, _ = self.mend(other)
        self.assertEqual(removed, 1)
        self.assertEqual(int(self.git(other, "rev-list", "--count", "HEAD")), 8)
        self.assertEqual(self.visible(), 8)

    def test_a_tip_that_is_not_mains_keeps_its_entry(self):
        """A pull request fetched one commit deep: its history is not here,
        and its entry is what says so."""
        self.git(self.server, "checkout", "-q", "-b", "side")
        for n in (1, 2):
            (self.server / "side.txt").open("a").write(f"side {n}\n")
            self.git(self.server, "add", "side.txt")
            self.git(self.server, "commit", "-q", "-m", f"side {n}")
        side = self.git(self.server, "rev-parse", "side")
        self.git(self.clone, "fetch", "-q", "--no-tags", "--depth=1", "origin",
                 "+refs/heads/side:refs/remotes/pr/1")
        cut = self.cut_at("origin/main~4")
        self.assertEqual(self.visible(), 5)
        removed, said = self.mend()
        self.assertEqual(removed, 1)
        self.assertIn("was cut at 1 commit ", said)
        self.assertEqual(self.visible(), 8)
        self.assertEqual((self.clone / ".git" / "shallow").read_text().split(), [side])
        self.assertNotIn(cut, (self.clone / ".git" / "shallow").read_text())
        self.assertEqual(int(self.git(self.clone, "rev-list", "--count", "pr/1")), 1)

    def test_a_clone_made_shallow_on_purpose_is_left_as_it_is(self):
        shallow = self.root / "shallow"
        self.git(self.root, "clone", "-q", "--depth", "3", f"file://{self.server}", str(shallow))
        before = (shallow / ".git" / "shallow").read_text()
        self.assertEqual(self.mend(shallow), (0, ""))
        self.assertEqual((shallow / ".git" / "shallow").read_text(), before)
        self.assertEqual(int(self.git(shallow, "rev-list", "--count", "origin/main")), 3)

    def test_it_waits_when_git_holds_the_lock(self):
        self.cut_at("origin/main~3")
        lock = self.clone / ".git" / "shallow.lock"
        lock.write_text("git is writing\n")
        before = (self.clone / ".git" / "shallow").read_text()
        self.assertEqual(self.mend(), (0, ""))
        self.assertEqual((self.clone / ".git" / "shallow").read_text(), before)
        self.assertEqual(lock.read_text(), "git is writing\n", "another writer's lock is not taken")
        lock.unlink()
        self.assertEqual(self.mend()[0], 1)
        self.assertEqual(self.visible(), 8)

    def test_a_walk_that_fails_or_never_ends_mends_nothing(self):
        self.cut_at("origin/main~3")
        before = (self.clone / ".git" / "shallow").read_text()
        # A walk that died part of the way had still listed the cut commit.
        failed = subprocess.CompletedProcess([], 128, stdout=before, stderr="fatal")
        for what in ({"return_value": failed},
                     {"side_effect": subprocess.TimeoutExpired("git", 1)},
                     {"side_effect": OSError("no git")}):
            with self.subTest(**what), patch.object(collab.subprocess, "run", **what) as walk:
                with patch.object(collab, "git", return_value=str(self.clone / ".git" / "shallow")):
                    self.assertEqual(self.mend(), (0, ""))
                walk.assert_called_once()
                self.assertEqual(walk.call_args.kwargs["timeout"], collab.MEND_SECONDS)
                self.assertEqual(Path(walk.call_args.kwargs["env"]["GIT_SHALLOW_FILE"]).name, "shallow")
            self.assertEqual((self.clone / ".git" / "shallow").read_text(), before)

    def test_a_walk_of_the_files_that_fails_or_never_ends_mends_nothing(self):
        self.cut_at("origin/main~3")
        before = (self.clone / ".git" / "shallow").read_text()
        run = subprocess.run
        for answer in (subprocess.CompletedProcess([], 128, stdout=before, stderr="fatal"),
                       subprocess.TimeoutExpired("git", 1)):
            def only_the_files(command, answer=answer, **options):
                if "--objects" not in command:
                    return run(command, **options)
                if isinstance(answer, Exception):
                    raise answer
                return answer
            with self.subTest(answer=answer), \
                    patch.object(collab.subprocess, "run", side_effect=only_the_files) as ran:
                self.assertEqual(self.mend(), (0, ""))
                self.assertEqual(sum("--objects" in call.args[0] for call in ran.call_args_list), 1)
            self.assertEqual((self.clone / ".git" / "shallow").read_text(), before)

    def test_an_entry_that_is_not_mains_costs_no_walk_of_the_files(self):
        """The `ledger` branch is fetched one commit deep, so its entry is in a
        clone that reads it. Each `start` and `ship` listed every file in
        `main`'s history for it, which ran for two minutes, to its limit, in a
        clone that fetches files only when it needs them (2026-12-24)."""
        self.git(self.server, "checkout", "-q", "--orphan", "ledger")
        self.git(self.server, "commit", "-q", "-m", "ledger: a game")
        self.git(self.clone, "fetch", "-q", "--no-tags", "--depth=1", "origin",
                 "+refs/heads/ledger:refs/remotes/origin/ledger")
        before = (self.clone / ".git" / "shallow").read_text()
        self.assertEqual(before.split(), [self.git(self.server, "rev-parse", "ledger")])
        with patch.object(collab.subprocess, "run", wraps=subprocess.run) as ran:
            self.assertEqual(self.mend(), (0, ""))
        walks = [call.args[0][3:] for call in ran.call_args_list if "rev-list" in call.args[0]]
        self.assertEqual(walks, [["rev-list", "origin/main"]])
        self.assertEqual((self.clone / ".git" / "shallow").read_text(), before)

    def test_a_whole_clone_is_not_walked_at_all(self):
        with patch.object(collab.subprocess, "run", wraps=subprocess.run) as ran:
            self.assertEqual(self.mend(), (0, ""))
        self.assertEqual([call.args[0][3:5] for call in ran.call_args_list],
                         [["rev-parse", "--git-path"]])
        self.assertEqual(self.mend(self.root / "nowhere"), (0, ""))   # Not a repository.
        # Nor is a clone whose file names no commit.
        (self.clone / ".git" / "shallow").write_text("\n")
        with patch.object(collab.subprocess, "run", wraps=subprocess.run) as ran:
            self.assertEqual(self.mend(), (0, ""))
        self.assertEqual(len(ran.call_args_list), 1)

    def test_ship_mends_before_it_asks_what_the_branch_changes(self):
        source = Path(collab.__file__).read_text(encoding="utf-8")
        ship = source[source.index("def ship_task("):]
        ship = ship[:ship.index("\ndef ", 1)]
        self.assertLess(ship.index("fetch_main(root)"), ship.index("mend_cut_history(root)"))
        self.assertLess(ship.index("mend_cut_history(root)"), ship.index('"origin/main...HEAD"'))
        self.assertLess(ship.index("mend_cut_history(root)"), ship.index("ship_errors(root, pr, branch)"))
        start = source[source.index("def start_task("):]
        start = start[:start.index("\ndef ", 1)]
        self.assertLess(start.index("refresh_repository(root"), start.index("mend_cut_history(root)"))
        self.assertLess(start.index("mend_cut_history(root)"), start.index('"worktree", "add"'))


class ShipTests(unittest.TestCase):
    def test_current_pr_names_the_branch_for_repo_scoped_gh(self):
        branch = "agent/m/a/task-20260723T210500Z-a31f"
        with (
            patch.object(collab, "git", return_value=branch),
            patch.object(collab, "gh_json", return_value={"number": 9}) as gh,
        ):
            self.assertEqual(collab.current_pr(Path.cwd()), {"number": 9})
        self.assertEqual(gh.call_args.args[0][2], branch)

    def test_pr_head_waits_for_the_pr_view_to_observe_the_pushed_ref(self):
        branch = "agent/m/a/task-20260723T210500Z-a31f"
        with (
            patch.object(
                collab,
                "current_pr",
                side_effect=[{"headRefOid": "old"}, {"headRefOid": "new"}],
            ),
            patch.object(collab, "remote_heads", return_value={branch: "new"}),
            patch.object(collab.time, "sleep"),
        ):
            result = collab.wait_for_pr_head(
                Path.cwd(),
                branch,
                "new",
                deadline=collab.time.monotonic() + 1,
                poll_seconds=0,
            )
        self.assertEqual(result["headRefOid"], "new")

    def test_pr_head_wait_stops_when_auto_merge_closes_the_pr(self):
        branch = "agent/m/a/task-20260723T210500Z-a31f"
        merged = {
            "number": 9,
            "state": "MERGED",
            "headRefOid": "old",
            "mergeCommit": {"oid": "squash123"},
        }
        with (
            patch.object(collab, "current_pr", return_value=merged),
            patch.object(collab, "remote_heads") as remote_heads,
        ):
            result = collab.wait_for_pr_head(
                Path.cwd(),
                branch,
                "new",
                deadline=collab.time.monotonic() + 1,
                poll_seconds=0,
            )
        self.assertEqual(result, merged)
        remote_heads.assert_not_called()

    def test_only_a_merged_pr_exposes_its_squash_commit(self):
        self.assertEqual(
            collab.pr_merge_sha(
                {"state": "MERGED", "mergeCommit": {"oid": "squash123"}}
            ),
            "squash123",
        )
        self.assertEqual(
            collab.pr_merge_sha(
                {"state": "OPEN", "mergeCommit": {"oid": "premature"}}
            ),
            "",
        )

    def test_ship_requires_a_finished_summary_and_every_checkbox(self):
        draft = {
            "state": "OPEN",
            "headRefName": "agent/m/a/task-20260723T210500Z-a31f",
            "body": "## What changed\n\nDraft claim; implementation is in "
                    "progress.\n\n" + validation_block(checked=False),
        }
        errors = collab.ship_pr_errors(draft, draft["headRefName"])
        self.assertTrue(any("checkbox" in error for error in errors))
        self.assertTrue(any("What changed" in error for error in errors))

    def test_ship_accepts_a_documented_validated_feature(self):
        finished = {
            "state": "OPEN",
            "headRefName": "agent/m/a/task-20260723T210500Z-a31f",
            "body": "## What changed\n\nAdded the fast shipping path.\n\n"
                    + validation_block(checked=True),
        }
        self.assertEqual(
            collab.ship_pr_errors(finished, finished["headRefName"]), []
        )

    def test_explicit_merge_race_accepts_the_auto_merged_pr(self):
        """Auto-merge can land after the successful-check poll but before PUT."""
        merged = {
            "state": "MERGED",
            "mergeCommit": {"oid": "squash123"},
        }
        with (
            patch.object(collab, "gh_api_write", return_value=None) as write,
            patch.object(collab, "current_pr", return_value=merged),
        ):
            result = collab.merge_pr_or_observe_auto_merge(
                Path.cwd(), number=9, local_head="head123"
            )
        self.assertEqual(result, "squash123")
        write.assert_called_once_with(
            "PUT", f"repos/{collab.REPOSITORY}/pulls/9/merge",
            {"merge_method": "squash", "sha": "head123"}, check=False,
        )

    def test_in_progress_auto_merge_is_rechecked_not_called_a_failure(self):
        still_open = {"state": "OPEN", "mergeCommit": {"oid": "not-yet"}}
        with (
            patch.object(collab, "gh_api_write", return_value=None),
            patch.object(collab, "current_pr", return_value=still_open),
        ):
            result = collab.merge_pr_or_observe_auto_merge(
                Path.cwd(), number=9, local_head="head123"
            )
        self.assertIsNone(result)

    def test_explicit_merge_uses_its_returned_squash_commit(self):
        with (
            patch.object(collab, "gh_api_write",
                         return_value={"merged": True, "sha": "squash123"}),
            patch.object(collab, "current_pr") as current,
        ):
            result = collab.merge_pr_or_observe_auto_merge(
                Path.cwd(), number=9, local_head="head123"
            )
        self.assertEqual(result, "squash123")
        current.assert_not_called()

    def test_real_merge_rejection_still_names_the_reason(self):
        open_pr = {"state": "OPEN", "mergeCommit": {"oid": "not-yet"}}
        with (
            patch.object(collab, "gh_api_write",
                         return_value={"merged": False, "message": "not mergeable"}),
            patch.object(collab, "current_pr", return_value=open_pr),
        ):
            with self.assertRaisesRegex(collab.CommandError, "not mergeable"):
                collab.merge_pr_or_observe_auto_merge(
                    Path.cwd(), number=9, local_head="head123"
                )

    def test_required_checks_use_the_newest_run_for_each_name(self):
        rows = [
            {
                "name": "cargo-test",
                "startedAt": "2026-07-23T22:30:00Z",
                "status": "COMPLETED",
                "conclusion": "FAILURE",
            },
            {
                "name": "cargo-test",
                "startedAt": "2026-07-23T22:35:00Z",
                "status": "COMPLETED",
                "conclusion": "SUCCESS",
            },
            {
                "name": "collaboration-policy",
                "startedAt": "2026-07-23T22:35:01Z",
                "status": "COMPLETED",
                "conclusion": "SUCCESS",
            },
        ]
        self.assertEqual(
            collab.required_check_state(
                green_rows_for_unmentioned_required(rows)), ("success", []))

    def test_ready_transition_does_not_reuse_an_old_draft_policy_check(self):
        rows = [
            {
                "name": "cargo-test",
                "startedAt": "2026-07-23T22:35:00Z",
                "status": "COMPLETED",
                "conclusion": "SUCCESS",
            },
            {
                "name": "collaboration-policy",
                "startedAt": "2026-07-23T22:34:00Z",
                "status": "COMPLETED",
                "conclusion": "SUCCESS",
            },
        ]
        self.assertEqual(
            collab.required_check_state(
                green_rows_for_unmentioned_required(rows),
                minimum_started={"collaboration-policy": "2026-07-23T22:35:00Z"},
            ),
            ("pending", ["collaboration-policy"]),
        )

    def test_pending_and_failed_checks_are_distinct(self):
        pending = [
            {
                "name": "cargo-test",
                "startedAt": "2026-07-23T22:35:00Z",
                "status": "IN_PROGRESS",
                "conclusion": "",
            }
        ]
        self.assertEqual(
            collab.required_check_state(pending),
            ("pending", sorted(collab.REQUIRED_CHECKS)),
        )
        failed = pending + [
            {
                "name": "collaboration-policy",
                "startedAt": "2026-07-23T22:35:01Z",
                "status": "COMPLETED",
                "conclusion": "FAILURE",
            }
        ]
        self.assertEqual(
            collab.required_check_state(
                green_rows_for_unmentioned_required(failed)),
            ("failed", ["collaboration-policy"]),
        )

    def test_a_cancelled_check_is_retryable_not_a_failure(self):
        """A cancelled run reached no verdict, and nothing re-starts it.

        This is the shape that stranded PR #1933: `cargo-test` was superseded
        by its own concurrency group, ended CANCELLED, and armed auto-merge
        then waited for a green check that could never arrive. Reporting it as
        a failure blames the tree for something the tree did not do; reporting
        it as pending waits forever.
        """
        for conclusion in ("CANCELLED", "TIMED_OUT", "STALE"):
            with self.subTest(conclusion=conclusion):
                rows = [
                    {
                        "name": "cargo-test",
                        "startedAt": "2026-08-18T00:52:20Z",
                        "status": "COMPLETED",
                        "conclusion": conclusion,
                    },
                    {
                        "name": "collaboration-policy",
                        "startedAt": "2026-08-18T00:52:21Z",
                        "status": "COMPLETED",
                        "conclusion": "SUCCESS",
                    },
                ]
                self.assertEqual(
                    collab.required_check_state(rows),
                    ("retryable", ["cargo-test"]),
                )

    def test_a_real_failure_outranks_a_cancellation_beside_it(self):
        """Report the verdict the tree earned, not the noise next to it."""
        rows = [
            {
                "name": "cargo-test",
                "startedAt": "2026-08-18T00:52:20Z",
                "status": "COMPLETED",
                "conclusion": "CANCELLED",
            },
            {
                "name": "collaboration-policy",
                "startedAt": "2026-08-18T00:52:21Z",
                "status": "COMPLETED",
                "conclusion": "FAILURE",
            },
        ]
        self.assertEqual(
            collab.required_check_state(rows),
            ("failed", ["collaboration-policy"]),
        )

    def test_a_cancellation_outranks_a_pending_sibling(self):
        """Dispatch the re-run now; the sibling can keep running meanwhile."""
        rows = [
            {
                "name": "cargo-test",
                "startedAt": "2026-08-18T00:52:20Z",
                "status": "COMPLETED",
                "conclusion": "CANCELLED",
            },
            {
                "name": "collaboration-policy",
                "startedAt": "2026-08-18T00:52:21Z",
                "status": "IN_PROGRESS",
                "conclusion": "",
            },
        ]
        self.assertEqual(
            collab.required_check_state(rows),
            ("retryable", ["cargo-test"]),
        )

    def test_check_run_id_reads_the_run_not_the_job(self):
        """`gh` hands back the job URL; only the run can be re-dispatched."""
        self.assertEqual(
            collab.check_run_id(
                {
                    "detailsUrl": "https://civvis.ai/github"
                    "/actions/runs/32086139697/job/95570795617"
                }
            ),
            "32086139697",
        )
        # A status context from outside Actions has nothing to re-dispatch.
        self.assertIsNone(
            collab.check_run_id({"detailsUrl": "https://example.com/scan/17"})
        )
        self.assertIsNone(collab.check_run_id({}))

    def test_rerun_targets_the_newest_run_of_the_named_check(self):
        calls: list = []

        def fake_write(method, path, payload, *, check=True):
            calls.append((method, path))
            return {}

        rows = [
            {
                "name": "cargo-test",
                "startedAt": "2026-08-18T00:49:31Z",
                "detailsUrl": "https://github.com/o/r/actions/runs/111/job/1",
            },
            {
                "name": "cargo-test",
                "startedAt": "2026-08-18T00:52:20Z",
                "detailsUrl": "https://github.com/o/r/actions/runs/222/job/2",
            },
            {
                "name": "overwrite-guard",
                "startedAt": "2026-08-18T00:52:20Z",
                "detailsUrl": "https://github.com/o/r/actions/runs/333/job/3",
            },
        ]
        original = collab.gh_api_write
        collab.gh_api_write = fake_write
        try:
            self.assertTrue(collab.rerun_required_check(rows, "cargo-test"))
            # An advisory check: `ship` does not gate on it, so it must not
            # spend CI re-running it either. This case named `rust-quality`
            # until it became required — and being required is exactly what
            # earns a check the retry, because a cancelled run reaches no
            # verdict and GitHub restarts nothing on its own.
            self.assertFalse(collab.rerun_required_check(rows, "overwrite-guard"))
            self.assertFalse(collab.rerun_required_check([], "cargo-test"))
        finally:
            collab.gh_api_write = original
        # The jobs without a verdict, and no job that has one.
        self.assertEqual(len(calls), 1)
        self.assertEqual(calls[0][0], "POST")
        self.assertTrue(calls[0][1].endswith("/actions/runs/222/rerun-failed-jobs"))
        # The whole run where GitHub will not start those alone.
        with mock.patch.object(collab, "gh_api_write", side_effect=[None, {}]) as write:
            self.assertTrue(collab.rerun_required_check(rows, "cargo-test"))
        self.assertEqual([call.args[1].rsplit("/", 1)[1] for call in write.call_args_list],
                         ["rerun-failed-jobs", "rerun"])
        with mock.patch.object(collab, "gh_api_write", return_value=None):
            self.assertFalse(collab.rerun_required_check(rows, "cargo-test"))

    def test_a_pin_only_edit_is_not_a_real_collision(self):
        """The source-contract pin collides by construction; see SOURCE_CONTRACT_PIN."""
        pin_only = [
            "/// #999 does a thing behind a flag. A compatibility re-pin.",
            "const ANCHOR_BEHAVIOUR_FNV: u64 = 0xdead_beef_dead_beef;",
        ]
        self.assertTrue(collab.is_pin_only_edit(pin_only))
        self.assertEqual(
            collab.drop_pin_only_collisions(
                ["src/main.rs"], {"src/main.rs": pin_only}
            ),
            [],
        )

    def test_a_real_main_rs_edit_still_collides(self):
        """Exempting the pin must not exempt the file it lives in."""
        with_real_code = [
            "const ANCHOR_BEHAVIOUR_FNV: u64 = 0xdead_beef_dead_beef;",
            "    let entrants = parse_tournament_entrants(spec)?;",
        ]
        self.assertFalse(collab.is_pin_only_edit(with_real_code))
        self.assertEqual(
            collab.drop_pin_only_collisions(
                ["src/main.rs"], {"src/main.rs": with_real_code}
            ),
            ["src/main.rs"],
        )

    def test_other_files_are_never_exempted(self):
        """Only src/main.rs carries the pin; nothing else may claim the exemption."""
        self.assertEqual(
            collab.drop_pin_only_collisions(
                ["src/elo.rs"],
                {"src/elo.rs": ["const ANCHOR_BEHAVIOUR_FNV: u64 = 0x1;"]},
            ),
            ["src/elo.rs"],
        )

    def test_an_edit_that_never_touches_the_pin_is_not_pin_only(self):
        """A doc-comment-only change to main.rs is a real edit, not a re-pin."""
        self.assertFalse(collab.is_pin_only_edit(["/// just a comment"]))
        self.assertFalse(collab.is_pin_only_edit([]))

    def test_exact_live_revision_is_accepted_without_git_lookup(self):
        self.assertTrue(
            collab.deployed_commit_covers(
                Path.cwd(), "abc1234", "abc1234567890"
            )
        )


class AProgramThisMachineLacksTests(unittest.TestCase):
    """`run` answers a missing program as it answers a failed one."""

    ABSENT = "civvis-no-such-program-b757"

    def test_it_is_a_command_error_that_names_the_program(self):
        with self.assertRaises(collab.CommandError) as raised:
            collab.run((self.ABSENT, "check", "--locked"))
        self.assertEqual(
            str(raised.exception),
            f"{self.ABSENT} check --locked failed: `{self.ABSENT}` is not installed, "
            "or not on this shell's PATH",
        )

    def test_it_is_one_even_where_a_failure_would_be_tolerated(self):
        """`check=False` means "tell me the exit code"; there is none."""
        with tempfile.TemporaryDirectory() as directory:
            with self.assertRaises(collab.CommandError) as raised:
                collab.run((self.ABSENT,), cwd=Path(directory), check=False, capture=False)
        self.assertIn(f"`{self.ABSENT}` is not installed", str(raised.exception))

    def test_a_directory_that_is_not_there_is_not_blamed_on_the_program(self):
        with tempfile.TemporaryDirectory() as directory:
            gone = Path(directory) / "gone"
            with self.assertRaises(collab.CommandError) as raised:
                collab.run(("git", "status"), cwd=gone)
        self.assertEqual(str(raised.exception), f"git status failed: no directory {gone}")

    def test_the_tool_ends_with_one_line_and_no_traceback(self):
        def lacks(args):
            return collab.run((self.ABSENT, "pr", "view"))

        parsed = collab.argparse.Namespace(command="ship", func=lacks)
        with mock.patch.object(collab.argparse.ArgumentParser, "parse_args", return_value=parsed), \
                contextlib.redirect_stderr(io.StringIO()) as said:
            verdict = collab.main([])
        self.assertNotEqual(verdict, 0)
        self.assertEqual(
            said.getvalue(),
            f"ERROR: {self.ABSENT} pr view failed: `{self.ABSENT}` is not installed, "
            "or not on this shell's PATH\n",
        )


class ApplesPythonTests(unittest.TestCase):
    """The five-minute job runs on whichever Python last ran `start`, and on a
    Mac `python3` is the system's 3.9. The gate runs 3.12, so it cannot meet
    what 3.9 lacks.

    On 2026-12-29 one `zip(strict=True)` ended that job with a TypeError after
    such a `start`: `main` still moved, but there was no heartbeat and no newer
    push guard was put in place, until a `start` under a newer Python.
    """

    #: Calls that need Python 3.10 or later, as (function, keyword).
    NEWER = {("zip", "strict"), ("dataclass", "slots"), ("dataclass", "kw_only")}

    def newer_calls(self, source):
        # Syntax first: a `match` or a parenthesized `with` is refused here.
        for node in ast.walk(ast.parse(source, feature_version=(3, 9))):
            if isinstance(node, ast.Call):
                name = getattr(node.func, "id", getattr(node.func, "attr", ""))
                for keyword in node.keywords:
                    if (name, keyword.arg) in self.NEWER:
                        yield f"line {node.lineno}: {name}({keyword.arg}=...)"

    def test_neither_file_needs_a_newer_python(self):
        for name in ("civvis_collab.py", "civvis_push_guard.py"):
            with self.subTest(file=name):
                source = (Path(collab.__file__).parent / name).read_text(encoding="utf-8")
                self.assertEqual(list(self.newer_calls(source)), [])

    def test_a_newer_call_is_found(self):
        self.assertEqual(list(self.newer_calls("x = 1\nzip(a, b, strict=True)\n")),
                         ["line 2: zip(strict=...)"])
        self.assertEqual(list(self.newer_calls("zip(a, b)\n")), [])


class LayoutBeforeThePushTests(unittest.TestCase):
    """`ship` passes on what the gate's own tool says about layout."""

    def test_the_tools_advice_is_an_error_and_its_silence_is_none(self):
        import rust_quality

        for advice, errors in (("run `rustfmt`", ["run `rustfmt`"]), ("", [])):
            with mock.patch.object(rust_quality, "layout_advice", return_value=advice) as asked:
                self.assertEqual(collab.layout_errors(Path("/repo")), errors)
            asked.assert_called_once_with(Path("/repo"))

    def test_without_the_tool_there_is_nothing_to_ask(self):
        with mock.patch.dict(sys.modules, {"rust_quality": None}):
            self.assertEqual(collab.layout_errors(Path("/repo")), [])


class ClaimsBeforeThePushTests(unittest.TestCase):
    """A push whose files the pull request does not claim, told on this machine."""

    TIP = "2" * 40

    def refusal(self, *changed, rows=None, answer=0, out=None):
        """What a push is told when it changes `changed[0]`, and `changed[1]`
        once `main` has been fetched again; and what was run to tell it."""
        seen = [list(names) for names in changed]
        ran = []

        def git(repo, *args, **kwargs):
            self.assertEqual(args[-1], f"origin/main...{self.TIP}")
            return "\n".join(seen.pop(0) if len(seen) > 1 else seen[0])

        def run(args, **kwargs):
            ran.append(tuple(args))
            self.assertEqual(kwargs["timeout"], collab.CLAIM_READ_SECONDS)
            told = json.dumps([{"number": 9, "body": body()}] if rows is None else rows)
            return subprocess.CompletedProcess(args, answer, stdout=told if out is None else out,
                                               stderr="")

        with mock.patch.object(collab, "git", git), mock.patch.object(collab, "run", run):
            said = collab.claim_refusal(Path("/repo"), BRANCH, self.TIP)
        return said, ran

    def test_an_unclaimed_file_is_refused_with_the_command_that_claims_it(self):
        said, _ = self.refusal(["src/game.rs", "tools/a b.py", "beta/x_test.py"])
        self.assertIn("PR #9 does not claim tools/a b.py, beta/x_test.py", said)
        self.assertNotIn("src/game.rs", said)
        self.assertTrue(said.endswith("civvis_collab.py claim 'tools/a b.py' beta/x_test.py"), said)

    def test_it_refuses_exactly_what_the_required_check_would(self):
        for files in (["src/game.rs"], ["data/a/b.json"], ["src/game.rs", "web/app.js"], ["docs/x.md"]):
            with self.subTest(files=files):
                errors = collab.validate_pr(pr(BRANCH, body()), files=files, commit_subjects=[])
                self.assertEqual(bool(self.refusal(files)[0]),
                                 any("changed path is not claimed" in e for e in errors))

    def test_an_empty_claim_asks_github_nothing(self):
        self.assertEqual(self.refusal([]), ("", []))

    def test_a_claimed_push_asks_once_and_fetches_nothing(self):
        said, ran = self.refusal(["src/game.rs", "data/governments.json"])
        self.assertEqual(said, "")
        self.assertEqual([args[:3] for args in ran], [("gh", "pr", "list")])

    def test_files_of_a_main_this_clone_had_not_fetched_are_not_the_tasks(self):
        said, ran = self.refusal(["src/game.rs", "web/app.js"], ["src/game.rs"])
        self.assertEqual(said, "")
        self.assertIn("fetch", ran[-1])

    def test_nothing_is_refused_when_it_cannot_be_told(self):
        for case in ({"answer": 1}, {"rows": []}, {"out": ""},
                     {"rows": [{"number": 9, "body": body(), "isCrossRepository": True}]},
                     {"rows": [{"number": 9, "body": ""}]},
                     {"rows": [{"number": n, "body": body()} for n in (9, 10)]}):
            with self.subTest(case=case):
                self.assertEqual(self.refusal(["web/app.js"], **case)[0], "")

    def test_a_long_list_is_cut(self):
        said, _ = self.refusal([f"web/{n}.js" for n in range(15)])
        self.assertIn("web/11.js and 3 more", said)
        self.assertNotIn("web/12.js", said)

    def test_a_claim_is_added_and_nothing_else_of_the_description_changes(self):
        quoted = "- Claimed paths: `quoted/**`"
        text = f"```\n{quoted}\n```\n" + body() + f"\n## Notes\n\n{quoted}\n"
        told = collab.with_claimed_paths(text, ["web/app.js", "data/x.json", "src/game.rs"])
        self.assertEqual(collab.split_paths(collab.parse_claims(told)["paths"]),
                         ["src/game.rs", "data/**", "web/app.js"])
        before, after = text.splitlines(), told.splitlines()
        self.assertEqual(len(before), len(after))
        self.assertEqual(sum(a != b for a, b in zip(before, after)), 1)
        self.assertTrue(told.endswith("\n"))
        self.assertEqual(collab.with_claimed_paths(told, ["web/app.js"]), told)

    def test_a_claim_left_empty_is_filled(self):
        for left in ("", "TODO", "none"):
            with self.subTest(left=left):
                told = collab.with_claimed_paths(body(paths=left), ["web/app.js"])
                self.assertEqual(collab.parse_claims(told)["paths"], "web/app.js")

    def test_a_claim_that_cannot_be_made_is_said(self):
        with self.assertRaisesRegex(collab.CommandError, "invalid claimed path"):
            collab.with_claimed_paths(body(), ["**"])
        with self.assertRaisesRegex(collab.CommandError, "no '- Claimed paths:' line"):
            collab.with_claimed_paths("## Ownership claim\n\n- Task: x\n", ["web/app.js"])

    def test_the_command_edits_this_tasks_pull_request(self):
        def claim(view, *paths):
            with mock.patch.object(collab, "repo_root", return_value=Path("/repo")), \
                    mock.patch.object(collab, "git", return_value=BRANCH), \
                    mock.patch.object(collab, "gh_json", return_value=view), \
                    mock.patch.object(collab, "run") as ran, \
                    contextlib.redirect_stdout(io.StringIO()):
                args = collab.build_parser().parse_args(["claim", *paths])
                self.assertEqual(args.func(args), 0)
            return [call.args[0] for call in ran.call_args_list]

        view = {"number": 9, "body": body(), "state": "OPEN"}
        self.assertEqual(claim(view, "src/game.rs"), [])
        (sent,) = claim(view, "web/app.js")
        self.assertEqual(sent[:4], ("gh", "pr", "edit", "9"))
        self.assertIn("web/app.js", collab.parse_claims(sent[-1])["paths"])
        with self.assertRaisesRegex(collab.CommandError, "not open"):
            claim({**view, "state": "MERGED"}, "web/app.js")


class DeletionsBeforeThePushTests(unittest.TestCase):
    """A push that deletes another pull request's recent lines without saying
    so, told on this machine and not by a red check and a mail."""

    TIP = "2" * 40
    SAID = ("deletes 39 recent lines from #10534 (Run the order planner in memory (#10534)). If "
            "replacing that work is intended, add 'Supersedes: #10534' to the PR body; otherwise "
            "rebuild on top of it.")

    def refusal(self, *verdicts, rows=None, answer=0):
        """What the push is told when the guard says `verdicts[0]` of an empty
        description and `verdicts[1]` of the real one; and what was asked."""
        asked, ran = [], []

        def verdict(repo, description, tip, seconds):
            asked.append(description)
            self.assertEqual((tip, seconds), (self.TIP, collab.OVERWRITE_PUSH_SECONDS))
            return verdicts[len(asked) - 1], ""

        def run(args, **kwargs):
            ran.append(tuple(args))
            self.assertEqual(kwargs["timeout"], collab.CLAIM_READ_SECONDS)
            told = json.dumps([{"number": 9, "body": "the description"}] if rows is None else rows)
            return subprocess.CompletedProcess(args, answer, stdout=told, stderr="")

        with mock.patch.object(collab, "overwrite_verdict", verdict), \
                mock.patch.object(collab, "run", run):
            said = collab.overwrite_refusal(Path("/repo"), BRANCH, self.TIP)
        return said, asked, ran

    def test_a_push_that_deletes_nothing_recent_asks_github_nothing(self):
        self.assertEqual(self.refusal([]), ("", [""], []))

    def test_a_refusal_names_the_work_and_the_command(self):
        other = self.SAID.replace("#10534", "#10746").replace("39", "26")
        said, asked, ran = self.refusal([self.SAID], [self.SAID, other])
        self.assertEqual(asked, ["", "the description"])
        self.assertIn("fetch", ran[-1])
        self.assertTrue(said.startswith(
            "PR #9 deletes 39 recent lines from #10534 (Run the order planner in memory (#10534)); "
            "it deletes 26 recent lines from #10746 ("), said)
        self.assertNotIn("PR body", said)
        self.assertTrue(said.endswith("civvis_collab.py supersedes 10534 10746"), said)

    def test_a_refusal_in_words_it_does_not_know_is_still_one(self):
        said, _, _ = self.refusal(["something new"], ["something new"])
        self.assertTrue(said.startswith("PR #9 something new. "), said)
        self.assertTrue(said.endswith("supersedes <number>"), said)

    def test_a_description_that_says_so_is_taken(self):
        said, asked, _ = self.refusal([self.SAID], [])
        self.assertEqual((said, asked), ("", ["", "the description"]))

    def test_nothing_is_refused_when_it_cannot_be_told(self):
        for case in ({"answer": 1}, {"rows": []}, {"rows": [{"number": n, "body": ""} for n in (9, 10)]},
                     {"rows": [{"number": 9, "body": "", "isCrossRepository": True}]}):
            with self.subTest(case=case):
                self.assertEqual(self.refusal([self.SAID], [self.SAID], **case)[:2], ("", [""]))

    def test_the_line_goes_above_the_checklist_and_nothing_else_changes(self):
        text = "```\n## Validation\n```\n## What changed\n\nA lens.\n\n## Validation\n\n- [ ] x\n"
        told = collab.with_replaced_work(text, ["10534", "#10746", "10534", "0123abcde"])
        said = "Supersedes: #10534, #10746, 0123abcde\n\n"
        self.assertEqual(told, text.replace("A lens.\n\n", "A lens.\n\n" + said))
        self.assertEqual(collab.with_replaced_work(told, ["#10746"]), told)
        # A longer number is another pull request, as it is to the guard.
        self.assertIn("Supersedes: #1053\n", collab.with_replaced_work(told, ["1053"]))
        self.assertEqual(collab.with_replaced_work("", ["7"]), "Supersedes: #7\n")
        self.assertEqual(collab.with_replaced_work("A lens.", ["7"]), "A lens.\n\nSupersedes: #7\n")
        for wrong in ("all", "#", "12345678901234567890x", "#12 34"):
            with self.subTest(wrong=wrong), self.assertRaisesRegex(collab.CommandError, "neither"):
                collab.with_replaced_work(text, [wrong])

    def test_the_line_is_the_one_the_guard_takes(self):
        import overwrite_guard

        for name, subject in (("10534", "A lens (#10534)"), ("0123abcde", "A lens")):
            told = collab.with_replaced_work("## What changed\n", [name])
            self.assertTrue(overwrite_guard.acknowledged(told, "0123abcdef", subject), told)
        self.assertFalse(overwrite_guard.acknowledged("## What changed\n", "0123abcdef", "A lens (#10534)"))

    def test_the_command_edits_this_tasks_pull_request(self):
        def supersedes(view, *work):
            with mock.patch.object(collab, "repo_root", return_value=Path("/repo")), \
                    mock.patch.object(collab, "git", return_value=BRANCH), \
                    mock.patch.object(collab, "gh_json", return_value=view), \
                    mock.patch.object(collab, "run") as ran, \
                    contextlib.redirect_stdout(io.StringIO()):
                args = collab.build_parser().parse_args(["supersedes", *work])
                self.assertEqual(args.func(args), 0)
            return [call.args[0] for call in ran.call_args_list]

        view = {"number": 9, "body": "Replaces #7.\n", "state": "OPEN"}
        self.assertEqual(supersedes(view, "7"), [])
        (sent,) = supersedes(view, "10534")
        self.assertEqual(sent[:4], ("gh", "pr", "edit", "9"))
        self.assertEqual(sent[-1], "Replaces #7.\n\nSupersedes: #10534\n")
        with self.assertRaisesRegex(collab.CommandError, "not open"):
            supersedes({**view, "state": "MERGED"}, "10534")


class MergeCurrentMainTests(unittest.TestCase):
    """`ship` merges `main` and compiles nothing: the gate does, at once."""

    def merge(self, *, advanced=True):
        import contextlib
        import io

        ran = []

        def run_result(args, **kwargs):
            ran.append(tuple(args))
            return subprocess.CompletedProcess(args, 0, "", "")

        with mock.patch.multiple(
            collab,
            fetch_main=mock.Mock(),
            ref_contains=mock.Mock(return_value=not advanced),
            git=mock.Mock(return_value=""),
            run=mock.Mock(side_effect=run_result),
        ), contextlib.redirect_stdout(io.StringIO()):
            return collab.merge_current_main(Path("/repo")), ran

    def test_it_merges_and_runs_nothing_else(self):
        merged, ran = self.merge()
        self.assertTrue(merged)
        self.assertEqual(ran, [("git", "-C", "/repo", "merge", "--no-edit", "origin/main")])

    def test_a_branch_that_already_holds_main_does_nothing(self):
        self.assertEqual(self.merge(advanced=False), (False, []))

    def test_the_gate_compiles_what_ship_no_longer_does(self):
        """The job that answers in its place, and that it can stop a merge."""
        workflow = (Path(collab.__file__).resolve().parents[1] / ".github" / "workflows" / "tests.yml").read_text(encoding="utf-8")
        job = workflow[workflow.index("\n  rust-warnings:\n"):]
        job = job[:re.search(r"\n  [a-z][a-z-]*:\n", job[1:]).start() + 1]
        self.assertIn("cargo check --workspace --profile ci --locked --all-targets", job)
        self.assertEqual(collab.FOLDED_CHECKS["rust-warnings"], "cargo-test")
        self.assertIn("cargo-test", collab.REQUIRED_CHECKS)


class DoomedChecksTests(unittest.TestCase):
    """`doomed_checks`: a required check that reads a failed job of its own
    run is known to be red before it says so."""

    RUN = "https://github.test/o/r/actions/runs/{}/job/{}"

    def row(self, name, conclusion="SUCCESS", *, status="COMPLETED", run=5, job=1,
            started="2026-12-13T12:00:00Z"):
        return {"name": name, "status": status, "conclusion": conclusion,
                "startedAt": started, "detailsUrl": self.RUN.format(run, job)}

    def running(self, name="cargo-test", **more):
        return self.row(name, "", status="IN_PROGRESS", **more)

    def test_each_job_a_required_check_reads_dooms_that_check(self):
        for job, check in collab.FOLDED_CHECKS.items():
            with self.subTest(job=job):
                rows = [self.running(check), self.row(job, "FAILURE", job=2)]
                (said,) = collab.doomed_checks(rows)
                self.assertTrue(said.startswith(f"{check} (the {job} job of its run has failed"))
        # What is doomed is always something `ship` is waiting on.
        self.assertLessEqual(set(collab.FOLDED_CHECKS.values()), set(collab.REQUIRED_CHECKS))

    def test_the_gate_and_the_cost_check_are_told_apart(self):
        rows = [self.running("cargo-test"), self.running("paired-cost", run=6),
                self.row("paired-cost-baseline", "FAILURE", run=6, job=2),
                self.row("rust-target-tests", "SUCCESS", job=3)]
        (said,) = collab.doomed_checks(rows)
        self.assertTrue(said.startswith("paired-cost (the paired-cost-baseline job"))

    def test_two_failed_jobs_are_both_named(self):
        rows = [self.running(), self.row("rust-warnings", "FAILURE", job=2),
                self.row("repository-ratchets", "FAILURE", job=3)]
        said = collab.doomed_checks(rows)
        self.assertEqual(len(said), 2)
        self.assertIn("repository-ratchets", said[0])
        self.assertIn("rust-warnings", said[1])

    def test_only_a_verdict_counts(self):
        for conclusion, status in (("CANCELLED", "COMPLETED"), ("TIMED_OUT", "COMPLETED"),
                                   ("STALE", "COMPLETED"), ("SKIPPED", "COMPLETED"),
                                   ("SUCCESS", "COMPLETED"), ("", "IN_PROGRESS"),
                                   ("", "QUEUED"), ("FAILURE", "IN_PROGRESS")):
            with self.subTest(conclusion=conclusion, status=status):
                rows = [self.running(),
                        self.row("rust-warnings", conclusion, status=status, job=2)]
                self.assertEqual(collab.doomed_checks(rows), [])

    def test_a_job_of_another_run_says_nothing_about_this_one(self):
        """An older push's run on the same head, a run before a re-open."""
        rows = [self.running(run=5), self.row("rust-warnings", "FAILURE", run=4, job=2)]
        self.assertEqual(collab.doomed_checks(rows), [])
        for missing in ("detailsUrl",):
            bare = self.row("rust-warnings", "FAILURE", job=2)
            del bare[missing]
            self.assertEqual(collab.doomed_checks([self.running(), bare]), [])
        gate = self.running()
        del gate["detailsUrl"]
        self.assertEqual(
            collab.doomed_checks([gate, self.row("rust-warnings", "FAILURE", job=2)]), [])
        # Neither row saying which run it belongs to is not the same run.
        self.assertEqual(collab.doomed_checks([gate, bare]), [])

    def test_the_newest_row_of_each_name_is_the_one_read(self):
        old_red = self.row("rust-warnings", "FAILURE", job=2, started="2026-12-13T12:00:10Z")
        rerun = self.running("rust-warnings", job=7, started="2026-12-13T12:20:00Z")
        self.assertEqual(collab.doomed_checks([self.running(), old_red, rerun]), [])
        self.assertEqual(collab.doomed_checks([self.running(), rerun, old_red]), [])
        old_green = self.row("rust-warnings", "SUCCESS", job=2, started="2026-12-13T12:00:10Z")
        new_red = self.row("rust-warnings", "FAILURE", job=7, started="2026-12-13T12:20:00Z")
        self.assertEqual(len(collab.doomed_checks([self.running(), old_green, new_red])), 1)
        # The gate's newest run, too: a failed job of the run it replaced is
        # history.
        old_gate = self.row("cargo-test", "FAILURE", run=4, started="2026-12-13T11:00:00Z")
        old_job = self.row("rust-warnings", "FAILURE", run=4, job=2,
                           started="2026-12-13T11:00:05Z")
        self.assertEqual(collab.doomed_checks(
            [old_gate, old_job, self.running(run=5, started="2026-12-13T12:00:00Z")]), [])

    def test_a_check_that_has_spoken_is_left_to_say_it(self):
        for conclusion in ("FAILURE", "SUCCESS", "CANCELLED"):
            with self.subTest(conclusion=conclusion):
                rows = [self.row("cargo-test", conclusion),
                        self.row("rust-warnings", "FAILURE", job=2)]
                self.assertEqual(collab.doomed_checks(rows), [])

    def test_jobs_the_gate_does_not_read_doom_nothing(self):
        for job in ("published-build", "control-mod", "overwrite-guard",
                    "collaboration-policy", "rust-quality"):
            with self.subTest(job=job):
                self.assertNotIn(job, collab.FOLDED_CHECKS)
                self.assertEqual(
                    collab.doomed_checks([self.running(), self.row(job, "FAILURE", job=2)]),
                    [])

    def test_nothing_to_read_dooms_nothing(self):
        self.assertEqual(collab.doomed_checks([]), [])
        self.assertEqual(collab.doomed_checks([self.row("rust-warnings", "FAILURE")]), [])
        self.assertEqual(collab.doomed_checks([self.running()]), [])

    def test_rest_field_names_are_read_too(self):
        rows = [{"name": "cargo-test", "status": "in_progress", "conclusion": None,
                 "started_at": "2026-12-13T12:00:00Z", "details_url": self.RUN.format(5, 1)},
                {"name": "rust-warnings", "status": "completed", "conclusion": "failure",
                 "started_at": "2026-12-13T12:00:05Z", "details_url": self.RUN.format(5, 2)}]
        self.assertEqual(len(collab.doomed_checks(rows)), 1)


class KeepableGateTests(unittest.TestCase):
    """`keepable_gate`, asked of a real repository.

        c0 ── c1 (b.txt) ── c2 (c.txt) ── ... ── c8        <- origin/main
          \\
           └── the task (a.txt)                             <- HEAD, pushed
    """

    JOB = "https://github.test/o/r/actions/runs/11/job/{}"

    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.repo = Path(self.temporary.name)
        self.git("init", "--quiet", "-b", "main")
        self.git("config", "user.name", "Fixture")
        self.git("config", "user.email", "fixture@example.invalid")
        for name in ("a.txt", "b.txt", "c.txt", "d.txt"):
            (self.repo / name).write_text("old\n")
        self.main = [self.commit("c0")]
        self.git("checkout", "--quiet", "-b", "task")
        (self.repo / "a.txt").write_text("the task\n")
        self.head = self.commit("the task")
        self.git("checkout", "--quiet", "main")
        for index, name in enumerate(["b.txt", "c.txt"] + ["d.txt"] * 6, start=1):
            (self.repo / name).write_text(f"main {index}\n")
            self.main.append(self.commit(f"c{index}"))
        self.git("checkout", "--quiet", "task")
        self.origin_main(self.main[-1])

    def git(self, *args):
        return subprocess.run(("git", "-C", str(self.repo), *args), check=True,
                              text=True, capture_output=True).stdout.strip()

    def commit(self, message):
        self.git("add", "--all")
        self.git("commit", "--quiet", "-m", message)
        return self.git("rev-parse", "HEAD")

    def origin_main(self, commit):
        self.git("update-ref", "refs/remotes/origin/main", commit)

    def test_an_exhaustive_pattern_and_a_new_field_in_either_order(self):
        source = self.repo / "tile.rs"
        original = "pub struct Tile {\n    x: usize,\n}\n\nfn inspect(t: Tile) {\n}\n"
        source.write_text(original)
        base = self.commit("old tile")
        source.write_text(original.replace("    x:", "    y: usize,\n    x:"))
        field = self.commit("a new field")
        self.git("checkout", "--quiet", "--detach", base)
        source.write_text(original.replace("t: Tile) {\n", "t: Tile) {\n    let Tile { x } = t;\n"))
        pattern = self.commit("the old fields are all there is")
        for head, main in ((pattern, field), (field, pattern)):
            self.git("checkout", "--quiet", "--detach", head)
            self.origin_main(main)
            for tested in (None, base, main):
                with mock.patch.object(collab, "gate_tested_main", return_value=tested):
                    expected = None if tested == main else "Tile in tile.rs"
                    self.assertEqual(collab.shared_rust_type(self.repo, self.rollup()), expected)

        self.git("checkout", "--quiet", "--detach", base)
        source.write_text(original + "// Tile { x } was here\nstruct Other {}\n")
        self.commit("same file, no use of Tile")
        self.origin_main(field)
        self.assertIsNone(collab.shared_rust_type(self.repo, []))

    def test_other_paths_do_not_cost_a_request_for_the_gate_notice(self):
        with mock.patch.object(collab, "gate_tested_main") as ask:
            self.assertIsNone(collab.shared_rust_type(self.repo, self.rollup()))
            ask.assert_not_called()

    def test_an_enum_gains_a_variant_while_a_match_is_added(self):
        source = self.repo / "kind.rs"
        old = "pub(crate) enum Kind {\n    First,\n}\n"
        source.write_text(old)
        base = self.commit("first kind")
        source.write_text(old.replace("First,", "First,\n    Second,"))
        self.origin_main(self.commit("another kind"))
        self.git("checkout", "--quiet", "--detach", base)
        source.write_text(old + "fn score(k: Kind) -> u8 { match k { Kind::First => 1 } }\n")
        self.commit("score the first kind")
        self.assertEqual(collab.shared_rust_type(self.repo, []), "Kind in kind.rs")

    def row(self, name, conclusion="SUCCESS", *, status="COMPLETED",
            started="2026-12-13T12:00:00Z", job=1):
        return {"name": name, "status": status, "conclusion": conclusion,
                "startedAt": started, "detailsUrl": self.JOB.format(job)}

    def rollup(self, **overrides):
        rows = {name: self.row(name) for name in collab.REQUIRED_CHECKS}
        for name, value in overrides.items():
            name = name.replace("_", "-")
            if value is None:
                del rows[name]
            else:
                rows[name] = value
        return list(rows.values())

    def ask(self, tested, *, rollup=None, head=None, merge_state="CLEAN", draft=False):
        """What `keepable_gate` says when the gate run names `tested`."""
        request = {"headRefOid": head or self.head, "mergeStateStatus": merge_state, "isDraft": draft,
                   "statusCheckRollup": self.rollup() if rollup is None else rollup}
        with mock.patch.object(collab, "gate_tested_main",
                               return_value=tested) as self.asked:
            return collab.keepable_gate(self.repo, request, self.head)

    def back(self, commits):
        """The `main` that was current `commits` commits ago."""
        return self.main[-1 - commits]

    def test_a_gate_that_tested_the_current_main_is_kept(self):
        why = self.ask(self.back(0))
        self.assertEqual(why, "its gate passed against the main that is still current")

    def test_a_gate_a_few_commits_old_is_kept_and_says_how_old(self):
        self.assertEqual(
            self.ask(self.back(1)),
            "its gate passed against main 1 commit ago, none of which touches "
            "this task's files")
        self.assertIn("main 3 commits ago", self.ask(self.back(3)))

    def test_the_limit_is_the_last_distance_kept(self):
        with mock.patch.object(collab, "GATE_KEEP_LIMIT", 6):
            self.assertIn("main 6 commits ago", self.ask(self.back(6)))
            self.assertIsNone(self.ask(self.back(7)))
        with mock.patch.object(collab, "GATE_KEEP_LIMIT", 0):
            self.assertIsNotNone(self.ask(self.back(0)))
            self.assertIsNone(self.ask(self.back(1)))

    def test_the_limit_is_as_far_as_the_record_of_re_tested_merges_goes(self):
        """Fifty, where `keepable_gate` says what was counted. Within the
        distance at which the policy check refuses a branch for being stale,
        so a kept run is never of a head that check would turn away."""
        self.assertEqual(collab.GATE_KEEP_LIMIT, 50)
        self.assertLess(collab.GATE_KEEP_LIMIT, collab.STALE_BASE_LIMIT)
        self.assertIn("main 8 commits ago", self.ask(self.back(8)))

    def test_the_guide_gives_the_limit_the_tool_keeps_to(self):
        guide = (Path(__file__).resolve().parent.parent / "docs" / "VERSION_CONTROL.md").read_text()
        said = re.findall(r"tested a `main` at most (\d+) commits behind", guide)
        self.assertEqual(said, [str(collab.GATE_KEEP_LIMIT)])

    def test_main_touching_a_file_of_the_task_is_not_kept(self):
        self.git("checkout", "--quiet", "main")
        (self.repo / "a.txt").write_text("somebody else\n")
        self.main.append(self.commit("c9 changes the task's file"))
        self.git("checkout", "--quiet", "task")
        self.origin_main(self.main[-1])
        self.assertIsNone(self.ask(self.back(1)))
        # ...and is, once the run is known to have tested that commit too.
        self.assertIsNotNone(self.ask(self.back(0)))

    def test_what_the_task_changes_is_read_past_its_own_merge_of_main(self):
        """A branch that merged `main` earlier changes what it changes, and
        not also what that merge brought in."""
        self.git("merge", "--quiet", "--no-edit", self.back(1))   # brings d.txt
        merged_head = self.git("rev-parse", "HEAD")
        self.assertIn("d.txt", self.git("diff", "--name-only", self.main[0], "HEAD"))
        request = {"headRefOid": merged_head, "mergeStateStatus": "CLEAN",
                   "statusCheckRollup": self.rollup()}
        # Since the run began main changed d.txt once more, and nothing else.
        self.assertEqual(self.git("diff", "--name-only", self.back(1), self.back(0)),
                         "d.txt")
        with mock.patch.object(collab, "gate_tested_main", return_value=self.back(1)):
            self.assertIn("main 1 commit ago",
                          collab.keepable_gate(self.repo, request, merged_head))

    def test_a_gate_still_running_is_kept_and_said_to_be_running(self):
        running = self.row("cargo-test", "", status="IN_PROGRESS")
        why = self.ask(self.back(2), rollup=self.rollup(cargo_test=running))
        self.assertIn("its gate is running against main 2 commits ago", why)

    def test_a_gate_that_failed_or_was_cancelled_is_not_kept(self):
        for conclusion in ("FAILURE", "CANCELLED", "TIMED_OUT", "SKIPPED"):
            with self.subTest(conclusion=conclusion):
                failed = self.row("cargo-test", conclusion)
                self.assertIsNone(self.ask(self.back(0),
                                           rollup=self.rollup(cargo_test=failed)))

    def test_the_newest_run_of_the_gate_is_the_one_read(self):
        old = self.row("cargo-test", "FAILURE", started="2026-12-13T11:00:00Z", job=1)
        new = self.row("cargo-test", "SUCCESS", started="2026-12-13T12:30:00Z", job=2)
        rows = self.rollup(cargo_test=None) + [new, old]
        self.assertIsNotNone(self.ask(self.back(0), rollup=rows))
        self.asked.assert_called_once_with(rows, new)
        rows = self.rollup(cargo_test=None) + [
            dict(old, conclusion="SUCCESS"), dict(new, conclusion="FAILURE")]
        self.assertIsNone(self.ask(self.back(0), rollup=rows))

    def test_a_draft_lacks_nothing_that_begins_when_it_is_ready(self):
        """`speed.yml` measures no draft. Without this every ship of one would
        start its gate again for a check that marking it ready starts."""
        without = self.rollup(paired_cost=None)
        self.assertEqual(self.ask(self.back(0), rollup=without, draft=True),
                         "its gate passed against the main that is still current")
        self.assertIsNone(self.ask(self.back(0), rollup=without))
        # One it does have, as an experiment does, is read like any other,
        # and nothing else may be missing.
        failed = self.rollup(paired_cost=self.row("paired-cost", "FAILURE"))
        self.assertIsNone(self.ask(self.back(0), rollup=failed, draft=True))
        self.assertIsNone(self.ask(self.back(0), rollup=self.rollup(paired_cost=None, rust_quality=None), draft=True))

    def test_another_required_check_failing_or_missing_is_not_kept(self):
        for name in ("paired-cost", "rust-quality"):
            key = name.replace("-", "_")
            with self.subTest(name=name, case="failed"):
                rows = self.rollup(**{key: self.row(name, "FAILURE")})
                self.assertIsNone(self.ask(self.back(0), rollup=rows))
            with self.subTest(name=name, case="cancelled"):
                rows = self.rollup(**{key: self.row(name, "CANCELLED")})
                self.assertIsNone(self.ask(self.back(0), rollup=rows))
            with self.subTest(name=name, case="missing"):
                self.assertIsNone(self.ask(self.back(0),
                                           rollup=self.rollup(**{key: None})))
            with self.subTest(name=name, case="running"):
                rows = self.rollup(**{key: self.row(name, "", status="QUEUED")})
                self.assertIn("is running", self.ask(self.back(0), rollup=rows))

    def test_the_drafts_policy_verdict_does_not_decide(self):
        """Marking ready runs the policy check again, and `ship` waits for
        that run; a draft's red or absent one says nothing about it."""
        red = self.rollup(collaboration_policy=self.row("collaboration-policy", "FAILURE"))
        self.assertIsNotNone(self.ask(self.back(0), rollup=red))
        self.assertIsNotNone(self.ask(self.back(0),
                                      rollup=self.rollup(collaboration_policy=None)))

    def test_nothing_unpushed_is_kept(self):
        self.assertIsNone(self.ask(self.back(0), head="f" * 40))
        self.asked.assert_not_called()

    def test_a_conflict_is_not_kept(self):
        self.assertIsNone(self.ask(self.back(0), merge_state="DIRTY"))
        self.assertIsNone(self.ask(self.back(0), merge_state="dirty"))

    def test_a_run_that_does_not_say_what_it_tested_is_not_kept(self):
        self.assertIsNone(self.ask(None))
        self.assertIsNone(self.ask(""))

    def test_a_tested_commit_that_is_not_on_main_is_not_kept(self):
        self.assertIsNone(self.ask(self.head))          # the task's own commit
        self.assertIsNone(self.ask("0123456789" * 4))   # no such object here
        # One commit past main's tip, on nobody's main: nothing on main is
        # missing from it, so by distance alone it would read as current.
        self.git("checkout", "--quiet", "--detach", self.main[-1])
        (self.repo / "d.txt").write_text("not on main\n")
        beside = self.commit("beside main")
        self.git("checkout", "--quiet", "task")
        self.assertEqual(
            self.git("rev-list", "--count", f"{beside}..refs/remotes/origin/main"), "0")
        self.assertIsNone(self.ask(beside))

    def test_a_branch_past_the_staleness_limit_is_merged_whatever_the_gate_tested(self):
        """`collaboration-policy` refuses such a branch outright; keeping its
        gate would walk it into that refusal."""
        with mock.patch.object(collab, "STALE_BASE_LIMIT", 9):
            self.assertIsNotNone(self.ask(self.back(0)))   # 8 behind
        with mock.patch.object(collab, "STALE_BASE_LIMIT", 8):
            self.assertIsNone(self.ask(self.back(0)))

    def test_no_checks_at_all_is_not_kept(self):
        self.assertIsNone(self.ask(self.back(0), rollup=[]))
        self.asked.assert_not_called()


class MainBeforeRunTests(unittest.TestCase):
    """What `ship` takes a gate run to have tested while the job that says so
    waits for a runner.

    c0 .. c8 are `main`, a commit every ten minutes from 12:00Z; the task
    changes a.txt, c5 changes b.txt and every other one c.txt.
    """

    RUN = "https://github.test/o/r/actions/runs/{}/job/{}"

    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.repo = Path(self.temporary.name)
        self.git("init", "--quiet", "-b", "main")
        for name in ("a.txt", "b.txt", "c.txt"):
            (self.repo / name).write_text("old\n")
        self.main = [self.commit("c0", "12:00")]
        for index in range(1, 9):
            (self.repo / ("b.txt" if index == 5 else "c.txt")).write_text(f"main {index}\n")
            self.main.append(self.commit(f"c{index}", f"{12 + index // 6}:{index % 6}0"))
        self.git("update-ref", "refs/remotes/origin/main", "HEAD")
        self.git("checkout", "--quiet", "-b", "task", self.main[0])
        (self.repo / "a.txt").write_text("the task\n")
        self.head = self.commit("the task", "12:25")

    def git(self, *args, at="12:00"):
        when = f"2026-12-24T{at}:00+00:00"
        return subprocess.run(
            ("git", "-C", str(self.repo), "-c", "user.name=Fixture",
             "-c", "user.email=fixture@example.invalid", *args),
            check=True, text=True, capture_output=True,
            env={**os.environ, "GIT_AUTHOR_DATE": when, "GIT_COMMITTER_DATE": when}).stdout.strip()

    def commit(self, message, at):
        self.git("add", "--all")
        self.git("commit", "--quiet", "-m", message, at=at)
        return self.git("rev-parse", "HEAD")

    def row(self, name, status="QUEUED", *, run=11, job=1, conclusion=""):
        return {"name": name, "status": status, "conclusion": conclusion,
                "startedAt": "2026-12-24T12:31:00Z", "detailsUrl": self.RUN.format(run, job)}

    def answering(self, began, returncode=0):
        """GitHub, for a run that began at `began` and has pinned no notice."""
        real = collab.run

        def run(args, **options):
            if args[0] != "gh":
                return real(args, **options)
            self.asked.append(args[2])
            said = "[]" if "annotations" in args[2] else began
            return subprocess.CompletedProcess(args, returncode, stdout=said, stderr="")

        self.asked = []
        return mock.patch.object(collab, "run", run)

    def ask(self, began="2026-12-24T12:31:00Z\n", *, first="QUEUED", returncode=0, rows=None):
        gate = self.row("cargo-test")
        rows = [gate, self.row(collab.TESTED_MAIN_JOB, first, job=2)] if rows is None else rows
        with self.answering(began, returncode):
            return collab.main_before_run(self.repo, rows, gate)

    def test_it_is_main_two_minutes_before_the_run_began(self):
        self.assertEqual(self.ask("2026-12-24T12:33:00Z\n"), self.main[3])
        self.assertEqual(self.asked, [f"repos/{collab.REPOSITORY}/actions/runs/11"])
        # c3 is a minute old here, so the run may have been merged before it.
        self.assertEqual(self.ask("2026-12-24T12:31:00Z\n"), self.main[2])
        self.assertEqual(self.ask(first="IN_PROGRESS"), self.main[2])

    def test_a_run_whose_first_job_is_done_is_not_guessed_at(self):
        """It had the chance to say, and did not."""
        self.assertIsNone(self.ask(first="COMPLETED"))
        self.assertIsNone(self.ask(first=""))
        self.assertIsNone(self.ask(rows=[self.row("cargo-test")]))
        self.assertIsNone(self.ask(rows=[self.row(collab.TESTED_MAIN_JOB, run=12, job=2)]))
        self.assertEqual(self.asked, [])

    def test_a_run_whose_start_is_not_known_is_not_guessed_at(self):
        for began, returncode in (("", 0), ("null\n", 0), ("2026-12-24T12:31:00", 0),
                                  ("2026-12-24T12:31:00Z\n", 1), ("2020-01-01T00:00:00Z", 0)):
            with self.subTest(began=began, returncode=returncode):
                self.assertIsNone(self.ask(began, returncode=returncode))

    def keep(self, first, *, began="2026-12-24T12:31:00Z\n"):
        rows = [self.row(name) for name in collab.REQUIRED_CHECKS]
        rows.append(self.row(collab.TESTED_MAIN_JOB, first, job=2))
        request = {"headRefOid": self.head, "mergeStateStatus": "CLEAN", "statusCheckRollup": rows}
        with self.answering(began):
            return collab.keepable_gate(self.repo, request, self.head)

    def test_a_run_that_waits_for_a_runner_is_kept(self):
        self.assertEqual(self.keep("QUEUED"),
                         "its gate is running against main 6 commits ago, none of which "
                         "touches this task's files")
        self.assertIsNone(self.keep("COMPLETED"))

    def test_the_commits_since_are_held_to_the_same_rules(self):
        with mock.patch.object(collab, "GATE_KEEP_LIMIT", 5):
            self.assertIsNone(self.keep("QUEUED"))
            self.assertIsNotNone(self.keep("QUEUED", began="2026-12-24T12:43:00Z"))
        self.git("checkout", "--quiet", "--detach", self.main[0])
        (self.repo / "b.txt").write_text("the task changes what c5 does\n")
        self.head = self.commit("the task", "12:25")
        self.assertIsNone(self.keep("QUEUED"))
        self.assertIsNotNone(self.keep("QUEUED", began="2026-12-24T12:53:00Z"))


class GateTestedMainTests(unittest.TestCase):
    """Reading back the notice in which a gate run names the `main` it tested."""

    SHA = "0123456789abcdef0123456789abcdef01234567"
    RUN = "https://github.test/o/r/actions/runs/49100000001/job/{}"
    GATE = {"name": "cargo-test", "detailsUrl": RUN.format(145700000002)}
    SCOPE = {"name": "scope", "detailsUrl": RUN.format(145700000009)}

    def read(self, annotations, *, gate=None, rollup=None, returncode=0, stdout=None):
        answer = subprocess.CompletedProcess(
            (), returncode,
            stdout=json.dumps(annotations) if stdout is None else stdout, stderr="")
        gate = self.GATE if gate is None else gate
        rollup = [gate, self.SCOPE] if rollup is None else rollup
        with mock.patch.object(collab, "run", return_value=answer) as self.run:
            return collab.gate_tested_main(rollup, gate)

    def notice(self, message=None, title=None):
        return {"annotation_level": "notice", "path": ".github",
                "title": collab.TESTED_MAIN_NOTICE if title is None else title,
                "message": self.SHA if message is None else message}

    def test_the_notice_is_read_from_the_scope_job_of_the_gates_own_run(self):
        self.assertEqual(self.read([self.notice()]), self.SHA)
        (call,) = self.run.call_args_list
        self.assertEqual(
            call.args[0],
            ("gh", "api", f"repos/{collab.REPOSITORY}/check-runs/145700000009"
                          "/annotations?per_page=100"))
        # A request that fails is an answer of "unknown", not an error.
        self.assertIs(call.kwargs["check"], False)

    def test_the_job_writes_the_title_this_reads_and_is_the_job_this_reads(self):
        import ci_merged_base
        self.assertEqual(ci_merged_base.NOTICE, collab.TESTED_MAIN_NOTICE)
        self.assertEqual(
            ci_merged_base.notice(["a" * 40, "b" * 40], "b" * 40),
            f"::notice title={collab.TESTED_MAIN_NOTICE}::{'a' * 40}")
        workflow = (Path(collab.__file__).resolve().parents[1]
                    / ".github/workflows/tests.yml").read_text(encoding="utf-8")
        job = workflow.split(f"\n  {collab.TESTED_MAIN_JOB}:\n", 1)[1]
        job = job.split(f"\n  {collab.GATE_RUN_CHECK}:\n", 1)[0]
        self.assertIn("tools/ci_merged_base.py --notice", job)

    def test_a_scope_job_of_another_run_says_nothing_about_this_one(self):
        """An older push's run, a re-opened pull request's: each run names
        the `main` its own checkouts were merged with."""
        other = {"name": "scope",
                 "detailsUrl": "https://github.test/o/r/actions/runs/49100000777/job/5"}
        self.assertIsNone(self.read([self.notice()], rollup=[self.GATE, other]))
        self.run.assert_not_called()
        self.assertEqual(self.read([self.notice()],
                                   rollup=[other, self.GATE, self.SCOPE]), self.SHA)
        self.assertIn("145700000009", self.run.call_args.args[0][2])

    def test_no_scope_job_or_two_of_them_is_unknown(self):
        for name, rollup in (
            ("none", [self.GATE]),
            ("only the gate's own job, under another name",
             [self.GATE, dict(self.SCOPE, name="rust-warnings")]),
            ("two in one run", [self.GATE, self.SCOPE,
                                dict(self.SCOPE, detailsUrl=self.RUN.format(7))]),
            ("one with no job in its address",
             [self.GATE, dict(self.SCOPE, detailsUrl=self.RUN.format("")[:-5])]),
        ):
            with self.subTest(name):
                self.assertIsNone(self.read([self.notice()], rollup=rollup))
                self.run.assert_not_called()

    def test_the_same_scope_job_listed_twice_is_one_job(self):
        self.assertEqual(
            self.read([self.notice()], rollup=[self.GATE, self.SCOPE, dict(self.SCOPE)]),
            self.SHA)

    def test_other_annotations_of_the_job_are_passed_over(self):
        noise = [{"annotation_level": "warning", "title": "", "message": self.SHA},
                 self.notice(title="Node.js 20 actions are deprecated"),
                 None, "text"]
        self.assertEqual(self.read(noise + [self.notice()]), self.SHA)
        self.assertEqual(self.read([self.notice(self.SHA + "\n")]), self.SHA)

    def test_anything_short_of_one_well_formed_answer_is_unknown(self):
        for name, annotations in (
            ("no notice", []),
            ("another title only", [self.notice(title="tested")]),
            ("two notices", [self.notice(), self.notice("f" * 40)]),
            ("the same notice twice", [self.notice(), self.notice()]),
            ("a short id", [self.notice(self.SHA[:12])]),
            ("an upper-case id", [self.notice(self.SHA.upper())]),
            ("words", [self.notice("main")]),
            ("no message", [{"title": collab.TESTED_MAIN_NOTICE}]),
            ("an object, not a list", {"message": "Not Found"}),
            ("null", None),
        ):
            with self.subTest(name):
                self.assertIsNone(self.read(annotations))

    def test_a_failed_or_empty_reply_is_unknown(self):
        self.assertIsNone(self.read([self.notice()], returncode=1))
        self.assertIsNone(self.read(None, stdout=""))
        self.assertIsNone(self.read(None, stdout="<html>502</html>"))

    def test_a_gate_row_with_no_run_behind_it_is_not_asked_about(self):
        for gate in ({"name": "cargo-test"}, {"name": "cargo-test", "detailsUrl": ""},
                     {"name": "cargo-test", "detailsUrl": "https://ci.example/build/9"}):
            with self.subTest(gate=gate):
                self.assertIsNone(self.read([self.notice()], gate=gate,
                                            rollup=[gate, self.SCOPE]))
                self.run.assert_not_called()

    def test_rest_field_names_are_read_too(self):
        gate = {"name": "cargo-test", "details_url": self.GATE["detailsUrl"]}
        scope = {"name": "scope", "details_url": self.SCOPE["detailsUrl"]}
        self.assertEqual(self.read([self.notice()], gate=gate, rollup=[gate, scope]),
                         self.SHA)


class BaseStalenessTests(unittest.TestCase):
    def test_a_current_branch_is_left_alone(self):
        self.assertIsNone(collab.base_staleness("ahead", 0))
        self.assertIsNone(collab.base_staleness("identical", 0))

    def test_mild_staleness_advises_and_says_nothing_enforces_it(self):
        kind, message = collab.base_staleness("behind", 3)
        self.assertEqual(kind, "advisory")
        self.assertIn("3 commits", message)
        self.assertIn("Nothing enforces freshness", message)

    def test_severe_staleness_is_refused(self):
        kind, message = collab.base_staleness(
            "behind", collab.STALE_BASE_LIMIT)
        self.assertEqual(kind, "error")
        self.assertIn("no CI run has tested", message)

    def test_diverged_history_uses_the_same_ladder(self):
        self.assertEqual(collab.base_staleness("diverged", 1)[0], "advisory")
        self.assertEqual(
            collab.base_staleness("diverged", collab.STALE_BASE_LIMIT + 40)[0],
            "error",
        )

    def test_one_commit_under_the_limit_still_only_advises(self):
        kind, _ = collab.base_staleness("behind", collab.STALE_BASE_LIMIT - 1)
        self.assertEqual(kind, "advisory")


class WhatThePolicyCheckAsksGitHubTests(unittest.TestCase):
    """Every page of a list, and the other open pull requests side by side
    and once each."""

    MINE = 77
    LINES_10_TO_12 = "@@ -10,3 +10,3 @@ fn f()\n-old\n+new\n ctx\n ctx"
    LINES_90_TO_92 = "@@ -90,3 +90,3 @@ fn g()\n-old\n+new\n ctx\n ctx"

    def pages(self, counts):
        """A GitHub whose every list has `counts[n - 1]` rows on page n."""
        asked = []

        def github(path, token):
            asked.append(path)
            page = int(re.search(r"[?&]per_page=100&page=(\d+)$", path).group(1))
            size = counts[page - 1] if page <= len(counts) else counts[-1]
            return [{"filename": f"f{(page - 1) * 100 + row}"} for row in range(size)]

        return asked, mock.patch.object(collab, "github_json", side_effect=github)

    def test_a_list_longer_than_a_page_is_read_to_its_end(self):
        asked, github = self.pages([100, 100, 7])
        with github:
            rows = collab.github_pages("/repos/o/r/pulls?state=open", "token")
        self.assertEqual([row["filename"] for row in rows], [f"f{n}" for n in range(207)])
        self.assertEqual(asked, [f"/repos/o/r/pulls?state=open&per_page=100&page={n}"
                                 for n in (1, 2, 3)])

    def test_a_short_first_page_is_the_only_request(self):
        asked, github = self.pages([3])
        with github:
            self.assertEqual(len(collab.github_pages("/repos/o/r/pulls/7/files", "token")), 3)
        self.assertEqual(asked, ["/repos/o/r/pulls/7/files?per_page=100&page=1"])

    def test_a_full_page_is_followed_by_a_look_at_the_next(self):
        asked, github = self.pages([100, 0])
        with github:
            self.assertEqual(len(collab.github_pages("/x", "token")), 100)
        self.assertEqual(len(asked), 2)

    def test_an_answer_of_nothing_is_no_rows(self):
        with mock.patch.object(collab, "github_json", return_value=None):
            self.assertEqual(collab.github_pages("/x", "token"), [])

    def test_a_list_that_never_ends_is_given_up_on(self):
        asked, github = self.pages([100])
        with github:
            rows = collab.github_pages("/x", "token")
        self.assertEqual(len(asked), collab.GITHUB_PAGES)
        self.assertEqual(len(rows), 100 * collab.GITHUB_PAGES)
        # All of what GitHub will list of one pull request's files.
        self.assertEqual(len(rows), 3000)

    def test_the_101st_file_a_pull_request_changes_is_seen(self):
        rows = [{"filename": f"src/f{n}.rs", "patch": "@@ -1,1 +1,2 @@\n ctx\n+added"}
                for n in range(150)]

        def github(path, token):
            page = int(path.rsplit("page=", 1)[1])
            return rows[(page - 1) * 100: page * 100]

        with mock.patch.object(collab, "github_json", side_effect=github):
            self.assertEqual(collab.pr_files("o/r", 7, "token")[-1], "src/f149.rs")
            self.assertEqual(len(collab.pr_file_ranges("o/r", 7, "token")), 150)
            files = collab.pr_file_rows("o/r", 7, "token")
            self.assertEqual(collab.added_lines_of(files)["src/f149.rs"], ["added"])

    def test_the_101st_commit_is_read_for_its_subject(self):
        commits = [{"commit": {"message": f"subject {n}\n\nbody"}} for n in range(120)]

        def github(path, token):
            page = int(path.rsplit("page=", 1)[1])
            return commits[(page - 1) * 100: page * 100]

        with mock.patch.object(collab, "github_json", side_effect=github):
            subjects = collab.commit_subjects_of(collab.pr_commits("o/r", 7, "token"))
        self.assertEqual(subjects[0], "subject 0")
        self.assertEqual(subjects[-1], "subject 119")

    def test_the_others_are_asked_side_by_side(self):
        """Three answers that each wait for the other two to be asked for."""
        together = threading.Barrier(3, timeout=5)

        def rows(repository, number, token):
            together.wait()
            return [{"filename": f"f{number}"}]

        with mock.patch.object(collab, "pr_file_rows", side_effect=rows):
            got = collab.other_pr_file_rows("o/r", [5, 6, 7], "token")
        self.assertEqual(got, {n: [{"filename": f"f{n}"}] for n in (5, 6, 7)})
        self.assertEqual(list(got), [5, 6, 7])

    def test_no_more_are_in_flight_than_the_limit(self):
        lock = threading.Lock()
        flying = [0, 0]

        def rows(repository, number, token):
            with lock:
                flying[0] += 1
                flying[1] = max(flying)
            time.sleep(0.01)
            with lock:
                flying[0] -= 1
            return []

        with mock.patch.object(collab, "pr_file_rows", side_effect=rows):
            got = collab.other_pr_file_rows("o/r", list(range(60)), "token")
        self.assertEqual(len(got), 60)
        self.assertEqual(flying[1], collab.OTHER_PR_REQUESTS_AT_ONCE)
        self.assertEqual(collab.OTHER_PR_REQUESTS_AT_ONCE, 8)

    def test_a_request_that_fails_fails_as_it_did_one_by_one(self):
        def rows(repository, number, token):
            if number == 6:
                raise collab.CommandError("GitHub API /repos/o/r/pulls/6/files failed (502): bad")
            return []

        with mock.patch.object(collab, "pr_file_rows", side_effect=rows), \
                self.assertRaisesRegex(collab.CommandError, r"pulls/6/files failed \(502\)"):
            collab.other_pr_file_rows("o/r", [5, 6, 7], "token")

    def test_no_others_is_nothing_to_ask(self):
        with mock.patch.object(collab, "pr_file_rows") as asked:
            self.assertEqual(collab.other_pr_file_rows("o/r", [], "token"), {})
        asked.assert_not_called()

    def check(self, others, *, mine=None, draft=False, graphql=None, commits=None, counts=None,
              comparison=None):
        """Run the whole check on pull request 77 beside `others`, a map of
        number to the rows GitHub gives for that pull request's files. Returns
        the exit code, what was printed and every path asked for. `graphql`
        replaces GitHub's answer to the one question about every path."""
        mine = [{"filename": "docs/X.md", "patch": self.LINES_10_TO_12}] if mine is None else mine
        listing = [{"number": self.MINE, "body": ""}] + [
            {"number": number,
             "body": body(machine="mbp-m5-max-128", agent="claude-2", paths="`docs/X.md`")}
            for number in others
        ]
        asked = []

        def github(path, token):
            asked.append(path)
            if "/compare/" in path:
                return comparison or {"status": "ahead", "behind_by": 0}
            page = int(path.rsplit("page=", 1)[1]) if "page=" in path else 1
            window = slice((page - 1) * 100, page * 100)
            if "/pulls?state=open" in path:
                return listing[window]
            if "/commits?" in path:
                return (commits or [self.commit("work")])[window]
            files = re.search(r"/pulls/(\d+)/files\?", path)
            if files:
                number = int(files.group(1))
                return (mine if number == self.MINE else others[number])[window]
            return []

        def paths(query, variables, token):
            rows = [(self.MINE, mine)] + list(others.items())
            start = int(variables["after"] or 0)
            return {"repository": {"pullRequests": {
                "pageInfo": {"hasNextPage": start + 100 < len(rows), "endCursor": str(start + 100)},
                "nodes": [{"number": number, "files": {
                    "totalCount": len(files),
                    "nodes": [{"path": row["filename"]} for row in files[:100]]}}
                    for number, files in rows[start:start + 100]],
            }}}

        tmp = Path(tempfile.mkdtemp(prefix="civvis-policy-"))
        self.addCleanup(shutil.rmtree, tmp, True)
        event = tmp / "event.json"
        event.write_text(json.dumps({"pull_request": {
            "number": self.MINE,
            "head": {"ref": "agent/mbp-m5-max-128/claude-1/t-20260817T000000Z-aaaa",
                     "sha": "head1234"},
            "base": {"sha": "base5678"},
            "draft": draft,
            **(counts or {}),
            "body": body(machine="mbp-m5-max-128", agent="claude-1", paths="`docs/X.md`"),
        }}))
        printed = io.StringIO()
        with mock.patch.object(collab, "github_json", side_effect=github), \
                mock.patch.object(collab, "github_graphql", side_effect=graphql or paths), \
                mock.patch.object(collab, "machine_registry", return_value=None), \
                contextlib.redirect_stdout(printed):
            code = collab.check_pr_action(event, "token", "o/r")
        return code, printed.getvalue(), asked

    def other(self, patch, path="docs/X.md"):
        return [{"filename": path, "patch": patch}]

    def commit(self, message):
        account = {"login": "martbot-1"}
        return {"author": account, "committer": account, "commit": {"message": message}}

    def comparison(self):
        rows = [self.commit("claim: docs"), self.commit("work")]
        for row, oid in zip(rows, ("claim123", "head1234")):
            row["sha"] = oid
            for role in ("author", "committer"):
                row["commit"][role] = {"name": "martbot-1", "email": "author@example.org"}
        return {"status": "ahead", "behind_by": 0, "ahead_by": 2, "total_commits": 2,
                "base_commit": {"sha": "base5678"}, "commits": rows}

    def test_a_complete_comparison_already_has_every_credit_and_subject(self):
        for case in ("clean", "author", "committer", "trailer", "subject"):
            with self.subTest(case):
                comparison = self.comparison()
                first = comparison["commits"][0]
                if case in ("author", "committer"):
                    first[case] = None
                if case == "trailer":
                    first["commit"]["message"] += "\n\nCo-authored-by: Nobody <nobody@example.org>"
                if case == "subject":
                    first["commit"]["message"] = "autosync: docs"
                code, said, asked = self.check({}, counts={"commits": 2}, comparison=comparison)
                self.assertEqual(code, 0 if case == "clean" else 1, said)
                self.assertFalse(any("/commits?" in path for path in asked))
                self.assertEqual(asked.count("/repos/o/r/compare/base5678...head1234"), 1)

    def text_comparison(self):
        row = {"filename": "docs/X.md", "patch": self.LINES_10_TO_12,
               "status": "modified", "additions": 1, "deletions": 1, "changes": 2}
        return dict(self.comparison(), merge_base_commit={"sha": "base5678"}, files=[row])

    def test_one_comparison_supplies_the_commit_list_and_our_actual_hunks(self):
        counts = dict(commits=2, changed_files=1, additions=1, deletions=1)
        clean, said, asked = self.check({}, counts=counts, comparison=self.text_comparison())
        self.assertEqual(clean, 0, said)
        self.assertFalse(any("/pulls/77/" in path for path in asked), asked)
        with mock.patch.object(collab, "validate_pr", wraps=collab.validate_pr) as validate:
            code, said, asked = self.check(
                {80: self.other(self.LINES_10_TO_12)}, counts=counts,
                comparison=self.text_comparison())
        self.assertEqual(code, 1, said)
        self.assertEqual(self.files_asked(asked), [80])
        self.assertFalse(any("/pulls/77/" in path for path in asked), asked)
        self.assertEqual(validate.call_args.kwargs["ranges"], {"docs/X.md": [(10, 12)]})
        self.assertEqual(validate.call_args.kwargs["added_lines"], {"docs/X.md": ["new"]})

    def test_an_incomplete_patch_or_uncertain_revision_reads_the_pr_files(self):
        for case in ("behind", "base", "head", "missing", "renamed", "truncated", "totals",
                     "count", "binary", "duplicate", "limit", "malformed", "no_changes"):
            with self.subTest(case):
                counts = dict(commits=2, changed_files=1, additions=1, deletions=1)
                diff = self.text_comparison()
                row = diff["files"][0]
                if case == "behind":
                    diff.update(status="diverged", behind_by=1)
                elif case == "base":
                    diff["merge_base_commit"]["sha"] = "old"
                elif case == "head":
                    diff["commits"][-1]["sha"] = "old"
                elif case == "missing":
                    del diff["files"]
                elif case == "renamed":
                    row["status"] = "renamed"
                elif case == "truncated":
                    row["patch"] = "@@ -10,3 +10,3 @@ fn f()\n-old"
                elif case == "totals":
                    counts["deletions"] = 2
                elif case == "count":
                    del counts["changed_files"]
                elif case == "binary":
                    del row["patch"]
                elif case == "malformed":
                    row["additions"] = True
                elif case == "no_changes":
                    row.update(patch="@@ -1 +1 @@\n ctx", additions=0, deletions=0, changes=0)
                    counts.update(additions=0, deletions=0)
                else:
                    n = 2 if case == "duplicate" else 300
                    counts.update(changed_files=n, additions=n, deletions=n)
                    diff["files"] = [dict(row, filename="docs/X.md" if n == 2 else str(i))
                                     for i in range(n)]
                _, _, asked = self.check({}, counts=counts, comparison=diff)
                self.assertEqual(sum("/pulls/77/files?" in path for path in asked), 1, asked)

    def test_incomplete_or_stale_comparisons_still_require_the_commit_list(self):
        for case in ("base", "head", "missing", "duplicate", "total", "ahead", "identity", "raw"):
            with self.subTest(case):
                comparison = self.comparison()
                rows = comparison["commits"]
                if case == "base":
                    comparison["base_commit"]["sha"] = "old"
                elif case == "head":
                    rows[-1]["sha"] = "old"
                elif case == "missing":
                    rows.pop(0)
                elif case == "duplicate":
                    rows[0]["sha"] = rows[-1]["sha"]
                elif case == "total":
                    del comparison["total_commits"]
                elif case == "ahead":
                    comparison["ahead_by"] = 3
                elif case == "identity":
                    del rows[0]["author"]
                else:
                    del rows[0]["commit"]["committer"]["email"]
                code, said, asked = self.check(
                    {}, counts={"commits": 2}, comparison=comparison,
                    commits=[self.commit("autosync: docs"), self.commit("work")])
                self.assertEqual(code, 1, said)
                self.assertEqual(sum("/commits?" in path for path in asked), 1)

    def empty_claim(self, **changes):
        def person():
            return {"name": "martbot-1", "email": "author@example.org",
                    "user": {"login": "martbot-1", "id": 285244636}}

        commit = {"oid": "head1234", "message": "claim: docs",
                  "author": person(), "committer": person()}
        return {"repository": {"pullRequest": {
            "headRefOid": "head1234", "isDraft": True, "changedFiles": 0,
            "commits": {"totalCount": 1, "nodes": [{"commit": commit}]},
            **changes,
        }}}

    def test_one_query_reads_the_empty_drafts_commit_and_checks_all_credits(self):
        counts = {"commits": 1, "changed_files": 0}
        for case in ("clean", "author", "committer", "trailer", "subject"):
            with self.subTest(case):
                answer = self.empty_claim()
                commit = answer["repository"]["pullRequest"]["commits"]["nodes"][0]["commit"]
                if case in ("author", "committer"):
                    commit[case]["user"] = None
                if case == "trailer":
                    commit["message"] += "\n\nCo-authored-by: Nobody <nobody@example.org>"
                if case == "subject":
                    commit["message"] = "autosync: docs"
                graphql = mock.Mock(return_value=answer)
                code, said, asked = self.check({}, mine=[], draft=True, counts=counts, graphql=graphql)
                self.assertEqual(code, 0 if case == "clean" else 1, said)
                self.assertEqual(asked, [])
                graphql.assert_called_once_with(
                    collab.EMPTY_CLAIM_QUERY, {"owner": "o", "name": "r", "number": self.MINE}, "token"
                )

    def test_stale_incomplete_or_unavailable_claims_still_read_files_and_commits(self):
        counts = {"commits": 1, "changed_files": 0}
        wrong = self.empty_claim()
        wrong["repository"]["pullRequest"]["commits"]["nodes"][0]["commit"]["oid"] = "old"
        for answer in (self.empty_claim(changedFiles=1), self.empty_claim(isDraft=False),
                       self.empty_claim(headRefOid="old"), self.empty_claim(commits=None),
                       self.empty_claim(commits={"totalCount": 1, "nodes": []}),
                       wrong, collab.CommandError("unavailable")):
            with self.subTest(answer=answer):
                graphql = mock.Mock(side_effect=[answer])
                bad = self.commit("claim: docs")
                bad["committer"] = None
                code, said, asked = self.check({}, mine=[], draft=True, graphql=graphql,
                                               commits=[bad], counts=counts)
                self.assertEqual(code, 1, said)
                self.assertIn("committed by", said)
                self.assertEqual(asked, [f"/repos/o/r/pulls/{self.MINE}/{key}?per_page=100&page=1"
                                         for key in ("files", "commits")])

    def test_other_drafts_do_not_pay_for_a_query_about_an_empty_claim(self):
        for counts in ({"commits": 2, "changed_files": 0}, {"commits": 1, "changed_files": 1}):
            graphql = mock.Mock(side_effect=AssertionError("unexpected query"))
            code, said, asked = self.check({}, mine=[], draft=True, graphql=graphql, counts=counts)
            self.assertEqual(len(asked), 2, said)
            graphql.assert_not_called()

    def test_empty_claim_still_checks_identity_without_asking_about_other_prs(self):
        bad = self.commit("claim: docs")
        bad["author"] = None
        graphql = mock.Mock(side_effect=AssertionError("nothing to compare"))
        code, said, asked = self.check({}, mine=[], draft=True, graphql=graphql, commits=[bad])
        self.assertEqual(code, 1, said)
        self.assertIn("address GitHub ties to no allowed account", said)
        self.assertEqual(asked, [f"/repos/o/r/pulls/{self.MINE}/{key}?per_page=100&page=1"
                                 for key in ("files", "commits")])

    def test_all_four_checks_get_the_second_page_without_fetching_it_twice(self):
        mine = [{"filename": f"docs/{i}.md", "patch": self.LINES_10_TO_12} for i in range(100)]
        mine.append({"filename": "docs/X.md", "patch": self.LINES_90_TO_92})
        commits = [self.commit(f"change {i}") for i in range(101)]
        commits[-1]["committer"] = None
        with mock.patch.object(collab, "validate_pr", return_value=[]) as validate:
            code, said, asked = self.check({}, mine=mine, commits=commits)
        self.assertEqual(code, 1, said)
        self.assertIn("committed by", said)
        given = validate.call_args.kwargs
        self.assertEqual(given["commit_subjects"][-1], "change 100")
        self.assertEqual(given["ranges"]["docs/X.md"], [(90, 92)])
        self.assertEqual(given["added_lines"]["docs/X.md"], collab.patch_added_lines(self.LINES_90_TO_92))
        self.assertEqual([p for p in asked if f"/pulls/{self.MINE}/" in p],
                         [f"/repos/o/r/pulls/{self.MINE}/{key}?per_page=100&page={page}"
                          for key in ("files", "commits") for page in (1, 2)])

    def test_another_pull_request_on_the_same_lines_is_still_a_collision(self):
        code, said, _ = self.check({80: self.other(self.LINES_10_TO_12)})
        self.assertEqual(code, 1, said)
        self.assertIn("::error::edits collide with PR #80 on the same lines of docs/X.md", said)

    def test_on_a_draft_it_is_still_only_a_warning_of_one(self):
        code, said, _ = self.check({80: self.other(self.LINES_10_TO_12)}, draft=True)
        self.assertEqual(code, 0, said)
        self.assertIn("::notice::edits collide with PR #80 on the same lines of docs/X.md", said)

    def test_a_draft_in_a_crowd_reads_none_of_its_neighbours(self):
        """Ten checks of a new rule's draft, at 98 requests each, spent what
        every check of the repository shares for an hour."""
        crowd = {number: self.other(self.LINES_10_TO_12) for number in range(80, 180)}
        crowd[300] = self.other(self.LINES_10_TO_12, "docs/Y.md")
        code, said, asked = self.check(crowd, draft=True)
        self.assertEqual(code, 0, said)
        self.assertEqual(asked, [f"/repos/o/r/pulls/{self.MINE}/{key}?per_page=100&page=1"
                                 for key in ("files", "commits")])
        self.assertEqual(said.count("::notice::"), 1)
        self.assertIn("::notice::100 open pull requests change a file this draft changes: "
                      "#179, #178, #177, #176, #175 and 95 more.", said)
        # Marked ready it is compared with every one of them, and refused.
        code, said, asked = self.check(crowd)
        self.assertEqual(code, 1, said)
        self.assertEqual(said.count("::error::edits collide with PR #"), 100)
        self.assertEqual(len([path for path in asked if "/files?" in path]), 101)

    def test_a_draft_with_a_few_neighbours_is_still_told_of_the_lines(self):
        few = {80 + n: self.other(self.LINES_10_TO_12) for n in range(collab.DRAFT_NEIGHBOURS_READ)}
        code, said, _ = self.check(few, draft=True)
        self.assertEqual(code, 0, said)
        self.assertEqual(said.count("::notice::edits collide with PR #"), len(few))

    def test_a_draft_reads_nobody_when_the_one_question_gets_no_answer(self):
        def refused(*_):
            raise collab.CommandError("GitHub GraphQL failed: limited")
        code, said, asked = self.check(
            {n: self.other(self.LINES_10_TO_12) for n in range(80, 90)}, draft=True, graphql=refused)
        self.assertEqual(code, 0, said)
        self.assertEqual(len(asked), 2)
        self.assertIn("::notice::could not ask which open pull requests change the same files", said)

    def test_one_on_other_lines_of_the_file_is_still_only_mentioned(self):
        code, said, _ = self.check({80: self.other(self.LINES_90_TO_92)})
        self.assertEqual(code, 0, said)
        self.assertIn("PR #80 edits the same file(s) in different places", said)

    def test_one_that_shares_no_path_is_not_mentioned(self):
        code, said, _ = self.check({80: self.other(self.LINES_10_TO_12, "docs/Y.md")})
        self.assertEqual(code, 0, said)
        self.assertNotIn("#80", said)

    @staticmethod
    def index_node(number, **changes):
        return {"number": number, "isDraft": False, "isCrossRepository": False,
                "title": "One change", "body": "", "files": {
                    "totalCount": 1, "nodes": [{"path": "docs/X.md"}]}, **changes}

    @staticmethod
    def index_page(nodes, total, more=None):
        return {"repository": {"pullRequests": {
            "totalCount": total, "nodes": nodes,
            "pageInfo": {"hasNextPage": bool(more), "endCursor": more}}}}

    def test_the_open_list_also_gives_the_paths_and_the_coordination(self):
        for draft in (True, False):
            with self.subTest(draft):
                graphql = mock.Mock(side_effect=[
                    self.index_page([self.index_node(self.MINE), self.index_node(80, isCrossRepository=True),
                                     self.index_node(81, title="Experiment A", isDraft=True)], 5, "next"),
                    self.index_page([self.index_node(82, body="- Coordinated with: #77"),
                                     self.index_node(83, title="Experiment B")], 5)])
                with mock.patch.object(collab, "validate_pr", wraps=collab.validate_pr) as validated:
                    code, said, asked = self.check(
                        {n: self.other(self.LINES_10_TO_12) for n in range(80, 84)},
                        graphql=graphql, draft=draft)
                self.assertEqual(code, 0 if draft else 1, said)
                self.assertIn("edits collide with PR #83", said)
                self.assertEqual(sorted(self.files_asked(asked)), [82, 83])
                self.assertEqual(validated.call_args.kwargs["other_coordination"], {82: {77}, 83: set()})
                self.assertFalse(any("/pulls?state=open" in path for path in asked))
                self.assertEqual([c.args[1]["after"] for c in graphql.call_args_list], [None, "next"])

    def test_unreliable_open_list_still_asks_rest_and_finds_the_conflict(self):
        mine = self.index_node(self.MINE)
        for page in (
            self.index_page([mine], 2),
            self.index_page([mine, mine], 2),
            self.index_page([mine], 1, "next"),
            self.index_page([mine, self.index_node(80, body=None)], 2),
            self.index_page([mine, self.index_node(80, isCrossRepository="false")], 2),
            self.index_page([mine, self.index_node(80, isDraft=None)], 2),
        ):
            with self.subTest(page=page):
                code, said, asked = self.check({80: self.other(self.LINES_10_TO_12)},
                                                graphql=mock.Mock(return_value=page))
                self.assertEqual(code, 1, said)
                self.assertIn("edits collide with PR #80", said)
                self.assertTrue(any("/pulls?state=open" in path for path in asked))

    def test_one_incomplete_path_list_does_not_make_the_open_list_incomplete(self):
        for files in (None, {"totalCount": 101, "nodes": [{"path": "docs/Y.md"}]},
                      {"totalCount": 1, "nodes": [{"path": None}]}):
            with self.subTest(files=files):
                page = self.index_page([self.index_node(self.MINE), self.index_node(80, files=files)], 2)
                code, said, asked = self.check({80: self.other(self.LINES_10_TO_12)},
                                                graphql=mock.Mock(return_value=page))
                self.assertEqual(code, 1, said)
                self.assertIn("edits collide with PR #80", said)
                self.assertFalse(any("/pulls?state=open" in path for path in asked))

    def test_only_the_ones_that_share_a_path_are_compared_line_by_line(self):
        with mock.patch.object(collab, "validate_pr", wraps=collab.validate_pr) as validated:
            self.check({80: self.other(self.LINES_90_TO_92),
                        81: self.other(self.LINES_10_TO_12, "docs/Y.md")})
        given = validated.call_args.kwargs
        self.assertEqual(given["other_ranges"], {80: {"docs/X.md": [(90, 92)]}})
        self.assertEqual(set(given["other_coordination"]), {80})

    def files_asked(self, asked):
        """The other pull requests whose files were asked for, in order."""
        numbers = [int(found.group(1)) for found in
                   (re.search(r"/pulls/(\d+)/files", path) for path in asked) if found]
        return [number for number in numbers if number != self.MINE]

    def test_only_the_ones_that_share_a_path_are_asked_about_and_once(self):
        _, _, asked = self.check({80: self.other(self.LINES_10_TO_12),
                                  81: self.other(self.LINES_90_TO_92, "docs/Y.md")})
        self.assertEqual(self.files_asked(asked), [80])

    def test_every_one_is_asked_about_when_the_one_question_fails(self):
        def refused(query, variables, token):
            raise collab.CommandError("GitHub GraphQL failed: HTTP Error 502: Bad Gateway")

        code, said, asked = self.check({80: self.other(self.LINES_10_TO_12),
                                        81: self.other(self.LINES_90_TO_92, "docs/Y.md")},
                                       graphql=refused)
        self.assertEqual(sorted(self.files_asked(asked)), [80, 81])
        self.assertEqual(code, 1, said)
        self.assertIn("reading every open pull request in turn (GitHub GraphQL failed", said)
        self.assertIn("edits collide with PR #80", said)

    def test_one_with_more_files_than_the_answer_lists_is_read_in_full(self):
        many = [{"filename": f"docs/{n}.md", "patch": self.LINES_90_TO_92} for n in range(120)]
        code, said, asked = self.check({80: many + self.other(self.LINES_10_TO_12)})
        self.assertEqual(code, 1, said)
        self.assertIn("edits collide with PR #80", said)

    def test_a_graphql_answer_that_reports_an_error_is_no_answer(self):
        answer = io.BytesIO(json.dumps({"errors": [{"type": "RATE_LIMITED"}], "data": None}).encode())
        with mock.patch.object(collab.urllib.request, "urlopen", return_value=answer), \
                self.assertRaisesRegex(collab.CommandError, "RATE_LIMITED"):
            collab.github_graphql("query {}", {}, "token")

    def test_the_check_reads_its_own_files_first(self):
        _, _, asked = self.check({})
        self.assertEqual([path for path in asked if f"/pulls/{self.MINE}/files" in path][0],
                         f"/repos/o/r/pulls/{self.MINE}/files?per_page=100&page=1")

    def test_the_101st_open_pull_request_is_compared_too(self):
        others = {number: self.other(self.LINES_90_TO_92, "docs/Y.md") for number in range(100, 230)}
        others[229] = self.other(self.LINES_10_TO_12)
        code, said, asked = self.check(others)
        self.assertEqual(code, 1, said)
        self.assertIn("edits collide with PR #229", said)
        self.assertIn("/repos/o/r/pulls?state=open&per_page=100&page=2", asked)

    def test_the_check_does_not_ask_about_itself_among_the_others(self):
        _, _, asked = self.check({80: self.other(self.LINES_90_TO_92)})
        mine = [path for path in asked if f"/pulls/{self.MINE}/files" in path]
        # The same patch supplies the lines it rewrites and the lines it adds.
        self.assertEqual(len(mine), 1)


class ComparisonUnavailableTests(unittest.TestCase):
    """A comparison GitHub will not answer must not block a merge.

    On 2026-08-17 `/repos/.../compare/A...B` returned 404 for this repository
    for every pair — including two adjacent commits on `main` — while
    `/commits/<sha>` resolved both SHAs. The call was unguarded in all three
    of its sites, so `collaboration-policy` exited 1 on a traceback and a
    required check nobody could turn green stopped every merge in the fleet.
    """

    def event(self, tmp: Path, *, draft: bool = False) -> Path:
        path = tmp / "event.json"
        path.write_text(json.dumps({"pull_request": {
            "number": 77,
            "head": {"ref": "agent/mbp-m5-max-128/claude-1/t-20260817T000000Z-aaaa",
                     "sha": "head1234"},
            "base": {"sha": "base5678"},
            "draft": draft,
            "body": body(machine="mbp-m5-max-128", agent="claude-1",
                         paths="`docs/X.md`"),
        }}))
        return path

    def run_check(self, compare_raises: bool):
        """Run `check_pr_action` with only the compare call able to fail."""
        def fake_github_json(path, token):
            if "/compare/" in path:
                if compare_raises:
                    raise collab.CommandError(
                        "GitHub API /repos/x/compare/a...b failed (404): "
                        '{"message":"Not Found"}')
                return {"status": "ahead", "behind_by": 0}
            if path.endswith("pulls?state=open&per_page=100"):
                return []
            return []

        printed = []
        tmp = Path(tempfile.mkdtemp(prefix="civvis-compare-"))
        self.addCleanup(shutil.rmtree, tmp, True)
        with patch.object(collab, "github_json", side_effect=fake_github_json), \
                patch.object(collab, "pr_file_rows", return_value=[{"filename": "docs/X.md"}]), \
                patch.object(collab, "commit_subjects_of", return_value=["work"]), \
                patch.object(collab, "machine_registry", return_value=None), \
                patch("builtins.print", side_effect=lambda *a, **k: printed.append(" ".join(str(x) for x in a))):
            code = collab.check_pr_action(
                self.event(tmp), "token", "someone/CIVVIS")
        return code, "\n".join(printed)

    def test_the_gate_passes_when_github_will_not_compare(self):
        code, output = self.run_check(compare_raises=True)
        self.assertEqual(code, 0, output)
        self.assertIn("::notice::", output)
        self.assertIn("could not measure how far this branch trails main",
                      output)
        self.assertNotIn("::error::", output)

    def test_a_measurable_current_branch_still_passes_silently(self):
        code, output = self.run_check(compare_raises=False)
        self.assertEqual(code, 0, output)
        self.assertNotIn("could not measure", output)

    def test_a_real_staleness_error_is_still_an_error(self):
        # The degradation must not have softened the one refusal that matters.
        kind, _ = collab.base_staleness("behind", collab.STALE_BASE_LIMIT)
        self.assertEqual(kind, "error")

    def test_an_unmeasurable_comparison_is_never_read_as_a_verdict(self):
        for body_value in (None, {}, {"status": ""}, "nonsense"):
            comparison, reason = collab.comparison_or_reason(
                lambda value=body_value: value)
            self.assertIsNone(comparison, body_value)
            self.assertTrue(reason)

    def test_a_real_comparison_passes_through(self):
        comparison, reason = collab.comparison_or_reason(
            lambda: {"status": "behind", "behind_by": 4})
        self.assertEqual(reason, "")
        self.assertEqual(comparison["behind_by"], 4)

    def test_the_merged_pr_audit_reports_unknown_not_over_the_limit(self):
        def fake_gh_json(args, *, cwd=None):
            joined = " ".join(args)
            if "compare" in joined:
                raise collab.CommandError("gh api compare failed (404): x")
            if "check-runs" in joined:
                return {"check_runs": []}
            return {"headRefOid": "head1234",
                    "mergedAt": "2026-08-17T03:00:00Z"}

        with patch.object(collab, "gh_json", side_effect=fake_gh_json):
            errors = collab.merged_pr_gate_errors(42, base_sha="base5678")
        self.assertTrue(any("staleness unverified" in e for e in errors), errors)
        self.assertFalse(any("past the" in e for e in errors), errors)


class MachineRegistryTests(unittest.TestCase):
    def registry_file(self, text: str) -> Path:
        directory = tempfile.mkdtemp(prefix="civvis-machines-")
        path = Path(directory) / "MACHINES.md"
        path.write_text(text, encoding="utf-8")
        self.addCleanup(lambda: subprocess.run(
            [sys.executable, "-c",
             f"import shutil; shutil.rmtree({directory!r}, ignore_errors=True)"]))
        return path

    def test_collects_every_backticked_id_wherever_it_sits(self):
        registry = collab.machine_registry(self.registry_file(
            "| `win-desktop` | desktop | `old-name` |\n"
            "- `old-mbp`\n"
            "Prose mentioning `mbp-m5-max-128` counts too.\n"
        ))
        self.assertEqual(
            registry,
            {"win-desktop", "old-name", "old-mbp", "mbp-m5-max-128"},
        )

    def test_rejects_tokens_that_could_never_be_machine_ids(self):
        registry = collab.machine_registry(self.registry_file(
            "`win-desktop` but not `Not-Valid` nor `has_underscore`\n"
        ))
        self.assertEqual(registry, {"win-desktop"})

    def test_a_missing_registry_reads_as_none_not_empty(self):
        missing = Path(tempfile.mkdtemp(prefix="civvis-machines-")) / "no.md"
        self.assertIsNone(collab.machine_registry(missing))
        # None means "stay silent"; an empty set would notice every PR.

    def test_an_agent_or_task_id_that_spells_a_name_is_written_with_a_stand_in(self):
        import test_no_personal_information as rules

        for value in (f"claude-{rules.GIVEN}-61", f"{rules.FLEET}-fixer", f"fix-{rules.GIVEN}s-notes"):
            with self.subTest(value=len(value)):
                shown = collab.public_identifier(value)
                self.assertEqual(len(shown), len(value))
                self.assertFalse(list(rules.findings(shown.encode())), shown)
                self.assertRegex(shown, collab.ID_RE.pattern if len(shown) <= 32 else collab.TASK_RE.pattern)
        for value in ("claude-fable-privacy", "codex-47", "branch-names-name-nobody", "mbp-m5-max-128"):
            with self.subTest(value=value):
                self.assertEqual(collab.public_identifier(value), value)

    def test_start_names_the_branch_after_the_stand_in(self):
        source = Path(collab.__file__).read_text()
        start = source.split("def start_task(")[1].split("\ndef ")[0]
        rewrite = start.index("agent, args.task = public_identifier(agent), public_identifier(args.task)")
        self.assertLess(rewrite, start.index('branch = f"agent/{machine}/{agent}/{args.task}-{stamp}-{nonce}"'))

    def test_a_retired_id_is_known_by_digest_and_never_by_name(self):
        # The IDs retired on 2026-12-11 were built from a person's name, so
        # the tree holds a digest of each and nothing else. Assembled here for
        # the same reason: this file is public too.
        fleet, given = "mart" "bot", "mar" "tin"
        self.assertEqual(collab.retired_machine(f"{fleet}-mbp-m5-max-128"), "mbp-m5-max-128")
        self.assertEqual(collab.retired_machine(f"{given}s-m4-air"), "m4-air")
        self.assertEqual(collab.retired_machine(f"{fleet}-9985"), "threadripper-9985")
        # One that fitted two machines stands for neither.
        self.assertEqual(collab.retired_machine(f"{fleet}-mbp"), "")
        # A canonical ID, and an ID nobody has heard of, were never retired.
        for current in ("mbp-m5-max-128", "m4-air", "render-win-02"):
            self.assertIsNone(collab.retired_machine(current))
        registry = collab.machine_registry(Path(collab.__file__).resolve().parent.parent / "docs/MACHINES.md")
        for canonical in set(collab.RETIRED_MACHINE_IDS.values()) - {""}:
            self.assertIn(canonical, registry)
        source = Path(collab.__file__).read_text(encoding="utf-8")
        self.assertNotIn(fleet + "-mbp", source)
        self.assertNotIn(given + "-", source)


class RepositoryIsAskedForTests(unittest.TestCase):
    """The repository's owner is an account's name, so it is read, not written."""

    def test_a_workflow_is_told_and_a_clone_reads_its_origin(self):
        with mock.patch.dict(os.environ, {"GITHUB_REPOSITORY": "someone/civvis"}):
            self.assertEqual(collab.origin_repository(), "someone/civvis")
        for url in ("https://github.com/someone/CIVVIS.git", "git@github.com:someone/CIVVIS.git",
                    "ssh://git@github.com/someone/CIVVIS", "https://x-access-token:abc@github.com/someone/CIVVIS"):
            self.assertEqual(collab._GITHUB_ORIGIN_RE.match(url).group("slug"), "someone/CIVVIS", url)
        for url in ("https://example.com/someone/CIVVIS.git", "/tmp/somewhere", ""):
            self.assertIsNone(collab._GITHUB_ORIGIN_RE.match(url), url)

    def test_a_tree_that_is_no_clone_names_nothing(self):
        with tempfile.TemporaryDirectory() as temporary:
            lone = Path(temporary) / "civvis_collab.py"
            shutil.copyfile(Path(collab.__file__), lone)
            env = {k: v for k, v in os.environ.items()
                   if k not in ("GITHUB_REPOSITORY", "PYTHONPATH", "GIT_DIR")}
            env["GIT_CEILING_DIRECTORIES"] = temporary
            asked = subprocess.run(
                (sys.executable, "-c",
                 "import civvis_collab, sys; sys.stdout.write(repr(civvis_collab.REPOSITORY))"),
                cwd=temporary, env=env, capture_output=True, text=True)
            self.assertEqual(asked.stdout, "''", asked.stderr)

    def test_the_tools_do_not_spell_an_owner(self):
        tools = Path(collab.__file__).resolve().parent
        for name in ("civvis_collab.py", "stranded_work_report.py", "pr_triage_timer.py",
                     "live_status.py", "civvis_desktop_apps.py", "civvis_play_app.py"):
            source = (tools / name).read_text(encoding="utf-8")
            self.assertIsNone(
                re.search(r"(?:github\.com[/:]|githubusercontent\.com/|/repos/)[A-Za-z0-9-]+/CIVVIS\b", source),
                name)


class ImpersonalIdentityTests(unittest.TestCase):
    """A clone committing as a personal mailbox is moved to its account's
    noreply address by `start`; any other clone is left as it is."""

    def setUp(self):
        self.addCleanup(setattr, collab, "_MERGE_AUTHOR_EMAIL", "")
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name)
        subprocess.run(("git", "init", "-q", str(self.root)), check=True)

    def configured(self) -> str:
        return subprocess.run(
            ("git", "-C", str(self.root), "config", "--local", "--get", "user.email"),
            text=True, stdout=subprocess.PIPE, check=False,
        ).stdout.strip()

    def set_identity(self, name: str, email: str) -> None:
        for key, value in (("user.name", name), ("user.email", email)):
            subprocess.run(("git", "-C", str(self.root), "config", key, value), check=True)

    def configured_name(self) -> str:
        return subprocess.run(
            ("git", "-C", str(self.root), "config", "--local", "--get", "user.name"),
            text=True, stdout=subprocess.PIPE, check=False,
        ).stdout.strip()

    def fleet(self) -> tuple:
        import commit_identity
        return (commit_identity.FLEET_IDENTITY["GIT_AUTHOR_NAME"],
                commit_identity.FLEET_IDENTITY["GIT_AUTHOR_EMAIL"])

    def test_a_mailbox_becomes_the_fleet_account(self):
        self.set_identity("t", "someone@" "gmail.com")
        name, email = self.fleet()
        self.assertEqual(collab.impersonal_identity(self.root), email)
        self.assertEqual((self.configured_name(), self.configured()), (name, email))
        # Once is enough: the fleet account is not somebody.
        self.assertIsNone(collab.impersonal_identity(self.root))

    def test_a_noreply_address_that_spells_a_name_is_no_better_than_a_mailbox(self):
        """What the first version put in a mailbox's place: the account's own
        noreply address, which carries the account's name."""
        import test_no_personal_information as rules

        self.set_identity("14" + rules.FAMILY, f"12+{rules.GIVEN}{rules.FAMILY}@users.noreply.github.com")
        name, email = self.fleet()
        self.assertEqual(collab.impersonal_identity(self.root), email)
        self.assertEqual((self.configured_name(), self.configured()), (name, email))

    def test_a_name_that_spells_one_is_replaced_whatever_the_address(self):
        import test_no_personal_information as rules

        name, email = self.fleet()
        self.set_identity(rules.FLEET, email)
        self.assertEqual(collab.impersonal_identity(self.root), email)
        self.assertEqual(self.configured_name(), name)

    def test_any_other_identity_is_left_alone(self):
        self.set_identity("t", "fleet@example.com")
        self.assertIsNone(collab.impersonal_identity(self.root))
        self.assertEqual((self.configured_name(), self.configured()), ("t", "fleet@example.com"))


class SignInTests(unittest.TestCase):
    """A used-up hour of REST requests is not a bad token (2026-12-24)."""

    def signed_in(self, status, limits):
        answers = {"auth": status, "api": limits}
        with mock.patch.object(collab, "run", side_effect=lambda argv, **options: subprocess.CompletedProcess(
                argv, answers[argv[1]], stdout="", stderr="The token in keyring is invalid.")) as asked, \
                contextlib.redirect_stdout(io.StringIO()) as said:
            collab.require_sign_in(Path("/repo"))
        return [call.args[0][1:] for call in asked.call_args_list], said.getvalue()

    def test_a_sign_in_github_accepts_is_asked_about_once(self):
        self.assertEqual(self.signed_in(0, 1), ([("auth", "status")], ""))

    def test_a_used_up_limit_goes_on_and_says_so(self):
        asked, said = self.signed_in(1, 0)
        self.assertEqual(asked, [("auth", "status"), ("api", "rate_limit")])
        self.assertIn("the sign-in is good", said)

    def test_a_bad_token_stops_with_what_gh_said(self):
        with self.assertRaisesRegex(collab.CommandError, "gh auth status failed .*keyring is invalid"):
            self.signed_in(1, 1)

    def test_the_merge_asks_nothing_of_the_rest_side(self):
        # `ship` waits and merges through GraphQL. One REST request on the way
        # is enough to leave a green pull request open.
        self.addCleanup(setattr, collab, "_MERGE_AUTHOR_EMAIL", "")
        collab._MERGE_AUTHOR_EMAIL = None
        replies = ["123+some-bot@users.noreply.github.com\n", "PR_node\n",
                   json.dumps({"data": {"mergePullRequest": {"pullRequest": {"merged": True, "mergeCommit": {"oid": "f" * 40}}}}})]
        with mock.patch.object(collab.subprocess, "run", side_effect=[
                subprocess.CompletedProcess((), 0, stdout=reply, stderr="") for reply in replies]) as asked:
            self.assertTrue(collab.squash_merge_with_author(7, "a" * 40)["merged"])
        for call in asked.call_args_list:
            self.assertTrue(call.args[0][1:3] in (("api", "graphql"), ("pr", "view")), call.args[0])


class MergeAuthorTests(unittest.TestCase):
    """A squash merge is authored with the account's noreply address."""

    def setUp(self):
        collab._MERGE_AUTHOR_EMAIL = None
        self.addCleanup(setattr, collab, "_MERGE_AUTHOR_EMAIL", "")

    def answer(self, stdout, returncode=0):
        return subprocess.CompletedProcess((), returncode, stdout=stdout, stderr="")

    def test_the_address_is_the_signed_in_accounts_noreply(self):
        with patch.object(collab.subprocess, "run",
                          return_value=self.answer("123+some-bot@users.noreply.github.com\n")) as run:
            self.assertEqual(collab.merge_author_email(), "123+some-bot@users.noreply.github.com")
            self.assertEqual(collab.merge_author_email(), "123+some-bot@users.noreply.github.com")
        self.assertEqual(run.call_count, 1, "asked once, then remembered")

    def test_no_answer_and_a_strange_answer_are_no_address(self):
        for stdout, code in (("", 1), ("null+null@users.noreply.github.com\n", 0),
                             ("someone@example.com\n", 0)):
            collab._MERGE_AUTHOR_EMAIL = None
            with patch.object(collab.subprocess, "run", return_value=self.answer(stdout, code)):
                self.assertEqual(collab.merge_author_email(), "", stdout)

    def test_the_merge_names_the_address_and_the_head_it_expects(self):
        collab._MERGE_AUTHOR_EMAIL = "123+some-bot@users.noreply.github.com"
        replies = [
            self.answer("PR_node\n"),
            self.answer(json.dumps({"data": {"mergePullRequest": {"pullRequest": {
                "merged": True, "mergeCommit": {"oid": "f" * 40}}}}})),
        ]
        with patch.object(collab.subprocess, "run", side_effect=replies) as run:
            self.assertEqual(collab.squash_merge_with_author(7, "a" * 40),
                             {"merged": True, "sha": "f" * 40})
        sent = run.call_args_list[1].args[0]
        self.assertIn("email=123+some-bot@users.noreply.github.com", sent)
        self.assertIn("oid=" + "a" * 40, sent)
        self.assertIn("id=PR_node", sent)
        self.assertIn("mergeMethod: SQUASH", " ".join(sent))

    def test_the_squash_message_is_githubs_default_without_the_names(self):
        import test_no_personal_information as rules

        pr = {"number": 7, "title": " Reports link through the site ",
              "body": f"- Agent/session ID: `claude-{rules.GIVEN}-61`\r\n- Task: x\r\n"}
        title, body = collab.squash_message(pr)
        self.assertEqual(title, "Reports link through the site (#7)")
        self.assertEqual(body.splitlines()[1], "- Task: x")
        self.assertNotIn("\r", body)
        self.assertFalse(list(rules.findings((title + "\n" + body).encode())), body)
        # A caller that never read the pull request leaves GitHub its default.
        self.assertIsNone(collab.squash_message({"number": 7}))
        self.assertIsNone(collab.squash_message({"title": "x"}))

    def test_a_message_that_is_passed_is_sent_with_every_kind_of_merge(self):
        collab._MERGE_AUTHOR_EMAIL = "123+some-bot@users.noreply.github.com"
        replies = [
            self.answer("PR_node\n"),
            self.answer(json.dumps({"data": {"mergePullRequest": {"pullRequest": {
                "merged": True, "mergeCommit": {"oid": "f" * 40}}}}})),
        ]
        with patch.object(collab.subprocess, "run", side_effect=replies) as run:
            collab.squash_merge_with_author(7, "a" * 40, ("Title (#7)", "Body\nlines"))
        sent = run.call_args_list[1].args[0]
        self.assertIn("headline=Title (#7)", sent)
        self.assertIn("body=Body\nlines", sent)
        self.assertIn("commitHeadline: $headline, commitBody: $body", " ".join(sent))
        # The plain merge it falls back to carries the same words.
        with patch.object(collab, "squash_merge_with_author", return_value=None), \
             patch.object(collab, "gh_api_write", return_value={"merged": True, "sha": "s"}) as write:
            self.assertEqual(collab.merge_pr_or_observe_auto_merge(
                Path.cwd(), number=7, local_head="h", message=("Title (#7)", "Body")), "s")
        self.assertEqual(write.call_args.args[2], {
            "merge_method": "squash", "sha": "h",
            "commit_title": "Title (#7)", "commit_message": "Body"})

    def test_auto_merge_is_armed_with_the_message_and_the_address(self):
        address = "123+some-bot@users.noreply.github.com"
        words = ["--subject", "Title (#7)", "--body", "What changed"]
        for codes, armed, sent in (
                # An account that will not take the address may still merge.
                ([0], True, [True]), ([1, 0], True, [True, False]),
                ([1, 1], False, [True, False])):
            with self.subTest(codes=codes), \
                 patch.object(collab, "merge_author_email", return_value=address), \
                 patch.object(collab, "run", side_effect=[
                     subprocess.CompletedProcess([], code) for code in codes]) as run:
                shipment = collab.Shipment(
                    Path("/repo"), "branch", collab.build_parser().parse_args(["ship"]))
                shipment.pr = {"number": 7, "title": "Title", "body": "What changed"}
                shipment.arm_auto_merge()
                self.assertIs(shipment.auto_merge_armed, armed)
                commands = [call.args[0] for call in run.call_args_list]
                self.assertEqual([address in command for command in commands], sent)
                for command in commands:
                    at = command.index("--subject")
                    self.assertEqual(command[at:at + 4], words)
                    self.assertIn("--auto", command)

    def test_a_refusal_or_an_unknown_address_falls_back_to_the_plain_merge(self):
        collab._MERGE_AUTHOR_EMAIL = ""
        with patch.object(collab.subprocess, "run") as run:
            self.assertIsNone(collab.squash_merge_with_author(7, "a" * 40))
        run.assert_not_called()
        collab._MERGE_AUTHOR_EMAIL = "123+some-bot@users.noreply.github.com"
        with patch.object(collab.subprocess, "run",
                          side_effect=[self.answer("PR_node\n"), self.answer("", 1)]):
            self.assertIsNone(collab.squash_merge_with_author(7, "a" * 40))


class EveryManagedServiceIsRepairedOnEveryTask(unittest.TestCase):
    """A service `bootstrap` installs and `start` does not repair reaches only
    the machines bootstrapped after it was written.

    That is not hypothetical. `com.civvis.ladder-watchdog` was built on
    2026-08-17 to end a 14.3-hour silent ladder outage, and on 2026-08-18
    `mbp-m5-pro-64` — a host `host_plays_civ6()` calls a Civilization VI seat,
    with both freshness services loaded — did not have it, because the machine
    was bootstrapped before it existed and `start` repaired only the push guard
    and the freshness service.
    """

    def _source(self) -> str:
        return Path(collab.__file__).read_text(encoding="utf-8")

    def test_every_launchagent_installer_is_in_the_registry(self):
        """Discovered, not listed: find the installers, do not trust a list.

        Any `install_*` whose body writes into `~/Library/LaunchAgents` is a
        managed service and has to be repaired like one.
        """
        tree = ast.parse(self._source())
        installers = set()
        for node in ast.walk(tree):
            if not isinstance(node, ast.FunctionDef):
                continue
            if not node.name.startswith("install_"):
                continue
            body = ast.dump(node)
            if "LaunchAgents" in body:
                installers.add(node.name)
        self.assertTrue(installers, "no LaunchAgent installer was found at all")
        registered = {function for _name, function, _absent
                      in collab.MANAGED_SERVICES}
        self.assertEqual(
            installers - registered, set(),
            "an installer writes a LaunchAgent but nothing repairs it on "
            "`start`; add it to MANAGED_SERVICES",
        )

    def test_the_registry_names_real_functions(self):
        for _name, function, _absent in collab.MANAGED_SERVICES:
            with self.subTest(function=function):
                self.assertTrue(callable(getattr(collab, function, None)),
                                f"MANAGED_SERVICES names {function}, which does "
                                f"not exist")

    DISABLED = ('\tdisabled services = {\n\t\t"com.civvis.memguard" => disabled\n'
                '\t\t"\ncom.example.pasted\n" => enabled\n'
                '\t\t"com.civvis.spectator" => enabled\n\t\t"com.civvis.ladder-watchdog" => true\n\t}\n')

    def test_a_service_switched_off_in_launchd_is_left_alone(self):
        """2026-12-24: `start` rewrote two disabled services' plists to name a
        scratch clone, then failed because launchd would not load them."""
        called = []
        fakes = [mock.patch.object(collab, function, side_effect=lambda _repo, f=function: called.append(f))
                 for _name, function, _absent in collab.MANAGED_SERVICES]
        answer = subprocess.CompletedProcess((), 0, stdout=self.DISABLED, stderr="")
        with contextlib.ExitStack() as stack:
            for fake in fakes:
                stack.enter_context(fake)
            stack.enter_context(mock.patch.object(collab.sys, "platform", "darwin"))
            stack.enter_context(mock.patch.object(collab.os, "getuid", return_value=501, create=True))
            stack.enter_context(mock.patch.object(collab, "run", return_value=answer))
            stack.enter_context(mock.patch.object(collab, "repo_root", return_value=Path("/repo")))
            stack.enter_context(mock.patch.object(collab, "freshness_service_label", return_value="com.civvis.freshness.x"))
            self.assertEqual(collab.disabled_services(), {"com.civvis.memguard", "com.civvis.ladder-watchdog"})
            results = collab.install_managed_services(Path("/repo"))
        self.assertEqual(set(called), {function for _n, function, _a in collab.MANAGED_SERVICES}
                         - {"install_memory_guard", "install_ladder_supervisor"})
        off = {name for name, why, paths in results if "switched off" in why and not paths}
        self.assertEqual(off, {"memory guard", "ladder service"})

    def test_launchd_not_answering_switches_nothing_off(self):
        # An empty PATH is a real missing `launchctl`, which `run` raises for.
        with mock.patch.object(collab.sys, "platform", "darwin"), \
                mock.patch.object(collab.os, "getuid", return_value=501, create=True), \
                mock.patch.dict(os.environ, {"PATH": ""}):
            self.assertEqual(collab.disabled_services(), frozenset())
        with mock.patch.object(collab.sys, "platform", "linux"):
            self.assertEqual(collab.disabled_services(), frozenset())

    def test_every_managed_service_has_a_label_to_look_up(self):
        with mock.patch.object(collab, "repo_root", return_value=Path("/repo")), \
                mock.patch.object(collab, "freshness_service_label", return_value="com.civvis.freshness.x"):
            for _name, function, _absent in collab.MANAGED_SERVICES:
                with self.subTest(function=function):
                    self.assertTrue(collab.managed_service_label(function, Path("/repo")).startswith("com.civvis."))

    PROGRAMS = ("tools/civvis_collab.py", "tools/civ6_ladder.py", "tools/spectator_supervisor.py", "tools/ops/memguard.py",
                "tools/ops/ladder_watchdog.py", "tools/ops/civvis-game-supervisor.sh", "tools/ops/civvis_cache_prune.py",
                "tools/ops/civvis-spectator-runner.sh")

    def test_no_service_is_installed_from_the_task_that_repaired_it(self):
        """`start` is often run in a task worktree, and those are deleted. By
        2026-12-25 a memory guard had been installed from 19 of them, and had
        not run for 18 hours in all."""
        loaded, real = set(), collab.run

        def run(args, *rest, **options):
            if args[0] != "launchctl":
                return real(args, *rest, **options)
            label = Path(args[-1]).stem if args[1] == "bootstrap" else args[-1].split("/")[-1]
            there = label in loaded
            {"bootstrap": loaded.add, "bootout": loaded.discard}.get(args[1], str)(label)
            return subprocess.CompletedProcess(args, int(args[1] == "print" and not there), stdout="", stderr="")

        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp).resolve()
            clone, task = home / "CIVVIS", home / "civvis-a-task-0a1b"
            for name in self.PROGRAMS:
                (clone / name).parent.mkdir(parents=True, exist_ok=True)
                (clone / name).write_text("#\n", encoding="utf-8")
            (home / "civvis-civ6-runs").mkdir()
            for command in (("init", "-q", "-b", "main"), ("add", "."),
                            ("-c", "user.name=t", "-c", "user.email=t@example.com", "commit", "-q", "-m", "all"),
                            ("worktree", "add", "-q", "-b", "agent/a-task", str(task)),
                            ("worktree", "add", "-q", "--detach", str(home / "civvis-spectator-src"))):
                subprocess.run(["git", *command], cwd=clone, check=True, capture_output=True)
            with mock.patch.object(collab.Path, "home", staticmethod(lambda: home)), \
                    mock.patch.object(collab.sys, "platform", "darwin"), \
                    mock.patch.object(collab.os, "getuid", return_value=501, create=True), \
                    mock.patch.object(collab, "disabled_services", return_value=frozenset()), \
                    mock.patch.object(collab, "run", run):
                collab.install_managed_services(task)
                labels = {collab.managed_service_label(function, task) for _name, function, _absent in collab.MANAGED_SERVICES}
            agents = {path.stem: path.read_text(encoding="utf-8") for path in (home / "Library" / "LaunchAgents").glob("*.plist")}
            self.assertEqual(set(agents), labels, "a service this test did not get installed is one it does not hold")
            for label, text in agents.items():
                with self.subTest(label):
                    self.assertIn(str(clone), text)
                    self.assertNotIn(str(task), text)
        self.assertEqual(loaded, labels)

    def test_start_repairs_the_services_and_not_one_of_them(self):
        """`start` used to call `install_freshness_service` directly, which is
        precisely the shape that could not grow."""
        source = self._source()
        start = source.split("def start_task(")[1].split("\ndef ")[0]
        self.assertIn("install_managed_services(root)", start)
        self.assertNotIn("install_freshness_service(root)", start)

    def test_bootstrap_repairs_through_the_same_registry(self):
        source = self._source()
        boot = source.split("def bootstrap_command(")[1].split("\ndef ")[0]
        self.assertIn("install_managed_services(root)", boot)
        for _name, function, _absent in collab.MANAGED_SERVICES:
            with self.subTest(function=function):
                self.assertNotIn(f"{function}(root)", boot)


class APullRequestFromOutside(unittest.TestCase):
    """Anybody can open one on a public repository. The owner takes no code
    from outside (CONTRIBUTING.md), and until 2026-12-26 nothing here asked
    whose branch it was."""

    @staticmethod
    def pull(copy, number=7, **more):
        return {"number": number, "body": "", "head": {"ref": "main", "sha": "a", "repo": copy and {"full_name": copy}},
                "base": {"sha": "b", "repo": {"full_name": "o/r"}}, **more}

    def test_it_is_known_by_either_of_githubs_two_answers(self):
        self.assertFalse(collab.from_outside(self.pull("o/r")))
        self.assertTrue(collab.from_outside(self.pull("stranger/r")))
        self.assertTrue(collab.from_outside(self.pull(None)), "a copy deleted since")
        self.assertTrue(collab.from_outside({"isCrossRepository": True}))
        self.assertFalse(collab.from_outside({"isCrossRepository": False}))

    def test_the_policy_check_refuses_it_and_asks_nothing_more(self):
        with tempfile.TemporaryDirectory() as raw:
            event = Path(raw) / "event.json"
            event.write_text(json.dumps({"pull_request": self.pull("stranger/r")}), encoding="utf-8")
            said = io.StringIO()
            with mock.patch.object(collab, "github_json", side_effect=AssertionError("a request")), \
                    contextlib.redirect_stdout(said):
                self.assertEqual(collab.check_pr_action(event, "token", "o/r"), 1)
        self.assertIn(f"::error::{collab.FROM_OUTSIDE}", said.getvalue())

    def test_ship_refuses_it(self):
        self.assertIn(collab.FROM_OUTSIDE, collab.ship_pr_errors({"isCrossRepository": True}, "main"))
        self.assertNotIn(collab.FROM_OUTSIDE, collab.ship_pr_errors({"isCrossRepository": False}, "main"))
        with mock.patch.object(collab, "git", return_value="main"), \
                mock.patch.object(collab, "gh_json", return_value={}) as asked:
            collab.current_pr(Path("."))
        self.assertIn("isCrossRepository", asked.call_args.args[0][-1].split(","))

    def test_its_lines_hold_up_none_of_ours(self):
        ours, theirs = self.pull("o/r", 8), self.pull("stranger/r", 9)
        rows = [{"filename": "docs/X.md", "patch": "@@ -1 +1 @@\n-a\n+b"}]
        with mock.patch.object(collab, "github_pages", return_value=[ours, theirs]), \
                mock.patch.object(collab, "open_pr_index", return_value=(None, {})), \
                mock.patch.object(collab, "other_pr_file_rows", side_effect=lambda _r, numbers, _t: {n: rows for n in numbers}):
            ranges, _ = collab.edits_of_other_prs("o/r", 1, ["docs/X.md"], "token")
        self.assertEqual(list(ranges), [8])

    def test_the_agents_are_told_and_the_owners_word_still_stands(self):
        root = Path(collab.__file__).resolve().parent.parent
        self.assertIn("## What comes from outside", (root / "AGENTS.md").read_text(encoding="utf-8"))
        # The owner's own words, which may be reworded: "direct" came on 2026-12-29.
        self.assertRegex((root / "CONTRIBUTING.md").read_text(encoding="utf-8"),
                         r"hold off on accepting (?:\w+ )?code contributions",
                         "the owner takes code from outside now: AGENTS.md and FROM_OUTSIDE say otherwise")


class AnExperimentIsNotForMerge(unittest.TestCase):
    """A draft whose title begins with `Experiment` measures something and is
    closed, never merged (`docs/VERSION_CONTROL.md`, "An experiment on a
    runner"). Until 2026-12-26 every ship that rewrote one of its lines was
    refused until it named it: 42 times in ten hours for two of them."""

    @staticmethod
    def pull(number, title, draft=True):
        return {"number": number, "title": title, "draft": draft, "body": "",
                "head": {"ref": "b", "sha": "a", "repo": {"full_name": "o/r"}},
                "base": {"sha": "b", "repo": {"full_name": "o/r"}}}

    def compared_with(self, number, *pulls):
        rows = [{"filename": "docs/X.md", "patch": "@@ -1 +1 @@\n-a\n+b"}]
        with mock.patch.object(collab, "github_pages", return_value=list(pulls)), \
                mock.patch.object(collab, "open_pr_index", return_value=(None, {})), \
                mock.patch.object(collab, "other_pr_file_rows", side_effect=lambda _r, numbers, _t: {n: rows for n in numbers}):
            ranges, _ = collab.edits_of_other_prs("o/r", number, ["docs/X.md"], "token")
        return sorted(ranges)

    def test_its_lines_hold_up_none_of_ours(self):
        self.assertEqual(self.compared_with(
            1,
            self.pull(8, "Experiment (not for merge): what a late city is worth"),
            self.pull(9, "Experiment only: four rules against the real pace"),
            self.pull(10, "A Settler keeps out of a raider's reach"),
        ), [10])

    def test_marked_ready_or_under_another_title_it_is_compared(self):
        self.assertEqual(self.compared_with(
            1,
            self.pull(8, "Experiment only: four rules against the real pace", draft=False),
            self.pull(9, "An experiment with the opening builds"),
            self.pull(10, "Experiments page: each series is an Experiment"),
            self.pull(11, "Experimental cache for the planner's reads"),
        ), [8, 9, 10, 11])
        for title in ("Experiment: x", "Experiment, not for merging: x", "Experiment (not for merge): x", "Experiment"):
            with self.subTest(title=title):
                self.assertTrue(collab.experiment_draft({"title": title, "draft": True}))
        self.assertFalse(collab.experiment_draft({"title": "Experiment: x", "isDraft": False}))
        self.assertTrue(collab.experiment_draft({"title": "Experiment: x", "isDraft": True}))
        self.assertFalse(collab.experiment_draft({"title": None, "draft": True}))

    def test_when_it_is_the_one_checked_it_is_compared_with_every_other(self):
        self.assertEqual(self.compared_with(
            8,
            self.pull(8, "Experiment (not for merge): what a late city is worth"),
            self.pull(9, "Experiment only: four rules against the real pace"),
            self.pull(10, "A Settler keeps out of a raider's reach"),
            self.pull(11, "The Grand Bazaar's Amenities come after the luxuries", draft=False),
        ), [10, 11])

    def test_the_title_is_the_one_the_gate_measures_a_draft_by(self):
        root = Path(collab.__file__).resolve().parent.parent
        speed = (root / ".github" / "workflows" / "speed.yml").read_text(encoding="utf-8")
        self.assertIn(f"startsWith(github.event.pull_request.title, '{collab.EXPERIMENT_TITLE}')", speed)
        told = (root / "docs" / "VERSION_CONTROL.md").read_text(encoding="utf-8")
        self.assertIn(f"`{collab.EXPERIMENT_TITLE} (not for merge): <the question>` and leave it a draft", told)

    def test_the_agents_are_told(self):
        root = Path(collab.__file__).resolve().parent.parent
        for name in ("AGENTS.md", "docs/collaboration-policy.md"):
            with self.subTest(name=name):
                self.assertIn("draft titled `Experiment`", (root / name).read_text(encoding="utf-8"))


class EveryCheckIsRequiredOrSaysWhyNot(unittest.TestCase):
    """There is no branch protection on this repository, so `REQUIRED_CHECKS`
    is the only thing that makes a check binding.

    `rust-quality` was in neither list and merged red: five commits on `main`
    in its forty most recent runs are failures, and #1954 merged with its final
    `rust-quality` run FAILING while every other check was green. A ratchet
    nobody has to pass ratchets nothing.

    Discovered, not listed: the check names are read out of the workflows that
    actually run on a pull request, so a gate added tomorrow is a deliberate
    decision rather than an omission nobody can tell from an oversight.
    """

    WORKFLOWS = Path(collab.__file__).resolve().parent.parent / ".github" / "workflows"

    def pull_request_checks(self) -> set:
        """Every check name a pull request gets: one per job, not per workflow.

        `published-build` and `control-mod` are jobs inside `cargo-test`'s
        workflow, so keying on workflow names alone would miss two of the six.
        """
        names = set()
        for path in sorted(self.WORKFLOWS.glob("*.yml")):
            text = path.read_text(encoding="utf-8")
            trigger = text.split("jobs:", 1)[0]
            if "pull_request" not in trigger:
                continue
            inside = False
            for line in text.splitlines():
                if line.startswith("jobs:"):
                    inside = True
                    continue
                if inside and line and not line[0].isspace():
                    break
                if inside and re.match(r"^  [A-Za-z][\w-]*:\s*$", line):
                    names.add(line.strip().rstrip(":"))
        return names

    def test_the_workflows_are_read_not_assumed(self):
        found = self.pull_request_checks()
        self.assertTrue(found, "no pull-request workflow jobs were found")
        # The two that live inside another workflow are the reason this reads
        # jobs rather than workflow names.
        self.assertIn("published-build", found)
        self.assertIn("control-mod", found)

    def test_every_one_is_required_or_carries_a_reason(self):
        unaccounted = sorted(
            self.pull_request_checks()
            - set(collab.REQUIRED_CHECKS)
            - set(collab.FOLDED_CHECKS)
            - set(collab.HELD_UNLESS_RED_ON_MAIN)
            - set(collab.HELD_WHERE_STARTED)
            - set(collab.ADVISORY_CHECKS))
        self.assertEqual(unaccounted, [], (
            "these checks run on every pull request and nothing says whether "
            "they may block a merge. Add them to REQUIRED_CHECKS, or to "
            "ADVISORY_CHECKS with the reason they may go red and merge anyway: "
            f"{unaccounted}"))

    def test_no_check_is_both(self):
        self.assertEqual(
            set(collab.REQUIRED_CHECKS) & set(collab.ADVISORY_CHECKS), set())
        self.assertEqual(
            set(collab.FOLDED_CHECKS)
            & (set(collab.REQUIRED_CHECKS) | set(collab.ADVISORY_CHECKS)), set())
        self.assertEqual(
            set(collab.HELD_UNLESS_RED_ON_MAIN)
            & (set(collab.REQUIRED_CHECKS) | set(collab.ADVISORY_CHECKS)
               | set(collab.FOLDED_CHECKS)), set())

    def test_a_check_only_some_get_holds_those_that_get_it(self):
        def row(name, conclusion="SUCCESS", status="COMPLETED"):
            return {"name": name, "status": status, "conclusion": conclusion, "startedAt": "2026-12-26T06:00:00Z"}

        required = [row(name) for name in collab.REQUIRED_CHECKS]
        gate, publish = "site-rehearsal / gate", "site-rehearsal / publish"
        self.assertEqual(collab.required_check_state(required), ("success", []))
        for rows, verdict in (
            ([row(gate, "", "QUEUED")], ("pending", [publish])),
            ([row(gate)], ("pending", [publish])),
            ([row(gate), row(publish, "", "IN_PROGRESS")], ("pending", [publish])),
            ([row(gate), row(publish, "FAILURE")], ("failed", [publish])),
            ([row(gate), row(publish, "CANCELLED")], ("retryable", [publish])),
            ([row(gate), row(publish)], ("success", [])),
        ):
            with self.subTest(rows=rows):
                self.assertEqual(collab.required_check_state(required + rows), verdict)

    def test_the_rehearsal_is_the_publish_with_nothing_sent(self):
        """The check's name is made of both workflows' job names, and a
        rehearsal must neither deploy nor wait in the publishes' line."""
        found = self.pull_request_checks()
        for job, check in collab.HELD_WHERE_STARTED.items():
            self.assertIn(job, found)
            self.assertNotIn(job, collab.ADVISORY_CHECKS)
        rehearsal = (self.WORKFLOWS / "site-rehearsal.yml").read_text(encoding="utf-8")
        publish = (self.WORKFLOWS / "to-test-auto-30.yml").read_text(encoding="utf-8")
        self.assertIn("  site-rehearsal:\n    uses: ./.github/workflows/to-test-auto-30.yml\n"
                      "    with:\n      deploy: false\n      rehearsal: true\n", rehearsal)
        self.assertNotIn("secrets:", rehearsal)
        self.assertIn("\n  publish:\n", publish)
        self.assertIn("  group: ${{ inputs.rehearsal && format('site-rehearsal-of-{0}', github.ref) || 'to-test-auto-30' }}\n"
                      "  cancel-in-progress: ${{ inputs.rehearsal || false }}\n", publish)
        # What it builds is of a merge that never was: no engine is kept.
        self.assertEqual(len(re.findall(r"outputs\.built == 'true' && !inputs\.rehearsal\n", publish)), 2)
        self.assertNotRegex(publish, r"outputs\.built == 'true'\n")

    def test_a_check_held_unless_main_is_red_binds_through_a_required_one(self):
        """These two are in neither of the other lists: they are not
        advisory, and their failure does not doom the check that reads them,
        which may yet find the same failure on `main`. `test_ci_gate.py`
        holds the workflow to the list."""
        self.assertEqual(collab.HELD_UNLESS_RED_ON_MAIN,
                         {"published-build": "cargo-test", "control-mod": "cargo-test"})
        found = self.pull_request_checks()
        for name, through in collab.HELD_UNLESS_RED_ON_MAIN.items():
            with self.subTest(check=name):
                self.assertIn(name, found)
                self.assertIn(through, collab.REQUIRED_CHECKS)
                self.assertNotIn(name, collab.ADVISORY_CHECKS)

    def test_a_folded_check_binds_through_a_required_one(self):
        """A job is left out of `REQUIRED_CHECKS` this way only while a
        required check fails for it; `test_ci_gate.py` holds the workflow to
        that."""
        found = self.pull_request_checks()
        for name, through in collab.FOLDED_CHECKS.items():
            with self.subTest(check=name):
                self.assertIn(name, found)
                self.assertIn(through, collab.REQUIRED_CHECKS)

    def test_an_advisory_reason_is_a_reason(self):
        for name, reason in collab.ADVISORY_CHECKS.items():
            with self.subTest(check=name):
                self.assertGreater(len(reason), 40,
                                   f"{name} is waved through without a reason")

    def test_rust_quality_is_required(self):
        """The specific hole this closes; a rename must not silently reopen it."""
        self.assertIn("rust-quality", collab.REQUIRED_CHECKS)


class AManagedJobThatFailsToLoadSaysSo(unittest.TestCase):
    """`launchctl bootout` is asynchronous and `bootstrap` behind it fails.

    Measured on `mbp-m5-max-128` 2026-08-18: `bootstrap` printed "installed
    CIVVIS spectator service" while `launchctl print` could not find the job at
    all. The identical command by hand a moment later loaded it first try — the
    signature of a race, not a bad plist. Every call in the loader passed
    `check=False`, so nothing said a word, and the service simply stopped
    existing.
    """

    def _driver(self, script):
        """A fake `run` whose `launchctl print` answers follow `script`."""
        state = {"loaded": script.pop(0), "calls": []}

        class Done:
            def __init__(self, rc):
                self.returncode = rc
                self.stdout = ""
                self.stderr = ""

        def run(argv, **kwargs):
            state["calls"].append(list(argv))
            verb = argv[1] if len(argv) > 1 else ""
            if verb == "print":
                return Done(0 if state["loaded"] else 1)
            if verb == "bootout":
                return Done(0)
            if verb == "bootstrap":
                if script:
                    state["loaded"] = script.pop(0)
                return Done(0 if state["loaded"] else 1)
            return Done(0)

        return run, state

    def test_a_bootstrap_that_loses_the_race_is_retried(self):
        # loaded, then still-not-loaded once, then loaded.
        run, state = self._driver([True, False, True])
        with mock.patch.object(collab, "run", run), \
             mock.patch.object(collab.time, "sleep", lambda s: None):
            collab.load_managed_job("com.example.job", Path("/x.plist"))
        bootstraps = [c for c in state["calls"] if c[1] == "bootstrap"]
        self.assertGreaterEqual(len(bootstraps), 2, state["calls"])

    def test_a_job_that_never_loads_raises_rather_than_reporting_success(self):
        run, _ = self._driver([False])
        with mock.patch.object(collab, "run", run), \
             mock.patch.object(collab.time, "sleep", lambda s: None):
            with self.assertRaises(collab.CommandError) as caught:
                collab.load_managed_job("com.example.job", Path("/x.plist"),
                                               attempts=3)
        self.assertIn("absent", str(caught.exception))

    def test_a_job_that_loads_first_try_is_not_retried(self):
        run, state = self._driver([False, True])
        with mock.patch.object(collab, "run", run), \
             mock.patch.object(collab.time, "sleep", lambda s: None):
            collab.load_managed_job("com.example.job", Path("/x.plist"))
        bootstraps = [c for c in state["calls"] if c[1] == "bootstrap"]
        self.assertEqual(len(bootstraps), 1, state["calls"])

    def test_the_bootout_is_waited_out_before_bootstrapping(self):
        run, state = self._driver([True, True])
        with mock.patch.object(collab, "run", run), \
             mock.patch.object(collab.time, "sleep", lambda s: None):
            try:
                collab.load_managed_job("com.example.job", Path("/x.plist"),
                                               attempts=2)
            except collab.CommandError:
                pass
        order = [c[1] for c in state["calls"]]
        self.assertIn("bootout", order)
        self.assertLess(order.index("bootout"), order.index("bootstrap"),
                        "the teardown has to be waited out first")


class GeneratedDocumentMergeTests(unittest.TestCase):
    """`ship` resolves a generated-document conflict and nothing else."""

    def git(self, repo, *args):
        return subprocess.run(
            ("git", "-C", str(repo), *args),
            check=True,
            capture_output=True,
            text=True,
        ).stdout.strip()

    def repo_with_generator(self, root):
        """A repo whose `docs/generated.txt` is the sorted union of `arms/`."""
        self.git(root.parent, "init", "--initial-branch=main", str(root))
        self.git(root, "config", "user.email", "merge@example.invalid")
        self.git(root, "config", "user.name", "Merge Test")
        (root / "tools").mkdir()
        (root / "docs").mkdir()
        (root / "arms").mkdir()
        (root / "tools" / "gen.py").write_text(
            "import sys\n"
            "from pathlib import Path\n"
            "root = Path(__file__).resolve().parent.parent\n"
            "arms = sorted(p.name for p in (root / 'arms').iterdir())\n"
            "want = ''.join(name + '\\n' for name in arms)\n"
            "out = root / 'docs' / 'generated.txt'\n"
            "if '--check' in sys.argv:\n"
            "    sys.exit(0 if out.read_text() == want else 1)\n"
            "out.write_text(want)\n",
            encoding="utf-8",
        )
        (root / "arms" / "base").write_text("", encoding="utf-8")
        (root / "docs" / "generated.txt").write_text("base\n", encoding="utf-8")
        self.git(root, "add", "-A")
        self.git(root, "commit", "-m", "seed")

    def diverge(self, root):
        """Two branches that each register an arm, so the generated file collides."""
        self.git(root, "checkout", "-b", "task")
        (root / "arms" / "mine").write_text("", encoding="utf-8")
        (root / "docs" / "generated.txt").write_text("base\nmine\n", encoding="utf-8")
        self.git(root, "add", "-A")
        self.git(root, "commit", "-m", "mine")
        self.git(root, "checkout", "main")
        (root / "arms" / "theirs").write_text("", encoding="utf-8")
        (root / "docs" / "generated.txt").write_text("base\ntheirs\n", encoding="utf-8")
        self.git(root, "add", "-A")
        self.git(root, "commit", "-m", "theirs")
        self.git(root, "checkout", "task")

    def registry(self):
        return {"docs/generated.txt": ("tools/gen.py", "--write")}

    def test_a_generated_only_conflict_is_resolved_by_regenerating_both_sides(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "repo"
            self.repo_with_generator(root)
            self.diverge(root)
            merged = subprocess.run(
                ("git", "-C", str(root), "merge", "--no-edit", "main"),
                capture_output=True,
                text=True,
            )
            self.assertNotEqual(merged.returncode, 0, "the fixture must actually conflict")
            with patch.dict(collab.REGENERATED_ON_MERGE, self.registry(), clear=True):
                conflicted = collab.settleable_conflicts(root)
                self.assertEqual(conflicted, ["docs/generated.txt"])
                collab.resolve_by_regenerating(root, conflicted)
            self.git(root, "commit", "--no-edit")
            # Both registrations survive: the resolution is the generator's
            # output over the merged sources, not either branch's file.
            self.assertEqual(
                (root / "docs" / "generated.txt").read_text(encoding="utf-8"),
                "base\nmine\ntheirs\n",
            )
            self.assertEqual(self.git(root, "diff", "--name-only", "--diff-filter=U"), "")

    def test_a_conflict_touching_anything_else_is_left_to_the_author(self):
        """⚠ The whole safety argument: regenerating over a conflicted *source*
        would publish one side's arms and call it a merge."""
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "repo"
            self.repo_with_generator(root)
            self.git(root, "checkout", "-b", "task")
            (root / "arms" / "mine").write_text("", encoding="utf-8")
            (root / "docs" / "generated.txt").write_text("base\nmine\n", encoding="utf-8")
            (root / "tools" / "gen.py").write_text("# mine\n", encoding="utf-8")
            self.git(root, "add", "-A")
            self.git(root, "commit", "-m", "mine")
            self.git(root, "checkout", "main")
            (root / "arms" / "theirs").write_text("", encoding="utf-8")
            (root / "docs" / "generated.txt").write_text("base\ntheirs\n", encoding="utf-8")
            (root / "tools" / "gen.py").write_text("# theirs\n", encoding="utf-8")
            self.git(root, "add", "-A")
            self.git(root, "commit", "-m", "theirs")
            self.git(root, "checkout", "task")
            subprocess.run(
                ("git", "-C", str(root), "merge", "--no-edit", "main"),
                capture_output=True,
                text=True,
            )
            unmerged = self.git(root, "diff", "--name-only", "--diff-filter=U").split("\n")
            self.assertIn("tools/gen.py", unmerged)
            with patch.dict(collab.REGENERATED_ON_MERGE, self.registry(), clear=True):
                self.assertEqual(
                    collab.settleable_conflicts(root),
                    [],
                    "a source conflict must disable the automatic resolution entirely",
                )

    def test_a_clean_tree_offers_nothing_to_resolve(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "repo"
            self.repo_with_generator(root)
            with patch.dict(collab.REGENERATED_ON_MERGE, self.registry(), clear=True):
                self.assertEqual(collab.settleable_conflicts(root), [])

    def test_the_registry_covers_every_artifact_the_generator_owns(self):
        """Discovered, not listed: a third artifact cannot be added to
        `eval_manifest.py` and quietly left out of the merge resolver."""
        sys.path.insert(0, str(Path(__file__).resolve().parent))
        import eval_manifest

        self.assertEqual(
            sorted(name for name, command in collab.REGENERATED_ON_MERGE.items()
                   if command[0] == "tools/eval_manifest.py"),
            sorted(eval_manifest.GENERATED_OUTPUTS),
        )
        self.assertTrue(eval_manifest.GENERATED_OUTPUTS)

    def test_the_gene_ledger_entry_names_what_its_writer_writes(self):
        """The five paths are the writers' own constants, read here, so a
        sixth output added to `genes.py write` fails this test instead of
        stopping every settled merge on a path nobody listed."""
        sys.path.insert(0, str(Path(__file__).resolve().parent))
        import genes
        import genome_cost

        root = Path(__file__).resolve().parent.parent
        written = {
            str(path.relative_to(root))
            for path in (genes.LEDGER_JSON, genes.REGISTRY_PATH, genes.RANKING_MD,
                         genes.EVIDENCE_MD, genome_cost.RECORD_JSON)
        }
        self.assertEqual(set(collab.REGENERATION_ALSO_WRITES[collab.GENE_LEDGER_WRITE]), written)
        settled = {name for name, command in collab.REGENERATED_ON_MERGE.items()
                   if command == collab.GENE_LEDGER_WRITE}
        self.assertEqual(settled, {"GENE_HEURISTIC_RANKING.md", "docs/GENE_RANKING_EVIDENCE.md"})
        self.assertLess(settled, written)
        # What `write` reads is a source: a conflict in it is never settled
        # by running `write`.
        for source in (genes.LEDGER_JSON, genes.REGISTRY_PATH):
            self.assertNotIn(str(source.relative_to(root)), collab.REGENERATED_ON_MERGE)
        # The two commands exist under the names this tool runs them by.
        tool = (root / "tools" / "genes.py").read_text(encoding="utf-8")
        self.assertEqual(collab.GENE_LEDGER_WRITE, ("tools/genes.py", "write"))
        self.assertEqual(collab.REGENERATION_CHECKS[collab.GENE_LEDGER_WRITE],
                         ("tools/genes.py", "check"))
        for command in ("write", "check"):
            self.assertIn(f'sub.add_parser("{command}"', tool)

    def test_every_generator_with_a_check_of_its_own_is_one_that_settles(self):
        commands = set(collab.REGENERATED_ON_MERGE.values())
        self.assertLessEqual(set(collab.REGENERATION_CHECKS), commands)
        self.assertLessEqual(set(collab.REGENERATION_ALSO_WRITES), commands)
        self.assertFalse(set(collab.REGENERATED_ON_MERGE) & set(collab.MERGED_AS_NAME_SETS))

    def repo_with_a_ledger(self, root):
        """A generator shaped like the gene ledger's: `write` and `check`
        subcommands, and a second file (`docs/count.txt`, the number of arms)
        that both branches change to the same bytes. It merges cleanly and is
        wrong afterwards, which is what the ledger beside a conflicted
        ranking is."""
        self.repo_with_generator(root)
        (root / "tools" / "ledger.py").write_text(
            "import sys\n"
            "from pathlib import Path\n"
            "root = Path(__file__).resolve().parent.parent\n"
            "arms = sorted(p.name for p in (root / 'arms').iterdir())\n"
            "if 'broken' in arms:\n"
            "    print('table of everything')\n"
            "    print('ledger: reading the sources', file=sys.stderr)\n"
            "    sys.exit('ledger: the arm named broken cannot be priced')\n"
            "want = {'docs/generated.txt': ''.join(a + '\\n' for a in arms),\n"
            "        'docs/count.txt': str(len(arms)) + '\\n'}\n"
            "if 'stray' in arms:\n"
            "    want['docs/stray.txt'] = 'x\\n'\n"
            "if sys.argv[1] == 'check':\n"
            "    if 'unpriced' in arms:\n"
            "        sys.exit('ledger: the rule removes unpriced; cut it first')\n"
            "    sys.exit(0 if all((root / n).read_text() == t for n, t in want.items()) else 1)\n"
            "assert sys.argv[1] == 'write'\n"
            "for n, t in want.items():\n"
            "    (root / n).write_text(t)\n",
            encoding="utf-8",
        )
        (root / "docs" / "count.txt").write_text("1\n", encoding="utf-8")
        (root / "docs" / "stray.txt").write_text("\n", encoding="utf-8")
        self.git(root, "add", "-A")
        self.git(root, "commit", "-m", "ledger")

    WRITE = ("tools/ledger.py", "write")

    def ledger(self, *, also=("docs/count.txt",)):
        """The three registries patched to the fixture's generator."""
        stack = contextlib.ExitStack()
        stack.enter_context(patch.dict(
            collab.REGENERATED_ON_MERGE, {"docs/generated.txt": self.WRITE}, clear=True))
        stack.enter_context(patch.dict(
            collab.REGENERATION_CHECKS, {self.WRITE: ("tools/ledger.py", "check")}, clear=True))
        stack.enter_context(patch.dict(
            collab.REGENERATION_ALSO_WRITES, {self.WRITE: tuple(also)}, clear=True))
        return stack

    def diverge_with_a_ledger(self, root, mine="mine", theirs="theirs"):
        for branch, arm in (("task", mine), ("main", theirs)):
            self.git(root, "checkout", "-b" if branch == "task" else "-q", branch)
            (root / "arms" / arm).write_text("", encoding="utf-8")
            (root / "docs" / "generated.txt").write_text(f"base\n{arm}\n", encoding="utf-8")
            (root / "docs" / "count.txt").write_text("2\n", encoding="utf-8")
            self.git(root, "add", "-A")
            self.git(root, "commit", "-m", arm)
        self.git(root, "checkout", "task")
        merged = subprocess.run(("git", "-C", str(root), "merge", "--no-edit", "main"),
                                capture_output=True, text=True)
        self.assertNotEqual(merged.returncode, 0, "the fixture must actually conflict")
        self.assertEqual(self.git(root, "diff", "--name-only", "--diff-filter=U"),
                         "docs/generated.txt", "and only in the generated document")

    def test_what_the_generator_rewrites_beside_the_conflict_is_committed_too(self):
        """The file that merged cleanly said 2 on both sides; three arms make
        it 3. Staging only the conflicted document would commit a count its
        own generator calls stale."""
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "repo"
            self.repo_with_a_ledger(root)
            self.diverge_with_a_ledger(root)
            self.assertEqual((root / "docs" / "count.txt").read_text(), "2\n")
            with self.ledger(), contextlib.redirect_stdout(io.StringIO()) as said:
                collab.settle_merge_conflict(root, "CONFLICT in docs/generated.txt")
            self.assertIn("regenerating docs/generated.txt", said.getvalue())
            self.assertEqual((root / "docs" / "generated.txt").read_text(),
                             "base\nmine\ntheirs\n")
            self.assertEqual((root / "docs" / "count.txt").read_text(), "3\n")
            self.assertEqual(self.git(root, "status", "--porcelain"), "")
            self.assertEqual(self.git(root, "show", "HEAD:docs/count.txt"), "3")
            self.assertEqual(self.git(root, "log", "-1", "--format=%B").splitlines()[-1],
                             "Settled by ship: regenerated docs/generated.txt")
            self.assertEqual(len(self.git(root, "rev-list", "--parents", "-1", "HEAD").split()), 3)
            # Its own check, by its own name: `ledger.py --check` would have
            # died on the assert.
            done = subprocess.run((sys.executable, str(root / "tools" / "ledger.py"), "check"))
            self.assertEqual(done.returncode, 0)

    def test_a_path_the_generator_is_not_known_to_write_stops_the_merge(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "repo"
            self.repo_with_a_ledger(root)
            self.diverge_with_a_ledger(root)
            with self.ledger(also=()):
                with self.assertRaises(collab.CommandError) as raised:
                    with contextlib.redirect_stdout(io.StringIO()):
                        collab.settle_merge_conflict(root, "CONFLICT in docs/generated.txt")
            self.assertIn("also changed docs/count.txt", str(raised.exception))
            self.assertIn("the merge is open", str(raised.exception))
            # Nothing was committed: the merge is still the author's to finish.
            self.assertTrue((root / ".git" / "MERGE_HEAD").exists())
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "repo"
            self.repo_with_a_ledger(root)
            self.diverge_with_a_ledger(root, mine="stray")
            with self.ledger():
                with self.assertRaises(collab.CommandError) as raised:
                    with contextlib.redirect_stdout(io.StringIO()):
                        collab.settle_merge_conflict(root, "CONFLICT in docs/generated.txt")
            self.assertIn("also changed docs/stray.txt", str(raised.exception))
            self.assertNotIn("count.txt", str(raised.exception))

    def test_a_generator_that_cannot_write_or_does_not_pass_its_check_stops_the_merge(self):
        for arm, command, reason in (
                ("broken", "write", "the arm named broken cannot be priced"),
                ("unpriced", "check", "the rule removes unpriced; cut it first")):
            with self.subTest(arm=arm), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary) / "repo"
                self.repo_with_a_ledger(root)
                self.diverge_with_a_ledger(root, mine=arm)
                with self.ledger():
                    with self.assertRaises(collab.CommandError) as raised:
                        with contextlib.redirect_stdout(io.StringIO()):
                            collab.settle_merge_conflict(root, "CONFLICT")
                said = str(raised.exception)
                self.assertIn(f"`python3 tools/ledger.py {command}` could not settle", said)
                self.assertIn(reason, said)
                self.assertNotIn("table of everything", said)
                self.assertNotIn("reading the sources", said, "its last line is the reason")
                self.assertIn("finish it by hand", said)
                self.assertTrue((root / ".git" / "MERGE_HEAD").exists())

    def test_settle_finishes_a_generated_only_conflict(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "repo"
            self.repo_with_generator(root)
            self.diverge(root)
            subprocess.run(
                ("git", "-C", str(root), "merge", "--no-edit", "main"),
                capture_output=True,
                text=True,
            )
            with patch.dict(collab.REGENERATED_ON_MERGE, self.registry(), clear=True):
                collab.settle_merge_conflict(root, "conflict in docs/generated.txt")
            self.assertEqual(self.git(root, "diff", "--name-only", "--diff-filter=U"), "")
            self.assertEqual(
                (root / "docs" / "generated.txt").read_text(encoding="utf-8"),
                "base\nmine\ntheirs\n",
            )
            # The merge is committed, not left staged for somebody else to find.
            self.assertEqual(self.git(root, "status", "--porcelain"), "")

    def test_settle_re_raises_anything_it_may_not_touch(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "repo"
            self.repo_with_generator(root)
            with patch.dict(collab.REGENERATED_ON_MERGE, self.registry(), clear=True):
                with self.assertRaises(collab.CommandError) as raised:
                    collab.settle_merge_conflict(root, "CONFLICT in src/game.rs")
            self.assertIn("resolve this task worktree", str(raised.exception))
            self.assertIn("src/game.rs", str(raised.exception))


class SharedCheckoutTests(unittest.TestCase):
    """A new worktree's big unchanged files are this clone's own bytes."""

    BIG = collab.SHARE_AT_LEAST_BYTES

    def git(self, repo, *args):
        return subprocess.run(("git", "-C", str(repo), *args), check=True, capture_output=True,
                              text=True).stdout.strip()

    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.base = Path(folder.name).resolve()
        self.root = self.base / "clone"
        self.git(self.base, "init", "--quiet", "--initial-branch=main", str(self.root))
        self.git(self.root, "config", "user.email", "share@example.invalid")
        self.git(self.root, "config", "user.name", "Share Test")
        self.write("docs/eval/big.json", "a" * self.BIG)
        self.write("docs/eval/bigger.json", "b" * (3 * self.BIG))
        self.write("docs/eval/just-under.json", "c" * (self.BIG - 1))
        self.write("src/small.rs", "fn main() {}\n")
        self.write("tools/run.sh", "#!/bin/sh\n" + "# padding\n" * self.BIG)
        (self.root / "tools" / "run.sh").chmod(0o755)
        (self.root / "docs" / "link.json").symlink_to("eval/bigger.json")
        self.git(self.root, "add", "-A")
        self.git(self.root, "commit", "--quiet", "-m", "one")
        self.new = self.base / "civvis-new-task-0001"
        self.cloned = []
        self.inodes = {}

    def write(self, path, text):
        target = self.root / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(text, encoding="utf-8")

    def add_worktree(self, commit="HEAD"):
        self.git(self.root, "worktree", "add", "--quiet", "--no-checkout", "-b", "task", str(self.new), commit)

    def copying(self, source, destination):
        """A stand-in for the clone that every filesystem has: a real copy,
        made the way a clone is (the destination must not exist)."""
        if os.path.exists(destination):
            return False
        shutil.copy2(source, destination)
        self.cloned.append(str(Path(destination).relative_to(self.new)))
        self.inodes[self.cloned[-1]] = os.stat(destination).st_ino
        return True

    def populate(self, clone=None):
        with patch.object(collab, "clone_file", side_effect=clone or self.copying):
            return collab.populate_worktree(self.root, self.new)

    def files(self, home):
        """Every file of a worktree with its bytes and whether it may be run."""
        found = {}
        for path in sorted(home.rglob("*")):
            if ".git" in path.relative_to(home).parts or path.is_dir():
                continue
            name = str(path.relative_to(home))
            found[name] = (os.readlink(path) if path.is_symlink()
                           else (path.read_bytes(), os.access(path, os.X_OK)))
        return found

    def test_the_worktree_is_the_commit_and_its_big_files_are_the_clones(self):
        self.add_worktree()
        line = self.populate()
        self.assertEqual(sorted(self.cloned), ["docs/eval/big.json", "docs/eval/bigger.json", "tools/run.sh"])
        self.assertRegex(line, r"^disk:     \d[\d,]* MB in 3 unchanged files shared with this clone "
                               r"\(copy-on-write: no disk until one changes\)$")
        self.assertEqual(self.files(self.new), self.files(self.root))
        self.assertTrue(os.access(self.new / "tools" / "run.sh", os.X_OK))
        self.assertEqual(self.git(self.new, "status", "--porcelain"), "")
        # Git found the shared files right and left them be: had it written
        # them again, each would be a new file and nothing would be shared.
        self.assertEqual({path: (self.new / path).stat().st_ino for path in self.cloned}, self.inodes)
        self.assertEqual(self.git(self.new, "rev-parse", "HEAD"), self.git(self.root, "rev-parse", "HEAD"))
        self.assertEqual(self.git(self.new, "symbolic-ref", "--short", "HEAD"), "task")
        # The claim commit `start` makes next is made from this index: it
        # must hold the whole commit, or that commit would delete the rest.
        self.git(self.new, "commit", "--quiet", "--allow-empty", "-m", "claim")
        self.assertEqual(self.git(self.new, "rev-parse", "HEAD^{tree}"), self.git(self.root, "rev-parse", "HEAD^{tree}"))

    def test_sharing_asks_git_for_listings_and_never_for_a_blob(self):
        """A clone that fetches blobs on demand would fetch one for every
        size it was asked: the sizes come from the files."""
        real_run, asked = collab.run, []

        def recording(argv, **kwargs):
            asked.append(tuple(argv))
            return real_run(argv, **kwargs)

        self.add_worktree()
        with patch.object(collab, "run", side_effect=recording), \
                patch.object(collab, "clone_file", side_effect=self.copying):
            self.assertEqual(collab.share_unchanged_files(self.root, self.new)[0], 3)
        self.assertEqual([argv[3:] for argv in asked], [
            ("ls-tree", "-r", "-z", "HEAD"), ("ls-files", "-s", "-z"), ("diff-files", "--name-only", "-z")])
        self.assertEqual([argv[2] for argv in asked], [str(self.new), str(self.root), str(self.root)])

    def test_a_file_changed_here_and_not_committed_is_not_shared(self):
        self.write("docs/eval/big.json", "X" * self.BIG)   # this clone's own unfinished edit
        self.add_worktree()
        self.populate()
        self.assertNotIn("docs/eval/big.json", self.cloned)
        self.assertEqual((self.new / "docs/eval/big.json").read_text(encoding="utf-8"), "a" * self.BIG)
        self.assertEqual(self.git(self.new, "status", "--porcelain"), "")

    def test_a_file_the_new_commit_has_differently_comes_from_git(self):
        self.git(self.root, "checkout", "--quiet", "-b", "ahead")
        self.write("docs/eval/big.json", "n" * self.BIG)
        self.write("docs/eval/new.json", "m" * self.BIG)
        self.git(self.root, "add", "-A")
        self.git(self.root, "commit", "--quiet", "-m", "two")
        self.git(self.root, "checkout", "--quiet", "main")     # this clone stays a commit behind
        self.add_worktree("ahead")
        self.populate()
        self.assertEqual(sorted(self.cloned), ["docs/eval/bigger.json", "tools/run.sh"])
        self.assertEqual((self.new / "docs/eval/big.json").read_text(encoding="utf-8"), "n" * self.BIG)
        self.assertEqual((self.new / "docs/eval/new.json").read_text(encoding="utf-8"), "m" * self.BIG)
        self.assertEqual(self.git(self.new, "status", "--porcelain"), "")

    def test_a_file_missing_here_comes_from_git(self):
        (self.root / "docs/eval/bigger.json").unlink()
        self.git(self.root, "update-index", "--skip-worktree", "docs/eval/bigger.json")   # a slimmed clone
        self.add_worktree()
        self.populate()
        self.assertEqual(sorted(self.cloned), ["docs/eval/big.json", "tools/run.sh"])
        self.assertEqual((self.new / "docs/eval/bigger.json").read_text(encoding="utf-8"), "b" * (3 * self.BIG))

    def test_a_clone_that_came_out_wrong_is_put_right_by_git(self):
        """The safety net: whatever sharing does, git checks every shared
        file against the commit and rewrites one that differs."""
        def wrong(source, destination):
            self.copying(source, destination)
            if destination.endswith("big.json"):
                Path(destination).write_text("Z" * self.BIG, encoding="utf-8")
            return True

        self.add_worktree()
        self.populate(wrong)
        self.assertEqual(self.files(self.new), self.files(self.root))
        self.assertEqual(self.git(self.new, "status", "--porcelain"), "")

    def test_where_nothing_can_be_cloned_git_checks_everything_out(self):
        asked = []

        def refuses(source, destination):
            asked.append(destination)
            return False

        self.more_big_files()
        self.add_worktree()
        self.assertIsNone(self.populate(refuses))
        self.assertEqual(len(asked), 3, "it stops asking a filesystem that makes no clones")
        self.assertEqual(self.files(self.new), self.files(self.root))
        self.assertEqual(self.git(self.new, "status", "--porcelain"), "")

    def more_big_files(self):
        for name in "defgh":
            self.write(f"docs/eval/more-{name}.json", name * self.BIG)
        self.git(self.root, "add", "-A")
        self.git(self.root, "commit", "--quiet", "-m", "more")

    def test_refusals_among_clones_are_only_those_files(self):
        """Once one file has been cloned the filesystem can do it, so three
        that could not be are three files and not a verdict."""
        def refuses_three(source, destination):
            if destination.endswith(("more-d.json", "more-e.json", "more-f.json")):
                return False
            return self.copying(source, destination)

        self.more_big_files()
        self.add_worktree()
        self.assertIn(" in 5 unchanged files ", self.populate(refuses_three))
        self.assertEqual(sorted(self.cloned), ["docs/eval/big.json", "docs/eval/bigger.json",
                                               "docs/eval/more-g.json", "docs/eval/more-h.json", "tools/run.sh"])
        self.assertEqual(self.files(self.new), self.files(self.root))

    def test_an_error_while_sharing_still_ends_in_a_full_checkout(self):
        for error in (OSError("disk"), ValueError("a listing it could not read"), collab.CommandError("git")):
            with self.subTest(error=error):
                def breaks(source, destination, error=error):
                    raise error

                self.new = self.base / f"civvis-{type(error).__name__}"
                self.git(self.root, "worktree", "add", "--quiet", "--no-checkout", "--detach", str(self.new))
                self.assertIsNone(self.populate(breaks))
                self.assertEqual(self.files(self.new), self.files(self.root))

    def test_every_file_is_as_new_as_one_git_had_just_written(self):
        """A shared file must not carry this clone's old time into the new
        worktree: a build tool that compares times would take the new
        worktree's sources for old ones."""
        old = time.time() - 86_400
        for path in ("docs/eval/big.json", "docs/eval/bigger.json", "tools/run.sh", "src/small.rs"):
            os.utime(self.root / path, (old, old))
        self.git(self.root, "update-index", "--refresh")
        before = time.time() - 2
        self.add_worktree()
        self.populate()
        self.assertEqual(len(self.cloned), 3)
        for path in self.files(self.new):
            if not (self.new / path).is_symlink():
                self.assertGreaterEqual((self.new / path).stat().st_mtime, before, path)

    def test_the_real_clone_on_this_system_is_a_whole_copy_or_nothing(self):
        source, clone = self.root / "docs/eval/bigger.json", self.base / "clone-of-bigger.json"
        made = collab.clone_file(str(source), str(clone))
        if sys.platform == "darwin":
            self.assertTrue(made, "the fleet's laptops clone on APFS")
        if made:
            self.assertEqual(clone.read_bytes(), source.read_bytes())
            self.assertEqual(clone.stat().st_mode, source.stat().st_mode)
            clone.write_text("changed", encoding="utf-8")       # the two are separate files
            self.assertEqual(source.read_text(encoding="utf-8"), "b" * (3 * self.BIG))
        else:
            self.assertFalse(clone.exists())
        # Never over something that is there.
        clone.write_text("mine", encoding="utf-8")
        self.assertFalse(collab.clone_file(str(source), str(clone)))
        self.assertEqual(clone.read_text(encoding="utf-8"), "mine")
        self.assertFalse(collab.clone_file(str(self.base / "nowhere"), str(self.base / "nothing")))
        self.assertFalse((self.base / "nothing").exists())

    def test_the_linux_clone_is_a_whole_copy_or_nothing_too(self):
        """Run here whatever this system is, with the kernel's answer stood
        in: Linux has no clone on the filesystem its runners use."""
        source, clone = self.root / "tools/run.sh", self.base / "clone-of-run.sh"
        with patch.object(collab.sys, "platform", "linux"):
            with patch("fcntl.ioctl", side_effect=OSError("not supported")) as asked:
                self.assertFalse(collab.clone_file(str(source), str(clone)))
                self.assertFalse(clone.exists(), "a refused clone leaves no empty file behind")
                self.assertEqual(asked.call_args.args[1], collab.LINUX_CLONE_REQUEST)
            with patch("fcntl.ioctl", return_value=0):
                self.assertTrue(collab.clone_file(str(source), str(clone)))
                self.assertEqual(stat.S_IMODE(clone.stat().st_mode), stat.S_IMODE(source.stat().st_mode))
                clone.write_text("mine", encoding="utf-8")
                self.assertFalse(collab.clone_file(str(source), str(clone)))
                self.assertEqual(clone.read_text(encoding="utf-8"), "mine")
        self.assertEqual(collab.LINUX_CLONE_REQUEST, 0x40049409)

    def test_other_systems_make_no_clones(self):
        with patch.object(collab.sys, "platform", "win32"):
            self.assertFalse(collab.clone_file(str(self.root / "src/small.rs"), str(self.base / "x")))
        self.assertFalse((self.base / "x").exists())


class WhyTests(unittest.TestCase):
    """A red check is answered with what its log said."""

    JOB = "https://github.test/o/r/actions/runs/{}/job/{}"

    def row(self, name, conclusion="FAILURE", *, job=1, run=5, status="COMPLETED",
            started="2026-12-13T03:00:00Z"):
        return {"name": name, "status": status, "conclusion": conclusion, "startedAt": started,
                "detailsUrl": self.JOB.format(run, job)}

    def test_only_a_verdict_of_the_newest_run_of_each_name_is_a_failed_job(self):
        rows = [
            self.row("cargo-test", job=1),
            self.row("rust-warnings", "CANCELLED", job=2),
            self.row("control-mod", "TIMED_OUT", job=3),
            self.row("rust-target-tests", "", job=4, status="IN_PROGRESS"),
            self.row("paired-cost", "SUCCESS", job=5),
            # An older failure a newer run has replaced, and an older pass a
            # newer run has failed.
            self.row("collaboration-policy", job=6, started="2026-12-13T02:00:00Z"),
            self.row("collaboration-policy", "SUCCESS", job=7, started="2026-12-13T03:30:00Z"),
            self.row("repository-ratchets", "SUCCESS", job=8, started="2026-12-13T02:00:00Z"),
            self.row("repository-ratchets", job=9, started="2026-12-13T03:30:00Z"),
            # A status from outside Actions has no job and so no log.
            {"context": "GitGuardian", "state": "FAILURE", "status": "COMPLETED", "conclusion": "FAILURE",
             "detailsUrl": "https://dashboard.test/incident/1"},
            self.row("published-build", job=10),
        ]
        self.assertEqual(collab.failed_jobs(rows), [
            {"name": "published-build", "job": "10", "url": self.JOB.format(5, 10)},
            {"name": "repository-ratchets", "job": "9", "url": self.JOB.format(5, 9)},
            {"name": "cargo-test", "job": "1", "url": self.JOB.format(5, 1)},
        ])
        self.assertEqual(collab.failed_jobs([]), [])

    def test_a_job_comes_before_the_check_that_only_reports_it(self):
        for job, check in collab.FOLDED_CHECKS.items():
            with self.subTest(job=job):
                names = [found["name"] for found in collab.failed_jobs([self.row(check, job=1), self.row(job, job=2)])]
                self.assertEqual(names, [job, check])

    def test_rows_as_the_rest_api_spells_them_are_read_the_same(self):
        rows = [{"name": "cargo-test", "status": "completed", "conclusion": "failure",
                 "started_at": "2026-12-13T03:00:00Z", "details_url": self.JOB.format(5, 1)}]
        self.assertEqual(collab.failed_jobs(rows), [{"name": "cargo-test", "job": "1", "url": self.JOB.format(5, 1)}])

    def test_the_failed_jobs_of_a_run_are_listed_the_same_way(self):
        listed = {"jobs": [
            {"name": "cargo-test", "id": 11, "conclusion": "failure", "html_url": self.JOB.format(5, 11)},
            {"name": "scope", "id": 12, "conclusion": "success", "html_url": self.JOB.format(5, 12)},
            {"name": "rust-warnings", "id": 13, "conclusion": "failure", "html_url": self.JOB.format(5, 13)},
            {"name": "published-build", "id": 14, "conclusion": "cancelled", "html_url": self.JOB.format(5, 14)},
        ]}
        with patch.object(collab, "gh_api_optional", return_value=(0, listed)) as api:
            self.assertEqual(collab.failed_jobs_of_run("5"), [
                {"name": "rust-warnings", "job": "13", "url": self.JOB.format(5, 13)},
                {"name": "cargo-test", "job": "11", "url": self.JOB.format(5, 11)},
            ])
        api.assert_called_once_with(f"repos/{collab.REPOSITORY}/actions/runs/5/jobs?per_page=100")
        with patch.object(collab, "gh_api_optional", return_value=(1, None)), \
                self.assertRaisesRegex(collab.CommandError, "would not list the jobs of run 5"):
            collab.failed_jobs_of_run("5")

    LOG = ("2026-12-13T03:30:00.0000001Z ##[group]Run cargo nextest run\n"
           "2026-12-13T03:30:00.0000002Z ##[endgroup]\n"
           "2026-12-13T03:30:00.0000003Z         \x1b[31;1mFAIL\x1b[0m [   0.052s] ( 1/2) civvis tests::it_broke\n"
           "2026-12-13T03:30:00.0000004Z     thread 'tests::it_broke' (1) panicked at src/t.rs:9:5:\n"
           "2026-12-13T03:30:00.0000005Z     it said why\n"
           "2026-12-13T03:30:00.0000006Z \n"
           "2026-12-13T03:30:00.0000007Z ##[error]Process completed with exit code 100.\n")

    def why(self, jobs, *, steps=("Run the library's unit tests",), log=LOG, detail_status=0):
        detail = {"steps": [{"name": "Set up job", "conclusion": "success"},
                            {"name": "Only on main", "conclusion": "skipped"}]
                  + [{"name": name, "conclusion": "failure"} for name in steps]
                  + [{"name": "Post", "conclusion": "skipped"}]}
        with patch.object(collab, "gh_api_optional", return_value=(detail_status, detail if not detail_status else None)) as api, \
                patch.object(collab, "job_log", return_value=log) as fetched:
            lines = collab.why_failed(jobs)
        return lines, api, fetched

    def test_a_failed_job_is_answered_with_the_step_and_what_its_log_said(self):
        job = {"name": "cargo-test", "job": "11", "url": self.JOB.format(5, 11)}
        lines, api, fetched = self.why([job])
        self.assertEqual(lines, [
            f'why cargo-test failed, at "Run the library\'s unit tests" ({self.JOB.format(5, 11)}):',
            "  FAIL tests::it_broke",
            "      at src/t.rs:9:5",
            "      it said why",
        ])
        api.assert_called_once_with(f"repos/{collab.REPOSITORY}/actions/jobs/11")
        fetched.assert_called_once_with("11")

    def test_the_first_failed_step_is_named_and_an_advisory_job_is_called_one(self):
        job = {"name": "live-decisions", "job": "14", "url": self.JOB.format(5, 14)}
        self.assertIn("live-decisions", collab.ADVISORY_CHECKS)
        lines, _, _ = self.why([job], steps=("Count the moved orders", "Upload"))
        self.assertEqual(lines[0], 'why live-decisions failed, at "Count the moved orders" '
                                   f"(advisory: it holds nothing back) ({self.JOB.format(5, 14)}):")

    def test_the_site_check_is_said_to_hold_unless_main_fails_it_too(self):
        job = {"name": "published-build", "job": "14", "url": self.JOB.format(5, 14)}
        self.assertNotIn("published-build", collab.ADVISORY_CHECKS)
        lines, _, _ = self.why([job], steps=("The publish pipeline's own tests", "Upload"))
        self.assertEqual(lines[0], 'why published-build failed, at "The publish pipeline\'s own tests" '
                                   "(it holds a pull request unless main's own run fails it too) "
                                   f"({self.JOB.format(5, 14)}):")

    def test_what_cannot_be_read_is_said_in_a_line(self):
        job = {"name": "cargo-test", "job": "11", "url": self.JOB.format(5, 11)}
        lines, _, _ = self.why([job], log=None)
        self.assertEqual(lines, ['why cargo-test failed, at "Run the library\'s unit tests": '
                                 f"its log could not be read ({self.JOB.format(5, 11)})"])
        lines, _, _ = self.why([job], detail_status=1)
        self.assertEqual(lines[0], f"why cargo-test failed ({self.JOB.format(5, 11)}):")
        self.assertEqual(len(lines), 4)
        lines, _, _ = self.why([job], log="")
        self.assertEqual(lines[1:], ["  its log names no failure"])
        self.assertEqual(self.why([])[0], [])

    def test_each_job_gets_its_own_answer_in_the_order_given(self):
        jobs = [{"name": "rust-warnings", "job": "13", "url": "u13"}, {"name": "cargo-test", "job": "11", "url": "u11"}]
        lines, api, fetched = self.why(jobs)
        self.assertEqual([line for line in lines if line.startswith("why ")],
                         ['why rust-warnings failed, at "Run the library\'s unit tests" (u13):',
                          'why cargo-test failed, at "Run the library\'s unit tests" (u11):'])
        self.assertEqual([call.args[0] for call in fetched.call_args_list], ["13", "11"])

    def test_a_jobs_log_is_fetched_as_bytes_and_decoded_leniently(self):
        done = subprocess.CompletedProcess([], 0, stdout=b"a stray \xff byte\n", stderr=None)
        with patch.object(collab.subprocess, "run", return_value=done) as ran:
            self.assertEqual(collab.job_log("11"), "a stray \ufffd byte\n")
        self.assertEqual(ran.call_args.args[0], ["gh", "api", f"repos/{collab.REPOSITORY}/actions/jobs/11/logs"])
        self.assertNotIn("text", ran.call_args.kwargs)
        refused = subprocess.CompletedProcess([], 1, stdout=b"Not Found", stderr=None)
        with patch.object(collab.subprocess, "run", return_value=refused):
            self.assertIsNone(collab.job_log("11"))

    def printed(self, function, *args):
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            result = function(*args)
        return result, out.getvalue().splitlines()

    def test_ship_explains_only_what_binds(self):
        rows = [self.row("live-decisions", job=9), self.row("published-build", job=10),
                self.row("rust-warnings", job=13), self.row("cargo-test", job=11)]
        with patch.object(collab, "why_failed", return_value=["why …", "  FAIL x"]) as why:
            _, lines = self.printed(collab.explain_failed_checks, rows)
        self.assertEqual(lines, ["why …", "  FAIL x"])
        # The site's check holds a pull request through `cargo-test`, so it
        # is explained; the count of moved orders holds nothing and is not.
        self.assertEqual([job["name"] for job in why.call_args.args[0]],
                         ["published-build", "rust-warnings", "cargo-test"])
        for name in (*collab.REQUIRED_CHECKS, *collab.FOLDED_CHECKS, *collab.HELD_UNLESS_RED_ON_MAIN):
            with self.subTest(name=name), patch.object(collab, "why_failed", return_value=[]) as why:
                collab.explain_failed_checks([self.row(name)])
                self.assertEqual([job["name"] for job in why.call_args.args[0]], [name])

    def test_a_reason_that_cannot_be_read_never_hides_the_verdict(self):
        """`ship` is about to say the gate failed; nothing here may raise
        in its place."""
        for error in (collab.CommandError("gh failed"), json.JSONDecodeError("bad", "", 0),
                      OSError("no gh"), KeyError("job")):
            with self.subTest(error=error), patch.object(collab, "why_failed", side_effect=error):
                _, lines = self.printed(collab.explain_failed_checks, [self.row("cargo-test")])
                self.assertEqual(len(lines), 1)
                self.assertTrue(lines[0].startswith("note: the reason could not be read ("), lines)
                self.assertIn("python3 tools/civvis_collab.py why", lines[0])

    def command(self, *argv, pr=None, run_jobs=None):
        args = collab.build_parser().parse_args(["why", *argv])
        self.assertIs(args.func, collab.why_command)
        patches = {
            "gh_json": mock.Mock(return_value=pr),
            "current_pr": mock.Mock(return_value=pr),
            "repo_root": mock.Mock(return_value=Path("/repo")),
            "failed_jobs_of_run": mock.Mock(return_value=run_jobs or []),
            "why_failed": mock.Mock(side_effect=lambda jobs: [f"why {job['name']} failed" for job in jobs]),
        }
        with mock.patch.multiple(collab, **patches):
            code, lines = self.printed(args.func, args)
        self.assertEqual(code, 0)
        return lines, patches

    def test_why_reads_this_tasks_pull_request_unless_told_another(self):
        pr = {"number": 7, "statusCheckRollup": [self.row("cargo-test"), self.row("scope", "SUCCESS", job=2)]}
        lines, calls = self.command(pr=pr)
        self.assertEqual(lines, ["why cargo-test failed"])
        calls["current_pr"].assert_called_once_with(Path("/repo"))
        calls["gh_json"].assert_not_called()
        lines, calls = self.command("--pr", "7", pr=pr)
        self.assertEqual(lines, ["why cargo-test failed"])
        calls["current_pr"].assert_not_called()
        self.assertEqual(calls["gh_json"].call_args.args[0][:3], ("pr", "view", "7"))
        self.assertIn("statusCheckRollup", calls["gh_json"].call_args.args[0][-1])

    def test_why_says_so_when_nothing_has_failed(self):
        green = {"number": 7, "statusCheckRollup": [self.row("cargo-test", "SUCCESS")]}
        self.assertEqual(self.command(pr=green)[0], ["no check of PR #7 has failed"])
        waiting = {"number": 7, "statusCheckRollup": [
            self.row("cargo-test", "", status="IN_PROGRESS"), self.row("scope", "", job=2, status="QUEUED"),
            self.row("paired-cost", "SUCCESS", job=3)]}
        self.assertEqual(self.command(pr=waiting)[0], ["no check of PR #7 has failed (2 still at work)"])
        self.assertEqual(self.command(pr={"number": 7})[0], ["no check of PR #7 has failed"])
        self.assertEqual(self.command("--run", "5")[0], ["no check of run 5 has failed"])

    def test_why_reads_a_run_by_its_id_or_its_address(self):
        jobs = [{"name": "published-build", "job": "14", "url": "u"}]
        for said in ("49105045112", " 49105045112 ",
                     "https://github.test/o/r/actions/runs/49105045112",
                     "https://github.test/o/r/actions/runs/49105045112/job/151051661130",
                     "https://github.test/o/r/actions/runs/49105045112/attempts/2"):
            with self.subTest(said=said):
                lines, calls = self.command("--run", said, run_jobs=jobs)
                self.assertEqual(lines, ["why published-build failed"])
                calls["failed_jobs_of_run"].assert_called_once_with("49105045112")
                calls["current_pr"].assert_not_called()
        for said in ("main", "https://github.test/o/r/pull/7382", "12a"):
            with self.subTest(said=said), self.assertRaisesRegex(collab.CommandError, "not a run id"):
                self.command("--run", said)


class StartSharesTheCheckoutTests(unittest.TestCase):
    """`start` makes the worktree empty and has it filled, unless told `--plain`."""

    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.base = Path(folder.name).resolve()
        self.root = self.base / "clone"
        self.root.mkdir()

    def start(self, *argv):
        """`start` with everything that leaves this process stubbed out;
        returns the calls in order and what was printed."""
        order = []

        def git(repo, *args, **kwargs):
            order.append(args[0] if args[0] != "worktree" else " ".join(args[:3]))
            return "machine"

        def populate(root, worktree):
            order.append("populate")
            self.assertEqual((root, worktree.parent), (self.root, self.base))
            return self.shared

        created = subprocess.CompletedProcess((), 0, stdout="https://github.test/pull/9\n", stderr="")
        out = io.StringIO()
        with mock.patch.object(collab, "repo_root", return_value=self.root), \
                mock.patch.object(collab.shutil, "which", return_value="gh"), \
                mock.patch.object(collab, "run", return_value=created), \
                mock.patch.object(collab, "git", side_effect=git), \
                mock.patch.object(collab, "existing_pr_claims", return_value=[]), \
                mock.patch.object(collab, "configure_clone"), \
                mock.patch.object(collab, "impersonal_identity", return_value=False), \
                mock.patch.object(collab, "install_push_guard"), \
                mock.patch.object(collab, "install_managed_services",
                                  side_effect=lambda _root: order.append("services")), \
                mock.patch.object(collab, "refresh_repository", return_value=self.refreshed) as refresh, \
                mock.patch.object(collab, "red_on_main", return_value=["note: main is red"]), \
                mock.patch.object(collab, "site_not_publishing", return_value=self.site), \
                mock.patch.object(collab, "site_published_without", return_value=[]), \
                mock.patch.object(collab, "site_near_budget", return_value=[]), \
                mock.patch.object(collab, "disk_low_space", return_value=[]), \
                mock.patch.object(collab, "populate_worktree", side_effect=populate), \
                contextlib.redirect_stdout(out):
            code = collab.main(["start", "share-it", "--machine", "machine", "--agent", "tester",
                                "--parent", str(self.base), *argv])
        self.assertEqual(code, self.exit_code, out.getvalue())
        if not code:
            refresh.assert_called_once_with(self.root, wait_seconds=30.0, check_other_changes=False)
        return order, out.getvalue().splitlines()

    shared = "disk:     shared"
    site: list = []
    refreshed: dict = {}
    exit_code = 0

    def test_a_dirty_main_is_reported_and_the_task_starts_from_origin_main(self):
        """2026-12-14 to 12-24: twelve uncommitted files in one computer's main
        checkout refused every task started there."""
        self.refreshed = {"main_update_error": "refusing to force-update dirty main management worktree: /m",
                          "main_dirty": {"path": "/m", "files": 12}}
        order, lines = self.start("--path", "src/game.rs")
        self.assertIn("worktree add --no-checkout", order)
        self.assertTrue(lines[0].startswith("note: 12 uncommitted file(s) in the main checkout, /m,"), lines[0])
        self.assertIn("--rescue", lines[0])
        # Services run out of the main checkout, so a stale one installs none.
        self.assertNotIn("services", order)
        # Nothing is done to those files, or to the checkout that holds them.
        self.assertFalse([step for step in order if step.split()[0] in {"reset", "stash", "checkout", "clean"}], order)

    def test_a_clean_main_still_repairs_the_services(self):
        order, _ = self.start("--path", "src/game.rs")
        self.assertIn("services", order)

    def test_any_other_failed_update_of_main_still_stops_it(self):
        self.refreshed = {"main_update_error": "cannot determine whether local main precedes origin/main"}
        self.exit_code = collab.StartSyncError.exit_code
        with contextlib.redirect_stderr(io.StringIO()):
            order, _ = self.start("--path", "src/game.rs")
        self.assertFalse([step for step in order if step.startswith("worktree")], order)

    def test_start_ends_with_what_is_wrong_on_main_and_then_on_the_site(self):
        self.site = ["note: civvis.ai is not publishing"]
        _, lines = self.start("--path", "src/game.rs")
        self.assertEqual(lines[-2:], ["note: main is red", "note: civvis.ai is not publishing"])

    def test_start_fills_an_empty_worktree_and_says_so_with_the_rest(self):
        for paths in (("--path", "src/game.rs"), ("--path", "docs/a.md", "--path", "tools/x.py")):
            with self.subTest(paths=paths):
                order, lines = self.start(*paths)
                made = order.index("worktree add --no-checkout")
                self.assertEqual(order[made:made + 3], ["worktree add --no-checkout", "populate", "commit"])
                self.assertEqual([line.split(":")[0] for line in lines],
                                 ["worktree", "branch", "draft PR", "disk", "note"])
                self.assertEqual(lines[3], "disk:     shared")

    def test_nothing_shared_is_nothing_said(self):
        self.shared = None
        order, lines = self.start("--path", "src/game.rs")
        self.assertIn("populate", order)
        self.assertEqual([line.split(":")[0] for line in lines], ["worktree", "branch", "draft PR", "note"])

    def test_plain_is_gits_own_checkout(self):
        order, lines = self.start("--path", "src/game.rs", "--plain")
        made = order.index("worktree add -b")
        self.assertEqual(order[made:made + 2], ["worktree add -b", "commit"])
        self.assertNotIn("populate", order)
        self.assertEqual([line.split(":")[0] for line in lines], ["worktree", "branch", "draft PR", "note"])


class RedOnMainTests(unittest.TestCase):
    """`start` says when `main`'s own run is red."""

    RUN = {"id": 77, "conclusion": "failure", "head_sha": "0123456789abcdef",
           "html_url": "https://github.test/o/r/actions/runs/77"}
    JOBS = {"jobs": [
        {"name": "scope", "conclusion": "success", "steps": []},
        {"name": "repository-ratchets", "conclusion": "failure", "steps": [
            {"name": "Run actions/checkout@v4", "conclusion": "success"},
            {"name": "Test the repository tooling", "conclusion": "failure"},
            {"name": "Check generated evaluation status", "conclusion": "skipped"},
            {"name": "Post Run actions/checkout@v4", "conclusion": "failure"}]},
    ]}

    def ask(self, answers):
        """`red_on_main` against a GitHub that answers each path from `answers`
        (a prefix of the path -> (status, body))."""
        asked = []

        def api(path):
            asked.append(path)
            for prefix, answer in answers.items():
                if prefix in path:
                    return answer
            return 1, None

        with patch.object(collab, "gh_api_optional", side_effect=api):
            return collab.red_on_main(), asked

    def test_a_green_main_says_nothing_and_asks_once_a_workflow(self):
        green = (0, {"workflow_runs": [{**self.RUN, "conclusion": "success"}]})
        lines, asked = self.ask({"/workflows/": green})
        self.assertEqual(lines, [])
        self.assertEqual(len(asked), len(collab.MAIN_WORKFLOWS))
        for path, workflow in zip(asked, collab.MAIN_WORKFLOWS):
            self.assertIn(f"/actions/workflows/{workflow}/runs?", path)
            # The newest finished run of a push to main: one still running is
            # no verdict, and a pull request's run is not main's.
            for said in ("branch=main", "event=push", "status=completed", "per_page="):
                self.assertIn(said, path)

    def runs(self, *conclusions):
        """`red_on_main` with these runs of the gate, newest first."""
        listed = [{**self.RUN, "id": 100 + n, "conclusion": said, "head_sha": f"{n}" * 40}
                  for n, said in enumerate(conclusions)]
        return self.ask({"/workflows/tests.yml/": (0, {"workflow_runs": listed}), "/jobs": (0, self.JOBS)})

    def test_the_runs_a_later_merge_replaced_are_passed_over(self):
        """`main` runs its gate once at a time, so most of its finished runs
        are cancelled ones, the newest of them too, and hide no fault."""
        (line,), asked = self.runs("cancelled", "cancelled", "failure", "cancelled", "failure", "cancelled", "success", "success")
        self.assertIn(" failed on 222222222 ", line)
        self.assertIn("why --run 102` says what failed", line)
        self.assertEqual([path for path in asked if "/jobs" in path], [f"repos/{collab.REPOSITORY}/actions/runs/102/jobs?per_page=100"])
        # A red run is about every merge since the last that passed.
        self.assertIn("The last commit that passed is 666666666: `git log --oneline 666666666..222222222` lists ", line)

    def test_the_newest_verdict_is_the_answer(self):
        for conclusions in (["success", "failure"], ["cancelled", "success", "failure"], ["cancelled"] * 3, ["timed_out", "success"]):
            with self.subTest(conclusions=conclusions):
                lines, asked = self.runs(*conclusions)
                self.assertEqual((lines, len(asked)), ([], len(collab.MAIN_WORKFLOWS)))

    def test_with_no_green_run_listed_none_is_named(self):
        (line,), _ = self.runs("failure", "cancelled", "failure")
        self.assertNotIn("git log", line)
        self.assertIn("failed on 000000000 ", line)

    def test_enough_runs_are_read_to_find_a_verdict_among_the_replaced(self):
        """At worst ten merges shared one run in the hours this was reckoned
        from (2026-12-24)."""
        self.assertGreaterEqual(collab.MAIN_RUNS_READ, 40)
        self.assertLessEqual(collab.MAIN_RUNS_READ, 100, "GitHub lists a hundred at most")

    def test_a_red_run_is_named_with_the_job_and_step_that_failed(self):
        lines, asked = self.ask({
            "/workflows/tests.yml/": (0, {"workflow_runs": [self.RUN]}), "/runs/77/jobs": (0, self.JOBS)})
        (line,) = lines
        self.assertTrue(line.startswith(
            'note: main is red: repository-ratchets at "Test the repository tooling" '
            "failed on 012345678 (https://github.test/o/r/actions/runs/77). "), line)
        self.assertIn("that repair is worth a task of its own", line)
        self.assertIn("`python3 tools/civvis_collab.py why --run 77` says what failed. ", line)
        self.assertNotIn("scope", line)
        self.assertEqual(len(asked), 2)

    def test_two_red_workflows_are_both_said(self):
        red = (0, {"workflow_runs": [self.RUN]})
        with patch.object(collab, "MAIN_WORKFLOWS", ("other.yml", "tests.yml")):
            lines, _ = self.ask({"/workflows/": red, "/runs/77/jobs": (0, self.JOBS)})
        self.assertEqual(len(lines), 2)

    def test_the_workflows_read_are_those_that_check_a_merge(self):
        """Each starts on a push to `main`. One that stopped would keep its
        last verdict there for good."""
        workflows = Path(collab.__file__).resolve().parent.parent / ".github/workflows"
        for name in collab.MAIN_WORKFLOWS:
            text = (workflows / name).read_text(encoding="utf-8").split("\njobs:\n", 1)[0]
            self.assertRegex(text, r"\n  push:\n    branches: \[main\]\n")

    def test_a_run_whose_jobs_cannot_be_read_is_still_said(self):
        lines, _ = self.ask({"/workflows/tests.yml/": (0, {"workflow_runs": [self.RUN]})})
        (line,) = lines
        self.assertIn("main is red: tests.yml failed on 012345678", line)

    def test_only_a_failure_counts_and_an_unanswered_question_is_silence(self):
        for conclusion in ("success", "cancelled", "skipped", "timed_out", None):
            with self.subTest(conclusion=conclusion):
                lines, _ = self.ask({"/workflows/": (0, {"workflow_runs": [{**self.RUN, "conclusion": conclusion}]})})
                self.assertEqual(lines, [])
        for answer in ((1, None), (0, None), (0, {}), (0, {"workflow_runs": []}),
                       (1, {"workflow_runs": [self.RUN]})):
            with self.subTest(answer=answer):
                lines, _ = self.ask({"/workflows/": answer})
                self.assertEqual(lines, [])

    def test_start_says_it_after_the_claim_is_made(self):
        """Read from the source: `start` creates a worktree and a pull
        request, which a unit test should not."""
        source = Path(collab.__file__).read_text(encoding="utf-8")
        start = source[source.index("def start_task("):source.index("\n\n\n", source.index("def start_task("))]
        said = ("    for line in (*red_on_main(), *site_not_publishing(), *site_published_without(),\n"
                "                 *site_near_budget(), *disk_low_space(root)):\n")
        self.assertIn(said + "        print(line)\n    return 0", start)
        self.assertLess(start.index('    print(f"draft PR: {result.stdout.strip()}")\n'), start.index(said))


class SiteNearBudgetTests(unittest.TestCase):
    """`start` says when the published site is close to a size it cannot pass."""

    BUDGET = 27 * 1024 * 1024
    FILE = 25 * 1024 * 1024

    def setUp(self):
        # No test here reaches the site: a change that reads a stamp where it
        # should not fails here instead of asking civvis.ai.
        refused = mock.patch.object(collab.urllib.request, "urlopen", side_effect=AssertionError("a request"))
        refused.start()
        self.addCleanup(refused.stop)

    def said(self, bundle=20_000_000, engine=17_000_000, budget=BUDGET, **more):
        stamp = {"short": "713828be8", "bundle_bytes": bundle, "wasm_bytes": engine, **more}
        return collab.site_near_budget(stamp, budget)

    def test_it_says_nothing_until_the_bundle_is_at_97_percent(self):
        self.assertEqual(collab.BUNDLE_SHARE_TO_SAY, 97)
        at = -(-self.BUDGET * 97 // 100)                  # 27,462,206: the first byte count at 97%
        self.assertEqual(at * 100 >= self.BUDGET * 97, True)
        self.assertEqual((at - 1) * 100 >= self.BUDGET * 97, False)
        self.assertEqual(self.said(bundle=at - 1), [])
        self.assertEqual(self.said(bundle=26_830_522), [])         # the site on 2026-12-14: 94.8%
        line, = self.said(bundle=at)
        self.assertEqual(line, (
            "note: civvis.ai's bundle is at 97.0% of its budget (27,462,206 of 28,311,552 bytes at "
            "713828be8), 849,346 bytes under it. The publish refuses a bundle over its budget, and nothing "
            "merged after that reaches the site. `beta/README.md`, \"Weight\", says what the budget "
            "counts and where weight was found before."))

    def test_the_share_is_rounded_down_and_the_room_is_exact(self):
        for bundle, share, room in ((28_311_552, "100.0%", "0 bytes under it"),
                                    (28_311_551, "99.9%", "1 bytes under it"),
                                    (28_300_000, "99.9%", "11,552 bytes under it"),
                                    (28_311_553, "100.0%", "1 bytes over it"),
                                    (28_400_000, "100.3%", "88,448 bytes over it")):
            with self.subTest(bundle=bundle):
                line, = self.said(bundle=bundle)
                self.assertIn(f"is at {share} of its budget ({bundle:,} of 28,311,552 bytes", line)
                self.assertIn(f"), {room}. The publish refuses", line)

    def test_the_engine_is_not_held_to_the_largest_file_the_host_serves(self):
        """It was, until the site served the engine from its compressed
        copies and stopped uploading the file (`beta/upload_tree.py`). A
        note that the engine "has to shrink" is then a note about a limit
        that is not one, at the start of every task."""
        self.assertFalse(hasattr(collab, "PAGES_FILE_LIMIT_BYTES"))
        for engine in (-(-self.FILE * 97 // 100), self.FILE, self.FILE + 1, 40_000_000):
            with self.subTest(engine=engine):
                self.assertEqual(self.said(engine=engine), [])
        # The bundle is still said, and alone.
        lines = self.said(bundle=27_900_000, engine=25_900_000)
        self.assertEqual([line.split(" is at ")[0] for line in lines], ["note: civvis.ai's bundle"])
        # And what leaves the engine out is there to do it.
        root = Path(collab.__file__).resolve().parent.parent
        self.assertIn("run: python3 beta/upload_tree.py site --serve-from-copies",
                      (root / ".github/workflows/to-test-auto-30.yml").read_text(encoding="utf-8"))

    def test_a_stamp_or_a_budget_that_cannot_be_read_says_nothing(self):
        near = 27_900_000
        for stamp in ({}, {"bundle_bytes": str(near)}, {"bundle_bytes": float(near)}, {"bundle_bytes": True},
                      {"bundle_bytes": None}, {"bundle_bytes": [near]}, {"wasm_bytes": "25900000"},
                      [], "x", 7):
            with self.subTest(stamp=stamp):
                self.assertEqual(collab.site_near_budget(stamp, self.BUDGET), [])
        for budget in (0, -1, "28311552", 28311552.0, True):
            with self.subTest(budget=budget):
                self.assertEqual(self.said(bundle=near, budget=budget), [])
        with mock.patch.object(collab, "bundle_budget", return_value=None):
            self.assertEqual(collab.site_near_budget({"bundle_bytes": near, "wasm_bytes": 1}), [])
        # A stamp with no commit still says the sizes.
        line, = collab.site_near_budget({"bundle_bytes": near, "wasm_bytes": 1}, self.BUDGET)
        self.assertIn("bytes at the published commit), ", line)

    def test_a_site_that_does_not_answer_never_stops_a_task(self):
        for error in (collab.urllib.error.URLError("down"), TimeoutError(), OSError("reset"),
                      ValueError("not JSON"), KeyError("x"), RuntimeError("anything")):
            with self.subTest(error=error), mock.patch.object(collab, "read_site_stamp", side_effect=error):
                self.assertEqual(collab.site_near_budget(), [])
        with mock.patch.object(collab, "read_site_stamp", return_value={"bundle_bytes": 27_900_000}), \
                mock.patch.object(collab, "bundle_budget", side_effect=OSError("no script")):
            self.assertEqual(collab.site_near_budget(), [])

    def test_it_reads_the_stamp_of_the_test_lane_and_this_trees_budget(self):
        with mock.patch.object(collab, "read_site_stamp", return_value={"bundle_bytes": 27_900_000, "short": "abc"}) as read, \
                mock.patch.object(collab, "bundle_budget", return_value=self.BUDGET) as budget:
            line, = collab.site_near_budget()
        self.assertIn("(27,900,000 of 28,311,552 bytes at abc)", line)
        # Then the front page's, for a pace: the same stamp twice is none.
        self.assertEqual(read.call_args_list, [mock.call(), mock.call(collab.SITE_STABLE_STAMP)])
        budget.assert_called_once_with()
        self.assertEqual(collab.SITE_BUILD_STAMP, "https://civvis.ai/test/build.json")

    def test_the_stamp_is_one_bounded_request_that_names_nobody(self):
        import io
        asked = []

        def urlopen(request, timeout=None):
            asked.append((request.full_url, dict(request.header_items()), timeout))
            return io.BytesIO(b'{"bundle_bytes": 5, "short": "abc"}')

        with mock.patch.object(collab.urllib.request, "urlopen", side_effect=urlopen):
            self.assertEqual(collab.read_site_stamp(), {"bundle_bytes": 5, "short": "abc"})
        (url, headers, timeout), = asked
        self.assertEqual(url, "https://civvis.ai/test/build.json")
        self.assertEqual(headers, {"User-agent": "civvis-collab", "Accept": "application/json"})
        self.assertEqual(timeout, 4.0)
        with mock.patch.object(collab.urllib.request, "urlopen", return_value=io.BytesIO(b"[1, 2]")):
            self.assertEqual(collab.read_site_stamp(), {})

    def test_the_budget_is_the_one_the_publish_script_applies(self):
        import civvis_desktop_apps
        self.assertEqual(collab.bundle_budget(), civvis_desktop_apps.BUNDLE_BUDGET_BYTES)
        self.assertEqual(collab.BUNDLE_BUDGET_SCRIPT, "beta/publish.sh")
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            self.assertIsNone(collab.bundle_budget(root))                 # no script
            (root / "beta").mkdir()
            script = root / "beta" / "publish.sh"
            for text, expected in (("budget=${BUNDLE_BUDGET_BYTES:-123}\n", 123),
                                   ("x=1\nbudget=${BUNDLE_BUDGET_BYTES:-28311552}\ny=2\n", 28311552),
                                   ("# budget=${BUNDLE_BUDGET_BYTES:-123}\n", None),
                                   ("  budget=${BUNDLE_BUDGET_BYTES:-123}\n", None),
                                   ("budget=${BUNDLE_BUDGET_BYTES:-123}\nbudget=${BUNDLE_BUDGET_BYTES:-456}\n", None),
                                   ("budget=$BUNDLE_BUDGET_BYTES\n", None), ("", None)):
                with self.subTest(text=text):
                    script.write_text(text, encoding="utf-8")
                    self.assertEqual(collab.bundle_budget(root), expected)

    def test_the_share_it_speaks_from_is_the_share_the_publish_warns_from(self):
        script = (Path(collab.__file__).resolve().parent.parent / "beta" / "publish.sh").read_text(encoding="utf-8")
        self.assertIn("if [ $(( bundle_bytes * 100 )) -ge $(( budget * 97 )) ]; then", script)

    # The two lanes as civvis.ai served them on 2026-12-15, the budget of that
    # day, and what they said at 21:50Z.
    HEAD = {"short": "a197b9430", "commit_time": "2026-12-15T13:10:28-08:00",
            "wasm_bytes": 18919649, "bundle_bytes": 28076933}
    STABLE = {"short": "720bfb360", "commit_time": "2026-12-15T04:26:19-08:00",
              "wasm_bytes": 18316594, "bundle_bytes": 27463283}
    TODAY = 34_603_008
    NOW = dt.datetime(2026, 12, 15, 21, 50, tzinfo=dt.timezone.utc)
    LINE = ("note: civvis.ai's bundle is at 81.1% of its budget (28,076,933 of 34,603,008 bytes at a197b9430) "
            "and grew 613,650 bytes in the 8 h 44 min of main between its two lanes (since 720bfb360), "
            "603,055 of them the engine: about 1.7 MB a day. At that pace it passes the budget around "
            "2026-12-19, in about 4 days. The publish refuses a bundle over its budget, and nothing merged "
            "after that reaches the site. `beta/README.md`, \"Weight\", says what the budget counts and "
            "where weight was found before.")
    # The newer lane at 97.1% of that budget, and what the share says of it.
    NEAR = 33_600_000
    NEAR_LINE = ("note: civvis.ai's bundle is at 97.1% of its budget (33,600,000 of 34,603,008 bytes at "
                 "a197b9430), 1,003,008 bytes under it. The publish refuses a bundle over its budget, and "
                 "nothing merged after that reaches the site. `beta/README.md`, \"Weight\", says what the "
                 "budget counts and where weight was found before.")
    GONE = object()

    def quiet(self, head, stable, now=NOW, budget=TODAY):
        """`site_near_budget` given both stamps: it asks the site nothing."""
        with mock.patch.object(collab, "read_site_stamp", side_effect=AssertionError("a request")) as read:
            lines = collab.site_near_budget(head, budget, stable, now)
        read.assert_not_called()
        return lines

    def paced(self, head=None, stable=None, **more):
        """The day's two stamps, each with `head` / `stable` changed in it
        (`GONE` takes a key out)."""
        def changed(stamp, changes):
            merged = {**stamp, **(changes or {})}
            return {key: value for key, value in merged.items() if value is not self.GONE}
        return self.quiet(changed(self.HEAD, head), changed(self.STABLE, stable), **more)

    def even(self, left, rate=1, until="2026-12-15T12:00:00+00:00"):
        """Two stamps ten hours of `main` apart over which the bundle grew
        `rate` bytes a second, the newer `left` bytes under the day's budget:
        at that pace the budget is reached exactly `left / rate` seconds
        after `until`."""
        then = dt.datetime.fromisoformat(until) - dt.timedelta(hours=10)
        head = {"short": "b1b1b1b1b", "commit_time": until,
                "bundle_bytes": self.TODAY - left, "wasm_bytes": 19_000_000}
        stable = {"short": "a1a1a1a1a", "commit_time": then.isoformat(),
                  "bundle_bytes": self.TODAY - left - rate * 36_000, "wasm_bytes": 18_990_000}
        return head, stable

    def test_the_lanes_of_2026_12_15_say_the_pace_and_about_when_it_passes(self):
        """97% of that budget was some fourteen hours of notice at that pace;
        this says it four days out."""
        self.assertEqual(self.paced(), [self.LINE])
        # The share alone said nothing of the same site.
        self.assertEqual(self.quiet(self.HEAD, None), [])

    def test_no_pace_is_said_while_the_budget_is_far(self):
        """The lanes of 2026-12-25: a new record of games for the compiler made
        the same engine a megabyte larger, and the line gave the site three days."""
        head = {"short": "5b68b11ec", "commit_time": "2026-12-25T03:37:00-08:00",
                "wasm_bytes": 14286293, "bundle_bytes": 24065835}
        stable = {"short": "fb7ca6068", "commit_time": "2026-12-24T21:37:00-08:00",
                  "wasm_bytes": 13400252, "bundle_bytes": 23169038}
        now = dt.datetime(2026, 12, 25, 12, 14, tzinfo=dt.timezone.utc)
        self.assertEqual(self.quiet(head, stable, now=now), [])
        self.assertEqual(collab.PACE_SHARE_TO_SAY, 80)
        at = -(-self.TODAY * 80 // 100)
        grown = {**stable, "bundle_bytes": at - 896_797}
        self.assertEqual(self.quiet({**head, "bundle_bytes": at - 1}, grown, now=now), [])
        line, = self.quiet({**head, "bundle_bytes": at}, grown, now=now)
        self.assertIn("bundle is at 80.0% of its budget ", line)

    def test_the_pace_is_the_growth_from_the_front_pages_lane_to_the_test_lane(self):
        self.assertEqual(collab.bundle_pace(self.HEAD, self.STABLE), {
            "bytes": 613_650, "seconds": 31_449.0, "engine": 603_055, "since": "720bfb360",
            "until": dt.datetime(2026, 12, 15, 21, 10, 28, tzinfo=dt.timezone.utc)})
        for head, stable in ((self.STABLE, self.HEAD), (self.HEAD, self.HEAD), (self.HEAD, None),
                             (None, self.STABLE), (self.HEAD, {**self.STABLE, "bundle_bytes": 0}),
                             (self.HEAD, {**self.STABLE, "commit_time": "2026-12-15T10:10:29-08:00"}),
                             (self.HEAD, {**self.STABLE, "bundle_bytes": self.HEAD["bundle_bytes"]})):
            with self.subTest(head=head, stable=stable):
                self.assertIsNone(collab.bundle_pace(head, stable))
        # The smallest size is one byte.
        self.assertEqual(collab.bundle_pace(self.HEAD, {**self.STABLE, "bundle_bytes": 1})["bytes"], 28_076_932)
        # An engine size that cannot be read leaves the engine's part unknown.
        for engine in (None, "18316594", 0, -1):
            with self.subTest(engine=engine):
                self.assertIsNone(collab.bundle_pace(self.HEAD, {**self.STABLE, "wasm_bytes": engine})["engine"])
                self.assertIsNone(collab.bundle_pace({**self.HEAD, "wasm_bytes": engine}, self.STABLE)["engine"])
        self.assertEqual(collab.bundle_pace(self.HEAD, {**self.STABLE, "wasm_bytes": 1})["engine"], 18_919_648)

    def test_the_time_between_the_lanes_is_said_in_whole_minutes_rounded_down(self):
        line, = self.paced(head={"commit_time": "2026-12-15T13:11:18-08:00"})       # 8 h 44 min 59 s
        self.assertIn(" grew 613,650 bytes in the 8 h 44 min of main between ", line)
        line, = self.paced(head={"commit_time": "2026-12-15T13:11:19-08:00"})       # 8 h 45 min
        self.assertIn(" grew 613,650 bytes in the 8 h 45 min of main between ", line)

    def test_with_no_time_given_it_is_now(self):
        """The forecast is counted to the clock of the machine that starts the
        task, in UTC."""
        until = dt.datetime.now(dt.timezone.utc).replace(microsecond=0) - dt.timedelta(hours=1)
        head, stable = self.even(73 * 3600, until=until.isoformat())
        with mock.patch.object(collab, "read_site_stamp", side_effect=AssertionError("a request")):
            line, = collab.site_near_budget(head, self.TODAY, stable)
        self.assertIn(f"passes the budget around {until + dt.timedelta(hours=73):%Y-%m-%d}, in about 3 days. ", line)

    def test_the_front_page_is_the_earlier_lane_a_week_is_said_and_three_hours_make_a_pace(self):
        self.assertEqual(collab.SITE_STABLE_STAMP, "https://civvis.ai/build.json")
        self.assertEqual(collab.BUDGET_DAYS_TO_SAY, 7)
        self.assertEqual(collab.PACE_HOURS_TO_READ, 3)

    def test_under_three_hours_of_main_between_the_lanes_is_no_pace(self):
        """A promotion has just made the lanes one site, or one large change
        landed in an hour: neither is a pace."""
        short = {"commit_time": "2026-12-15T10:10:29-08:00"}               # 2 h 59 min 59 s
        self.assertEqual(self.paced(stable=short), [])
        self.assertEqual(self.paced(head={"bundle_bytes": self.NEAR}, stable=short), [self.NEAR_LINE])
        line, = self.paced(stable={"commit_time": "2026-12-15T10:10:28-08:00"})  # 3 h
        self.assertEqual(line, (
            "note: civvis.ai's bundle is at 81.1% of its budget (28,076,933 of 34,603,008 bytes at a197b9430) "
            "and grew 613,650 bytes in the 3 h 0 min of main between its two lanes (since 720bfb360), "
            "603,055 of them the engine: about 4.9 MB a day. At that pace it passes the budget around "
            "2026-12-17, in about 31 h. The publish refuses a bundle over its budget, and nothing merged "
            "after that reaches the site. `beta/README.md`, \"Weight\", says what the budget counts and "
            "where weight was found before."))
        # The same stamp twice, and an earlier lane newer than the later one.
        self.assertEqual(self.quiet(self.HEAD, dict(self.HEAD)), [])
        self.assertEqual(self.quiet(self.STABLE, self.HEAD), [])
        self.assertEqual(self.quiet({**self.STABLE, "bundle_bytes": self.NEAR},
                                    {**self.HEAD, "bundle_bytes": self.NEAR - 613_650}), [
            self.NEAR_LINE.replace("a197b9430", "720bfb360")])

    def test_a_bundle_that_did_not_grow_is_no_pace(self):
        for grown in (0, -1, -613_650):
            with self.subTest(grown=grown):
                self.assertEqual(self.paced(stable={"bundle_bytes": self.HEAD["bundle_bytes"] - grown}), [])
                self.assertEqual(self.paced(head={"bundle_bytes": self.NEAR},
                                            stable={"bundle_bytes": self.NEAR - grown}), [self.NEAR_LINE])
        # One byte is a pace, if a slow one; and a byte under the budget is
        # not yet 100.0% of it.
        line, = self.paced(head={"bundle_bytes": self.TODAY - 1}, stable={"bundle_bytes": self.TODAY - 2})
        self.assertIn("is at 99.9% of its budget (34,603,007 of 34,603,008 bytes at a197b9430) "
                      "and grew 1 bytes in the 8 h 44 min of main ", line)

    def test_a_size_or_a_time_that_cannot_be_read_is_no_pace_and_the_share_decides(self):
        """Each stamp is JSON from a web server: a pace needs a whole count of
        bytes above nothing and a time placed in a time zone, in both."""
        sizes = ("27463283", 27463283.0, True, False, None, self.GONE, 0, -1, -10 ** 400, [27463283], {})
        times = ("2026-12-15T04:26:19", "2026-12-15", "yesterday", "", None, self.GONE, 20261215,
                 1765801579.0, True, ["2026-12-15T04:26:19-08:00"], "2026-12-15T04:26:19-08:00Z",
                 "2026-12-15T04:26:19+24:00")
        for key, values in (("bundle_bytes", sizes), ("commit_time", times)):
            for value in values:
                for lane in ("head", "stable"):
                    with self.subTest(key=key, value=value, lane=lane):
                        changed = {key: value}
                        if lane == "stable":
                            self.assertEqual(self.paced(stable=changed), [])
                            near = self.paced(head={"bundle_bytes": self.NEAR}, stable=changed)
                            self.assertEqual(near, [self.NEAR_LINE])
                        elif key == "commit_time":
                            self.assertEqual(self.paced(head=changed), [])
                            near = self.paced(head={"bundle_bytes": self.NEAR, **changed})
                            self.assertEqual(near, [self.NEAR_LINE])
                        else:
                            # The share needs the newer lane's size too.
                            self.assertEqual(self.paced(head=changed), [])

    def test_a_time_written_with_z_is_the_same_time(self):
        self.assertEqual(self.paced(stable={"commit_time": "2026-12-15T12:26:19Z"}), [self.LINE])
        self.assertEqual(self.paced(head={"commit_time": "2026-12-15T21:10:28Z"},
                                    stable={"commit_time": "2026-12-15T20:26:19+08:00"}), [self.LINE])

    def test_the_time_of_a_stamp_is_placed_in_utc_or_is_none(self):
        when = collab.stamp_time({"commit_time": "2026-12-15T13:10:28-08:00"})
        self.assertEqual(when, dt.datetime(2026, 12, 15, 21, 10, 28, tzinfo=dt.timezone.utc))
        self.assertEqual(when.utcoffset(), dt.timedelta(0))
        self.assertEqual(collab.stamp_time({"commit_time": "2026-12-15T21:10:28Z"}), when)
        for stamp in ({"commit_time": "2026-12-15T13:10:28"}, {"commit_time": "junk"}, {"commit_time": None},
                      {}, None, [], "commit_time", {"commit_time": "0001-01-01T03:00:00+05:00"},
                      {"commit_time": "9999-12-31T20:00:00-08:00"}):
            with self.subTest(stamp=stamp):
                self.assertIsNone(collab.stamp_time(stamp))

    def test_a_front_page_stamp_that_is_not_a_dict_is_no_pace(self):
        for stable in ([], [self.STABLE], "x", 7, True, None, 27463283):
            with self.subTest(stable=stable):
                self.assertEqual(self.quiet(self.HEAD, stable), [])
                self.assertEqual(self.quiet({**self.HEAD, "bundle_bytes": self.NEAR}, stable), [self.NEAR_LINE])
        for head in ([], [self.HEAD], "x", 7, True):
            with self.subTest(head=head):
                self.assertEqual(self.quiet(head, self.STABLE), [])

    def test_a_week_out_is_said_and_a_second_more_is_not(self):
        start = dt.datetime(2026, 12, 15, 12, tzinfo=dt.timezone.utc)
        close = ("note: civvis.ai's bundle is at 98.2% of its budget (33,998,208 of 34,603,008 bytes at "
                 "b1b1b1b1b), 604,800 bytes under it. The publish refuses a bundle over its budget, and nothing "
                 "merged after that reaches the site. `beta/README.md`, \"Weight\", says what the budget counts "
                 "and where weight was found before.")
        for rate, day, share in ((4, "0.3 MB", []), (1, "86 KB", [close])):
            with self.subTest(rate=rate):
                head, stable = self.even(rate * 7 * 86400, rate=rate)
                line, = self.quiet(head, stable, now=start)
                self.assertIn(f" and grew {rate * 36_000:,} bytes in the 10 h 0 min of main between its two lanes "
                              f"(since a1a1a1a1a), 10,000 of them the engine: about {day} a day. At that "
                              "pace it passes the budget around 2026-12-22, in about 7 days. ", line)
                # A second earlier it is more than a week out, and the share
                # alone decides.
                self.assertEqual(self.quiet(head, stable, now=start - dt.timedelta(seconds=1)), share)

    def test_close_and_growing_is_one_line_the_pace(self):
        lines = self.paced(head={"bundle_bytes": self.NEAR}, stable={"bundle_bytes": self.NEAR - 613_650})
        self.assertEqual(lines, [
            "note: civvis.ai's bundle is at 97.1% of its budget (33,600,000 of 34,603,008 bytes at a197b9430) "
            "and grew 613,650 bytes in the 8 h 44 min of main between its two lanes (since 720bfb360), "
            "603,055 of them the engine: about 1.7 MB a day. At that pace it passes the budget around "
            "2026-12-16, in about 14 h. The publish refuses a bundle over its budget, and nothing merged "
            "after that reaches the site. `beta/README.md`, \"Weight\", says what the budget counts and "
            "where weight was found before."])

    def test_at_or_over_the_budget_the_share_says_it_and_not_the_pace(self):
        for bundle, room in ((self.TODAY, "100.0% of its budget (34,603,008 of 34,603,008 bytes at a197b9430), "
                                          "0 bytes under it. "),
                             (self.TODAY + 1, "100.0% of its budget (34,603,009 of 34,603,008 bytes at a197b9430), "
                                              "1 bytes over it. "),
                             (self.TODAY + 613_650, "101.7% of its budget (35,216,658 of 34,603,008 bytes at "
                                                    "a197b9430), 613,650 bytes over it. ")):
            with self.subTest(bundle=bundle):
                line, = self.paced(head={"bundle_bytes": bundle}, stable={"bundle_bytes": bundle - 613_650})
                self.assertEqual(line, "note: civvis.ai's bundle is at " + room + (
                    "The publish refuses a bundle over its budget, and nothing merged after that reaches the "
                    "site. `beta/README.md`, \"Weight\", says what the budget counts and where weight was "
                    "found before."))

    def test_a_budget_that_cannot_be_read_says_nothing_with_a_pace_either(self):
        for budget in (None, 0, -1, "34603008", 34603008.0, True):
            with self.subTest(budget=budget), mock.patch.object(collab, "bundle_budget", return_value=None):
                self.assertEqual(self.paced(budget=budget), [])
                self.assertEqual(self.paced(head={"bundle_bytes": self.NEAR}, budget=budget), [])

    def test_under_two_days_it_counts_hours_and_a_moment_passed_is_said_as_passed(self):
        start = dt.datetime(2026, 12, 15, 12, tzinfo=dt.timezone.utc)
        passes = "At that pace it passes the budget around "
        passed = "At that pace it passed the budget around 2026-12-15: what has merged since may already be over it. "
        for left, now, said in ((1, start, passes + "2026-12-15, within the hour. "),
                                (3599, start, passes + "2026-12-15, within the hour. "),       # 59 min 59 s
                                (3600, start, passes + "2026-12-15, in about 1 h. "),
                                (47 * 3600, start, passes + "2026-12-17, in about 47 h. "),
                                (48 * 3600 - 1, start, passes + "2026-12-17, in about 48 h. "),
                                (48 * 3600, start, passes + "2026-12-17, in about 2 days. "),
                                # Rounded to the nearest hour, and to the nearest day.
                                (5 * 3600 + 1799, start, passes + "2026-12-15, in about 5 h. "),
                                (5 * 3600 + 1801, start, passes + "2026-12-15, in about 6 h. "),
                                (3 * 86400 + 12 * 3600 - 1, start, passes + "2026-12-18, in about 3 days. "),
                                (3 * 86400 + 12 * 3600 + 1, start, passes + "2026-12-19, in about 4 days. "),
                                (3600, start - dt.timedelta(hours=1), passes + "2026-12-15, in about 2 h. "),
                                (3600, start + dt.timedelta(minutes=59, seconds=59),
                                 passes + "2026-12-15, within the hour. "),
                                (3600, start + dt.timedelta(hours=1), passed),
                                (3600, start + dt.timedelta(days=3), passed)):
            with self.subTest(left=left, now=now):
                line, = self.quiet(*self.even(left), now=now)
                self.assertIn(": about 86 KB a day. " + said + "The publish refuses", line)

    def test_the_pace_is_said_in_mb_from_a_tenth_of_one_a_day_in_kb_from_one_and_else_in_bytes(self):
        start = dt.datetime(2026, 12, 15, 12, tzinfo=dt.timezone.utc)
        for grown, said in ((1_700_000, "1.7 MB"), (100_000, "0.1 MB"), (99_999, "100 KB"), (99_499, "99 KB"),
                            (1000, "1 KB"),
                            (999, "999 bytes"), (1, "1 bytes")):
            with self.subTest(grown=grown):
                # A day of `main` between the lanes, and a day of room at its pace.
                head = {"short": "b1b1b1b1b", "commit_time": "2026-12-15T12:00:00+00:00",
                        "bundle_bytes": self.TODAY - grown}
                stable = {"commit_time": "2026-12-14T12:00:00+00:00", "bundle_bytes": self.TODAY - 2 * grown}
                line, = self.quiet(head, stable, now=start)
                self.assertIn(f" bytes in the 24 h 0 min of main between its two lanes: about {said} a day. "
                              "At that pace it passes the budget around 2026-12-16, in about 24 h. ", line)

    def test_a_pace_is_of_its_hours_a_week_back_or_a_day_ahead_and_no_further(self):
        """From a site whose newest lane was built from a commit a week old,
        or from a stamp dated ahead of the clock, the pace says nothing of
        now: the share alone decides."""
        until = dt.datetime(2026, 12, 15, 12, tzinfo=dt.timezone.utc)
        week = dt.timedelta(days=collab.BUDGET_DAYS_TO_SAY)
        for now, to_go, said in ((until + week, 8, "in about 24 h. "),
                                 (until - dt.timedelta(days=1), 2, "in about 3 days. ")):
            for rate, share in ((1, "98.0%" if to_go == 8 else "99.5%"), (8, None)):
                with self.subTest(now=now, rate=rate):
                    head, stable = self.even(rate * to_go * 86400, rate=rate)
                    line, = self.quiet(head, stable, now=now)
                    self.assertIn(f"At that pace it passes the budget around {until + dt.timedelta(days=to_go):%Y-%m-%d}, "
                                  + said, line)
                    # A second further out, and the pace is not read.
                    further = now + (dt.timedelta(seconds=1) if now > until else -dt.timedelta(seconds=1))
                    lines = self.quiet(head, stable, now=further)
                    if share is None:
                        self.assertEqual(lines, [])
                    else:
                        line, = lines
                        self.assertTrue(line.startswith(f"note: civvis.ai's bundle is at {share} of its budget "), line)
                        self.assertIn(f" bytes at b1b1b1b1b), {rate * to_go * 86400:,} bytes under it. The publish", line)

    def test_a_clock_with_no_zone_is_read_as_utc(self):
        self.assertEqual(self.paced(now=self.NOW.replace(tzinfo=None)), [self.LINE])
        head, stable = self.even(1800)
        line, = self.quiet(head, stable, now=dt.datetime(2026, 12, 15, 12))
        self.assertIn("passes the budget around 2026-12-15, within the hour. ", line)

    def test_the_engine_is_said_only_as_a_part_of_the_growth(self):
        part = ", 603,055 of them the engine: about 1.7 MB a day. "
        alone = " between its two lanes (since 720bfb360): about 1.7 MB a day. "
        for head, stable, said in (({}, {}, part),
                                   ({}, {"wasm_bytes": 18919649 - 613_650}, part.replace("603,055", "613,650")),
                                   ({}, {"wasm_bytes": 18919649 - 1}, part.replace("603,055", "1")),
                                   ({}, {"wasm_bytes": 18919649}, alone),                # did not grow
                                   ({}, {"wasm_bytes": 18919650}, alone),                # shrank
                                   ({}, {"wasm_bytes": 18919649 - 613_651}, alone),      # more than the bundle
                                   *(({}, {"wasm_bytes": bad}, alone) for bad in (
                                       "18316594", 18316594.0, True, None, self.GONE, 0, -1)),
                                   *(({"wasm_bytes": bad}, {}, alone) for bad in (
                                       "18919649", 18919649.0, True, None, self.GONE, 0, -1))):
            with self.subTest(head=head, stable=stable):
                line, = self.paced(head=head, stable=stable)
                self.assertIn(said, line)

    def test_the_earlier_lanes_commit_is_said_when_its_stamp_has_one(self):
        for short, said in (("720bfb360", " between its two lanes (since 720bfb360), 603,055 "),
                            ("720bfb3601234567890abcdef", " between its two lanes (since 720bfb360123), 603,055 "),
                            ("", " between its two lanes, 603,055 "), (None, " between its two lanes, 603,055 "),
                            (self.GONE, " between its two lanes, 603,055 ")):
            with self.subTest(short=short):
                line, = self.paced(stable={"short": short})
                self.assertIn(said, line)

    def test_the_date_is_utcs_whatever_offset_the_commits_carry(self):
        # 13:00 at -08:00 is 21:00Z; four hours on it is 01:00Z on the 16th
        # and still the 15th at -08:00.
        head, stable = self.even(4 * 3600, until="2026-12-15T13:00:00-08:00")
        line, = self.quiet(head, stable, now=dt.datetime(2026, 12, 15, 21, tzinfo=dt.timezone.utc))
        self.assertIn("passes the budget around 2026-12-16, in about 4 h. ", line)
        # 08:00 at +09:00 is 23:00Z on the 15th; half an hour on it is the
        # 15th in UTC and the 16th at +09:00.
        head, stable = self.even(1800, until="2026-12-16T08:00:00+09:00")
        line, = self.quiet(head, stable, now=dt.datetime(2026, 12, 15, 21, 30, tzinfo=dt.timezone.utc))
        self.assertIn("passes the budget around 2026-12-15, in about 2 h. ", line)

    def test_a_pace_too_slow_for_a_date_or_a_time_out_of_the_calendar_leaves_the_share_to_decide(self):
        """One byte in three days at 97% reaches the budget past the year
        9999; the forecast is then no reason to lose the share's line."""
        at = {"bundle_bytes": self.NEAR}
        for head, stable in (({**at, "commit_time": "2026-12-15T20:00:00+00:00"},
                              {"bundle_bytes": self.NEAR - 1, "commit_time": "2026-12-12T20:00:00+00:00"}),
                             ({**at, "commit_time": "9999-12-31T23:00:00+00:00"}, {}),
                             ({**at, "commit_time": "0001-01-01T03:00:00+05:00"},
                              {"bundle_bytes": self.NEAR - 613_650, "commit_time": "0001-01-01T00:00:00+23:00"})):
            with self.subTest(head=head, stable=stable):
                self.assertEqual(self.paced(head=head, stable=stable), [self.NEAR_LINE])

    def test_with_no_stamp_given_both_lanes_are_read_in_order_once_each(self):
        with mock.patch.object(collab, "read_site_stamp", side_effect=[self.HEAD, self.STABLE]) as read, \
                mock.patch.object(collab, "bundle_budget", return_value=self.TODAY):
            self.assertEqual(collab.site_near_budget(now=self.NOW), [self.LINE])
        self.assertEqual(read.call_args_list, [mock.call(), mock.call("https://civvis.ai/build.json")])
        # A front page's stamp given is not read again.
        with mock.patch.object(collab, "read_site_stamp", side_effect=[self.HEAD]) as read, \
                mock.patch.object(collab, "bundle_budget", return_value=self.TODAY):
            self.assertEqual(collab.site_near_budget(stable=self.STABLE, now=self.NOW), [self.LINE])
        self.assertEqual(read.call_args_list, [mock.call()])

    def test_the_front_page_not_answering_leaves_the_share_to_decide(self):
        near = {**self.HEAD, "bundle_bytes": self.NEAR}
        for error in (collab.urllib.error.URLError("down"), TimeoutError(), ValueError("not JSON"),
                      OSError("reset"), RuntimeError("anything")):
            for head, said in ((near, [self.NEAR_LINE]), (self.HEAD, [])):
                with self.subTest(error=error, head=head["bundle_bytes"]), \
                        mock.patch.object(collab, "read_site_stamp", side_effect=[head, error]) as read, \
                        mock.patch.object(collab, "bundle_budget", return_value=self.TODAY):
                    self.assertEqual(collab.site_near_budget(now=self.NOW), said)
                    self.assertEqual(read.call_count, 2)
        # Nor does an answer that is no stamp.
        for answer in ({}, {"bundle_bytes": "27463283"}):
            with self.subTest(answer=answer), \
                    mock.patch.object(collab, "read_site_stamp", side_effect=[near, answer]), \
                    mock.patch.object(collab, "bundle_budget", return_value=self.TODAY):
                self.assertEqual(collab.site_near_budget(now=self.NOW), [self.NEAR_LINE])

    def test_a_stamp_given_is_all_that_is_read(self):
        """Given the newer lane's stamp, no request is made for either."""
        with mock.patch.object(collab, "read_site_stamp", side_effect=AssertionError("a request")) as read:
            self.assertEqual(collab.site_near_budget(self.HEAD, self.TODAY, now=self.NOW), [])
            self.assertEqual(collab.site_near_budget({**self.HEAD, "bundle_bytes": self.NEAR}, self.TODAY,
                                                     now=self.NOW), [self.NEAR_LINE])
            self.assertEqual(collab.site_near_budget(self.HEAD, self.TODAY, self.STABLE, self.NOW), [self.LINE])
        read.assert_not_called()


class ShipSaysAFailingPublishTests(unittest.TestCase):
    """Merged is not published: `ship` ends with the same line `start` does."""

    def finish(self, note, deleted=0):
        printed = io.StringIO()
        with patch.object(collab, "run", return_value=mock.Mock(returncode=deleted)), \
                patch.object(collab, "fetch_main"), \
                patch.object(collab, "wait_for_local_live_build", return_value=False) as waited, \
                patch.object(collab, "site_not_publishing", return_value=note) as asked, \
                contextlib.redirect_stdout(printed):
            code = collab.finish_ship(Path("/nowhere"), number=7791, branch="agent/x/y/z",
                                      merged_sha="d640610d2c", live_url="https://example.invalid/",
                                      live_timeout_seconds=0, poll_seconds=1)
        return code, printed.getvalue().splitlines(), asked, waited

    def test_a_site_that_publishes_adds_nothing_to_a_merge(self):
        code, lines, asked, _ = self.finish([])
        self.assertEqual(code, 0)
        self.assertEqual(lines, ["PR #7791 squash-merged as d640610"])
        asked.assert_called_once_with()

    def test_a_failing_publish_is_the_last_thing_a_merge_says(self):
        note = 'note: civvis.ai is not publishing: all 2 runs of to-test-auto-30 since 2026-12-15 09:20Z failed'
        code, lines, _, waited = self.finish([note], deleted=1)
        self.assertEqual(code, 0)
        self.assertEqual(lines, ["PR #7791 squash-merged as d640610",
                                 "remote branch was already deleted or could not be deleted", note])
        # After the wait for a local spectator, so nothing is printed below it.
        waited.assert_called_once()

    def test_it_is_asked_after_the_merge_is_settled_and_never_refuses_one(self):
        source = Path(collab.__file__).read_text(encoding="utf-8")
        body = source[source.index("def finish_ship("):source.index("\n_MERGE_", source.index("def finish_ship("))]
        self.assertLess(body.index("wait_for_local_live_build("), body.index("for line in site_not_publishing():"))
        self.assertTrue(body.rstrip().endswith("return 0"))
        # What GitHub answers cannot turn a merge into a failure: the notice
        # itself returns nothing when it cannot be asked.
        with patch.object(collab, "gh_api_optional", side_effect=OSError("no gh")):
            self.assertEqual(collab.site_not_publishing(), [])


class SitePublishedWithoutTests(unittest.TestCase):
    """The warnings of the newest publish are said at the start of a task."""

    # As GitHub gave them for run 51783847070, 2026-12-25.
    GITHUBS = {"annotation_level": "warning", "title": "", "path": ".github",
               "message": "Node.js 20 is deprecated. The following actions target Node.js 20"}
    HINTS = {"annotation_level": "warning", "title": "", "path": ".github",
             "message": "the engine's rare branches could not be counted; it is published without\nthem"}

    def said(self, runs, notes=(), failing=""):
        """The lines, and what was asked, for runs that are each the
        conclusion of their publish job, newest first."""
        asked = []

        def answer(path):
            asked.append(path)
            if failing and failing in path:
                return 1, None
            if "/workflows/" in path:
                return 0, {"workflow_runs": [{"id": number} for number in range(len(runs))]}
            if "/runs/" in path:
                run = int(path.split("/runs/")[1].split("/")[0])
                return 0, {"jobs": [{"id": 70 + run, "name": "gate", "conclusion": "success"},
                                    {"id": 90 + run, "name": "publish", "conclusion": runs[run]}]}
            return 0, list(notes)

        with mock.patch.object(collab, "gh_api_optional", side_effect=answer):
            return collab.site_published_without(), asked

    def test_a_step_left_out_is_said_once_and_githubs_own_words_are_not(self):
        lines, asked = self.said(["success"], [self.GITHUBS, self.HINTS, dict(self.HINTS),
                                               {"annotation_level": "notice", "message": "all is well"}])
        self.assertEqual(lines, ["note: civvis.ai's newest publish (run 0) went out with a warning: "
                                 "the engine's rare branches could not be counted; it is published without them"])
        self.assertTrue(asked[-1].endswith("/check-runs/90/annotations"))
        self.assertEqual(self.said(["success"], [self.GITHUBS])[0], [])

    def test_the_newest_run_that_made_a_site_is_the_one_read(self):
        lines, asked = self.said(["skipped", "success", "success"], [self.HINTS])
        self.assertIn("(run 1)", lines[0])
        self.assertEqual(len(asked), 4)
        self.assertEqual(self.said(["skipped"] * 3, [self.HINTS])[0], [])

    def test_a_github_that_does_not_answer_stops_no_task(self):
        for failing in ("/workflows/", "/runs/0/jobs", "/annotations"):
            with self.subTest(failing):
                self.assertEqual(self.said(["success"], [self.HINTS], failing)[0], [])
        with mock.patch.object(collab, "gh_api_optional", side_effect=OSError):
            self.assertEqual(collab.site_published_without(), [])

    def test_the_workflow_still_has_the_job(self):
        workflow = Path(collab.__file__).resolve().parent.parent / ".github" / "workflows" / collab.PUBLISH_WORKFLOW
        self.assertRegex(workflow.read_text(encoding="utf-8"), rf"(?m)^  {collab.PUBLISH_JOB}:$")


class SiteNotPublishingTests(unittest.TestCase):
    """`start` says when civvis.ai has stopped publishing."""

    NOW = dt.datetime(2026, 12, 14, 21, 45, tzinfo=dt.timezone.utc)

    @staticmethod
    def runs(*conclusions, first_id=900, newest="2026-12-14T20:41:36Z"):
        """Finished runs, newest first, half an hour apart."""
        at = dt.datetime.fromisoformat(newest.replace("Z", "+00:00"))
        return [{"id": first_id - index, "status": "completed", "conclusion": conclusion,
                 "created_at": f"{at - dt.timedelta(minutes=30 * index):%Y-%m-%dT%H:%M:%SZ}"}
                for index, conclusion in enumerate(conclusions)]

    #: What GitHub says of a failed run's jobs: the publish job stopped at one step.
    STOPPED = (0, {"jobs": [
        {"name": "gate", "conclusion": "success", "steps": [{"name": "Is a scheduled deploy worth it?", "conclusion": "success"}]},
        {"name": "publish", "conclusion": "failure", "steps": [
            {"name": "Build the test lane", "conclusion": "success"},
            {"name": "Check the test lane plays", "conclusion": "failure"},
            {"name": "Deploy to Cloudflare Pages", "conclusion": "skipped"}]}]})

    def ask(self, answer, now=None, jobs=STOPPED):
        asked = []

        def api(path):
            asked.append(path)
            return jobs if "/jobs?" in path else answer

        with patch.object(collab, "gh_api_optional", side_effect=api):
            return collab.site_not_publishing(now or self.NOW), asked

    def said(self, *conclusions, jobs=STOPPED, **how):
        lines, _ = self.ask((0, {"workflow_runs": self.runs(*conclusions, **how)}), jobs=jobs)
        return lines

    def test_a_site_that_publishes_says_nothing_and_is_asked_once(self):
        lines, asked = self.ask((0, {"workflow_runs": self.runs(*["success"] * 6)}))
        self.assertEqual(lines, [])
        (path,) = asked
        self.assertIn("/actions/workflows/to-test-auto-30.yml/runs?", path)
        # Finished runs only: one at work is no verdict.
        self.assertIn("status=completed", path)
        self.assertIn(f"per_page={collab.PUBLISH_RUNS_READ}", path)
        self.assertGreaterEqual(collab.PUBLISH_RUNS_READ, 30)

    def test_failures_in_a_row_are_said_with_when_it_began_where_it_stopped_and_how_to_read_why(self):
        (line,) = self.said("failure", "failure", "failure", "success", "failure")
        self.assertEqual(
            line,
            "note: civvis.ai is not publishing: all 3 runs of to-test-auto-30 since "
            '2026-12-14 19:41Z failed (2 h 3 min), the newest at "Check the test lane plays", '
            "so nothing merged since then is on the site. "
            "`python3 tools/civvis_collab.py why --run 900` says what failed. "
            "If no pull request repairs it (open, or merged within the hour: the runs "
            "that began before a repair still fail), that repair is worth a task of its own.")

    def test_two_in_a_row_are_a_site_that_is_not_publishing(self):
        self.assertEqual(collab.PUBLISH_FAILURES_TO_SAY, 2)
        (line,) = self.said("failure", "failure", "success", "failure", "failure", "failure")
        self.assertIn("note: civvis.ai is not publishing: all 2 runs of to-test-auto-30 since "
                      '2026-12-14 20:11Z failed (1 h 33 min), the newest at "Check the test lane plays"', line)
        (line,) = self.said("failure", "failure")
        self.assertIn("at least 2 runs of to-test-auto-30 since", line)

    def test_one_failed_run_is_said_as_one_failed_run(self):
        (line,) = self.said("failure", "success", "success")
        self.assertEqual(
            line,
            'note: civvis.ai\'s newest publish failed at "Check the test lane plays" '
            "(run 900 of to-test-auto-30, begun 2026-12-14 20:41Z, 1 h 3 min ago), so nothing "
            "merged since the publish before it is on the site yet. One failed run can be "
            "followed by a green one; 2 in a row are said here as a site that is not publishing. "
            "`python3 tools/civvis_collab.py why --run 900` says what failed.")
        # It is not called a fault, and nobody is sent to repair it yet.
        self.assertNotIn("is not publishing:", line)
        self.assertNotIn("worth a task", line)
        self.assertEqual(self.said(), [])

    def test_the_step_is_asked_for_only_when_there_is_a_failure_to_say(self):
        _, asked = self.ask((0, {"workflow_runs": self.runs("success", "failure", "failure")}))
        self.assertEqual(len(asked), 1)
        _, asked = self.ask((0, {"workflow_runs": self.runs("cancelled", "failure", "failure", "success")}))
        self.assertEqual(len(asked), 2)
        # Of the newest run that failed, which is the one `why` is pointed at.
        self.assertIn("/actions/runs/899/jobs?", asked[1])

    def test_the_step_is_the_first_failed_step_of_the_job_that_failed(self):
        jobs = (0, {"jobs": [
            {"conclusion": "success", "steps": [{"name": "never this", "conclusion": "failure"}]},
            {"conclusion": "failure", "steps": [
                {"name": "Fetch what the two lanes read", "conclusion": "success"},
                {"name": "  Build the\n  test lane ", "conclusion": "failure"},
                {"name": "Post Run actions/checkout@v4", "conclusion": "failure"}]},
            {"conclusion": "failure", "steps": [{"name": "nor this", "conclusion": "failure"}]}]})
        (line,) = self.said("failure", "success", jobs=jobs)
        self.assertIn('newest publish failed at "Build the test lane" (run 900', line)

    def test_without_the_step_the_line_is_said_all_the_same(self):
        unanswered = ((1, None), (0, None), (0, {}), (0, {"jobs": []}), (0, {"jobs": "no"}), (0, []),
                      (0, {"jobs": [{"conclusion": "failure"}]}),
                      (0, {"jobs": [{"conclusion": "failure", "steps": [{"name": "", "conclusion": "failure"}]}]}),
                      (0, {"jobs": [{"conclusion": "failure", "steps": [{"name": "Deploy", "conclusion": "success"}]}]}))
        for jobs in unanswered:
            with self.subTest(jobs=jobs):
                (line,) = self.said("failure", "success", jobs=jobs)
                self.assertIn("note: civvis.ai's newest publish failed (run 900 of to-test-auto-30, begun", line)
                (line,) = self.said("failure", "failure", "failure", "success", jobs=jobs)
                self.assertIn("failed (2 h 3 min), so nothing merged since then is on the site.", line)

        def api(path):
            if "/jobs?" in path:
                raise OSError("no gh")
            return 0, {"workflow_runs": self.runs("failure", "failure", "success")}

        with patch.object(collab, "gh_api_optional", side_effect=api):
            (line,) = collab.site_not_publishing(self.NOW)
        self.assertIn("all 2 runs of to-test-auto-30 since 2026-12-14 20:11Z failed (1 h 33 min), so nothing", line)

    def test_one_success_is_the_end_of_it(self):
        self.assertEqual(self.said("success", *["failure"] * 19), [])

    def test_a_cancelled_run_says_nothing_either_way(self):
        # Neither a break in the failures nor one of them.
        (line,) = self.said("cancelled", "failure", "cancelled", "skipped", "failure", "failure",
                            "success")
        self.assertIn("all 3 runs of to-test-auto-30 since 2026-12-14 18:11Z failed (3 h 33 min)", line)
        self.assertIn("why --run 899`", line)          # The newest that failed, not the cancelled one.
        (line,) = self.said("cancelled", "failure", "cancelled", "success", "failure")
        self.assertIn("newest publish failed", line)
        self.assertIn("(run 899 of to-test-auto-30, begun 2026-12-14 20:11Z, 1 h 33 min ago)", line)
        self.assertEqual(self.said("timed_out", "cancelled", None, "success", "failure", "failure"), [])

    def test_with_no_success_in_sight_it_does_not_claim_to_know_the_first(self):
        (line,) = self.said(*["failure"] * 5)
        self.assertIn("at least 5 runs of to-test-auto-30 since 2026-12-14 18:41Z failed", line)

    def test_under_an_hour_is_said_in_minutes(self):
        now = dt.datetime(2026, 12, 14, 20, 30, tzinfo=dt.timezone.utc)
        runs = self.runs("failure", "failure", "failure", "success", newest="2026-12-14T20:20:00Z")
        for run, minutes in zip(runs, (0, 10, 20, 30)):
            run["created_at"] = f"{dt.datetime(2026, 12, 14, 20, 20, tzinfo=dt.timezone.utc) - dt.timedelta(minutes=minutes):%Y-%m-%dT%H:%M:%SZ}"
        (line,) = self.ask((0, {"workflow_runs": runs}), now)[0]
        self.assertIn("since 2026-12-14 20:00Z failed (30 min)", line)

    def test_the_day_it_was_built_for(self):
        """The runs of 2026-12-14 as GitHub listed them at 21:45Z: nineteen
        failed from 09:24Z with five cancelled among them."""
        day = (["failure"] * 2 + ["cancelled"] * 4 + ["failure"] * 12 + ["cancelled"]
               + ["failure"] * 5 + ["success"] * 4)
        runs = self.runs(*day)
        runs[-5]["created_at"] = "2026-12-14T09:24:25Z"
        (line,) = self.ask((0, {"workflow_runs": runs}))[0]
        self.assertIn("all 19 runs of to-test-auto-30 since 2026-12-14 09:24Z failed (12 h 20 min)", line)
        # And three runs into it, an hour and a half after it began, it was already said.
        early = self.runs("failure", "failure", "failure", "success", newest="2026-12-14T10:18:52Z")
        early[2]["created_at"] = "2026-12-14T09:24:25Z"
        (line,) = self.ask((0, {"workflow_runs": early}),
                           dt.datetime(2026, 12, 14, 11, 2, tzinfo=dt.timezone.utc))[0]
        self.assertIn("all 3 runs of to-test-auto-30 since 2026-12-14 09:24Z failed (1 h 37 min)", line)

    def test_the_day_it_was_made_to_speak_sooner_for(self):
        """2026-12-15: a script error on `main` failed the publish's check of
        the page in the run begun 09:20Z and in the one begun 09:43Z; the
        repair merged at 10:00Z. Waiting for three, this said nothing at all."""
        def listed(*runs):
            return (0, {"workflow_runs": [
                {"id": ident, "status": "completed", "conclusion": conclusion, "created_at": created}
                for ident, conclusion, created in runs]})

        first = (49506630142, "failure", "2026-12-15T09:20:38Z")
        green = (49500566016, "success", "2026-12-15T08:45:39Z")
        # 09:36Z, the first failed run a minute old as a finished one.
        (line,), asked = self.ask(listed(first, green), dt.datetime(2026, 12, 15, 9, 36, tzinfo=dt.timezone.utc))
        self.assertIn('note: civvis.ai\'s newest publish failed at "Check the test lane plays" '
                      "(run 49506630142 of to-test-auto-30, begun 2026-12-15 09:20Z, 15 min ago)", line)
        self.assertIn("/actions/runs/49506630142/jobs?", asked[1])
        # 10:01Z, the second finished: a site that is not publishing, forty minutes in.
        second = (49510751937, "failure", "2026-12-15T09:43:39Z")
        (line,), _ = self.ask(listed(second, first, green), dt.datetime(2026, 12, 15, 10, 1, tzinfo=dt.timezone.utc))
        self.assertIn("note: civvis.ai is not publishing: all 2 runs of to-test-auto-30 since "
                      '2026-12-15 09:20Z failed (40 min), the newest at "Check the test lane plays"', line)
        self.assertIn("why --run 49510751937`", line)

    def test_a_question_github_does_not_answer_is_silence(self):
        for answer in ((1, None), (0, None), (0, {}), (0, {"workflow_runs": []}), (0, []), (0, "no"),
                       (1, {"workflow_runs": self.runs(*["failure"] * 5)}),
                       (0, {"workflow_runs": [{"conclusion": "failure"}] * 3}),
                       (0, {"workflow_runs": [{"conclusion": "failure", "id": 1, "created_at": "soon"}] * 3})):
            with self.subTest(answer=answer):
                self.assertEqual(self.ask(answer)[0], [])
        with patch.object(collab, "gh_api_optional", side_effect=OSError("no gh")):
            self.assertEqual(collab.site_not_publishing(self.NOW), [])
        with patch.object(collab, "gh_api_optional", side_effect=json.JSONDecodeError("x", "y", 0)):
            self.assertEqual(collab.site_not_publishing(self.NOW), [])

    def test_the_workflow_it_reads_is_the_one_that_publishes(self):
        workflow = (Path(collab.__file__).resolve().parents[1] / ".github" / "workflows"
                    / collab.PUBLISH_WORKFLOW)
        text = workflow.read_text(encoding="utf-8")
        self.assertIn("schedule:", text)
        self.assertIn("beta/publish.sh", text)


class NameSetMergeTests(unittest.TestCase):
    """`ship` merges a one-line set of names as a set."""

    LIST = "deploy/live-force-on.txt"

    def test_a_name_either_side_added_is_kept_and_one_either_side_removed_is_gone(self):
        merge = collab.merged_name_set
        self.assertEqual(merge("a,b\n", "a,b,c\n", "a,b,d\n"), "a,b,c,d\n")
        self.assertEqual(merge("a,b\n", "a,b,c\n", "a,b,c\n"), "a,b,c\n", "the same name twice")
        self.assertEqual(merge("a,b,c\n", "a,c\n", "a,b,c,d\n"), "a,c,d\n", "removed on one side")
        self.assertEqual(merge("a,b,c\n", "a,c\n", "a,c\n"), "a,c\n", "removed on both")
        self.assertEqual(merge("a,b,c\n", "a,b\n", "b,c\n"), "b\n", "one removal a side")
        self.assertEqual(merge("a,b\n", "a,b-2\n", "a,b,c\n"), "a,b-2,c\n", "a version replaced")
        self.assertEqual(merge("a\n", "a\n", "a,b\n"), "a,b\n", "one side unchanged")
        self.assertEqual(merge("b\n", "a,b\n", "b,z\n"), "a,b,z\n", "sorted where they land")
        # Neither side's order of events matters.
        self.assertEqual(merge("a,b\n", "a,b,d\n", "a,b,c\n"), merge("a,b\n", "a,b,c\n", "a,b,d\n"))

    def test_any_other_form_is_refused(self):
        merge = collab.merged_name_set
        good = "a,b\n"
        self.assertEqual(merge(good, good, good), good)
        for name, bad in (("two lines", "a\nb\n"), ("no newline at the end", "a,b"),
                          ("a blank line after", "a,b\n\n"), ("unsorted", "b,a\n"),
                          ("a name twice", "a,a,b\n"), ("a space", "a, b\n"),
                          ("a comment", "# armed\n"), ("an upper-case name", "A,b\n"),
                          ("an empty name", "a,,b\n"), ("a trailing comma", "a,b,\n"),
                          ("a carriage return", "a,b\r\n"), ("an empty file", ""),
                          ("an empty line", "\n"), ("conflict markers", "<<<<<<< HEAD\n")):
            for at in range(3):
                sides = [good, good, good]
                sides[at] = bad
                with self.subTest(form=name, side=at):
                    self.assertIsNone(merge(*sides))
        # A merge that would leave nothing is not one this tool writes.
        self.assertIsNone(merge("a,b\n", "a\n", "b\n"))

    def test_the_live_list_is_in_the_form_the_merge_writes(self):
        """If this fails the file has changed shape: either restore one sorted
        line of unique names, or take it out of `MERGED_AS_NAME_SETS` and
        teach its readers and this merge the new form together."""
        root = Path(__file__).resolve().parent.parent
        self.assertEqual(collab.MERGED_AS_NAME_SETS, (self.LIST,))
        for name in collab.MERGED_AS_NAME_SETS:
            text = (root / name).read_text(encoding="utf-8")
            self.assertEqual(collab.merged_name_set(text, text, text), text, name)
            self.assertGreater(text.count(","), 100, "the list every live seat is armed from")

    def git(self, repo, *args):
        return subprocess.run(("git", "-C", str(repo), *args), check=True,
                              capture_output=True, text=True).stdout.strip()

    def repo(self, root, mine, theirs, *, base="alpha,gamma\n", source=None):
        """A task branch and a main that each rewrite the list (None deletes
        it); `source` is a second file both rewrite differently."""
        self.git(root.parent, "init", "--initial-branch=main", str(root))
        self.git(root, "config", "user.email", "merge@example.invalid")
        self.git(root, "config", "user.name", "Merge Test")
        (root / "deploy").mkdir()
        (root / "src").mkdir()
        (root / self.LIST).write_text(base, encoding="utf-8")
        (root / "src" / "game.rs").write_text("base\n", encoding="utf-8")
        self.git(root, "add", "-A")
        self.git(root, "commit", "-m", "seed")
        for branch, text in (("task", mine), ("main", theirs)):
            self.git(root, "checkout", "-b" if branch == "task" else "-q", branch)
            if text is None:
                (root / self.LIST).unlink()
            else:
                (root / self.LIST).write_text(text, encoding="utf-8")
            if source:
                (root / "src" / "game.rs").write_text(f"{branch}\n", encoding="utf-8")
            self.git(root, "add", "-A")
            self.git(root, "commit", "-m", branch)
        self.git(root, "checkout", "task")
        merged = subprocess.run(("git", "-C", str(root), "merge", "--no-edit", "main"),
                                capture_output=True, text=True)
        self.assertNotEqual(merged.returncode, 0, "the fixture must actually conflict")

    def settle(self, root):
        with contextlib.redirect_stdout(io.StringIO()) as said:
            collab.settle_merge_conflict(root, "CONFLICT in the fixture")
        return said.getvalue()

    def test_two_branches_that_each_arm_a_gene_merge_without_the_author(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "repo"
            self.repo(root, "alpha,beta,gamma\n", "alpha,delta\n")
            self.assertEqual(collab.settleable_conflicts(root), [self.LIST])
            said = self.settle(root)
            self.assertIn(f"merging {self.LIST} as a set", said)
            # beta and delta were added; gamma was removed on main.
            self.assertEqual((root / self.LIST).read_text(), "alpha,beta,delta\n")
            self.assertEqual(self.git(root, "status", "--porcelain"), "")
            self.assertEqual(len(self.git(root, "rev-list", "--parents", "-1", "HEAD").split()), 3)

    def test_a_list_that_cannot_be_merged_as_a_set_is_handed_back_as_git_left_it(self):
        for name, mine, theirs in (("a second line", "alpha,beta,gamma\n# why\n", "alpha,delta\n"),
                                   ("unsorted", "alpha,gamma,beta\n", "alpha,delta,gamma\n"),
                                   ("deleted on one side", None, "alpha,delta,gamma\n")):
            with self.subTest(case=name), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary) / "repo"
                self.repo(root, mine, theirs)
                before = self.git(root, "status", "--porcelain")
                left = (root / self.LIST).read_bytes() if (root / self.LIST).exists() else None
                with self.assertRaises(collab.CommandError) as raised:
                    self.settle(root)
                self.assertIn("resolve this task worktree", str(raised.exception))
                self.assertEqual(self.git(root, "status", "--porcelain"), before)
                self.assertEqual(
                    (root / self.LIST).read_bytes() if (root / self.LIST).exists() else None, left)
                self.assertTrue((root / ".git" / "MERGE_HEAD").exists())

    def test_a_source_conflict_beside_the_list_leaves_the_list_alone_too(self):
        """All or nothing: a half-settled tree looks resolved."""
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "repo"
            self.repo(root, "alpha,beta,gamma\n", "alpha,delta,gamma\n", source=True)
            self.assertEqual(collab.settleable_conflicts(root), [])
            left = (root / self.LIST).read_text()
            self.assertIn("<<<<<<<", left)
            with self.assertRaises(collab.CommandError):
                self.settle(root)
            self.assertEqual((root / self.LIST).read_text(), left)
            self.assertIn(self.LIST, self.git(root, "diff", "--name-only", "--diff-filter=U"))

    def test_a_list_and_a_generated_document_are_settled_in_one_merge(self):
        """Six of the ten recorded conflicts in the live list came with one
        in the gene ranking's evidence beside it."""
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "repo"
            self.git(root.parent, "init", "--initial-branch=main", str(root))
            self.git(root, "config", "user.email", "merge@example.invalid")
            self.git(root, "config", "user.name", "Merge Test")
            for folder in ("deploy", "docs", "tools", "arms"):
                (root / folder).mkdir()
            (root / "tools" / "gen.py").write_text(
                "import sys\n"
                "from pathlib import Path\n"
                "root = Path(__file__).resolve().parent.parent\n"
                "want = ''.join(sorted(p.name + '\\n' for p in (root / 'arms').iterdir()))\n"
                "out = root / 'docs' / 'generated.txt'\n"
                "if '--check' in sys.argv:\n"
                "    sys.exit(0 if out.read_text() == want else 1)\n"
                "out.write_text(want)\n", encoding="utf-8")
            (root / "arms" / "base").write_text("", encoding="utf-8")
            (root / "docs" / "generated.txt").write_text("base\n", encoding="utf-8")
            (root / self.LIST).write_text("alpha\n", encoding="utf-8")
            self.git(root, "add", "-A")
            self.git(root, "commit", "-m", "seed")
            for branch, arm in (("task", "mine"), ("main", "theirs")):
                self.git(root, "checkout", "-b" if branch == "task" else "-q", branch)
                (root / "arms" / arm).write_text("", encoding="utf-8")
                (root / "docs" / "generated.txt").write_text(f"base\n{arm}\n", encoding="utf-8")
                (root / self.LIST).write_text(",".join(sorted(["alpha", arm])) + "\n",
                                              encoding="utf-8")
                self.git(root, "add", "-A")
                self.git(root, "commit", "-m", arm)
            self.git(root, "checkout", "task")
            subprocess.run(("git", "-C", str(root), "merge", "--no-edit", "main"),
                           capture_output=True, text=True)
            with patch.dict(collab.REGENERATED_ON_MERGE,
                            {"docs/generated.txt": ("tools/gen.py", "--write")}, clear=True):
                self.assertEqual(collab.settleable_conflicts(root),
                                 [self.LIST, "docs/generated.txt"])
                said = self.settle(root)
            self.assertLess(said.index("as a set"), said.index("regenerating"),
                            "the set is merged before anything is generated from the tree")
            # The merge commit keeps git's own message and says who settled it.
            message = self.git(root, "log", "-1", "--format=%B")
            self.assertTrue(message.startswith("Merge branch 'main' into task"), message)
            self.assertIn(f"Settled by ship: merged {self.LIST} as a set; "
                          "regenerated docs/generated.txt", message.splitlines())
            self.assertEqual((root / self.LIST).read_text(), "alpha,mine,theirs\n")
            self.assertEqual((root / "docs" / "generated.txt").read_text(), "base\nmine\ntheirs\n")
            self.assertEqual(self.git(root, "status", "--porcelain"), "")


class RulesPinSettlementTests(unittest.TestCase):
    """Two changes to the rules data conflict on the pinned fingerprint, and
    `ship` settles it: both entries kept, the value computed from the merged
    data. The repositories here are real ones, merged by Git."""

    FILE = collab.RULES_PIN_FILE
    TABLE = (
        "pub const DATA_FILES: [(&str, &str); 2] = [\n"
        '    ("units", include_str!("../../../data/units.json")),\n'
        '    ("terrains", include_str!("../../../data/terrains.json")),\n'
        "];\n"
    )
    HEAD_OF_FILE = "#[test]\nfn an_older_test() {\n    check(1);\n}\n\n"
    PINNED = (
        "#[test]\n"
        "fn shipped_ruleset_fingerprint_tracks_the_audited_firaxis_rows() {{\n"
        "    // The fingerprint is the ledger's binding.\n"
        "    // Moved again by the first audit.\n"
        "{entries}"
        "    assert_eq!(\n"
        "        Rules::shipped().source_fingerprint(),\n"
        '        "{value}"\n'
        "    );\n"
        "}}\n"
    )
    REST_OF_FILE = "\n#[test]\nfn a_later_test() {\n    check(2);\n}\n"

    def git(self, repo, *args):
        return subprocess.run(("git", "-C", str(repo), *args), check=True,
                              capture_output=True, text=True).stdout.strip()

    def pinned_file(self, root, *entries, head=None, rest=None):
        """Write the pinned file with these entries, pinned to what the data
        in the tree fingerprints as, which is what an honest branch holds."""
        import rules_fingerprint

        value, _ = rules_fingerprint.fingerprint(root)
        text = (
            (self.HEAD_OF_FILE if head is None else head)
            + self.PINNED.format(entries="".join(f"    // {line}\n" for line in entries), value=value)
            + (self.REST_OF_FILE if rest is None else rest)
        )
        (root / self.FILE).write_text(text, encoding="utf-8")
        return value

    def repo(self, root, mine, theirs):
        """`mine` and `theirs` each change the tree on their own branch from
        the same seed; then `task` merges `main`."""
        self.git(root.parent, "init", "--initial-branch=main", str(root))
        # A detached repack after the merge can still be writing to .git/objects
        # when TemporaryDirectory removes this fixture.
        self.git(root, "config", "--local", "maintenance.auto", "false")
        self.git(root, "config", "user.email", "merge@example.invalid")
        self.git(root, "config", "user.name", "Merge Test")
        (root / "crates" / "civvis-rules" / "src" / "rules").mkdir(parents=True)
        (root / "data").mkdir()
        (root / "crates" / "civvis-rules" / "src" / "rules.rs").write_text(self.TABLE, encoding="utf-8")
        (root / "data" / "units.json").write_text('{"warrior": {"cost": 40}}\n', encoding="utf-8")
        (root / "data" / "terrains.json").write_text('{"grass": {"food": 2}}\n', encoding="utf-8")
        self.seed = self.pinned_file(root)
        self.git(root, "add", "-A")
        self.git(root, "commit", "-m", "seed")
        for branch, change in (("task", mine), ("main", theirs)):
            self.git(root, "checkout", "-b" if branch == "task" else "-q", branch)
            change(root)
            self.git(root, "add", "-A")
            self.git(root, "commit", "-m", branch)
        self.git(root, "checkout", "task")
        return subprocess.run(("git", "-C", str(root), "merge", "--no-edit", "main"),
                              capture_output=True, text=True).returncode

    def units(self, root, cost):
        (root / "data" / "units.json").write_text(f'{{"warrior": {{"cost": {cost}}}}}\n', encoding="utf-8")

    def terrains(self, root, food):
        (root / "data" / "terrains.json").write_text(f'{{"grass": {{"food": {food}}}}}\n', encoding="utf-8")

    def mine(self, root):
        self.units(root, 45)
        self.pinned_file(root, "Moved again by the Warrior's cost,", "which the installed row puts at 45.")

    def theirs(self, root):
        self.terrains(root, 3)
        self.pinned_file(root, "Moved again by Grassland's food.")

    def settle(self, root):
        with contextlib.redirect_stdout(io.StringIO()) as said:
            collab.settle_merge_conflict(root, "CONFLICT in the fixture")
        return said.getvalue()

    def refused(self, root):
        """It is handed back exactly as Git left it."""
        left = (root / self.FILE).read_text()
        self.assertIn("<<<<<<<", left)
        with self.assertRaises(collab.CommandError) as raised:
            self.settle(root)
        self.assertIn("did not merge cleanly", str(raised.exception))
        self.assertEqual((root / self.FILE).read_text(), left)
        self.assertIn(self.FILE, self.git(root, "diff", "--name-only", "--diff-filter=U"))

    def test_two_changes_to_the_data_are_merged_without_the_author(self):
        import rules_fingerprint

        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "repo"
            self.assertNotEqual(self.repo(root, self.mine, self.theirs), 0, "the fixture must conflict")
            self.assertEqual(collab.settleable_conflicts(root), [self.FILE])
            said = self.settle(root)

            together, _ = rules_fingerprint.fingerprint(root)
            self.assertNotIn(together, (self.seed,))
            self.assertEqual((root / self.FILE).read_text(), self.HEAD_OF_FILE + self.PINNED.format(
                entries="    // Moved again by Grassland's food.\n"
                        "    // Moved again by the Warrior's cost,\n"
                        "    // which the installed row puts at 45.\n",
                value=together) + self.REST_OF_FILE)
            # Both changes are in the data the value was computed from.
            self.assertEqual((root / "data" / "units.json").read_text(), '{"warrior": {"cost": 45}}\n')
            self.assertEqual((root / "data" / "terrains.json").read_text(), '{"grass": {"food": 3}}\n')
            self.assertEqual(rules_fingerprint.pinned(root)[1], rules_fingerprint.fingerprint(root)[0])
            self.assertIn(f"keeping both entries in {self.FILE} and pinning {together}", said)
            message = self.git(root, "log", "-1", "--format=%B")
            self.assertTrue(message.startswith("Merge branch 'main' into task"), message)
            self.assertIn(f"Settled by ship: kept both entries in {self.FILE} and pinned {together}",
                          message.splitlines())
            self.assertEqual(self.git(root, "status", "--porcelain"), "")

    def test_a_side_that_only_moved_the_value_is_settled_too(self):
        import rules_fingerprint

        def bare(root):
            self.terrains(root, 3)
            self.pinned_file(root)

        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "repo"
            self.assertNotEqual(self.repo(root, self.mine, bare), 0)
            self.settle(root)
            self.assertEqual(rules_fingerprint.pinned(root)[1], rules_fingerprint.fingerprint(root)[0])
            self.assertEqual((root / self.FILE).read_text().count("// "), 4)

    def test_other_tests_added_on_each_side_merge_as_git_merges_them(self):
        import rules_fingerprint

        def mine(root):
            self.units(root, 45)
            self.pinned_file(root, "Mine.", head="#[test]\nfn mine() {}\n\n" + self.HEAD_OF_FILE)

        def theirs(root):
            self.terrains(root, 3)
            self.pinned_file(root, "Theirs.", rest=self.REST_OF_FILE + "\n#[test]\nfn theirs() {}\n")

        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "repo"
            self.assertNotEqual(self.repo(root, mine, theirs), 0)
            self.settle(root)
            text = (root / self.FILE).read_text()
            self.assertTrue(text.startswith("#[test]\nfn mine() {}\n"))
            self.assertTrue(text.endswith("fn theirs() {}\n"))
            self.assertLess(text.index("// Theirs."), text.index("// Mine."))
            self.assertEqual(rules_fingerprint.pinned(root)[1], rules_fingerprint.fingerprint(root)[0])

    def test_an_entry_put_above_the_last_one_is_still_only_an_entry(self):
        """As a hand merge has left them: `main`'s new entry is not at the end."""
        import rules_fingerprint

        def theirs(root):
            self.terrains(root, 3)
            self.pinned_file(root)
            path = root / self.FILE
            path.write_text(path.read_text().replace(
                "    // Moved again by the first audit.\n",
                "    // Moved again by Grassland's food.\n    // Moved again by the first audit.\n"))

        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "repo"
            self.assertNotEqual(self.repo(root, self.mine, theirs), 0)
            self.settle(root)
            lines, start, end, _ = collab.rules_pin_parts((root / self.FILE).read_text())
            self.assertEqual([line.strip() for line in lines[start:end]], [
                "// The fingerprint is the ledger's binding.",
                "// Moved again by Grassland's food.",
                "// Moved again by the first audit.",
                "// Moved again by the Warrior's cost,",
                "// which the installed row puts at 45.",
            ])
            self.assertEqual(rules_fingerprint.pinned(root)[1], rules_fingerprint.fingerprint(root)[0])

    def test_the_same_entry_on_both_sides_is_kept_once(self):
        def also(root):
            self.terrains(root, 3)
            self.pinned_file(root, "Moved again by the Warrior's cost,", "which the installed row puts at 45.")

        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "repo"
            self.assertNotEqual(self.repo(root, self.mine, also), 0)
            self.settle(root)
            self.assertEqual((root / self.FILE).read_text().count("which the installed row puts at 45."), 1)

    def test_lines_are_added_or_they_are_not(self):
        for before, after, adds in (
            ("ab", "ab", True), ("ab", "xaybz", True), ("", "x", True), ("ab", "a", False),
            ("ab", "ba", False), ("ab", "aXb", True), ("aa", "a", False), ("aa", "axa", True),
            ("ab", "ac", False),
        ):
            with self.subTest(before=before, after=after):
                self.assertEqual(collab.only_adds_lines(list(before), list(after)), adds)

    def test_a_side_that_rewrote_an_older_entry_is_the_authors_to_merge(self):
        def rewrote(root):
            self.units(root, 45)
            self.pinned_file(root, "Mine.")
            path = root / self.FILE
            path.write_text(path.read_text().replace("by the first audit.", "by the first audit, in August."))

        def removed(root):
            self.units(root, 45)
            self.pinned_file(root, "Mine.")
            path = root / self.FILE
            path.write_text(path.read_text().replace("    // Moved again by the first audit.\n", ""))

        def main_rewrote(root):
            self.terrains(root, 3)
            self.pinned_file(root, "Theirs.")
            path = root / self.FILE
            path.write_text(path.read_text().replace("by the first audit.", "by the first audit, in August."))

        for mine, theirs in ((rewrote, self.theirs), (removed, self.theirs), (self.mine, main_rewrote)):
            with self.subTest(mine=mine.__name__, theirs=theirs.__name__), \
                    tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary) / "repo"
                self.assertNotEqual(self.repo(root, mine, theirs), 0)
                self.refused(root)

    def test_a_merge_that_lost_or_doubled_what_was_set_aside_is_no_merge(self):
        """The entries and the value are set aside while the rest is merged,
        and put back where they were: once each, or not at all."""
        text = self.HEAD_OF_FILE + self.PINNED.format(entries="", value="fnv1a64:" + "1" * 16)
        real = collab.three_way_merge

        def merge(base, ours, theirs, **how):
            merged = real(base, ours, theirs, **how)
            return merged if how else spoil(merged)

        for name, spoil in (
            ("as it is", lambda merged: merged),
            ("entries twice", lambda merged: merged + collab.RULES_PIN_ENTRIES_HERE),
            ("no entries", lambda merged: merged.replace(collab.RULES_PIN_ENTRIES_HERE, "")),
            ("value twice", lambda merged: merged + collab.RULES_PIN_VALUE_HERE),
            ("no value", lambda merged: merged.replace(collab.RULES_PIN_VALUE_HERE, "")),
        ):
            with self.subTest(name=name), mock.patch.object(collab, "three_way_merge", side_effect=merge):
                merged = collab.merged_rules_pin_file(text, text, text)
                if name == "as it is":
                    self.assertEqual(merged, text.replace('"fnv1a64:' + "1" * 16 + '"', collab.RULES_PIN_VALUE_HERE))
                else:
                    self.assertIsNone(merged)

    def test_a_conflict_elsewhere_in_the_file_is_the_authors_to_merge(self):
        def mine(root):
            self.units(root, 45)
            self.pinned_file(root, "Mine.", rest=self.REST_OF_FILE.replace("check(2)", "check(20)"))

        def theirs(root):
            self.terrains(root, 3)
            self.pinned_file(root, "Theirs.", rest=self.REST_OF_FILE.replace("check(2)", "check(200)"))

        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "repo"
            self.assertNotEqual(self.repo(root, mine, theirs), 0)
            self.refused(root)

    def test_a_conflict_in_the_data_itself_settles_nothing(self):
        """All or nothing: the value would be of one side's data."""
        def theirs(root):
            self.units(root, 50)
            self.pinned_file(root, "Theirs.")

        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "repo"
            self.assertNotEqual(self.repo(root, self.mine, theirs), 0)
            self.assertEqual(collab.settleable_conflicts(root), [])
            self.refused(root)

    def test_a_file_that_is_not_shaped_as_the_pin_is_handed_back(self):
        def no_assertion(root):
            self.units(root, 45)
            self.pinned_file(root, "Mine.")
            path = root / self.FILE
            path.write_text(path.read_text().replace("    assert_eq!(\n", "    assert_ne!(\n"))

        def two_assertions(root):
            self.units(root, 45)
            self.pinned_file(root, "Mine.")
            path = root / self.FILE
            path.write_text(path.read_text() + self.PINNED.format(entries="", value="fnv1a64:" + "0" * 16))

        for change in (no_assertion, two_assertions):
            with self.subTest(change=change.__name__), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary) / "repo"
                self.assertNotEqual(self.repo(root, change, self.theirs), 0)
                self.refused(root)

    def test_data_the_tool_cannot_read_is_handed_back(self):
        def mine(root):
            self.units(root, 45)
            self.pinned_file(root, "Mine.")
            (root / "data" / "units.json").write_text('{"warrior": ', encoding="utf-8")

        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary) / "repo"
            self.assertNotEqual(self.repo(root, mine, self.theirs), 0)
            self.refused(root)

    def test_the_parts_of_the_file_are_found_or_it_is_not_read(self):
        text = self.HEAD_OF_FILE + self.PINNED.format(entries="    // One more.\n", value="fnv1a64:" + "1" * 16)
        lines, start, end, value = collab.rules_pin_parts(text)
        self.assertEqual(lines[start:end], ["    // The fingerprint is the ledger's binding.",
                                            "    // Moved again by the first audit.", "    // One more."])
        self.assertEqual(lines[end], "    assert_eq!(")
        self.assertEqual(lines[value], '        "fnv1a64:1111111111111111"')
        for broken in (text.replace("assert_eq!(", "assert!("), text + text,
                       text.replace('"fnv1a64:1111111111111111"', "EXPECTED"), "", "Rules::shipped().source_fingerprint(),"):
            with self.subTest(broken=broken[-60:]):
                self.assertIsNone(collab.rules_pin_parts(broken))

    def test_a_merge_git_cannot_be_asked_for_is_no_merge(self):
        self.assertEqual(collab.three_way_merge("a\nb\nc\n", "A\nb\nc\n", "a\nb\nC\n"), "A\nb\nC\n")
        self.assertIsNone(collab.three_way_merge("a\n", "b\n", "c\n"))
        # Two additions at one place: a conflict, unless both are wanted.
        self.assertIsNone(collab.three_way_merge("a\n", "a\nours\n", "a\ntheirs\n"))
        self.assertEqual(collab.three_way_merge("a\n", "a\nours\n", "a\ntheirs\n", keep_both=True),
                         "a\nours\ntheirs\n")
        with mock.patch.object(collab, "run", side_effect=collab.CommandError("no git")):
            self.assertIsNone(collab.three_way_merge("a\n", "a\n", "a\n"))


# --- Writing about the ownership gate must not switch it off ----------------
#
# Every fixture in the four classes below carries the exact text it is about,
# because that is what the old code matched: a body that *discussed* the
# protocol replaced the claim the required `collaboration-policy` check then
# validated. `assert_quotes` asserts the quoted line really is present before
# asserting that it changed nothing, so a fixture that quietly stopped carrying
# it would fail rather than pass while proving nothing — the same guard
# `test_overwrite_guard.assert_mentions_but_does_not_waive` uses.

BRANCH = "agent/render-win-02/codex-47/government-cleanup-20260723T210500Z-a31f"


class QuotationFixture(unittest.TestCase):
    def assert_quotes(self, text, quoted):
        self.assertIn(quoted, text,
                      "fixture no longer contains the text it exists to quote")


class ClaimHijackTests(QuotationFixture):
    """The claim is the ownership block, not the last matching line anywhere.

    `parse_claims` matched `^\\s*-\\s*([^:]+):` over the whole body, at any
    indentation, and assigned on every match — last occurrence wins. Both
    directions were live and neither made a sound.
    """

    def test_a_fenced_example_block_does_not_replace_the_claim(self):
        quoted = "- Claimed paths: `src/**`, `web/**`"
        text = body() + f"\nThe template looks like:\n\n```\n{quoted}\n```\n"
        self.assert_quotes(text, quoted)
        self.assertEqual(
            collab.split_paths(collab.parse_claims(text)["paths"]),
            ["src/game.rs", "data/**"])

    def test_a_fenced_example_block_does_not_replace_the_machine_id(self):
        quoted = "- Machine ID: `render-win-99`"
        text = body() + f"\nAnother machine writes:\n\n```\n{quoted}\n```\n"
        self.assert_quotes(text, quoted)
        self.assertEqual(collab.parse_claims(text)["machine"], "render-win-02")

    def test_an_indented_example_block_is_not_a_claim(self):
        quoted = "    - Claimed paths: `src/**`"
        text = body() + f"\nFor example:\n\n{quoted}\n"
        self.assert_quotes(text, quoted)
        self.assertEqual(
            collab.split_paths(collab.parse_claims(text)["paths"]),
            ["src/game.rs", "data/**"])

    def test_a_later_unfenced_line_does_not_win_and_is_reported(self):
        quoted = "- Coordinated with: #4242"
        text = body().replace(
            "- Coordinated with: none",
            f"- Coordinated with: none\n{quoted}",
        )
        self.assert_quotes(text, quoted)
        self.assertEqual(collab.parse_claims(text)["coordinated"], "none")
        advisories = []
        collab.validate_pr(pr(BRANCH, text), files=["src/game.rs"],
                           commit_subjects=[], advisories=advisories)
        self.assertTrue(any("was ignored" in note for note in advisories),
                        advisories)

    def test_a_claim_line_outside_the_ownership_section_is_ignored(self):
        quoted = "- Claimed paths: `src/**`"
        text = body() + f"\n## Notes for integration\n\n{quoted}\n"
        self.assert_quotes(text, quoted)
        self.assertEqual(
            collab.split_paths(collab.parse_claims(text)["paths"]),
            ["src/game.rs", "data/**"])

    def test_quoting_a_broad_claim_no_longer_widens_the_real_one(self):
        """The end-to-end version: this silenced the path gate completely."""
        quoted = "- Claimed paths: `src/**`, `web/**`, `docs/**`"
        text = body(paths="`tools/only_this.py`") + (
            f"\nA claim is written like this:\n\n```\n{quoted}\n```\n")
        self.assert_quotes(text, quoted)
        errors = collab.validate_pr(pr(BRANCH, text), files=["src/game.rs"],
                                    commit_subjects=[])
        self.assertTrue(any("changed path is not claimed" in e for e in errors),
                        errors)

    def test_quoting_a_foreign_machine_no_longer_refuses_an_honest_pr(self):
        """The same looseness in the other direction: a false refusal."""
        quoted = "- Machine ID: `render-win-99`"
        text = body() + f"\nOther agents write:\n\n```\n{quoted}\n```\n"
        self.assert_quotes(text, quoted)
        errors = collab.validate_pr(pr(BRANCH, text), files=["src/game.rs"],
                                    commit_subjects=[])
        self.assertEqual(errors, [])

    def test_a_body_without_the_heading_still_parses_and_says_so(self):
        text = body().replace("## Ownership claim\n", "")
        self.assertEqual(collab.parse_claims(text)["machine"], "render-win-02")
        advisories = []
        collab.validate_pr(pr(BRANCH, text), files=["src/game.rs"],
                           commit_subjects=[], advisories=advisories)
        self.assertTrue(
            any("no '## Ownership claim' heading" in note for note in advisories),
            advisories)

    def test_the_launcher_body_round_trips_through_its_own_checker(self):
        """A legitimate, launcher-written claim must still work.

        `start` writes this body; `check-pr` reads it. If tightening the parser
        broke the round trip, every new task would open refusing itself.
        """
        machine, agent = "render-win-02", "codex-47"
        text = collab.format_claim_body(
            machine=machine, agent=agent, task="government-cleanup",
            paths=["src/game.rs", "data/**"], coordinated=[2337],
        )
        claims = collab.parse_claims(text)
        self.assertEqual(claims["machine"], machine)
        self.assertEqual(claims["agent"], agent)
        self.assertEqual(collab.split_paths(claims["paths"]),
                         ["src/game.rs", "data/**"])
        self.assertEqual(collab.split_coordination(claims["coordinated"]), {2337})
        # A draft, as `start` creates it: no errors, unticked boxes and all.
        self.assertEqual(
            collab.validate_pr(pr(BRANCH, text), files=["src/game.rs"],
                               commit_subjects=[]),
            [],
        )
        # And ready once the boxes are ticked, which is the only edit `ship`
        # asks the author for.
        ready = text.replace("- [ ]", "- [x]").replace(
            "Draft claim; implementation is in progress.", "Did the thing.")
        self.assertEqual(
            collab.validate_pr(pr(BRANCH, ready, draft=False),
                               files=["src/game.rs"], commit_subjects=[]),
            [],
        )
        self.assertEqual(collab.ship_pr_errors(
            {"state": "OPEN", "headRefName": BRANCH, "body": ready}, BRANCH), [])


class CoordinationEscapeTests(QuotationFixture):
    """`Coordinated with: #N` is the escape that makes the overlap error optional."""

    OTHERS = {5: {"src/game.rs": [(100, 140)]}}
    MINE = {"src/game.rs": [(110, 130)]}

    def verdict(self, text, *, other_coordination=None, advisories=None):
        return collab.validate_pr(
            pr(BRANCH, text, number=9, draft=False),
            files=["src/game.rs"], commit_subjects=[], ranges=dict(self.MINE),
            other_ranges={k: dict(v) for k, v in self.OTHERS.items()},
            other_coordination=other_coordination,
            advisories=advisories,
        )

    def test_a_fenced_coordination_line_does_not_silence_the_overlap(self):
        quoted = "- Coordinated with: #5"
        text = body() + f"\nCoordination is recorded like this:\n\n```\n{quoted}\n```\n"
        self.assert_quotes(text, quoted)
        errors = self.verdict(text)
        self.assertTrue(any("edits collide with PR #5" in e for e in errors), errors)

    def test_a_real_coordination_still_passes_but_is_recorded(self):
        advisories = []
        errors = self.verdict(body(coordinated="#5"), advisories=advisories)
        self.assertEqual(errors, [])
        self.assertTrue(
            any("does not name PR #9 back" in note for note in advisories),
            advisories)

    def test_a_reciprocated_coordination_is_not_flagged(self):
        advisories = []
        errors = self.verdict(body(coordinated="#5"),
                              other_coordination={5: {9}}, advisories=advisories)
        self.assertEqual(errors, [])
        self.assertFalse(any("does not name PR #9 back" in n for n in advisories),
                         advisories)


class ValidationSectionTests(QuotationFixture):
    """A gate that only checks unticked boxes rewards deleting the boxes."""

    def ready(self, text):
        return collab.validate_pr(pr(BRANCH, text, draft=False),
                                  files=["src/game.rs"], commit_subjects=[])

    def test_a_ready_pr_with_no_validation_section_is_refused(self):
        text = body().split("## Validation")[0]
        self.assertNotIn("- [", text)
        self.assertTrue(any("must carry a '## Validation' section" in e
                            for e in self.ready(text)))

    def test_ship_refuses_a_body_with_no_validation_section(self):
        text = body().split("## Validation")[0] + "## What changed\n\nDid it.\n"
        errors = collab.ship_pr_errors(
            {"state": "OPEN", "headRefName": BRANCH, "body": text}, BRANCH)
        self.assertTrue(any("must carry a '## Validation' section" in e
                            for e in errors), errors)

    def test_a_shortened_checklist_is_refused(self):
        text = body().replace(
            "- [x] Soak run for engine changes, or reason it is not applicable\n", "")
        self.assertTrue(any("the template asks for" in e for e in self.ready(text)),
                        self.ready(text))

    def test_a_fenced_unticked_box_no_longer_refuses_a_ready_pr(self):
        quoted = "- [ ] Relevant focused tests"
        text = body() + f"\nThe template ships:\n\n```\n{quoted}\n```\n"
        self.assert_quotes(text, quoted)
        self.assertEqual(self.ready(text), [])

    def test_an_unticked_box_still_refuses_a_ready_pr(self):
        self.assertTrue(any("must complete every validation checkbox" in e
                            for e in self.ready(body(checked=False))))

    def test_the_two_templates_ask_for_the_same_validation(self):
        """`start` writes one and GitHub's form offers the other; a task
        reads whichever it meets. Nothing held them together."""
        def checklist(text):
            return [line for line in text.splitlines() if line.startswith("- [ ] ")]

        written = collab.format_claim_body(
            machine="m", agent="a", task="t", paths=["p"], coordinated=())
        offered = (Path(collab.__file__).resolve().parents[1] / ".github" / "pull_request_template.md").read_text(encoding="utf-8")
        self.assertEqual(checklist(offered), checklist(written))
        self.assertGreater(len(checklist(written)), 1)

    GUIDE = Path(collab.__file__).resolve().parents[1] / "docs" / "VERSION_CONTROL.md"

    def test_it_asks_for_the_tests_of_what_changed_and_not_for_the_whole_suite(self):
        """The gate runs every test on every pull request. Of 218 that merged
        from 2026-12-23, the 104 that had also run the whole suite on their
        own machine met a red Rust test as rarely as the 114 that had not, at
        14 minutes of a shared computer's processor time each.

        The line names the light run, and the guide opens with the same one.
        """
        written = collab.format_claim_body(
            machine="m", agent="a", task="t", paths=["p"], coordinated=())
        self.assertNotIn("cargo test", written)
        lines = [line for line in written.splitlines() if "harness_share.py" in line]
        self.assertEqual(len(lines), 1, lines)
        command = lines[0].split("`")[1]
        self.assertEqual(command, "python3 tools/harness_share.py --changed")
        section = self.GUIDE.read_text(encoding="utf-8").split("\nBefore marking the PR ready:\n")[1]
        self.assertIn(f"\n{command}\n```\n", section.split("cargo test", 1)[0])

    def whole_suite_command(self):
        """The guide's one command for the whole suite on your own machine."""
        found = re.findall(r"(?m)^(?:CARGO_PROFILE_CI_\w+=\S+ )+cargo test --profile ci --locked$",
                           self.GUIDE.read_text(encoding="utf-8"))
        self.assertEqual(len(found), 1, found)
        return found[0]

    #: What the guide's command sets and the gate does not. One setting,
    #: and the test below it says what it rests on.
    LOCAL_ONLY = {"CARGO_PROFILE_CI_CODEGEN_UNITS": "256"}

    def test_the_guides_whole_suite_builds_as_the_gate_builds(self):
        """The guide's command for the whole suite carries every `CARGO_PROFILE_CI_*`
        setting the gate's unit-test job builds with, and beyond them only
        `LOCAL_ONLY`.

        ⚠ It carried none while the gate set `CARGO_PROFILE_CI_LTO=off`
        (#7332), so every local run of the suite built with the profile's
        thin-local LTO: the same tests, on nearly twice the build.
        """
        workflow = (Path(collab.__file__).resolve().parents[1] / ".github" / "workflows" / "tests.yml").read_text(encoding="utf-8")
        job = workflow[workflow.index("\n  cargo-test:\n"):]
        job = job[:re.search(r"\n  [a-z][a-z-]*:\n", job[1:]).start() + 1]
        gate = dict(re.findall(r"^      (CARGO_PROFILE_CI_[A-Z_]+): \"?([^\"\n]+)\"?$", job, re.MULTILINE))
        self.assertEqual(gate, {"CARGO_PROFILE_CI_LTO": "off"},
                         "the gate's settings changed: change the guide's command with them")
        asked = dict(re.findall(r"(CARGO_PROFILE_CI_[A-Z_]+)=(\S+)", self.whole_suite_command()))
        self.assertEqual(asked, {**gate, **self.LOCAL_ONLY})

    def test_the_setting_the_gate_does_not_share_is_for_a_cache_the_gate_does_not_keep(self):
        """256 codegen units pay where the compiler's incremental cache is,
        and cost where it is not (the guide has both tables). The cache is on
        for a local build because the profile says so, and off in the gate
        because every job that builds says so. If either stops being true the
        setting is on the wrong command; and it is on the command, not in the
        profile, because the profile also builds the simulators that are
        measured and played.
        """
        root = Path(collab.__file__).resolve().parents[1]
        manifest = (root / "Cargo.toml").read_text(encoding="utf-8")
        self.assertEqual(manifest.count("\n[profile.ci]\n"), 1)
        profile = re.split(r"(?m)^\[", manifest.split("\n[profile.ci]\n")[1])[0]
        settings = dict(re.findall(r"(?m)^([a-z-]+) = (\S+)$", profile))
        self.assertEqual(settings.get("incremental"), "true")
        self.assertEqual(settings.get("codegen-units"), "16")
        workflow = (root / ".github" / "workflows" / "tests.yml").read_text(encoding="utf-8")
        self.assertNotIn("CODEGEN_UNITS", workflow)
        jobs = re.split(r"(?m)^  (?=[a-z][a-z0-9-]*:$)", workflow[workflow.index("\njobs:\n"):])[1:]
        # A step's `run:` or a line of its script, the step named or not.
        builders = {job.split(":", 1)[0]: job for job in jobs
                    if re.search(r"(?m)^\s+(?:- )?(?:run: )?cargo (?:nextest|test|build|check)\b", job)}
        # By name, not by count: the count fell from four to three the day
        # two of the test jobs became one, and a count has no way to say
        # whether the scan lost a job or the gate did.
        self.assertLessEqual({"cargo-test", "rust-target-tests", "rust-warnings", "published-build"},
                             set(builders))
        for name, job in builders.items():
            with self.subTest(job=name):
                self.assertRegex(job, r"(?m)^      CARGO_INCREMENTAL: 0$")

    def test_the_guide_says_what_its_own_setting_is_for(self):
        guide = self.GUIDE.read_text(encoding="utf-8")
        for name, value in self.LOCAL_ONLY.items():
            self.assertIn(f"`{name}={value}` is for the build after the first", guide)

    def test_the_required_count_follows_the_template(self):
        template = collab.format_claim_body(
            machine="m", agent="a", task="t", paths=["p"], coordinated=())
        self.assertEqual(collab.required_validation_items(),
                         template.count("- [ ] "))
        self.assertGreater(collab.required_validation_items(), 1)


class EvidenceGateTests(unittest.TestCase):
    """`docs/EVAL_INTEGRITY.md` §4: a promoted number is not quotable alone."""

    def report(self, *lines):
        return collab.unevidenced_effect_sizes({"docs/EVAL.md": list(lines)})

    def test_continuous_integration_is_not_a_confidence_interval(self):
        self.assertTrue(self.report(
            "The adaptive seat is worth +61 Elo-equivalent.",
            "CI runs the gate on every pull request, so nothing regresses."))

    def test_a_real_interval_still_carries_the_number(self):
        self.assertFalse(self.report(
            "The adaptive seat is worth +61 Elo-equivalent, 95% CI [+51, +147]."))

    def test_ci_naming_its_interval_still_carries_the_number(self):
        self.assertFalse(self.report(
            "holy-lane-parity returned +99 Elo, CI [+51, +147] on disjoint seeds."))

    def test_a_distant_unrelated_issue_number_does_not_launder_a_bare_claim(self):
        self.assertTrue(self.report(
            "The adaptive seat is worth +61 Elo-equivalent.",
            "x" * (collab.CITATION_WINDOW_CHARS + 40),
            "This follows the worktree cleanup in #2290."))

    def test_a_citation_attached_to_the_figure_still_carries_it(self):
        self.assertFalse(self.report(
            "`city_target_floor = 6` measured **-41 Elo** and was removed (#1504)."))


class PushGuardMarkerTests(unittest.TestCase):
    """Naming this repository's guard is not being it."""

    def install_over(self, existing):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        root = Path(temporary.name)
        (root / "tools").mkdir()
        (root / "tools" / "civvis_push_guard.py").write_text(
            f'#!/usr/bin/env python3\nPUSH_GUARD_MARKER = "{collab.PUSH_GUARD_MARKER}"\n',
            encoding="utf-8")
        hooks = root / ".git" / "hooks"
        hooks.mkdir(parents=True)
        (hooks / "pre-push").write_text(existing, encoding="utf-8")
        with patch.object(collab, "common_git_dir", return_value=root / ".git"):
            collab.install_push_guard(root)
        return (hooks / "pre-push").read_text(encoding="utf-8")

    def test_a_hook_that_only_mentions_the_guard_is_not_overwritten(self):
        mine = ("#!/bin/sh\n"
                f"# runs before the {collab.PUSH_GUARD_MARKER} does\n"
                "exit 0\n")
        self.assertIn(collab.PUSH_GUARD_MARKER, mine)
        with self.assertRaises(collab.CommandError) as raised:
            self.install_over(mine)
        self.assertIn("unmanaged pre-push hook", str(raised.exception))

    def test_a_hook_carrying_the_marker_as_its_own_line_is_replaced(self):
        replaced = self.install_over(
            f"#!/usr/bin/env python3\n# {collab.PUSH_GUARD_MARKER}\nold body\n")
        self.assertIn("PUSH_GUARD_MARKER", replaced)
        self.assertNotIn("old body", replaced)

    def test_a_hook_carrying_the_constant_assignment_is_replaced(self):
        replaced = self.install_over(
            "#!/usr/bin/env python3\n"
            f'PUSH_GUARD_MARKER = "{collab.PUSH_GUARD_MARKER}"\nold body\n')
        self.assertNotIn("old body", replaced)

    def test_the_marker_matches_the_versioned_guards_own(self):
        self.assertEqual(collab.PUSH_GUARD_MARKER, push_guard.PUSH_GUARD_MARKER)
        source = (Path(__file__).resolve().parent / "civvis_push_guard.py").read_text(
            encoding="utf-8")
        self.assertTrue(collab.is_managed_push_guard(source.encode("utf-8")),
                        "the shipped guard must recognise itself")


class OneIdiomTests(unittest.TestCase):
    """The fleet gets one anchoring idiom, and that is a check, not a claim.

    `overwrite_guard.WAIVER`, `speed_ab.ACKNOWLEDGEMENT` and `CLAIM_LINE` all
    exist because a marker matched as a bare substring let a body switch a
    required gate off by writing about it. Three hand-maintained copies of that
    shape drift, and the way they drift is one of them getting looser.
    """

    def setUp(self):
        import overwrite_guard
        import speed_ab
        self.guard = overwrite_guard
        self.speed = speed_ab

    def test_all_three_gates_blank_fenced_blocks_identically(self):
        text = "intro\n- Machine ID: `real`\n```\n- Machine ID: `fake`\n```\ntail\n"
        self.assertEqual(collab.prose(text), self.guard.prose(text))
        self.assertEqual(collab.prose(text), self.speed.prose(text))

    def test_all_three_gates_agree_on_what_a_fence_is(self):
        self.assertEqual(collab.FENCE.pattern, self.guard.FENCE.pattern)
        self.assertEqual(collab.FENCE.pattern, self.speed.FENCE.pattern)

    def test_the_claim_line_anchors_the_way_the_waiver_does(self):
        bullet = r"^(?:[-*+][ \t]+)"
        self.assertTrue(self.guard.WAIVER.pattern.startswith(bullet))
        self.assertTrue(self.speed.ACKNOWLEDGEMENT.pattern.startswith(bullet))
        self.assertTrue(collab.CLAIM_LINE.pattern.startswith(bullet))

    def test_the_claim_line_matches_under_the_same_flags(self):
        self.assertEqual(collab.CLAIM_LINE.flags, self.guard.WAIVER.flags)

    def test_every_anchored_marker_refuses_four_space_indentation(self):
        """Four leading spaces is a Markdown code block in all three."""
        self.assertIsNone(self.guard.waiver_reason("    overwrite-guard: allow why"))
        self.assertIsNone(self.speed.acknowledged("    paired-cost: allow why"))
        self.assertEqual(collab.parse_claims("    - Machine ID: `sneaky`"), {})


class TheLadderKeeperIsInstalledSomewhereItSurvives(unittest.TestCase):
    """Two ways the keeper for the live Civ 6 ladder stopped being a keeper.

    Both were live on 2026-08-28 and neither is visible from the process table:
    the job was loaded and green the whole time.
    """

    def test_a_state_directory_is_not_somewhere_a_service_may_live(self):
        home = Path.home()
        self.assertTrue(collab.ephemeral_service_source(
            home / ".civvis-gene-batch-joined-20260828/repo/tools/ops/ladder_watchdog.py"))
        self.assertTrue(collab.ephemeral_service_source(
            home / ".civvis-gene-batch/sources/abc/tools/ops/ladder_watchdog.py"))
        self.assertFalse(collab.ephemeral_service_source(
            home / "CIVVIS/tools/ops/ladder_watchdog.py"))
        self.assertFalse(collab.ephemeral_service_source(
            home / "civvis-main/tools/ops/ladder_watchdog.py"))

    def test_nor_is_a_temporary_folder(self):
        # Services were found naming clones in a temporary folder twice.
        with mock.patch.object(collab.Path, "home", staticmethod(lambda: Path("/Users/civvis"))):
            for root in (tempfile.gettempdir(), "/private/tmp", "/tmp"):
                self.assertTrue(collab.ephemeral_service_source(Path(root) / "scratch/CIVVIS/tools/ops/memguard.py"), root)
            self.assertFalse(collab.ephemeral_service_source(Path("/Users/civvis/tmp/CIVVIS/tools/ops/memguard.py")))

    def test_a_scratch_clone_leaves_a_durable_memory_guard_alone(self):
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp).resolve()
            path = home / "Library" / "LaunchAgents" / f"{collab.MEMGUARD_LABEL}.plist"
            path.parent.mkdir(parents=True)
            scratch = home / ".civvis-gene-batch" / "repo"
            for tree in (home / "CIVVIS", scratch):
                (tree / "tools" / "ops").mkdir(parents=True)
                (tree / "tools" / "ops" / "memguard.py").write_text("#\n", encoding="utf-8")
            path.write_bytes(collab.macos_memguard_plist(home / "CIVVIS" / "tools" / "ops" / "memguard.py"))
            before = path.read_bytes()
            with mock.patch.object(collab.Path, "home", staticmethod(lambda: home)), \
                    mock.patch.object(collab, "main_worktree", return_value=scratch), \
                    mock.patch.object(collab.sys, "platform", "darwin"), \
                    mock.patch.object(collab, "run") as launchd:
                self.assertEqual(collab.install_memory_guard(scratch), path)
            self.assertEqual(path.read_bytes(), before)
            launchd.assert_not_called()

    def test_a_durable_keeper_is_recognised_and_an_ephemeral_one_is_not(self):
        with tempfile.TemporaryDirectory() as tmp:
            durable = Path(tmp) / "durable.plist"
            durable.write_bytes(collab.macos_ladder_watchdog_plist(
                Path.home() / "CIVVIS/tools/ops/ladder_watchdog.py"))
            self.assertTrue(collab.installed_keeper_is_durable(durable))

            ephemeral = Path(tmp) / "ephemeral.plist"
            ephemeral.write_bytes(collab.macos_ladder_watchdog_plist(
                Path.home()
                / ".civvis-gene-batch-joined-20260828/repo/tools/ops/ladder_watchdog.py"))
            self.assertFalse(collab.installed_keeper_is_durable(ephemeral))

            self.assertFalse(collab.installed_keeper_is_durable(
                Path(tmp) / "absent.plist"))

    def test_the_keeper_hands_the_operators_own_wrapper_to_the_restart(self):
        """Without `--supervisor` a recovery restarts the STOCK launcher.

        That is how the configured chain — difficulty, victory lane, mirror
        bounds, attempts per cycle — was replaced by the tree's defaults on
        2026-08-19 and stayed replaced.
        """
        watchdog = Path.home() / "CIVVIS/tools/ops/ladder_watchdog.py"
        wrapper = Path.home() / "civvis-verification-launch.command"
        arguments = plistlib.loads(
            collab.macos_ladder_watchdog_plist(watchdog, wrapper)
        )["ProgramArguments"]
        self.assertEqual(arguments[-2:], ["--supervisor", str(wrapper)])
        self.assertIn("--stale-hours", arguments)

        without = plistlib.loads(
            collab.macos_ladder_watchdog_plist(watchdog))["ProgramArguments"]
        self.assertNotIn("--supervisor", without)

    def test_an_ephemeral_bootstrap_leaves_a_durable_keeper_alone(self):
        """It may install one where none exists; it may not replace a good one."""
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            agents = home / "Library" / "LaunchAgents"
            agents.mkdir(parents=True)
            path = agents / f"{collab.LADDER_WATCHDOG_LABEL}.plist"
            durable = home / "CIVVIS" / "tools" / "ops" / "ladder_watchdog.py"
            durable.parent.mkdir(parents=True)
            durable.write_text("#\n")
            path.write_bytes(collab.macos_ladder_watchdog_plist(durable))
            before = path.read_bytes()

            scratch = (home / ".civvis-gene-batch-joined-20260828" / "repo"
                       / "tools" / "ops")
            scratch.mkdir(parents=True)
            watchdog = scratch / "ladder_watchdog.py"
            watchdog.write_text("#\n")
            supervisor = scratch / "civvis-game-supervisor.sh"
            supervisor.write_text("#\n")
            (home / "civvis-civ6-runs").mkdir()

            with mock.patch.object(collab.Path, "home", staticmethod(lambda: home)), \
                    mock.patch.object(collab, "repo_root",
                                      lambda repo: Path(repo)), \
                    mock.patch.object(collab, "retire_ladder_keepalive_job",
                                      lambda: None), \
                    mock.patch.object(collab.sys, "platform", "darwin"):
                written = collab.install_ladder_supervisor(
                    home / ".civvis-gene-batch-joined-20260828" / "repo")

            self.assertEqual(written, [path])
            self.assertEqual(path.read_bytes(), before,
                             "an ephemeral bootstrap overwrote the live keeper")


def service_clone(base, *scripts):
    """A real local fetch with only the service sources under test."""
    seed, clone = base / "seed", base / "clone"
    subprocess.run(["git", "init", "-q", "-b", "main", str(seed)], check=True)
    for name in scripts:
        script = seed / "tools" / name
        script.parent.mkdir(parents=True, exist_ok=True)
        script.write_text("#!/usr/bin/env python3\n", encoding="utf-8")
    (seed / "tools" / "civvis_collab.py").write_text(f"# {collab.FRESHNESS_MARKER}\n", encoding="utf-8")
    subprocess.run(["git", "-C", str(seed), "add", "tools"], check=True)
    subprocess.run(["git", "-C", str(seed), "-c", "user.name=Test", "-c", "user.email=t@example.invalid",
                    "commit", "-q", "-m", "init"], check=True)
    subprocess.run(["git", "clone", "-q", str(seed), str(clone)], check=True)
    return clone


class LedgerPublishServiceTests(unittest.TestCase):
    """Every Civ VI seat gets a periodic catch-up publisher across platforms."""

    def test_macos_plist_carries_marker_interval_and_durable_main_target(self):
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            (home / "civvis-civ6-runs").mkdir()
            main_repo = home / "CIVVIS"
            ladder = main_repo / "tools" / "civ6_ladder.py"
            ladder.parent.mkdir(parents=True)
            ladder.write_text("#\n", encoding="utf-8")
            with mock.patch.object(collab.Path, "home", staticmethod(lambda: home)), \
                    mock.patch.object(collab, "main_worktree", return_value=main_repo), \
                    mock.patch.object(collab, "repo_root", return_value=home / "task-wt"), \
                    mock.patch.object(collab.sys, "platform", "darwin"), \
                    mock.patch.object(collab, "managed_job_is_loaded", return_value=False), \
                    mock.patch.object(collab, "load_managed_job") as load_job:
                installed = collab.install_ledger_publish_service(home / "task-wt")
            plist_path = home / "Library" / "LaunchAgents" / f"{collab.LEDGER_PUBLISH_LABEL}.plist"
            self.assertEqual(installed, [plist_path])
            load_job.assert_called_once_with(collab.LEDGER_PUBLISH_LABEL, plist_path)
            raw = plist_path.read_bytes()
            self.assertIn(collab.FRESHNESS_MARKER.encode("utf-8"), raw)
            payload = plistlib.loads(raw)
            self.assertEqual(payload["Label"], collab.LEDGER_PUBLISH_LABEL)
            self.assertEqual(payload["StartInterval"], collab.LEDGER_PUBLISH_INTERVAL_SECONDS)
            self.assertTrue(payload["RunAtLoad"])
            self.assertEqual(payload["EnvironmentVariables"]["GIT_TERMINAL_PROMPT"], "0")
            self.assertIn("/opt/homebrew/bin", payload["EnvironmentVariables"]["PATH"])
            self.assertEqual(
                payload["ProgramArguments"],
                [
                    sys.executable,
                    str(ladder),
                    "publish-pending",
                    "--all-lanes",
                    "--limit",
                    str(collab.LEDGER_PUBLISH_LIMIT),
                ],
            )
            # An ephemeral tree never overwrites an existing durable publisher.
            ephemeral = home / ".civvis-batch" / "repo"
            (ephemeral / "tools").mkdir(parents=True)
            (ephemeral / "tools" / "civ6_ladder.py").write_text("#\n", encoding="utf-8")
            with mock.patch.object(collab.Path, "home", staticmethod(lambda: home)), \
                    mock.patch.object(collab, "main_worktree", return_value=ephemeral), \
                    mock.patch.object(collab, "repo_root", return_value=ephemeral), \
                    mock.patch.object(collab.sys, "platform", "darwin"), \
                    mock.patch.object(collab, "load_managed_job") as load_ephemeral:
                kept = collab.install_ledger_publish_service(ephemeral)
            self.assertEqual(kept, [plist_path])
            self.assertEqual(plist_path.read_bytes(), raw)
            load_ephemeral.assert_not_called()

    def test_windows_and_linux_installers_render_managed_schedules(self):
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            (home / "civvis-civ6-runs").mkdir()
            repo = home / "CIVVIS"
            ladder = repo / "tools" / "civ6_ladder.py"
            ladder.parent.mkdir(parents=True)
            ladder.write_text("#\n", encoding="utf-8")
            (repo / ".git").mkdir()

            # Windows: hidden VBScript launcher + schtasks every 15 min.
            win_calls = []

            def fake_win_run(args, **kwargs):
                win_calls.append(args)
                rc = 1 if args[:2] == ("schtasks", "/Query") else 0
                return subprocess.CompletedProcess(args, rc, "", "")

            # On Python 3.9 Path() consults os.name at each call. Exercise
            # Windows scheduling while keeping the test's real host paths.
            with mock.patch.object(collab, "Path", type(home)), \
                    mock.patch.object(collab.Path, "home", staticmethod(lambda: home)), \
                    mock.patch.object(collab, "main_worktree", return_value=repo), \
                    mock.patch.object(collab, "repo_root", return_value=repo), \
                    mock.patch.object(collab, "common_git_dir", return_value=repo / ".git"), \
                    mock.patch.object(collab.sys, "platform", "win32"), \
                    mock.patch.object(collab.os, "name", "nt"), \
                    mock.patch.object(collab.shutil, "which", return_value="C:\\Windows\\wscript.exe"), \
                    mock.patch.object(collab, "run", side_effect=fake_win_run):
                win_paths = collab.install_ledger_publish_service(repo)
            self.assertEqual(len(win_paths), 1)
            vbs = win_paths[0].read_bytes().decode("utf-16")
            self.assertIn(collab.FRESHNESS_MARKER, vbs)
            self.assertIn("publish-pending", vbs)
            self.assertIn("--all-lanes", vbs)
            self.assertTrue(any(
                args[:2] == ("schtasks", "/Create")
                and collab.WINDOWS_LEDGER_PUBLISH_TASK in args
                for args in win_calls
            ))

            # Linux: systemd user service + timer.
            linux_calls = []

            def fake_linux_run(args, **kwargs):
                linux_calls.append(args)
                rc = 1 if "is-enabled" in args else 0
                return subprocess.CompletedProcess(args, rc, "", "")

            with mock.patch.object(collab.Path, "home", staticmethod(lambda: home)), \
                    mock.patch.object(collab, "main_worktree", return_value=repo), \
                    mock.patch.object(collab, "repo_root", return_value=repo), \
                    mock.patch.object(collab.sys, "platform", "linux"), \
                    mock.patch.object(collab.os, "name", "posix"), \
                    mock.patch.object(collab.shutil, "which", return_value="/usr/bin/systemctl"), \
                    mock.patch.object(collab, "run", side_effect=fake_linux_run):
                linux_paths = collab.install_ledger_publish_service(repo)
            self.assertEqual(len(linux_paths), 2)
            svc_text = linux_paths[0].read_text(encoding="utf-8")
            tmr_text = linux_paths[1].read_text(encoding="utf-8")
            self.assertIn(collab.FRESHNESS_MARKER, svc_text)
            self.assertIn("publish-pending", svc_text)
            self.assertIn("GIT_TERMINAL_PROMPT=0", svc_text)
            self.assertIn(f"OnUnitActiveSec={collab.LEDGER_PUBLISH_INTERVAL_SECONDS}", tmr_text)
            self.assertTrue(any("enable" in args and "--now" in args for args in linux_calls))

    def test_non_civ6_host_does_not_install_ledger_publisher(self):
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            with mock.patch.object(collab.Path, "home", staticmethod(lambda: home)):
                self.assertEqual(collab.install_ledger_publish_service(home), [])

    def test_scheduled_refresh_heals_ledger_publish_service_on_civ6_hosts(self):
        with tempfile.TemporaryDirectory() as tmp:
            clone = service_clone(Path(tmp), "civ6_ladder.py")
            with mock.patch.object(collab.shutil, "disk_usage",
                                   return_value=mock.Mock(free=collab.SYNC_RESERVE_BYTES)), \
                    mock.patch.object(collab, "disabled_services", return_value=frozenset()) as disabled, \
                    mock.patch.object(collab, "install_ledger_publish_service") as install_lp, \
                    mock.patch.object(collab, "install_push_guard"):
                collab.refresh_repository(clone, scheduled=False)
                install_lp.assert_not_called()
                collab.refresh_repository(clone, scheduled=True)
                install_lp.assert_called_once()
                disabled.return_value = frozenset({collab.LEDGER_PUBLISH_LABEL})
                collab.refresh_repository(clone, scheduled=True)
                install_lp.assert_called_once()



class FleetDiskHygieneTests(unittest.TestCase):
    """Tracked cache-prune service, post-ship target cleanup, low-disk notice, and Git maintenance."""

    def test_install_cache_prune_service_writes_managed_plist_and_retires_legacy(self):
        with tempfile.TemporaryDirectory() as tmp:
            home = Path(tmp)
            repo = home / "main"
            pruner = repo / "tools" / "ops" / "civvis_cache_prune.py"
            pruner.parent.mkdir(parents=True)
            pruner.write_text("#!/usr/bin/env python3\n", encoding="utf-8")
            agents = home / "Library" / "LaunchAgents"
            agents.mkdir(parents=True)
            legacy = agents / "com.hostlocal.civvis-cache-prune.plist"
            legacy.write_text(
                "<plist><dict><key>Label</key><string>com.hostlocal.civvis-cache-prune</string>"
                "<string>/usr/local/bin/civvis_cache_prune.py</string></dict></plist>",
                encoding="utf-8",
            )
            unrelated = agents / "com.hostlocal.other.plist"
            unrelated.write_text("<plist><dict><key>Label</key><string>other</string></dict></plist>", encoding="utf-8")

            calls = []

            def fake_run(args, **kwargs):
                calls.append(tuple(args))
                if args[:2] == ("launchctl", "print"):
                    return subprocess.CompletedProcess(args, 1, "", "")
                return subprocess.CompletedProcess(args, 0, "", "")

            with mock.patch.object(collab.Path, "home", staticmethod(lambda: home)), \
                    mock.patch.object(collab, "main_worktree", return_value=repo), \
                    mock.patch.object(collab, "repo_root", return_value=repo), \
                    mock.patch.object(collab.sys, "platform", "darwin"), \
                    mock.patch.object(collab, "run", side_effect=fake_run), \
                    mock.patch.object(collab, "load_managed_job") as load_job:
                installed = collab.install_cache_prune_service(repo)
            self.assertEqual(installed, agents / f"{collab.CACHE_PRUNE_LABEL}.plist")
            self.assertTrue(installed.is_file())
            text = installed.read_text(encoding="utf-8")
            self.assertIn(collab.FRESHNESS_MARKER, text)
            self.assertIn(str(pruner), text)
            self.assertFalse(legacy.exists())
            self.assertTrue(unrelated.is_file())
            self.assertTrue(any("bootout" in c and "com.hostlocal.civvis-cache-prune" in c[-1] for c in calls))
            load_job.assert_called_once_with(collab.CACHE_PRUNE_LABEL, installed)

            # Non-darwin returns None.
            with mock.patch.object(collab.sys, "platform", "linux"):
                self.assertIsNone(collab.install_cache_prune_service(repo))

    def test_prune_merged_worktree_target_only_touches_clean_idle_linked_task_worktree(self):
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp).resolve()
            primary = base / "primary"
            main_wt = base / "main-wt"
            task_wt = base / "task-wt"
            primary.mkdir()
            subprocess.run(["git", "init", "-q", "-b", "main", str(primary)], check=True)
            subprocess.run(["git", "-C", str(primary), "config", "user.name", "Test"], check=True)
            subprocess.run(["git", "-C", str(primary), "config", "user.email", "t@example.invalid"], check=True)
            (primary / ".gitignore").write_text("/target\n", encoding="utf-8")
            (primary / "Cargo.toml").write_text("[package]\n", encoding="utf-8")
            subprocess.run(["git", "-C", str(primary), "add", "."], check=True)
            subprocess.run(["git", "-C", str(primary), "commit", "-qm", "init"], check=True)
            subprocess.run(["git", "-C", str(primary), "checkout", "--detach", "-q"], check=True)
            subprocess.run(["git", "-C", str(primary), "worktree", "add", "-q", str(main_wt), "main"], check=True)
            subprocess.run(["git", "-C", str(primary), "worktree", "add", "-q", "-b", "agent/m/a/t-20261222T000000Z-aaaa", str(task_wt)], check=True)

            for wt in (primary, main_wt, task_wt):
                (wt / "target" / "debug").mkdir(parents=True)
                (wt / "target" / "debug" / "bin").write_bytes(b"x")

            with mock.patch.object(collab, "_target_in_use", return_value=False):
                # Primary clone and main worktree are never pruned.
                self.assertFalse(collab.prune_merged_worktree_target(primary))
                self.assertFalse(collab.prune_merged_worktree_target(main_wt))
                self.assertTrue((primary / "target").is_dir())
                self.assertTrue((main_wt / "target").is_dir())

                # Dirty task worktree is preserved.
                (task_wt / "Cargo.toml").write_text("dirty\n", encoding="utf-8")
                self.assertFalse(collab.prune_merged_worktree_target(task_wt))
                self.assertTrue((task_wt / "target").is_dir())
                subprocess.run(["git", "-C", str(task_wt), "checkout", "--", "Cargo.toml"], check=True)

            # In-use target is preserved.
            with mock.patch.object(collab, "_target_in_use", return_value=True):
                self.assertFalse(collab.prune_merged_worktree_target(task_wt))
                self.assertTrue((task_wt / "target").is_dir())

            # Clean, idle linked task worktree drops target/ while keeping the worktree dir.
            with mock.patch.object(collab, "_target_in_use", return_value=False):
                self.assertTrue(collab.prune_merged_worktree_target(task_wt))
            self.assertFalse((task_wt / "target").exists())
            self.assertTrue(task_wt.is_dir())

    def test_disk_low_space_notice_fires_only_under_threshold(self):
        with mock.patch.object(collab.shutil, "disk_usage", return_value=mock.Mock(free=80 * 1024 ** 3)):
            self.assertEqual(collab.disk_low_space(Path(".")), [])
        with mock.patch.object(collab.shutil, "disk_usage", return_value=mock.Mock(free=20 * 1024 ** 3)):
            lines = collab.disk_low_space(Path("."))
            self.assertEqual(len(lines), 1)
            self.assertIn("20.0 GiB free", lines[0])
            self.assertIn("civvis_cache_prune.py", lines[0])
        with mock.patch.object(collab.shutil, "disk_usage", side_effect=OSError("statvfs")):
            self.assertEqual(collab.disk_low_space(Path(".")), [])

    def test_maintain_repository_guards_thresholds_cooldown_headroom_and_compacts(self):
        with tempfile.TemporaryDirectory() as tmp:
            repo = Path(tmp) / "repo"
            repo.mkdir()
            subprocess.run(["git", "init", "-q", "-b", "main", str(repo)], check=True)
            subprocess.run(["git", "-C", str(repo), "config", "user.name", "Test"], check=True)
            subprocess.run(["git", "-C", str(repo), "config", "user.email", "t@example.invalid"], check=True)
            (repo / "a.txt").write_text("hello\n", encoding="utf-8")
            subprocess.run(["git", "-C", str(repo), "add", "."], check=True)
            subprocess.run(["git", "-C", str(repo), "commit", "-qm", "init"], check=True)

            # Below thresholds -> skipped
            res = collab.maintain_repository(repo, force=False, dry_run=False)
            self.assertFalse(res["ran"])
            self.assertIn("below maintenance thresholds", res["skipped"])

            # Over threshold but insufficient free disk -> skipped
            high_stats = {"packs": 600, "loose": 50, "size_pack_bytes": 40 * 1024 ** 3, "size_loose_bytes": 0}
            with mock.patch.object(collab, "git_object_stats", return_value=high_stats), \
                    mock.patch.object(collab.shutil, "disk_usage", return_value=mock.Mock(free=20 * 1024 ** 3)):
                low_res = collab.maintain_repository(repo, force=False, dry_run=False)
            self.assertFalse(low_res["ran"])
            self.assertIn("insufficient free disk space", low_res["skipped"])

            # Forced dry-run -> does not run git repack
            dry = collab.maintain_repository(repo, force=True, dry_run=True)
            self.assertFalse(dry["ran"])
            self.assertTrue(dry["dry_run"])

            # Forced live run -> compacts loose objects into a pack and writes maintenance.json
            done = collab.maintain_repository(repo, force=True, dry_run=False)
            self.assertTrue(done["ran"])
            self.assertEqual(done["after"]["loose"], 0)
            self.assertGreaterEqual(done["after"]["packs"], 1)
            self.assertTrue(collab.maintenance_state_path(repo).is_file())

            # Within cooldown window -> skipped even when over threshold
            with mock.patch.object(collab, "git_object_stats", return_value=high_stats), \
                    mock.patch.object(collab.shutil, "disk_usage", return_value=mock.Mock(free=200 * 1024 ** 3)):
                cooled = collab.maintain_repository(repo, force=False, dry_run=False)
            self.assertFalse(cooled["ran"])
            self.assertIn("cooldown window", cooled["skipped"])

    def test_maintenance_takes_one_thread_beside_a_game(self):
        for playing, threads in ((True, 1), (False, 4)):
            with self.subTest(playing=playing), tempfile.TemporaryDirectory() as tmp:
                repo = Path(tmp) / "repo"
                subprocess.run(["git", "init", "-q", "-b", "main", str(repo)], check=True)
                with mock.patch.object(collab, "civ6_is_running", return_value=playing), \
                        mock.patch.object(collab, "run", wraps=collab.run) as ran:
                    self.assertTrue(collab.maintain_repository(repo, force=True)["ran"])
                repack = [call.args[0] for call in ran.call_args_list if "repack" in call.args[0]]
                self.assertEqual(len(repack), 1)
                self.assertIn(f"pack.threads={threads}", repack[0])

    def test_maintenance_keeps_a_commit_that_lost_its_branch_for_two_weeks(self):
        for days, kept in ((0, True), (15, False)):
            with self.subTest(days=days), tempfile.TemporaryDirectory() as tmp:
                repo = Path(tmp) / "repo"
                subprocess.run(["git", "init", "-q", "-b", "main", str(repo)], check=True)

                def git(*args):
                    return subprocess.run(
                        ["git", "-C", str(repo), "-c", "user.name=Test", "-c", "user.email=t@example.invalid",
                         "-c", "core.logAllRefUpdates=false", *args], capture_output=True, text=True)

                git("commit", "-q", "--allow-empty", "-m", "init")
                git("checkout", "-q", "-b", "task")
                git("commit", "-q", "--allow-empty", "-m", "work")
                lost = git("rev-parse", "HEAD").stdout.strip()
                git("repack", "-a", "-d", "-q")
                git("checkout", "-q", "main")
                git("branch", "-D", "task")
                then = time.time() - days * 24 * 3600
                for path in (repo / ".git" / "objects" / "pack").iterdir():
                    os.utime(path, (then, then))
                self.assertTrue(collab.maintain_repository(repo, force=True)["ran"])
                self.assertEqual(git("cat-file", "-t", lost).stdout.strip(), "commit" if kept else "")

    def test_scheduled_refresh_heals_the_cache_pruner_and_the_memory_guard_on_macos(self):
        with tempfile.TemporaryDirectory() as tmp:
            clone = service_clone(Path(tmp), "ops/civvis_cache_prune.py", "ops/memguard.py")
            with mock.patch.object(collab.sys, "platform", "darwin"), \
                    mock.patch.object(collab.shutil, "disk_usage",
                                      return_value=mock.Mock(free=collab.SYNC_RESERVE_BYTES)), \
                    mock.patch.object(collab, "disabled_services", return_value=frozenset()) as disabled, \
                    mock.patch.object(collab, "install_cache_prune_service") as install_cp, \
                    mock.patch.object(collab, "install_memory_guard") as install_guard, \
                    mock.patch.object(collab, "install_push_guard"):
                collab.refresh_repository(clone, scheduled=False)
                install_cp.assert_not_called()
                install_guard.assert_not_called()
                collab.refresh_repository(clone, scheduled=True)
                install_cp.assert_called_once()
                install_guard.assert_called_once()
                # One switched off by hand stays off.
                disabled.return_value = frozenset({collab.CACHE_PRUNE_LABEL, collab.MEMGUARD_LABEL})
                collab.refresh_repository(clone, scheduled=True)
                install_cp.assert_called_once()
                install_guard.assert_called_once()



class AuditTests(unittest.TestCase):
    """`audit`: every check adds to one report, and none silences the others."""

    TASK = "agent/mbp-m5-max-128/claude-x/{}-20261224T215112Z-715b"
    BODY = (
        "## Ownership claim\n\n- Machine ID: `mbp-m5-max-128`\n"
        "- Agent/session ID: `claude-x`\n- Task: a task\n"
        "- Claimed paths: `{path}`\n- Coordinated with: none\n"
        "- Related issue/request: a request\n"
    )
    PROTECTION = {
        "required_status_checks": {"contexts": ["cargo-test", "collaboration-policy"]},
        "required_conversation_resolution": {"enabled": True},
    }

    def setUp(self):
        """A repository and a computer with nothing wrong."""
        self.repo = {"delete_branch_on_merge": True, "permissions": {"admin": True}}
        self.protection = (0, self.PROTECTION)
        self.workflows = [{"path": path, "state": "active"}
                          for path in collab.Audit.REQUIRED_WORKFLOWS]
        self.prs = {7: self.pr("seven", "src/seven.rs"), 8: self.pr("eight", "src/eight.rs")}
        self.compare = {7: {"status": "ahead"}, 8: {"status": "identical"}}
        self.heads = {"main": "m", "ledger": "l", **{pr["headRefName"]: "h" for pr in self.prs.values()}}
        self.worktrees = [{"worktree": "/gone/main", "branch": "refs/heads/main"}]
        self.synced = {"worktrees": [{"branch": "main", "behind": 0}]}
        self.programs = {"gh"}
        self.status = ""
        home = tempfile.TemporaryDirectory()
        self.addCleanup(home.cleanup)
        self.home = Path(home.name)

    def pr(self, task, path):
        return {"headRefName": self.TASK.format(task), "headRefOid": f"head-{task}", "isDraft": True,
                "body": self.BODY.format(path=path), "files": [{"path": path}], "commits": []}

    def ask_github(self, args, *, cwd=None):
        if args[:2] == ("pr", "view"):
            return {"number": int(args[2]), **self.prs[int(args[2])]}
        if args[0] == "workflow":
            # As `gh` does: 50 rows unless it is asked for more.
            limit = int(args[args.index("--limit") + 1]) if "--limit" in args else 50
            return self.workflows[:limit]
        for number, pr in self.prs.items():
            if args[1].endswith(f"compare/m...{pr['headRefOid']}"):
                if isinstance(self.compare[number], Exception):
                    raise self.compare[number]
                return self.compare[number]
        return self.repo

    def audit(self, *, platform="darwin", errors=None):
        errors = errors or {}
        with patch.multiple(
            collab,
            gh_json=self.ask_github,
            gh_api_optional=lambda path: (0, []) if path.endswith("rulesets") else self.protection,
            remote_heads=lambda root: self.heads,
            existing_pr_claims=lambda root: [
                {"number": number, "headRefName": pr["headRefName"]} for number, pr in self.prs.items()],
            gh_pr_file_ranges=lambda number, cwd=None: {
                row["path"]: [(1, 9)] for row in self.prs[number]["files"]},
            git=lambda *args, **kwargs: self.status,
            parse_worktrees=lambda text: self.worktrees,
            push_guard_error=lambda root: errors.get("guard"),
            freshness_service_error=lambda root: errors.get("service"),
            freshness_state_error=lambda root, main: errors.get("state"),
            read_freshness_state=lambda root: self.synced,
        ), patch.object(collab.shutil, "which", lambda name: name if name in self.programs else None), \
                patch.object(collab.sys, "platform", platform), \
                patch.object(Path, "home", return_value=self.home):
            return collab.audit_repo(Path("/repo"))

    def test_nothing_wrong_is_said_check_by_check(self):
        found = self.audit()
        self.assertEqual((found["errors"], found["warnings"]), ([], []))
        self.assertEqual(found["ok"], [
            "squash is the only enabled merge method",
            "merged branches are deleted automatically",
            "GitHub protects main",
            "main requires cargo-test and collaboration-policy checks",
            "test and collaboration-policy workflows are active",
            "all 2 open PR claim(s) satisfy policy",
            "inspected 1 local worktree registration(s)",
            "shared local pre-push guard is installed and current",
            "automatic Git main synchronization service is installed and enabled",
            "this computer synchronized its management checkout to GitHub main recently",
            "no unmanaged mutating CIVVIS launch agent is installed",
        ])

    def test_a_pr_github_will_not_compare_does_not_silence_the_rest(self):
        """It once raised out of the loop, and `audit` printed nothing at all."""
        self.prs[7]["isDraft"] = self.prs[8]["isDraft"] = False
        self.compare = {7: collab.CommandError("gh failed (404): not found"), 8: {"status": "behind"}}
        self.heads["feature/x"] = "h"
        found = self.audit()
        self.assertEqual(len(found["warnings"]), 2)
        self.assertRegex(found["warnings"][0], r"^PR #7: could not compare .*404.*freshness unverified$")
        self.assertRegex(found["warnings"][1], r"^PR #8: behind current main")
        self.assertIn("nonconforming remote development branch: feature/x", found["errors"])
        self.assertIn("inspected 1 local worktree registration(s)", found["ok"])

    def test_two_prs_on_the_same_lines_are_told_of_each_other(self):
        self.prs[8] = self.pr("eight", "src/seven.rs")
        for number in self.prs:
            self.prs[number]["isDraft"] = False
        found = self.audit()
        collisions = [line.split(" on the same lines")[0] for line in found["errors"] if "collide" in line]
        self.assertEqual(collisions, ["PR #7: edits collide with PR #8", "PR #8: edits collide with PR #7"])
        self.assertFalse([line for line in found["ok"] if "satisfy policy" in line])

    def test_no_open_pr_is_not_praised_for_its_claims(self):
        self.prs, self.heads = {}, {"main": "m"}
        found = self.audit()
        self.assertEqual(found["errors"], [])
        self.assertFalse([line for line in found["ok"] if "satisfy policy" in line])

    def test_only_main_must_be_clean(self):
        self.status = " M src/lib.rs"
        task = self.TASK.format("seven")
        self.worktrees = [{"worktree": str(self.home), "branch": f"refs/heads/{branch}"}
                          for branch in ("main", task, "legacy")]
        found = self.audit()
        self.assertEqual(found["errors"], [f"main worktree is dirty: {self.home}"])
        self.assertEqual(found["warnings"], [
            f"legacy/nonconforming dirty worktree branch legacy: {self.home}"])

    def test_a_synchronization_that_failed_says_nothing_of_the_worktrees(self):
        """Its last report is old, so the distances in it are too."""
        self.synced = {"worktrees": [{"branch": "main", "behind": 3, "path": "/repo"}]}
        self.assertEqual(self.audit(errors={"state": "last synchronized 9 hours ago"})["errors"],
                         ["last synchronized 9 hours ago"])

    def test_a_workflow_far_down_the_list_is_still_found(self):
        """GitHub keeps listing old experiments, and `tests.yml` sorts after them."""
        self.workflows = [{"path": f".github/workflows/exp-{n}.yml", "state": "active"}
                          for n in range(300)] + self.workflows
        self.assertEqual(self.audit()["errors"], [])

    def test_what_github_must_enforce(self):
        self.repo = {"allow_rebase_merge": True}
        self.workflows = self.workflows[:1]
        self.protection = (0, {
            "required_status_checks": {"contexts": ["cargo-test"], "strict": True},
            "enforce_admins": {"enabled": True},
            "allow_force_pushes": {"enabled": True}, "allow_deletions": {"enabled": True}})
        missing, = collab.Audit.REQUIRED_WORKFLOWS - {self.workflows[0]["path"]}
        found = self.audit()
        self.assertEqual(found["errors"], [
            "repository permits non-squash merge methods",
            "merged branches are not deleted automatically",
            "main does not require both cargo-test and collaboration-policy",
            "main does not require conversation resolution",
            "main permits force pushes",
            "main permits deletion",
            f"required workflows are not active: {missing}",
        ])
        self.assertEqual([line.split(";")[0] for line in found["warnings"]], [
            "main requires up-to-date PR heads", "main holds admins to the required checks"])

    def test_protection_only_an_owner_can_see_is_unknown_to_anyone_else(self):
        self.protection = (1, None)
        self.assertIn("no active GitHub ruleset or branch protection protects main", self.audit()["errors"])
        self.repo["permissions"] = {"admin": False}
        found = self.audit()
        self.assertEqual(found["errors"], [])
        self.assertIn("rerun the audit with owner credentials", found["warnings"][0])

    def test_every_task_branch_needs_an_open_pr(self):
        orphan = self.TASK.format("orphan")
        self.heads.update({orphan: "h", "feature/x": "h"})
        self.assertEqual(self.audit()["errors"], [
            f"remote task branch has no open PR claim: {orphan}",
            "nonconforming remote development branch: feature/x"])

    def test_this_computer_is_checked_without_the_github_cli(self):
        self.programs = {"systemctl"}
        self.worktrees = [{"worktree": "/gone", "prunable": "gone"},
                          {"worktree": "/old", "branch": "refs/heads/legacy"}]
        self.synced = {"worktrees": [{"branch": "main", "behind": 3, "path": "/repo"},
                                     {"behind": 2, "path": "/other"}]}
        with patch.object(collab, "run", return_value=subprocess.CompletedProcess((), 0)):
            found = self.audit(platform="linux", errors={"guard": "the push guard is missing"})
        self.assertEqual(found["errors"], [
            "GitHub CLI is unavailable; remote enforcement cannot be audited",
            "the push guard is missing",
            "local worktree main is 3 commit(s) behind main: /repo",
            "unmanaged mutating CIVVIS systemd timer remains enabled"])
        self.assertEqual(found["warnings"], [
            "prunable worktree registration: /gone",
            "legacy/nonconforming clean worktree branch legacy: /old",
            "local worktree detached is 2 commit(s) behind main: /other"])

    def test_an_old_synchronization_job_is_still_an_error(self):
        agents = self.home / "Library" / "LaunchAgents"
        agents.mkdir(parents=True)
        (agents / "com.civvis.autosync.plist").write_text("")
        self.assertEqual(self.audit()["errors"], [
            f"unmanaged mutating CIVVIS launch agents remain installed: {agents / 'com.civvis.autosync.plist'}"])


class ADocumentShipRebuildsIsNobodysToAgreeOn(unittest.TestCase):
    """Two pull requests that change the same lines of a generated document
    have nothing to agree on: `ship` rebuilds it from the merged sources for
    whichever merges second (`settle_merge_conflict`). On 2026-12-26 one ship
    of a new rule was refused until it had left a note on four pull requests,
    each saying there was nothing to do by hand."""

    branch = "agent/render-win-02/codex-47/government-cleanup-20260723T210500Z-a31f"
    TABLE = "docs/GENE_RANKING_EVIDENCE.md"

    def judged(self, mine, theirs, *, draft=False):
        advisories = []
        errors = collab.validate_pr(
            pr(self.branch, body(paths=", ".join(f"`{path}`" for path in mine)), draft=draft),
            files=list(mine),
            commit_subjects=[],
            other_files={5: set(theirs)},
            advisories=advisories,
        )
        return errors, advisories

    def test_two_new_rules_ship_without_a_note(self):
        errors, advisories = self.judged([self.TABLE], [self.TABLE])
        self.assertEqual(errors, [])
        self.assertTrue(any("PR #5" in note and "rebuilds" in note for note in advisories), advisories)

    def test_every_document_ship_rebuilds_and_no_other_file(self):
        for path in collab.REGENERATED_ON_MERGE:
            with self.subTest(path=path):
                self.assertEqual(self.judged([path], [path])[0], [])
        # What the generators read is a source, a set of names is a decision,
        # and neither is settled without its author.
        for path in ("docs/gene_ledger.json", "src/ai/advanced/genes.rs", *collab.MERGED_AS_NAME_SETS):
            with self.subTest(path=path):
                errors, _ = self.judged([path], [path])
                self.assertTrue(any("collide with PR #5" in error for error in errors), errors)

    def test_a_source_beside_it_is_still_refused_and_named_alone(self):
        errors, _ = self.judged([self.TABLE, "src/ai/advanced/genes.rs"], [self.TABLE, "src/ai/advanced/genes.rs"])
        refusal = [error for error in errors if "collide with PR #5" in error]
        self.assertEqual(len(refusal), 1, errors)
        self.assertIn("src/ai/advanced/genes.rs", refusal[0])
        self.assertNotIn(self.TABLE, refusal[0])

    def test_what_is_dropped_is_what_a_conflict_is_settled_in(self):
        """The list is the one `settle_merge_conflict` regenerates from, so a
        document cannot be let through here and left to its author there."""
        self.assertEqual(
            collab.drop_rebuilt_by_ship([*collab.REGENERATED_ON_MERGE, "src/game.rs"]), ["src/game.rs"])
        self.assertIn(self.TABLE, collab.REGENERATED_ON_MERGE)


if __name__ == "__main__":
    unittest.main()

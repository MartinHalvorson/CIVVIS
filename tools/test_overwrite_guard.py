#!/usr/bin/env python3
"""Prove overwrite_guard's verdicts on a purpose-built history.

The fixture repo re-creates the failure this guard exists for, in miniature:
an old file, a young feature landed on main, and a branch that deletes the
young lines. Committer dates are pinned so the test controls "young" exactly
and never depends on the wall clock.

`WaiverMatchingTests` covers the second failure, the one in the guard itself:
`WAIVER in body` matched the marker as a bare substring, so a pull request that
merely *wrote about* the hatch switched the gate off. Every body in that class
contains the marker, so the old matcher waived every one of them; only three
are decisions. `MergeBaseTests` covers the third: `--base origin/main` used to
mean a two-dot diff, which charges a branch with everything `main` gained after
it was cut. `HowFarBackTheBlameReadsTests` covers the fourth, which cost time
and not a verdict: the blame read every version a file ever had, each a request
to the server in the workflow's clone, to learn that a line was old.
"""

from __future__ import annotations

import contextlib
import io
import os
import pathlib
import re
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import overwrite_guard

NOW = 1_800_000_000
OLD = NOW - 30 * 86400
YOUNG = NOW - 2 * 86400


def run(repo: pathlib.Path, *args: str, date: int | None = None) -> str:
    env = dict(os.environ)
    if date is not None:
        stamp = f"{date} +0000"
        env["GIT_AUTHOR_DATE"] = stamp
        env["GIT_COMMITTER_DATE"] = stamp
    result = subprocess.run(
        ["git", "-C", str(repo), *args], capture_output=True, text=True,
        env=env, check=True,
    )
    return result.stdout.strip()


class OverwriteGuardTests(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory(prefix="civvis-guard-")
        self.repo = pathlib.Path(self.dir.name)
        run(self.repo, "init", "-q", "-b", "main")
        run(self.repo, "config", "user.email", "guard@test")
        run(self.repo, "config", "user.name", "guard")
        (self.repo / "engine.txt").write_text(
            "\n".join(f"engine line {i}" for i in range(40)) + "\n")
        run(self.repo, "add", "engine.txt")
        run(self.repo, "commit", "-q", "-m", "Ancient foundation", date=OLD)
        feature = "\n".join(f"lens panel line {i}" for i in range(30)) + "\n"
        (self.repo / "panel.txt").write_text(feature)
        run(self.repo, "add", "panel.txt")
        run(self.repo, "commit", "-q", "-m", "Add the lens panel (#1109)",
            date=YOUNG)
        self.base = run(self.repo, "rev-parse", "HEAD")
        self.addCleanup(self.dir.cleanup)

    def branch_deleting(self, path: str, keep: int, message: str) -> str:
        run(self.repo, "checkout", "-q", "-b", f"topic-{keep}-{path}", self.base)
        lines = (self.repo / path).read_text().splitlines(keepends=True)
        (self.repo / path).write_text("".join(lines[:keep]))
        run(self.repo, "add", path)
        run(self.repo, "commit", "-q", "-m", message, date=NOW)
        return run(self.repo, "rev-parse", "HEAD")

    def verdict(self, head: str, body: str = "") -> int:
        body_file = self.repo / "body.txt"
        body_file.write_text(body)
        cwd = os.getcwd()
        os.chdir(self.repo)
        try:
            return overwrite_guard.main([
                "--base", self.base, "--head", head,
                "--body-file", str(body_file), "--now", str(NOW),
            ])
        finally:
            os.chdir(cwd)

    def test_the_guard_runs_standalone_from_a_temp_dir(self):
        """`.github/workflows/overwrite-guard.yml` exports main's copy of the
        tool alone into /tmp and runs it there, so it may not import a sibling
        module. #2642 made it import `_common` and every PR in the fleet failed
        the required check. This runs the file exactly the way the workflow
        does: copied by itself into an empty directory."""
        import shutil
        with tempfile.TemporaryDirectory() as tmp:
            copy = pathlib.Path(tmp) / "overwrite_guard.py"
            shutil.copy(pathlib.Path(overwrite_guard.__file__), copy)
            result = subprocess.run(
                [sys.executable, str(copy), "--help"],
                capture_output=True, cwd=tmp, check=False,
            )
        self.assertEqual(
            result.returncode, 0,
            f"the guard cannot run standalone:\n{result.stderr}",
        )

    def test_windows_pipe_preserves_the_verdict(self):
        """ship captures stdout. On Windows its encoding can be cp1252, which
        cannot print the merge-base arrow. A traceback also exits with 1,
        the code ship takes for a real refusal."""
        head = self.branch_deleting("panel.txt", 0, "Redesign the panel")
        body_file = self.repo / "body.txt"
        for body, code, message in (
            ("", 1, "::error title=overwrite-guard::deletes 30 recent lines from #1109"),
            ("Supersedes: #1109", 0, "(acknowledged)"),
        ):
            with self.subTest(body=body):
                body_file.write_text(body, encoding="utf-8")
                result = subprocess.run(
                    [sys.executable, overwrite_guard.__file__, "--base", self.base,
                     "--head", head, "--body-file", str(body_file), "--now", str(NOW)],
                    cwd=self.repo, capture_output=True, encoding="cp1252",
                    env={**os.environ, "PYTHONIOENCODING": "cp1252:strict"},
                )
                self.assertEqual(result.returncode, code, result.stderr)
                self.assertIn(message, result.stdout, result.stderr)

    def test_deleting_young_work_unacknowledged_fails(self):
        head = self.branch_deleting("panel.txt", 0, "Redesign the panel")
        self.assertEqual(self.verdict(head), 1)

    def test_naming_the_victim_pr_passes(self):
        head = self.branch_deleting("panel.txt", 0, "Redesign the panel")
        self.assertEqual(self.verdict(head, "Supersedes: #1109"), 0)

    def test_the_waiver_with_a_reason_passes(self):
        head = self.branch_deleting("panel.txt", 0, "Bulk rewrite")
        self.assertEqual(self.verdict(
            head, "overwrite-guard: allow the panel is regenerated wholesale"), 0)

    def test_a_bare_waiver_is_not_a_waiver(self):
        """The reason is the half that makes the hatch a decision.

        This is the one behaviour change a legitimate user can feel: before,
        the four words alone passed. #2059 is the standing example of a change
        that shipped because nobody had to write the sentence.
        """
        head = self.branch_deleting("panel.txt", 0, "Bulk rewrite")
        self.assertEqual(self.verdict(head, "overwrite-guard: allow"), 1)

    def test_a_body_that_only_discusses_the_waiver_still_reports_its_victims(self):
        """End to end, on a real deletion: the hole this change closes.

        The body below is what a pull request *about* the guard looks like. The
        old matcher read it as a waiver and printed "waived"; the victim is
        supposed to be reported.
        """
        head = self.branch_deleting("panel.txt", 0, "Redesign the panel")
        body = ("This PR documents the hatch: a body carrying "
                "`overwrite-guard: allow` waives the whole check.\n")
        self.assertEqual(self.verdict(head, body), 1)

    def test_deleting_old_lines_is_ordinary_maintenance(self):
        head = self.branch_deleting("engine.txt", 0, "Retire the foundation")
        self.assertEqual(self.verdict(head), 0)

    def test_small_adjacent_churn_stays_quiet(self):
        head = self.branch_deleting("panel.txt", 24, "Tweak six panel lines")
        self.assertEqual(self.verdict(head), 0)

    def test_the_league_snapshot_is_replaced_whole_without_a_word(self):
        # `SNAPSHOT_PATHS`: a league refresh rewrites it several times a day.
        run(self.repo, "checkout", "-q", "-b", "league", self.base)
        table = self.repo / "AI_PLAYER_ELO_RANKINGS.md"
        table.write_text("".join(f"| player {i} | 1000 |\n" for i in range(60)))
        run(self.repo, "add", table.name)
        run(self.repo, "commit", "-q", "-m", "League refresh (#1110)", date=YOUNG)
        base = run(self.repo, "rev-parse", "HEAD")
        table.write_text("".join(f"| player {i} | 1100 |\n" for i in range(60)))
        run(self.repo, "commit", "-q", "-am", "League refresh (#1111)", date=NOW)
        head = run(self.repo, "rev-parse", "HEAD")
        with inside(self.repo):
            self.assertTrue(overwrite_guard.deleted_ranges(base, head))
            self.assertEqual(overwrite_guard.young_victims(base, head, NOW), {})

    def test_a_rename_is_not_a_deletion(self):
        run(self.repo, "checkout", "-q", "-b", "rename", self.base)
        run(self.repo, "mv", "panel.txt", "panel_moved.txt")
        run(self.repo, "commit", "-q", "-m", "Move the panel", date=NOW)
        head = run(self.repo, "rev-parse", "HEAD")
        self.assertEqual(self.verdict(head), 0)


#: The paragraph from #2328's pull request body that found this defect, quoted
#: as published except for one restoration: the author had written the marker
#: out in full — `overwrite-guard: allow` — where the published text says
#: "`overwrite_guard.py` offers" and "`overwrite_guard.py` matches". They ran
#: the guard locally, saw it report "waived" where they expected victims,
#: worked out why, and reworded the sentence before the body was ever pushed.
#: Restoring the phrase restores the exact text that defeated the old matcher,
#: which is the text this fixture exists to refuse.
PR_2328_PARAGRAPH = (
    "3. **An intended cost can be accepted.** A promoted feature is a "
    "performance event by definition, so this gate *will* fire on honest "
    "changes. A `paired-cost: allow <reason>` line in the PR body passes the "
    "run, the same shape of hatch `overwrite-guard: allow` offers. "
    "\u26a0 Deliberately **line-anchored and reason-bearing**, unlike that "
    "one: `overwrite-guard: allow` matches its waiver as a bare substring, so "
    "a PR body that merely *discusses* the marker waives the gate \u2014 this "
    "body did, on the first local run, until it was reworded.\n"
)


class WaiverMatchingTests(unittest.TestCase):
    """Writing about the switch must not flip it.

    Every fixture here contains the exact marker, so `WAIVER in body` waived
    all of them. `assert_mentions_but_does_not_waive` asserts the marker really
    is present before asserting the refusal, because a fixture that quietly
    stopped containing it would pass while proving nothing.
    """

    def assert_mentions_but_does_not_waive(self, body: str):
        self.assertIn(overwrite_guard.WAIVER_MARKER.lower(), body.lower(),
                      "fixture no longer carries the marker, so it proves "
                      "nothing about the matcher")
        self.assertIsNone(overwrite_guard.waiver_reason(body))

    def test_the_paragraph_that_found_the_defect_does_not_waive(self):
        self.assert_mentions_but_does_not_waive(PR_2328_PARAGRAPH)

    def test_mid_sentence_prose_does_not_waive(self):
        self.assert_mentions_but_does_not_waive(
            "The escape hatch is overwrite-guard: allow, and it is grep-able.")

    def test_inline_backticks_do_not_waive(self):
        self.assert_mentions_but_does_not_waive(
            "`overwrite-guard: allow` in the body waives the whole check.\n")

    def test_an_indented_code_block_does_not_waive(self):
        self.assert_mentions_but_does_not_waive(
            "Add a line reading:\n\n    overwrite-guard: allow <reason>\n")

    def test_a_blockquote_does_not_waive(self):
        self.assert_mentions_but_does_not_waive(
            "The docstring says:\n\n> overwrite-guard: allow bulk rewrite\n")

    def test_a_fenced_code_block_does_not_waive(self):
        self.assert_mentions_but_does_not_waive(
            "Add:\n\n```\noverwrite-guard: allow bulk rewrite\n```\n")

    def test_a_tilde_fence_does_not_waive(self):
        self.assert_mentions_but_does_not_waive(
            "Add:\n\n~~~text\noverwrite-guard: allow bulk rewrite\n~~~\n")

    def test_an_html_comment_does_not_waive(self):
        self.assert_mentions_but_does_not_waive(
            "<!-- overwrite-guard: allow left in the template -->\n")

    def test_the_tools_own_docstring_does_not_waive(self):
        """The guard documents its hatch; quoting the guard is not using it.

        Discovered rather than written out: whatever shape the docstring shows
        the waiver in, pasting the docstring into a body must not waive.
        """
        self.assert_mentions_but_does_not_waive(overwrite_guard.__doc__)

    def test_a_bare_marker_is_not_a_waiver(self):
        self.assert_mentions_but_does_not_waive("overwrite-guard: allow\n")

    def test_whitespace_is_not_a_reason(self):
        self.assert_mentions_but_does_not_waive("overwrite-guard: allow   \t\n")

    def test_a_line_of_its_own_with_a_reason_waives(self):
        self.assertEqual(
            overwrite_guard.waiver_reason(
                "## What changed\n\noverwrite-guard: allow the lens panel is "
                "regenerated wholesale from data/lens.json\n"),
            "the lens panel is regenerated wholesale from data/lens.json")

    def test_a_list_bullet_waives_because_the_ownership_block_is_a_list(self):
        self.assertEqual(
            overwrite_guard.waiver_reason(
                "- Supersedes: #1109\n- overwrite-guard: allow whole-file "
                "regeneration\n"),
            "whole-file regeneration")

    def test_the_marker_is_case_insensitive(self):
        self.assertEqual(
            overwrite_guard.waiver_reason("Overwrite-Guard: ALLOW generated\n"),
            "generated")

    def test_carriage_returns_do_not_defeat_the_anchor(self):
        self.assertEqual(
            overwrite_guard.waiver_reason("intro\r\noverwrite-guard: allow "
                                          "generated output\r\n"),
            "generated output")

    def test_a_bare_marker_is_told_why_it_did_not_waive(self):
        note = overwrite_guard.waiver_note("overwrite-guard: allow\n")
        self.assertIn("carries no reason", note)

    def test_a_discussion_is_told_why_it_did_not_waive(self):
        note = overwrite_guard.waiver_note(PR_2328_PARAGRAPH)
        self.assertIn("not as a line of its own", note)

    def test_a_body_without_the_marker_is_not_lectured(self):
        self.assertIsNone(overwrite_guard.waiver_note("Supersedes: #1109\n"))


class AcknowledgementBoundaryTests(unittest.TestCase):
    """A victim's number is matched anywhere, but as a number.

    Naming the work you replace stays deliberately loose — `Supersedes:`,
    `Coordinated with:` and a sentence of prose are all honest. The number
    itself needs an edge: without one, victim #1 read any mention of #1109 as
    its own acknowledgement.
    """

    SHA = "0" * 40

    def test_a_longer_number_does_not_acknowledge_a_shorter_one(self):
        self.assertFalse(overwrite_guard.acknowledged(
            "Coordinated with: #1109", self.SHA, "Land the thing (#1)"))

    def test_the_victims_own_number_acknowledges_it(self):
        self.assertTrue(overwrite_guard.acknowledged(
            "Supersedes: #1109", self.SHA, "Add the lens panel (#1109)"))

    def test_punctuation_after_the_number_still_acknowledges(self):
        self.assertTrue(overwrite_guard.acknowledged(
            "This replaces #1109, deliberately.", self.SHA,
            "Add the lens panel (#1109)"))


class MergeBaseTests(unittest.TestCase):
    """`--base origin/main` must not charge the branch with main's own commits.

    Two-dot `git diff main HEAD` calls every line `main` gained after the fork
    a deletion by the branch. That is what told #2328's author their pull
    request was "deleting 2036 lines from #2335": a phantom, produced entirely
    by the trunk moving. CI never saw it because the workflow passes a merge
    base already — the local path was the broken one, and the local path is the
    one that would have shown the waiver hole a day earlier.
    """

    def setUp(self):
        self.dir = tempfile.TemporaryDirectory(prefix="civvis-guard-mb-")
        self.repo = pathlib.Path(self.dir.name)
        run(self.repo, "init", "-q", "-b", "main")
        run(self.repo, "config", "user.email", "guard@test")
        run(self.repo, "config", "user.name", "guard")
        (self.repo / "engine.txt").write_text(
            "\n".join(f"engine line {i}" for i in range(40)) + "\n")
        run(self.repo, "add", "engine.txt")
        run(self.repo, "commit", "-q", "-m", "Ancient foundation", date=OLD)
        self.fork = run(self.repo, "rev-parse", "HEAD")

        # The branch: it adds a file and deletes nothing at all.
        run(self.repo, "checkout", "-q", "-b", "topic", self.fork)
        (self.repo / "topic.txt").write_text("topic line\n")
        run(self.repo, "add", "topic.txt")
        run(self.repo, "commit", "-q", "-m", "Add a topic file", date=NOW)
        self.head = run(self.repo, "rev-parse", "HEAD")

        # main moves on afterwards, with young work the branch never saw.
        run(self.repo, "checkout", "-q", "main")
        (self.repo / "wing.txt").write_text(
            "\n".join(f"wing line {i}" for i in range(40)) + "\n")
        run(self.repo, "add", "wing.txt")
        run(self.repo, "commit", "-q", "-m", "Land the wing (#2335)", date=YOUNG)

        # A history the head shares nothing with, for the refusal below.
        run(self.repo, "checkout", "-q", "--orphan", "alien")
        run(self.repo, "rm", "-q", "-rf", ".")
        (self.repo / "alien.txt").write_text("alien\n")
        run(self.repo, "add", "alien.txt")
        run(self.repo, "commit", "-q", "-m", "Unrelated history", date=OLD)
        run(self.repo, "checkout", "-q", "main")
        self.addCleanup(self.dir.cleanup)

    def in_repo(self, call):
        cwd = os.getcwd()
        os.chdir(self.repo)
        try:
            return call()
        finally:
            os.chdir(cwd)

    def test_the_two_dot_diff_really_does_invent_the_deletion(self):
        """The phantom is real, so the fix is not guarding against nothing."""
        phantom = self.in_repo(
            lambda: overwrite_guard.deleted_ranges("main", self.head))
        self.assertIn("wing.txt", phantom)
        self.assertEqual(sum(end - start + 1 for start, end in phantom["wing.txt"]),
                         40)

    def test_the_merge_base_sees_no_deletion(self):
        real = self.in_repo(
            lambda: overwrite_guard.deleted_ranges(self.fork, self.head))
        self.assertEqual(real, {})

    def test_a_moving_branch_tip_is_safe_as_base(self):
        body = self.repo / "body.txt"
        body.write_text("")
        verdict = self.in_repo(lambda: overwrite_guard.main([
            "--base", "main", "--head", self.head,
            "--body-file", str(body), "--now", str(NOW),
        ]))
        self.assertEqual(verdict, 0)

    def test_a_merge_base_passed_directly_is_left_alone(self):
        """What CI passes. The merge base of a merge base and the head is it."""
        self.assertEqual(
            self.in_repo(lambda: overwrite_guard.merge_base(self.fork, self.head)),
            self.fork)

    def test_unrelated_histories_fall_back_to_the_base_as_given(self):
        self.assertEqual(
            self.in_repo(lambda: overwrite_guard.merge_base("main", "nope")),
            "main")

    def test_the_base_it_judged_against_is_printed_every_run(self):
        """#2328's docstring already said `--base <merge-base>` and was right.

        Its author passed `origin/main` anyway and was told they had deleted
        2036 lines from a pull request they had never touched. A tool that
        names the commit it judged against makes that visible in the first
        line of output instead of nowhere.
        """
        body = self.repo / "body.txt"
        body.write_text("")
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            self.in_repo(lambda: overwrite_guard.main([
                "--base", "main", "--head", self.head,
                "--body-file", str(body), "--now", str(NOW),
            ]))
        self.assertIn(self.fork[:9], out.getvalue())
        self.assertIn("merge base", out.getvalue())

    def test_a_base_the_head_does_not_descend_from_is_refused(self):
        """Neither 0 nor 1: there is no honest verdict, so it says so.

        Without this the fallback silently blames every line of an unrelated
        history on the branch — the phantom again, just with no merge base to
        rescue it.
        """
        body = self.repo / "body.txt"
        body.write_text("")
        verdict = self.in_repo(lambda: overwrite_guard.main([
            "--base", "alien", "--head", self.head,
            "--body-file", str(body), "--now", str(NOW),
        ]))
        self.assertEqual(verdict, 2)


class OneIdiomTests(unittest.TestCase):
    """The repository gets one waiver idiom, and that is a check, not a claim.

    `tools/speed_ab.py` spells the same hatch as `paired-cost: allow <reason>`.
    Two hand-maintained copies of a security-shaped pattern drift, and the way
    they drift is one of them getting looser — which is the whole defect this
    file exists for. The workflow copies the guard and its `_common.py` helper
    to `/tmp`, so it cannot import from the repository. Comparing them here is
    the cheap alternative.
    """

    def setUp(self):
        import speed_ab
        self.speed_ab = speed_ab

    def test_the_two_gates_spell_their_hatch_the_same_way(self):
        self.assertEqual(
            overwrite_guard.WAIVER.pattern.replace("overwrite-guard", "MARKER"),
            self.speed_ab.ACKNOWLEDGEMENT.pattern.replace("paired-cost", "MARKER"))

    def test_the_two_gates_match_under_the_same_flags(self):
        self.assertEqual(overwrite_guard.WAIVER.flags,
                         self.speed_ab.ACKNOWLEDGEMENT.flags)

    def test_both_blank_fenced_blocks_the_same_way(self):
        body = "intro\n```\nhidden\n```\ntail\n"
        self.assertEqual(overwrite_guard.prose(body), self.speed_ab.prose(body))

    def test_workflow_copies_the_guard_with_its_shared_helper(self):
        workflow = (
            pathlib.Path(__file__).resolve().parent.parent
            / ".github/workflows/overwrite-guard.yml"
        ).read_text()
        self.assertIn(
            "git show origin/main:tools/overwrite_guard.py > /tmp/overwrite_guard.py",
            workflow,
        )
        self.assertIn(
            "git show origin/main:tools/_common.py > /tmp/_common.py", workflow)


DAY = 86400
WEEK = overwrite_guard.KEEP_DAYS * DAY
#: Asking a clone what it lacks, without that being a fetch, needs git 2.45.
GIT = tuple(int(n) for n in re.findall(r"\d+", subprocess.run(
    ["git", "--version"], capture_output=True, text=True, check=False).stdout)[:2])
NEEDS_2_45 = unittest.skipIf(GIT < (2, 45), "needs git 2.45 (GIT_NO_LAZY_FETCH)")


class AClonesCutHistoryTests(unittest.TestCase):
    """A clone cut at a commit from this week reads every older line as that
    commit's. `server` has a month-old file, a young pull request that wrote
    thirty lines of another, and a young tip that wrote neither."""

    def setUp(self):
        self.dir = tempfile.TemporaryDirectory(prefix="civvis-guard-cut-")
        self.addCleanup(self.dir.cleanup)
        root = pathlib.Path(self.dir.name)
        self.server = root / "server"
        self.server.mkdir()
        run(self.server, "init", "-q", "-b", "main")
        run(self.server, "config", "user.email", "guard@test")
        run(self.server, "config", "user.name", "guard")
        (self.server / "engine.txt").write_text(
            "\n".join(f"engine line {i}" for i in range(60)) + "\n")
        run(self.server, "add", "engine.txt")
        run(self.server, "commit", "-q", "-m", "Ancient foundation", date=OLD)
        (self.server / "panel.txt").write_text(
            "\n".join(f"lens panel line {i}" for i in range(30)) + "\n")
        run(self.server, "add", "panel.txt")
        run(self.server, "commit", "-q", "-m", "Add the lens panel (#1109)", date=YOUNG)
        self.panel = run(self.server, "rev-parse", "HEAD")
        (self.server / "notes.txt").write_text("a note\n")
        run(self.server, "add", "notes.txt")
        run(self.server, "commit", "-q", "-m", "Add a note (#1200)", date=NOW - 3600)
        self.tip = run(self.server, "rev-parse", "HEAD")

    def clone(self, name: str, *how: str) -> pathlib.Path:
        clone = pathlib.Path(self.dir.name) / name
        subprocess.run(["git", "clone", "-q", *how, f"file://{self.server}", str(clone)],
                       check=True, capture_output=True)
        run(clone, "config", "user.email", "guard@test")
        run(clone, "config", "user.name", "guard")
        return clone

    def verdict(self, clone: pathlib.Path, delete: str, keep: int = 0):
        """The guard's answer to a branch of `clone` that cuts `delete` to
        its first `keep` lines."""
        lines = (clone / delete).read_text().splitlines()
        (clone / delete).write_text("".join(f"{line}\n" for line in lines[:keep]))
        run(clone, "commit", "-q", "-am", f"Cut {delete}", date=NOW)
        out, err = io.StringIO(), io.StringIO()
        with inside(clone), contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            victims = overwrite_guard.young_victims(self.tip, "HEAD", NOW)
            code = overwrite_guard.main(["--base", self.tip, "--head", "HEAD", "--now", str(NOW)])
        return victims, code, out.getvalue(), err.getvalue()

    def test_old_lines_are_not_blamed_on_the_commit_the_clone_is_cut_at(self):
        clone = self.clone("cut", "--depth", "1")
        self.assertEqual(overwrite_guard.git("-C", str(clone), "rev-parse",
                                             "--is-shallow-repository").strip(), "true")
        victims, code, out, err = self.verdict(clone, "engine.txt")
        # Sixty lines a month old, which blame here gives to an hour-old tip.
        self.assertEqual(victims, {})
        self.assertEqual(code, 0, out + err)
        self.assertIn("no young deletions", out)
        self.assertIn("note: 60 deleted lines end where this clone's history is cut", err)
        self.assertIn("The check on the pull request reads the whole history", err)

    def test_the_whole_clone_says_what_it_always_said(self):
        clone = self.clone("whole")
        self.assertEqual(overwrite_guard.git("-C", str(clone), "rev-parse",
                                             "--is-shallow-repository").strip(), "false")
        with inside(clone):
            self.assertEqual(overwrite_guard.edge_of_history(), frozenset())
        victims, code, out, err = self.verdict(clone, "engine.txt")
        self.assertEqual((victims, code), ({}, 0))
        self.assertNotIn("history is cut", err)
        victims, code, out, err = self.verdict(clone, "panel.txt")
        self.assertEqual(victims, {self.panel: 30})
        self.assertEqual(code, 1)
        self.assertIn("deletes 30 recent lines from #1109", out)
        self.assertNotIn("history is cut", err)

    def test_young_work_this_side_of_the_cut_is_still_counted(self):
        """Cut one commit further back: the pull request that wrote the panel
        is inside the clone, and deleting its lines is refused as ever."""
        clone = self.clone("deeper", "--depth", "2")
        with inside(clone):
            self.assertEqual(overwrite_guard.edge_of_history(), frozenset({self.panel}))
        # ...but the edge is that very commit here, so its own lines are the
        # ones nobody can date: counted as unknown, said, not refused.
        victims, code, out, err = self.verdict(clone, "panel.txt")
        self.assertEqual((victims, code), ({}, 0))
        self.assertIn("note: 30 deleted lines end where this clone's history is cut", err)
        # The note written an hour ago, by the tip this side of the edge.
        (clone / "notes.txt").write_text("".join(f"note {i}\n" for i in range(40)))
        run(clone, "commit", "-q", "-am", "Forty notes (#1300)", date=NOW - 60)
        inner = run(clone, "rev-parse", "HEAD")
        (clone / "notes.txt").write_text("")
        run(clone, "commit", "-q", "-am", "No notes", date=NOW)
        with inside(clone), contextlib.redirect_stderr(io.StringIO()) as err:
            victims = overwrite_guard.young_victims(inner, "HEAD", NOW)
        self.assertEqual(victims, {inner: 40})
        self.assertEqual(err.getvalue(), "")

    def test_a_clone_with_no_shallow_file_has_no_edge(self):
        with inside(self.server):
            self.assertEqual(overwrite_guard.edge_of_history(), frozenset())
        with inside(pathlib.Path(self.dir.name)):          # not a repository at all
            self.assertEqual(overwrite_guard.edge_of_history(), frozenset())


@contextlib.contextmanager
def inside(repo: pathlib.Path):
    cwd = os.getcwd()
    os.chdir(repo)
    try:
        yield
    finally:
        os.chdir(cwd)


class HowFarBackTheBlameReadsTests(unittest.TestCase):
    """A much-changed file, a branch that deletes most of it, and two clones.

    `server` is whole. `clone` is made the way `actions/checkout` makes the
    workflow's (`filter: blob:none`, `fetch-depth: 0`): every commit, no file
    contents, each version fetched when something reads it. The file has seven
    versions from a month ago, one from a minute outside the week, and three
    from inside it.
    """

    def setUp(self):
        self.dir = tempfile.TemporaryDirectory(prefix="civvis-guard-far-")
        self.addCleanup(self.dir.cleanup)
        root = pathlib.Path(self.dir.name)
        self.server = root / "server"
        self.server.mkdir()
        run(self.server, "init", "-q", "-b", "main")
        run(self.server, "config", "user.email", "guard@test")
        run(self.server, "config", "user.name", "guard")
        run(self.server, "config", "uploadpack.allowFilter", "true")
        run(self.server, "config", "uploadpack.allowAnySHA1InWant", "true")
        self.lines = [f"engine line {i}" for i in range(40)]
        self.versions = []  # the file's content at each commit, oldest first
        self.wrote = {}
        self.commit("Ancient foundation", OLD, [])
        for k in range(1, 7):
            self.commit(f"Old revision {k} (#100{k})", OLD + k * DAY, [k])
        self.commit("Just outside the week (#2001)", NOW - WEEK - 60, [10, 11])
        self.commit("Just inside the week (#2002)", NOW - WEEK + 60, [12, 13, 14])
        self.commit("Two days ago (#2003)", YOUNG, range(20, 25))
        self.commit("Yesterday (#2004)", NOW - DAY, [30, 31])
        self.base = run(self.server, "rev-parse", "HEAD")
        run(self.server, "checkout", "-q", "-b", "topic")
        (self.server / "engine.txt").write_text("\n".join(self.lines[:8]) + "\n")
        run(self.server, "commit", "-q", "-am", "Keep the first eight lines", date=NOW)
        self.head = run(self.server, "rev-parse", "HEAD")
        self.expected = {self.wrote["#2002"]: 3, self.wrote["#2003"]: 5,
                         self.wrote["#2004"]: 2}
        self.oldest = NOW - WEEK - overwrite_guard.BLAME_SLACK

    def commit(self, message: str, date: int, rewritten) -> None:
        for i in rewritten:
            self.lines[i] = f"engine line {i}, as of {message}"
        (self.server / "engine.txt").write_text("\n".join(self.lines) + "\n")
        run(self.server, "add", "engine.txt")
        run(self.server, "commit", "-q", "-m", message, date=date)
        self.versions.append(run(self.server, "rev-parse", "HEAD:engine.txt"))
        self.wrote[message.split("(")[-1].rstrip(")")] = run(
            self.server, "rev-parse", "HEAD")

    def clone_without_contents(self, spare: str = "") -> pathlib.Path:
        clone = pathlib.Path(self.dir.name) / f"clone-{spare}"
        clone.mkdir()
        run(clone, "init", "-q", "-b", "main")

        def a_remote_that_holds_none_of_it():
            # An engineer's clone here has one, for the game ledger, beside
            # `origin`; git asks each in the order the clone lists them.
            bare = pathlib.Path(self.dir.name) / f"spare-{spare}.git"
            run(pathlib.Path(self.dir.name), "init", "-q", "--bare", str(bare))
            run(clone, "remote", "add", "spare", bare.as_uri())
            run(clone, "config", "remote.spare.promisor", "true")
            run(clone, "config", "remote.spare.partialclonefilter", "blob:none")

        if spare == "first":
            a_remote_that_holds_none_of_it()
        run(clone, "remote", "add", "origin", self.server.as_uri())
        run(clone, "fetch", "-q", "--filter=blob:none", "origin",
            "+refs/heads/*:refs/remotes/origin/*")
        if spare == "last":
            a_remote_that_holds_none_of_it()
        return clone

    @staticmethod
    def requests(clone: pathlib.Path) -> int:
        """How many times this clone has been sent file contents."""
        return len(list((clone / ".git/objects/pack").glob("*.promisor")))

    def test_only_the_weeks_lines_are_charged_and_each_to_its_own_commit(self):
        # A minute inside the week counts and a minute outside does not, with
        # the blame stopping a day beyond that.
        with inside(self.server):
            self.assertEqual(
                overwrite_guard.young_victims(self.base, self.head, NOW), self.expected)

    def test_a_clone_without_contents_gives_the_same_answer(self):
        with inside(self.clone_without_contents()):
            self.assertEqual(
                overwrite_guard.young_victims(self.base, self.head, NOW), self.expected)

    @NEEDS_2_45
    def test_no_version_from_before_the_week_is_fetched(self):
        # The blame stops at the first commit past its limit, the sixth old
        # revision, whose version it reads to know what the week changed. The
        # six versions before that one are what a blame with no limit went on
        # to fetch, one request each, to date lines nobody is asked about.
        before, boundary = self.versions[:6], self.versions[6]
        with inside(self.clone_without_contents()):
            self.assertEqual(overwrite_guard.missing_here(set(before)), sorted(before))
            overwrite_guard.young_victims(self.base, self.head, NOW)
            self.assertEqual(overwrite_guard.missing_here(set(before)), sorted(before))
            self.assertEqual(overwrite_guard.missing_here({boundary}), [])

    @NEEDS_2_45
    def test_the_weeks_versions_come_in_one_request(self):
        clone = self.clone_without_contents()
        with inside(clone):
            # The comparison fetches the two versions it compares, as it did.
            self.assertTrue(overwrite_guard.deleted_ranges(self.base, self.head))
            asked = self.requests(clone)
            fetched = overwrite_guard.fetch_the_versions_blame_will_read(
                self.base, ["engine.txt"], self.oldest)
            # Three more from inside the week, and the one the week started from.
            self.assertEqual(fetched, 4)
            self.assertEqual(self.requests(clone), asked + 1)
            # And the blame then needs nothing more from the server.
            with mock.patch.dict(os.environ, {"GIT_NO_LAZY_FETCH": "1"}):
                self.assertEqual(
                    overwrite_guard.young_victims(self.base, self.head, NOW),
                    self.expected)
            self.assertEqual(self.requests(clone), asked + 1)

    @NEEDS_2_45
    def test_the_whole_check_is_three_requests_whatever_the_files_age(self):
        # One for the comparison's two versions, which git sends together, one
        # for the week's, and none per version: it was one per version, of
        # the 1,778 `src/ai/advanced.rs` had had by 2026-12-13.
        clone = self.clone_without_contents()
        with inside(clone):
            overwrite_guard.young_victims(self.base, self.head, NOW)
        self.assertLessEqual(self.requests(clone), 3)

    def test_a_whole_clone_asks_the_server_for_nothing(self):
        with inside(self.server):
            self.assertEqual(overwrite_guard.promisor_remotes(), [])
            with mock.patch.object(overwrite_guard, "missing_here",
                                   side_effect=AssertionError("looked")):
                self.assertEqual(overwrite_guard.fetch_the_versions_blame_will_read(
                    self.base, ["engine.txt"], self.oldest), 0)

    def test_a_clone_made_by_fetch_says_where_its_contents_come_from(self):
        # `actions/checkout` makes its clone with `git fetch --filter`, which
        # writes `remote.origin.promisor` and not the older
        # `extensions.partialclone`: reading only the older name found no
        # remote in the workflow's clone, and fetched nothing together.
        clone = self.clone_without_contents()
        self.assertEqual(run(clone, "config", "--get", "remote.origin.promisor"), "true")
        with inside(clone):
            self.assertEqual(overwrite_guard.promisor_remotes(), ["origin"])
        # A clone an older git made and a newer one has since fetched into
        # says it both ways, and is still one remote.
        run(clone, "config", "extensions.partialclone", "origin")
        with inside(clone):
            self.assertEqual(overwrite_guard.promisor_remotes(), ["origin"])
        run(clone, "config", "--unset", "remote.origin.promisor")
        with inside(clone):
            self.assertEqual(overwrite_guard.promisor_remotes(), ["origin"])

    @NEEDS_2_45
    def test_a_remote_without_the_versions_is_passed_over_for_one_with_them(self):
        for spare, order in (("first", ["spare", "origin"]), ("last", ["origin", "spare"])):
            with self.subTest(spare=spare), inside(self.clone_without_contents(spare)):
                self.assertEqual(overwrite_guard.promisor_remotes(), order)
                self.assertEqual(overwrite_guard.fetch_the_versions_blame_will_read(
                    self.base, ["engine.txt"], self.oldest), 5)
                self.assertEqual(overwrite_guard.missing_here(set(self.versions[6:])), [])

    def test_a_fetch_that_fails_costs_time_and_not_the_verdict(self):
        clone = self.clone_without_contents()
        err = io.StringIO()
        with inside(clone), contextlib.redirect_stderr(err), mock.patch.object(
                overwrite_guard, "fetch_the_versions_blame_will_read",
                side_effect=OSError("no route to the server")):
            self.assertEqual(
                overwrite_guard.young_victims(self.base, self.head, NOW), self.expected)
        self.assertIn("no route to the server", err.getvalue())
        self.assertIn("fetches them as it goes", err.getvalue())

    def test_a_commit_dated_before_its_parent_does_not_hide_the_work_under_it(self):
        # Why the blame reads a day past the week and does not stop at it: it
        # stops at a commit by that commit's own date. One dated an hour
        # outside the week, made on top of work from two days ago by a
        # machine whose clock was wrong, would take the blame for that work
        # and, being old, hide it.
        with inside(self.server):
            run(self.server, "checkout", "-q", "-b", "skewed", self.base)
            self.lines[39] = "engine line 39, by a machine with the wrong time"
            (self.server / "engine.txt").write_text("\n".join(self.lines) + "\n")
            run(self.server, "commit", "-q", "-am", "Dated an hour outside the week",
                date=NOW - WEEK - 3600)
            base = run(self.server, "rev-parse", "HEAD")
            (self.server / "engine.txt").write_text("\n".join(self.lines[:8]) + "\n")
            run(self.server, "commit", "-q", "-am", "Keep the first eight lines", date=NOW)
            head = run(self.server, "rev-parse", "HEAD")
            self.assertEqual(overwrite_guard.young_victims(base, head, NOW), self.expected)


if __name__ == "__main__":
    unittest.main()

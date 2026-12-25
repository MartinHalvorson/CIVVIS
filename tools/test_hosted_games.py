#!/usr/bin/env python3
"""`tools/hosted_games.py`: a batch played in slices is the batch."""

from __future__ import annotations

import contextlib
import datetime as dt
import io
import json
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

TOOLS = Path(__file__).resolve().parent
if str(TOOLS) not in sys.path:
    sys.path.insert(0, str(TOOLS))

import deity_gene_screen  # noqa: E402
import hosted_games as hosted  # noqa: E402

WORKFLOW = TOOLS.parent / ".github" / "workflows" / hosted.WORKFLOW


def stand_in(command, **_):
    """A `gene_screen` that plays nothing: two rows for each game of its slice,
    the later games first, as jobs side by side may end."""
    games, start = (int(hosted.value_of(command, flag)) for flag in ("--games", "--start-seed"))
    index, of = map(int, hosted.value_of(command, "--slice").split("/"))
    genome = Path(hosted.value_of(command, "--live-genome")).read_text(encoding="utf-8")
    rows = [{"kind": "header", "genome": genome, "games": games}]
    for game in reversed(range(index, games, of)):
        rows += [{"kind": "game", "game": game, "seed": start + game},
                 {"kind": "rival", "game": game, "seed": start + game}]
    Path(hosted.value_of(command, "--out")).write_text(
        "".join(json.dumps(row) + "\n" for row in rows), encoding="utf-8")


class Folder(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)

    def arm(self, name: str, games: int, genome: str = "one\n") -> list[str]:
        path = self.root / f"genome_{name}.txt"
        path.write_text(genome, encoding="utf-8")
        return ["--trace", "--live-genome", str(path), "--games", str(games), "--start-seed",
                "700", "--jobs", "4", "--out", str(self.root / f"{name}.jsonl"), "--quiet"]

    def on_runners(self, plan: str, runners: int) -> Path:
        """What `gh run download` leaves after the workflow played `plan`."""
        for index in range(runners):
            with contextlib.redirect_stdout(io.StringIO()):
                hosted.play_slice(hosted.unpacked(plan), index, runners, "gene_screen",
                                  self.root / "download" / f"games-{index}", run=stand_in)
        return self.root / "download"


class ThePlan(Folder):
    def test_it_carries_the_files_once_and_leaves_out_what_the_runner_sets(self):
        runs = [self.arm("a", 6), self.arm("b", 6), self.arm("c", 6, "two\n")]
        plan = hosted.unpacked(hosted.packed(hosted.plan_of(runs)))
        self.assertEqual(plan["files"], ["one\n", "two\n"])
        self.assertEqual(plan["runs"][2], ["--trace", "--live-genome", {"file": 1},
                                           "--games", "6", "--start-seed", "700"])

    def test_what_is_not_a_batch_of_games_is_refused(self):
        for flag in hosted.NOT_A_BATCH:
            with self.subTest(flag=flag), self.assertRaisesRegex(hosted.Refused, flag):
                hosted.plan_of([[*self.arm("a", 6), flag, "1"]])
        for gone in ("--games", "--out"):
            args = self.arm("a", 6)
            del args[args.index(gone):args.index(gone) + 2]
            with self.subTest(gone=gone), self.assertRaisesRegex(hosted.Refused, gone):
                hosted.plan_of([args])

    def test_a_batch_github_would_not_take_is_refused_here(self):
        with mock.patch.object(hosted, "MOST_INPUT", 20):
            with self.assertRaisesRegex(hosted.Refused, "fewer arms"):
                hosted.packed(hosted.plan_of([self.arm("a", 6)]))

    def test_the_runners_follow_the_games(self):
        self.assertEqual(hosted.runners_for(6), (1, 1))
        full = hosted.MOST_RUNNERS * hosted.SECONDS_A_RUNNER / hosted.SECONDS_A_GAME
        self.assertEqual(hosted.runners_for(int(full)), (hosted.MOST_RUNNERS, 1))
        most = hosted.MOST_RUNNERS * hosted.MOST_SECONDS_A_RUNNER / hosted.SECONDS_A_GAME
        self.assertEqual(hosted.runners_for(int(most)), (hosted.MOST_RUNNERS, hosted.MOST_RUNNERS))
        with self.assertRaisesRegex(hosted.Refused, "too many"):
            hosted.runners_for(1_000_000)

    def test_a_batch_gets_what_the_gate_leaves(self):
        for busy, got in ((0, 10), (20, 10), (24, 6), (27, 3), (40, 2), (90, 2)):
            with self.subTest(busy=busy):
                self.assertEqual(hosted.share(10, 1, busy), got)
        self.assertEqual(hosted.share(10, 8, 90), 8, "never fewer than finish in time")
        self.assertEqual(hosted.share(1, 1, 90), 1)

    def test_the_jobs_that_run_or_wait_are_counted_over_all_workflows(self):
        now = dt.datetime(2026, 12, 25, 12, tzinfo=dt.timezone.utc)
        made = lambda number, **ago: {"id": number, "created_at": (
            now - dt.timedelta(**ago)).strftime("%Y-%m-%dT%H:%M:%SZ")}
        jobs = {1: ["completed", "in_progress", "queued"], 2: ["queued"]}

        def api(path):
            if path.startswith("actions/runs?status="):
                # The last one GitHub has called queued since November.
                runs = [made(1, minutes=3)] if "in_progress" in path else [made(2, seconds=9), made(3, days=40)]
                return {"workflow_runs": runs}
            return {"jobs": [{"status": status} for status in jobs[int(path.split("/")[2])]]}

        with mock.patch.object(hosted, "api", api):
            self.assertEqual(hosted.busy_runners(now), 3)
            said = io.StringIO()
            with contextlib.redirect_stdout(said), mock.patch.object(hosted, "say"):
                hosted.main(["share", "--asked", "[0, 1, 2]", "--least", "1"])
            self.assertEqual(json.loads(said.getvalue()), [0, 1, 2])


class TheRows(Folder):
    def test_the_slices_together_are_every_game_in_order(self):
        plan = hosted.packed(hosted.plan_of([self.arm("a", 7), self.arm("b", 2)]))
        folder = self.on_runners(plan, 3)
        for number, games in enumerate((7, 2)):
            parts = sorted(folder.glob(f"games-*/{number}.jsonl"))
            self.assertEqual(len(parts), min(3, games))
            rows = [json.loads(line) for line in hosted.joined(parts, games, "a").splitlines()]
            self.assertEqual(rows[0]["kind"], "header")
            self.assertEqual([(row["game"], row["kind"]) for row in rows[1:]],
                             [(game, kind) for game in range(games) for kind in ("game", "rival")])

    def test_rows_that_are_not_one_whole_batch_are_refused(self):
        part = lambda name, *rows: (self.root / name, (self.root / name).write_text(
            "".join(json.dumps(row) + "\n" for row in rows), encoding="utf-8"))[0]
        head, other = {"kind": "header"}, {"kind": "header", "build": "another"}
        a = part("a", head, {"game": 0})
        for why, parts in (
            ("1 of 2 games did not come back", [a]),
            ("2 of 2 games did not come back", []),
            ("game 0 was played twice", [a, part("b", head, {"game": 0}, {"game": 1})]),
            ("headers differ", [a, part("c", other, {"game": 1})]),
            ("empty file", [a, part("d")]),
        ):
            with self.subTest(why=why), self.assertRaisesRegex(hosted.Refused, why):
                hosted.joined(parts, 2, "arm")


class FakeGitHub:
    """The API as the tool uses it, over the stand-in."""

    def __init__(self, case: Folder, conclusion: str = "success"):
        self.case, self.conclusion, self.sent = case, conclusion, {}

    def api(self, path, *args, stdin=None):
        if path.endswith("/dispatches"):
            self.sent = json.loads(stdin)
            return None
        if path.startswith(f"actions/workflows/{hosted.WORKFLOW}/runs"):
            title = f"games {self.sent['inputs']['batch']}" if self.sent else "games other"
            return {"workflow_runs": [{"id": 5, "display_title": title, "status": "completed"}]}
        if path == "actions/runs/5":
            return {"status": "completed", "conclusion": self.conclusion}
        raise AssertionError(path)

    def gh(self, *args, stdin=None):
        inputs = self.sent["inputs"]
        folder = self.case.on_runners(inputs["plan"], len(json.loads(inputs["runners"])))
        folder.rename(Path(args[args.index("--dir") + 1]) / "all")
        for part in (Path(args[args.index("--dir") + 1]) / "all").iterdir():
            part.rename(part.parent.parent / part.name)
        return ""

    def __enter__(self):
        self.patches = [mock.patch.object(hosted, "api", self.api),
                        mock.patch.object(hosted, "gh", self.gh),
                        mock.patch.object(hosted, "say"),
                        mock.patch.object(hosted, "commit_to_play", lambda asked: "HEAD"),
                        mock.patch.object(hosted.time, "sleep")]
        for patch in self.patches:
            patch.start()
        return self

    def __exit__(self, *_):
        for patch in self.patches:
            patch.stop()


class FromEndToEnd(Folder):
    def test_every_out_holds_its_run_and_the_state_can_fetch_it_again(self):
        with FakeGitHub(self) as github:
            hosted.play_all([self.arm("a", 100), self.arm("b", 40, "two\n")])
            a, b = self.root / "a.jsonl", self.root / "b.jsonl"
            self.assertEqual(len(a.read_text().splitlines()), 1 + 2 * 100)
            self.assertEqual(json.loads(b.read_text().splitlines()[0])["genome"], "two\n")
            self.assertGreater(len(json.loads(github.sent["inputs"]["runners"])), 1)
            again = a.read_text()
            a.unlink()
            self.assertEqual(hosted.main(["fetch", str(self.root / "hosted-run-5.json")]), 0)
            self.assertEqual(a.read_text(), again)

    def test_no_runner_is_asked_for_that_would_have_no_game(self):
        with FakeGitHub(self) as github:
            hosted.play_all([self.arm("a", 3)], runners=8)
            self.assertEqual(github.sent["inputs"]["runners"], "[0, 1, 2]")

    def test_a_run_that_failed_writes_nothing_and_says_how_to_go_on(self):
        with FakeGitHub(self, conclusion="failure"):
            with self.assertRaisesRegex(hosted.Refused, "gh run rerun 5 --failed"):
                hosted.play_all([self.arm("a", 3)])
        self.assertFalse((self.root / "a.jsonl").exists())

    def test_the_deity_test_plays_all_its_arms_as_one_batch(self):
        batches = []

        def play_all(runs):
            batches.append(runs)
            raise hosted.Refused("enough for this test")

        with mock.patch.object(hosted, "play_all", play_all):
            with self.assertRaisesRegex(SystemExit, "enough for this test"):
                deity_gene_screen.main(["run", "--hosted", "--profile", "rhai-5-live", "--genes",
                                        "settle-sooner", "--games", "8", "--work-dir",
                                        str(self.root / "work")])
        (runs,) = batches
        self.assertEqual([Path(hosted.value_of(args, "--out")).name for args in runs],
                         ["arm_baseline.jsonl", "arm_settle-sooner.jsonl"])
        self.assertEqual(len(hosted.plan_of(runs)["files"]), 2)


class TheCommit(unittest.TestCase):
    def answers(self, dirty="", commit="c" * 40, knows=0):
        def git(*args):
            text, code = {"status": (dirty, 0), "rev-parse": (commit, 0), "grep": ("", knows)}[args[0]]
            return subprocess.CompletedProcess(args, code, text, "")
        return mock.patch.object(hosted, "git", git)

    def test_work_the_runners_would_not_have_is_refused(self):
        with self.answers(dirty=" M src/ai.rs\n"), self.assertRaisesRegex(hosted.Refused, "not committed"):
            hosted.commit_to_play(None)
        with self.answers(knows=1), self.assertRaisesRegex(hosted.Refused, "merge main"):
            hosted.commit_to_play(None)
        absent = mock.Mock(side_effect=hosted.Refused("HTTP 422"))
        with self.answers(), mock.patch.object(hosted, "api", absent):
            with self.assertRaisesRegex(hosted.Refused, "push it first"):
                hosted.commit_to_play(None)

    def test_a_flag_the_commit_does_not_read_is_refused_before_anything_starts(self):
        known = ["--difficulty", "deity", "--games", "4", "--out", "rows.jsonl"]
        hosted.check_flags([known], "HEAD")
        with self.assertRaisesRegex(hosted.Refused, "does not read --nor-this --not-a-flag$"):
            hosted.check_flags([known, [*known, "--not-a-flag", "--nor-this", "5"]], "HEAD")

    def test_a_commit_that_is_named_plays_whatever_lies_here(self):
        with self.answers(dirty=" M src/ai.rs\n"), mock.patch.object(hosted, "api"):
            self.assertEqual(hosted.commit_to_play("main"), "c" * 40)


class TheWorkflow(unittest.TestCase):
    def test_it_takes_the_inputs_that_are_sent_and_calls_what_is_there(self):
        text = WORKFLOW.read_text(encoding="utf-8")
        inputs = text.split("    inputs:\n", 1)[1].split("\npermissions:", 1)[0]
        self.assertEqual(re.findall(r"(?m)^      (\w+):$", inputs), ["batch", "commit", "runners", "least", "plan"])
        self.assertIn("run-name: games ${{ inputs.batch }}\n", text)
        self.assertIn("name: games-${{ matrix.runner }}\n", text)
        for flag in ("--index", "--of", "--binary", "--out", "--asked", "--least"):
            self.assertIn(flag, text)
        # A plan is a writer's text: read from the environment, never pasted into the script.
        self.assertEqual(text.count("${{ inputs.plan }}"), 1)
        self.assertIn("          PLAN: ${{ inputs.plan }}\n", text)

    def test_the_rows_name_the_commit_that_played_and_not_mains(self):
        play = WORKFLOW.read_text(encoding="utf-8").split("\n  play:\n", 1)[1]
        self.assertIn("          CIVVIS_COMMIT: ${{ inputs.commit }}\n", play)


if __name__ == "__main__":
    unittest.main()

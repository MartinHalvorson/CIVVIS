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
import threading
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


def clock_stand_in(command, stdout, **_):
    """A `clock_export` that plays nothing: a row a game on standard output,
    told apart by the seed alone, the later games first."""
    games, start = (int(hosted.value_of(command, flag)) for flag in ("--games", "--start-seed"))
    assert "--out" not in command and "--slice" not in command
    stdout.writelines(json.dumps({"seed": start + game}) + "\n" for game in reversed(range(games)))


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

    def clocks(self, name: str, games: int, seed: int) -> list[str]:
        return ["--field", "site", "--games", str(games), "--start-seed", str(seed),
                "--out", str(self.root / f"{name}.jsonl")]

    def on_runners(self, plan: str, runners: int, program: str = "gene_screen") -> Path:
        """What `gh run download` leaves after the workflow played `plan`."""
        play = {"gene_screen": stand_in, "clock_export": clock_stand_in}[program]
        for index in range(runners):
            with contextlib.redirect_stdout(io.StringIO()):
                hosted.play_slice(hosted.unpacked(plan), index, runners, program,
                                  self.root / "download" / f"games-{index}", run=play)
        return self.root / "download"


class ThePlan(Folder):
    def test_it_carries_the_files_once_and_leaves_out_what_the_runner_sets(self):
        runs = [self.arm("a", 6), self.arm("b", 6), self.arm("c", 6, "two\n")]
        plan = hosted.unpacked(hosted.packed(hosted.plan_of(runs)))
        self.assertEqual(plan["files"], ["one\n", "two\n"])
        self.assertEqual(plan["runs"][2], ["--trace", "--live-genome", {"file": 1},
                                           "--games", "6", "--start-seed", "700"])

    def test_a_list_too_long_for_a_file_name_is_sent_as_it_is(self):
        genes = ",".join(f"some-rule-of-the-seat-{index}" for index in range(82))
        plan = hosted.plan_of([[*self.arm("a", 6), "--genes", genes]])
        self.assertEqual(plan["runs"][0][-2:], ["--genes", genes])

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
        most = hosted.MOST_SECONDS_A_BATCH / hosted.SECONDS_A_GAME
        self.assertEqual(hosted.runners_for(int(most)), (hosted.MOST_RUNNERS, 4))
        self.assertLess(4, hosted.MOST_NEEDED, "a small batch goes beside the largest")
        with self.assertRaisesRegex(hosted.Refused, "too many"):
            hosted.runners_for(1_000_000)

    def test_a_long_game_counts_as_one(self):
        def least(games, *turns):
            args = ["--games", str(games), *turns]
            return hosted.runners_for(games, hosted.seconds_of(args, "gene_screen"))[1]

        self.assertEqual(least(3000, "--turns", "120"), least(3000, "--turns", "100"))
        self.assertGreater(least(3000), least(3000, "--turns", "100"), "played to its end")
        self.assertGreater(least(3000, "--turns", "150"), least(3000, "--turns", "100"))
        self.assertGreater(least(2000, "--turns", "250"), least(2000, "--turns", "150"))

    def test_a_batch_gets_what_the_gate_leaves(self):
        for busy, got in ((0, 10), (20, 10), (24, 6), (27, 3), (29, 1), (40, 1), (90, 1)):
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

    def test_a_count_that_fails_is_taken_for_a_busy_hour(self):
        def api(path):
            raise hosted.Refused("gh api: HTTP 403: API rate limit exceeded")

        for least in (1, 2):
            with self.subTest(least=least), mock.patch.object(hosted, "api", api), \
                    mock.patch.object(hosted, "say") as told, \
                    contextlib.redirect_stdout(io.StringIO()) as said:
                hosted.main(["share", "--asked", "[0, 1, 2, 3, 4]", "--least", str(least)])
                self.assertEqual(json.loads(said.getvalue()), list(range(least)))
                self.assertIn("rate limit", told.call_args_list[0].args[0])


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


class GamesToldApartBySeed(Folder):
    """`clock_export`: a part is a range of seeds, and there is no header."""

    def test_the_parts_are_every_seed_once_and_near_equal(self):
        for games, of in ((10, 3), (3, 3), (2, 5), (1, 1), (97, 10)):
            parts = [hosted.part_by_seed(self.clocks("a", games, 700), part, of) for part in range(of)]
            ranges = [(int(hosted.value_of(args, "--start-seed")), hosted.games_of(args))
                      for args in parts if args]
            with self.subTest(games=games, of=of):
                self.assertEqual([seed + game for seed, count in ranges for game in range(count)],
                                 list(range(700, 700 + games)))
                sizes = [count for _, count in ranges]
                self.assertLessEqual(max(sizes) - min(sizes), 1)

    def test_a_run_without_a_first_seed_or_that_times_the_clocks_is_refused(self):
        args = self.clocks("a", 4, 700)
        with self.assertRaisesRegex(hosted.Refused, "--time-clocks"):
            hosted.plan_of([[*args, "--time-clocks", "yes"]], "clock_export")
        del args[args.index("--start-seed"):args.index("--start-seed") + 2]
        with self.assertRaisesRegex(hosted.Refused, "--start-seed"):
            hosted.plan_of([args], "clock_export")

    def test_rows_of_other_seeds_are_not_taken_for_the_runs(self):
        part = self.root / "part"
        part.write_text('{"seed": 700}\n{"seed": 702}\n', encoding="utf-8")
        with self.assertRaisesRegex(hosted.Refused, "1 of 2 games did not come back"):
            hosted.joined([part], 2, "a", 700)

    def test_a_list_of_runs_is_one_batch_and_can_be_fetched_again(self):
        listed = self.root / "runs.txt"
        listed.write_text("# two shapes\n\n" + "".join(
            " ".join(self.clocks(name, games, seed)) + "\n"
            for name, games, seed in (("a", 70, 1000), ("b", 3, 5000))), encoding="utf-8")
        with FakeGitHub(self) as github:
            self.assertEqual(hosted.main(
                ["play", "--program", "clock_export", "--runs", str(listed)]), 0)
            self.assertEqual(github.sent["inputs"]["program"], "clock_export")
            self.assertGreater(len(json.loads(github.sent["inputs"]["runners"])), 1)
            seeds = lambda name: [json.loads(line)["seed"] for line in
                                  (self.root / f"{name}.jsonl").read_text().splitlines()]
            self.assertEqual(seeds("a"), list(range(1000, 1070)))
            self.assertEqual(seeds("b"), [5000, 5001, 5002])
            (self.root / "b.jsonl").unlink()
            self.assertEqual(hosted.main(["fetch", str(self.root / "hosted-run-5.json")]), 0)
            self.assertEqual(seeds("b"), [5000, 5001, 5002])

    def test_nothing_to_play_is_refused(self):
        said = io.StringIO()
        with contextlib.redirect_stderr(said):
            self.assertEqual(hosted.main(["play", "--program", "clock_export"]), 1)
        self.assertIn("--runs FILE", said.getvalue())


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
        folder = self.case.on_runners(inputs["plan"], len(json.loads(inputs["runners"])),
                                      inputs["program"])
        folder.rename(Path(args[args.index("--dir") + 1]) / "all")
        for part in (Path(args[args.index("--dir") + 1]) / "all").iterdir():
            part.rename(part.parent.parent / part.name)
        return ""

    def __enter__(self):
        self.patches = [mock.patch.object(hosted, "api", self.api),
                        mock.patch.object(hosted, "gh", self.gh),
                        mock.patch.object(hosted, "say"),
                        mock.patch.object(hosted, "START_LOCK", self.case.root / "lock"),
                        mock.patch.object(hosted, "commit_to_play", lambda asked, program: "HEAD"),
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


class TheTurn(Folder):
    def test_batches_started_at_once_never_take_the_same_free_place(self):
        # One place is free. A batch is there to be counted a while after it
        # was asked for, and ends when somebody has waited for its place.
        playing, most, guard, pause = ["other"] * (hosted.BATCHES - 1), [], threading.Lock(), threading.Event()

        def begin(*_):
            pause.wait(0.05)
            with guard:
                playing.append("mine")
                most.append(len(playing))
            return len(most)

        def wait(_):
            with guard:
                if "mine" in playing:
                    playing.remove("mine")

        with mock.patch.object(hosted, "api", lambda *_, **__: {
                "workflow_runs": [{"status": "in_progress"} for _ in playing]}), \
                mock.patch.object(hosted, "start", begin), mock.patch.object(hosted.time, "sleep", wait), \
                mock.patch.object(hosted, "START_LOCK", self.root / "lock"), \
                mock.patch.object(hosted, "commit_to_play", lambda asked, program: "HEAD"), \
                mock.patch.object(hosted, "finish"), mock.patch.object(hosted, "say"), \
                mock.patch.object(hosted, "a_lull", lambda: False):
            arms = [threading.Thread(target=hosted.play_all, args=([self.arm(name, 3)],)) for name in "abc"]
            for arm in arms:
                arm.start()
            for arm in arms:
                arm.join(30)
        self.assertEqual(most, [hosted.BATCHES] * 3)

    def waited(self, least, *looks, lulls=()):
        """How often a batch that needs `least` waited, when each look at
        GitHub finds the batches of `looks`: what they need, None if unsaid.
        `lulls` says what each count of the jobs finds, and nothing after it."""
        looks, slept, lulls = iter(looks), [], iter(lulls)
        titles = lambda needs: ["games abc-1" + (f"-needs{n}" if n else "") for n in needs]
        with mock.patch.object(hosted, "api", lambda *_: {"workflow_runs": [
                {"status": "queued", "display_title": title} for title in titles(next(looks))]
                + [{"status": "completed", "display_title": "games old-needs10"}]}), \
                mock.patch.object(hosted.time, "sleep", slept.append), \
                mock.patch.object(hosted.time, "monotonic", lambda: sum(slept)), \
                mock.patch.object(hosted, "a_lull", lambda: next(lulls, False)), \
                mock.patch.object(hosted, "say"):
            hosted.my_turn(least)
        return len(slept)

    def test_large_batches_take_turns_and_small_ones_go_beside_them(self):
        self.assertEqual(self.waited(4, []), 0, "nobody plays")
        self.assertEqual(self.waited(2, [3]), 0)
        self.assertEqual(self.waited(1, [3, 1]), 0)
        self.assertEqual(self.waited(4, [4], [4], [1]), 2)
        self.assertEqual(self.waited(1, [1, 1, 1], [1, 1]), 1, "three at a time, small or not")
        self.assertEqual(self.waited(4, [None]), 0, "a batch that does not say counts as one")

    def test_a_large_batch_does_not_wait_for_good(self):
        longest = hosted.LONGEST_WAIT // hosted.LOOK_SECONDS
        self.assertEqual(self.waited(4, *[[2]] * (longest + 9)), longest + 1)
        self.assertEqual(self.waited(4, *[[1, 1, 1]] * (longest + 9), [1, 1]), longest + 9, "but for a place it does")

    def test_a_batch_beyond_the_third_goes_when_runners_are_to_spare(self):
        three = [1, 1, 1]
        self.assertEqual(self.waited(1, three, lulls=[True]), 0)
        self.assertEqual(self.waited(4, [4], lulls=[True]), 0, "and so does one that needs many")
        every = hosted.LOOKS_A_COUNT
        self.assertEqual(self.waited(1, *[three] * (2 * every + 1), lulls=[False, False, True]), 2 * every,
                         "the jobs are counted at every third look")
        full = [1] * hosted.BATCHES_IN_A_LULL
        self.assertEqual(self.waited(1, full, full, [1], lulls=[True] * 9), 2, "but not without end")

    def test_a_lull_is_a_batch_of_runners_free_beyond_the_gates(self):
        def lull(runs, jobs_a_run, asked):
            def api(path):
                asked.append(path)
                if "/jobs" in path:
                    return {"jobs": [{"status": "in_progress"}] * jobs_a_run + [{"status": "completed"}]}
                now = hosted.dt.datetime.now(hosted.dt.timezone.utc).isoformat()
                return {"workflow_runs": [{"id": n, "created_at": now} for n in range(runs)]
                        if "in_progress" in path else []}
            with mock.patch.object(hosted, "api", api):
                return hosted.a_lull()
        asked = []
        self.assertTrue(lull(4, 5, asked), "20 of the forty: ten for the gate and ten to spare")
        self.assertEqual(len(asked), 2 + 4)
        self.assertFalse(lull(3, 7, []))
        asked = []
        self.assertFalse(lull(21, 1, asked))
        self.assertEqual(len(asked), 2, "so many runs are too many jobs, whatever each has")
        with mock.patch.object(hosted, "api", side_effect=hosted.Refused("no answer")):
            self.assertFalse(hosted.a_lull())

    def test_in_the_workflow_a_batch_waits_for_those_before_it(self):
        def waited(least, *looks, lulls=()):
            looks, slept, lulls = iter(looks), [], iter(lulls)
            with mock.patch.object(hosted, "api", lambda *_: {"workflow_runs": [
                    {"id": 8, "status": "in_progress", "display_title": "games me-needs9"},
                    {"id": 9, "status": "queued", "display_title": "games later-needs10"},
                    {"id": 1, "status": "completed", "display_title": "games old-needs10"},
                    {"id": 7, "status": "in_progress", "display_title": f"games abc-1-needs{next(looks)}"}]}), \
                    mock.patch.object(hosted.time, "sleep", slept.append), \
                    mock.patch.object(hosted.time, "monotonic", lambda: sum(slept)), \
                    mock.patch.object(hosted, "a_lull", lambda: next(lulls, False)), \
                    mock.patch.object(hosted, "say"):
                hosted.wait_behind(8, least)
            return len(slept)
        self.assertEqual(waited(2, 3), 0, "neither itself, nor a later one, nor one that is over counts")
        self.assertEqual(waited(4, 10, 10, 1), 2)
        self.assertEqual(waited(4, 10, lulls=[True]), 0, "there is room for both")
        longest = hosted.LONGEST_WAIT_THERE // 60
        self.assertEqual(waited(4, *[10] * (longest + 9)), longest, "and not for good")

    def test_an_older_copy_that_asks_for_ten_gets_five(self):
        def api(path):
            return {"workflow_runs": [{"id": 9, "status": "in_progress", "display_title": "games me-needs10",
                                       "created_at": "2026-12-26T04:00:00Z"}]}
        with mock.patch.object(hosted, "api", api), mock.patch.object(hosted, "say"), \
                mock.patch.object(hosted, "busy_runners", lambda _: 200), \
                mock.patch.object(hosted.time, "sleep", side_effect=AssertionError("nobody is before it")), \
                contextlib.redirect_stdout(io.StringIO()) as said:
            hosted.main(["share", "--asked", json.dumps(list(range(10))), "--least", "10", "--run", "9"])
        self.assertEqual(json.loads(said.getvalue()), list(range(hosted.MOST_NEEDED)))

    def test_a_batch_says_what_it_needs_where_the_next_one_reads_it(self):
        with FakeGitHub(self) as github, mock.patch.object(hosted.time, "sleep"):
            hosted.start("plan", "c" * 40, 10, 4, "gene_screen")
            title = f"games {github.sent['inputs']['batch']}"
            self.assertEqual(hosted.needed_by({"display_title": title}), 4)


class TheLimit(unittest.TestCase):
    """What a request GitHub refuses does to a batch that has waited hours."""

    USED_UP = "gh: API rate limit exceeded for user ID 1. (HTTP 403)"

    def asked(self, *refusals, **flags):
        """`gh` with one refusal after another, then an answer: what it said
        and how long it waited between."""
        answers = [subprocess.CompletedProcess([], 1, "", text) for text in refusals]
        answers.append(subprocess.CompletedProcess([], 0, "the answer", ""))
        with mock.patch.object(hosted.subprocess, "run", side_effect=answers), \
                mock.patch.object(hosted.time, "sleep") as slept, \
                mock.patch.object(hosted, "say") as said, \
                mock.patch.object(hosted, "IN_THE_WORKFLOW", flags.get("there", False)):
            try:
                answer = hosted.gh("api", "x")
            except hosted.Refused as why:
                answer = str(why)
        return answer, [call.args[0] for call in slept.call_args_list], said.call_count

    def test_a_used_up_hour_is_waited_out_and_said_once(self):
        self.assertEqual(self.asked(*[self.USED_UP] * 12), ("the answer", [hosted.LIMIT_WAIT] * 12, 1))

    def test_a_limit_that_outlasts_the_hour_or_holds_a_runner_ends_it(self):
        most = hosted.LIMIT_PATIENCE // hosted.LIMIT_WAIT
        answer, slept, _ = self.asked(*[self.USED_UP] * (most + 1))
        self.assertIn("rate limit", answer)
        self.assertEqual(len(slept), most)
        answer, slept, _ = self.asked(self.USED_UP, there=True)
        self.assertIn("rate limit", answer)
        self.assertEqual(slept, [])

    def test_a_hiccup_is_asked_again_twice_and_a_wrong_request_never(self):
        self.assertEqual(self.asked("HTTP 502", "HTTP 502"), ("the answer", [5, 20], 0))
        self.assertIn("HTTP 502", self.asked(*["HTTP 502"] * 3)[0])
        answer, slept, _ = self.asked("gh: Not Found (HTTP 404)")
        self.assertIn("404", answer)
        self.assertEqual(slept, [])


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
        clocks = ["--field", "site", "--start-seed", "7", "--games", "4", "--out", "rows.jsonl"]
        hosted.check_flags([clocks], "HEAD", "clock_export")
        with self.assertRaisesRegex(hosted.Refused, "clock_export at HEAD does not read --trace$"):
            hosted.check_flags([[*clocks, "--trace"]], "HEAD", "clock_export")

    def test_a_commit_that_is_named_plays_whatever_lies_here(self):
        with self.answers(dirty=" M src/ai.rs\n"), mock.patch.object(hosted, "api"):
            self.assertEqual(hosted.commit_to_play("main"), "c" * 40)


class TheWorkflow(unittest.TestCase):
    def test_it_takes_the_inputs_that_are_sent_and_calls_what_is_there(self):
        text = WORKFLOW.read_text(encoding="utf-8")
        inputs = text.split("    inputs:\n", 1)[1].split("\npermissions:", 1)[0]
        self.assertEqual(re.findall(r"(?m)^      (\w+):$", inputs), ["batch", "commit", "program", "runners", "least", "plan"])
        self.assertIn(f"        options: [{', '.join(hosted.PROGRAMS)}]\n", text)
        self.assertIn("run-name: games ${{ contains(inputs.batch, '-needs') && inputs.batch"
                      " || format('{0}-needs{1}', inputs.batch, inputs.least) }}\n", text)
        self.assertIn("name: games-${{ matrix.runner }}\n", text)
        for flag in ("--index", "--of", "--binary", "--out", "--asked", "--least"):
            self.assertIn(flag, text)
        # A plan is a writer's text: read from the environment, never pasted into the script.
        self.assertEqual(text.count("${{ inputs.plan }}"), 1)
        self.assertIn("          PLAN: ${{ inputs.plan }}\n", text)

    def test_exact_hit_skips_sources_but_still_distributes_the_program_and_counts_runners(self):
        build = WORKFLOW.read_text(encoding="utf-8").split("\n  play:\n", 1)[0]
        steps = re.split(r"(?m)^      - ", re.sub(r"(?m)^ *#.*$", "", build))[1:]
        miss = "        if: steps.kept.outputs.cache-hit != 'true'\n"
        hit = [step for step in steps if miss not in step]
        restore, upload, reader, share = hit
        self.assertIn("id: kept", restore)
        self.assertIn("uses: actions/cache/restore@v4", restore)
        self.assertIn("uses: actions/upload-artifact@v4", upload)
        self.assertIn("uses: actions/checkout@v4", reader)
        self.assertNotIn("restore-keys:", restore)
        self.assertIn("if-no-files-found: error", upload)
        self.assertIn("sparse-checkout: tools/hosted_games.py", reader)
        self.assertIn("of-main/tools/hosted_games.py share", share)
        self.assertIn('--run "$GITHUB_RUN_ID"', share)
        self.assertEqual(steps[0], restore)
        sources, compile_step, save = (next(step for step in steps if marker in step)
                                       for marker in ("ref: ${{ inputs.commit }}", "cargo build", "actions/cache/save@"))
        self.assertLess(steps.index(sources), steps.index(compile_step))
        self.assertLess(steps.index(compile_step), steps.index(save))
        self.assertLess(steps.index(save), steps.index(upload))
        self.assertIn('strip --strip-all -o "$PROGRAM" "target/release/$PROGRAM"', compile_step)
        for step in (restore, save, upload):
            self.assertIn("path: ${{ inputs.program }}", step)
        for step in (restore, save):
            self.assertIn("key: ${{ inputs.program }}-${{ runner.os }}-${{ inputs.commit }}", step)

    def test_the_rows_name_the_commit_that_played_and_not_mains(self):
        play = WORKFLOW.read_text(encoding="utf-8").split("\n  play:\n", 1)[1]
        self.assertIn("          CIVVIS_COMMIT: ${{ inputs.commit }}\n", play)


if __name__ == "__main__":
    unittest.main()

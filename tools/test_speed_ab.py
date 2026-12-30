#!/usr/bin/env python3
"""The paired harness refuses the conclusions the prose kept having to warn about."""

from __future__ import annotations

import datetime as dt
import io
import json
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))

import speed_ab  # noqa: E402

REPO = Path(__file__).resolve().parent.parent
WORKFLOWS = REPO / ".github" / "workflows"


def workflow_text() -> str:
    """Every workflow, with comments stripped.

    Stripped for the same reason `test_ci_wiring.py` strips them: this file's
    own first draft matched `- 'tools/speed_ab.py'` inside a `paths:` filter
    and called that "wired".
    """
    return "\n".join(
        "\n".join(line.partition("#")[0]
                  for line in path.read_text(encoding="utf-8").splitlines())
        for path in sorted(WORKFLOWS.glob("*.yml")))


def gate_invocation() -> list[str]:
    """The argv `speed.yml` actually runs the harness with."""
    found = re.search(r"python3 tools/speed_ab\.py(?P<args>(?:[^\n]*\\\n)*[^\n]*)",
                      workflow_text())
    if not found:
        return []
    return found.group("args").replace("\\\n", " ").split()


def gate_flags() -> dict[str, str]:
    """`--flag value` pairs from that argv, so a shape can be compared as data."""
    argv = gate_invocation()
    return {argv[i].lstrip("-"): argv[i + 1]
            for i in range(len(argv) - 1)
            if argv[i].startswith("--") and not argv[i + 1].startswith("--")}


def a_run(cpu: float, turns: int, digest: str = "same"):
    return (cpu, digest, turns)


def a_pair(seed: int, base_cpu: float, cand_cpu: float, base_turns: int,
           cand_turns: int | None = None, agree: bool = True) -> dict:
    cand_turns = base_turns if cand_turns is None else cand_turns
    return {
        "seed": seed, "interleave": 0,
        "baseline": {"cpu": base_cpu, "turns": base_turns},
        "candidate": {"cpu": cand_cpu, "turns": cand_turns},
        "agree": agree,
        "delta_pct": speed_ab.pct(base_cpu / base_turns, cand_cpu / cand_turns),
    }


def a_result(pairs: list[dict]) -> dict:
    return speed_ab.summarise(pairs, [p["seed"] for p in pairs], 1,
                              {"start": 1.0, "peak": 1.0, "end": 1.0})


class TheBenchmarkClock(unittest.TestCase):
    def test_counts_the_childs_user_cpu_and_excludes_waiting(self):
        # Have the child report the same clock from inside. Sleeping makes
        # substituting elapsed time for CPU time an observable error.
        program = """
import os, time
time.sleep(0.2)
while os.times().user < 0.08:
    sum(i * i for i in range(10000))
print(os.times().user)
"""
        # A Windows venv can launch Python in a grandchild. Time the
        # interpreter itself, just as the benchmark runs the game directly.
        python = getattr(sys, "_base_executable", sys.executable) if sys.platform == "win32" else sys.executable
        cpu, done = speed_ab.timed_command([python, "-S", "-c", program])
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertGreater(cpu, 0)
        self.assertAlmostEqual(cpu, float(done.stdout), delta=0.05)

    def test_failed_games_keep_their_exit_status_and_diagnostic(self):
        _, done = speed_ab.timed_command([
            sys.executable, "-S", "-c", "import sys; sys.stderr.write('invalid game'); sys.exit(7)",
        ])
        self.assertEqual((done.returncode, done.stderr), (7, "invalid game"))


class TheHostCountsWhatTheClockCannotSee(unittest.TestCase):
    SAID = ("        9.01 real         8.90 user         0.08 sys\n"
            "           412345678  maximum resident set size\n"
            "        200000000000  instructions retired\n"
            "         40000000000  cycles elapsed\n")

    def test_the_two_counts_are_read_together_or_not_at_all(self):
        self.assertEqual(speed_ab.read_counts(self.SAID),
                         {"instructions": 200_000_000_000, "cycles": 40_000_000_000})
        self.assertEqual(speed_ab.read_counts(""), {})
        self.assertEqual(speed_ab.read_counts(self.SAID.split("instructions")[0]), {})

    def test_compare_carries_the_counts_to_the_printed_line(self):
        ran = {"a": (1.0, "same", 100, {"instructions": 1000, "cycles": 500}),
               "b": (1.0, "same", 100, {"instructions": 997, "cycles": 505})}
        with mock.patch.object(speed_ab, "run_once", lambda b, s, o: ran[b.name]):
            result = speed_ab.compare(Path("a"), Path("b"), [1, 2], {})
        said = speed_ab.counted(result)
        self.assertIn("instructions -0.30%", said)
        self.assertIn("cycles +1.00%", said)

    def test_a_host_that_does_not_count_prints_nothing(self):
        self.assertEqual(speed_ab.counted(a_result([a_pair(1, 1.0, 1.0, 100)])), "")


class TheReportIdentityCheck(unittest.TestCase):
    def test_the_timing_line_is_stripped_not_compared(self):
        """Two runs of the same game differ in elapsed time and nothing else."""
        a = "[12.5s] done\nRome score=17\nChina score=17"
        b = "[13.9s] done\nRome score=17\nChina score=17"
        self.assertEqual(speed_ab.report_digest(a), speed_ab.report_digest(b))

    def test_any_other_difference_is_a_different_game(self):
        a = "[12.5s] done\nRome score=17"
        b = "[12.5s] done\nRome score=18"
        self.assertNotEqual(speed_ab.report_digest(a), speed_ab.report_digest(b))


class TheTurnCountComesFromTheReport(unittest.TestCase):
    """The divisor of the primary metric, read from the game's own words.

    `standings()` in `src/main.rs` prints exactly one of three lines. All three
    are here because the metric has no meaning without one of them, and a
    fourth wording would make this harness silently wrong if it defaulted.
    """

    def test_a_victory_names_its_turn(self):
        self.assertEqual(speed_ab.turns_played(
            "[9.1s]\nWinner: Greece (player 2) by religious on turn 165\n"
            "  Rome       score=497  cities=5\n"), 165)

    def test_a_draw_names_its_turn(self):
        self.assertEqual(speed_ab.turns_played(
            "[9.1s]\nDraw: turn limit reached on turn 250\n"), 250)

    def test_an_undecided_game_names_its_turn(self):
        self.assertEqual(speed_ab.turns_played(
            "[9.1s]\nNo winner: turn 120 of 120, and no enabled victory was "
            "achieved\n"), 120)

    def test_a_report_it_cannot_read_is_a_hard_error(self):
        """⚠ Not a zero, and not a fallback to whole-game time.

        An engine wording change has to turn this red. Defaulting the divisor
        would quietly restore the mixture that `docs/SIMULATOR_PERFORMANCE.md`
        retracted a -48.7% reading over.
        """
        with self.assertRaises(SystemExit) as raised:
            speed_ab.turns_played("[9.1s]\nRome score=17\n")
        self.assertIn("no turn count", str(raised.exception))

    def test_the_score_victory_wording_is_read_too(self):
        """A game that reaches the clock announces a `score` victory, and the
        250-turn screen ends that way in about half its games."""
        self.assertEqual(speed_ab.turns_played(
            "[3.2s]\nWinner: Rome (player 0) by score on turn 40\n"), 40)


class TheArmsAlternate(unittest.TestCase):
    """Never all of A and then all of B: host load has to fall on both."""

    def _order(self, seeds, interleaves=1):
        order = []

        def fake(binary, seed, opts):
            order.append((seed, Path(binary).name))
            return a_run(1.0, 100)

        with mock.patch.object(speed_ab, "run_once", fake):
            speed_ab.compare(Path("/x/base"), Path("/x/cand"), seeds,
                             speed_ab.DEFAULTS, interleaves)
        return order

    def test_both_arms_run_on_every_seed(self):
        order = self._order([10, 11, 12])
        for seed in (10, 11, 12):
            arms = {name for s, name in order if s == seed}
            self.assertEqual(arms, {"base", "cand"}, f"seed {seed}: {order}")

    def test_the_order_flips_between_seeds(self):
        """A host drifting in one direction would otherwise always favour
        whichever arm runs second."""
        order = self._order([10, 11])
        first_of = {seed: [name for s, name in order if s == seed][0]
                    for seed in (10, 11)}
        self.assertNotEqual(first_of[10], first_of[11], order)

    def test_the_order_flips_between_interleaves_too(self):
        """Repeating a seed must not repeat its ordering, or the extra pairs
        only re-measure the same bias more precisely."""
        order = self._order([10], interleaves=2)
        self.assertEqual(len(order), 4, order)
        self.assertNotEqual(order[0][1], order[2][1], order)

    def test_more_interleaves_make_more_pairs(self):
        with mock.patch.object(speed_ab, "run_once",
                               lambda b, s, o: a_run(1.0, 100)):
            result = speed_ab.compare(Path("/x/base"), Path("/x/cand"),
                                      [10, 11, 12], speed_ab.DEFAULTS, 3)
        self.assertEqual(len(result["deltas"]), 9)
        self.assertEqual(result["interleaves"], 3)


class ThePrimaryMetricIsPerCompletedTurn(unittest.TestCase):
    """#2301: whole-game time is cost times length, and only one is overhead.

    `docs/SIMULATOR_PERFORMANCE.md` (2026-08-22) retracts a -48.7% reading of
    `precise_evacuation` because withholding it made games run 745 turns → 951.
    Per completed turn the same change is -33.3% on both revisions it was
    measured on.
    """

    def test_equal_turns_make_the_two_metrics_the_same_number(self):
        """The property a byte-identical optimization relies on. If these ever
        differ for equal turn totals, one of them is computed wrong."""
        result = a_result([a_pair(1, 100.0, 90.0, 250),
                           a_pair(2, 200.0, 180.0, 250)])
        self.assertAlmostEqual(result["per_turn_change_pct"],
                               result["change_pct"], places=9)
        self.assertEqual(result["length_change_pct"], 0.0)

    def test_a_length_change_separates_them(self):
        """The retracted reading, in miniature: the same cost per turn, over
        fewer turns, reads as a large whole-game saving and no saving at all."""
        result = a_result([a_pair(1, 100.0, 80.0, 1000, 800, agree=False)])
        self.assertAlmostEqual(result["per_turn_change_pct"], 0.0, places=9)
        self.assertAlmostEqual(result["change_pct"], -20.0, places=9)
        self.assertAlmostEqual(result["length_change_pct"], -20.0, places=9)

    def test_the_disagreement_is_printed_not_hidden(self):
        said = speed_ab.secondary(a_result(
            [a_pair(1, 100.0, 80.0, 1000, 800, agree=False)]))
        self.assertIn("DISAGREE", said)
        self.assertIn("LENGTH", said)
        self.assertIn("1000 turns", said)

    def test_agreement_is_printed_too(self):
        """Saying "these agree" is worth a line: it is what makes a
        byte-identical optimization readable at a glance."""
        said = speed_ab.secondary(a_result([a_pair(1, 100.0, 90.0, 250)]))
        self.assertIn("agree", said)
        self.assertIn("250 turns", said)


class TheGateStatisticSurvivesOneBadPair(unittest.TestCase):
    """A median, because the fleet's machines are not quiet.

    Measured on `mbp-m5-max-128` 2026-08-23 with twelve sibling agents
    building: the same binary against itself read 0.1134 s/turn at load 6 and
    0.1761 at load 94 — the absolute inflated 55% — while the interleaved
    paired delta stayed inside ±0.6%. What interleaving cannot cancel is a
    burst landing on one arm of one pair, and that is what a median can.
    """

    def _four_clean_and_one_contended(self):
        pairs = [a_pair(seed, 100.0, 100.0, 100) for seed in range(4)]
        pairs.append(a_pair(9, 100.0, 250.0, 100))
        return a_result(pairs)

    def test_one_contended_pair_does_not_move_the_median(self):
        result = self._four_clean_and_one_contended()
        self.assertAlmostEqual(result["median_pct"], 0.0, places=9)

    def test_it_does_move_the_pooled_ratio(self):
        """Which is why the pooled number is reported and not gated on."""
        result = self._four_clean_and_one_contended()
        self.assertGreater(result["per_turn_change_pct"], 25.0)

    def test_the_spread_shows_the_bad_pair(self):
        result = self._four_clean_and_one_contended()
        self.assertEqual(result["range_pct"][1], 150.0)
        self.assertGreater(result["resolution_pct"], 0.0)

    def test_a_uniform_regression_is_not_hidden_by_the_median(self):
        """The median is robust, not blind. Every pair slower is a regression
        and the statistic has to say so."""
        result = a_result([a_pair(seed, 100.0, 140.0, 100) for seed in range(5)])
        self.assertAlmostEqual(result["median_pct"], 40.0, places=9)
        self.assertTrue(speed_ab.over_budget(result, 8.0))


class TheRunReportsItsOwnConditions(unittest.TestCase):
    """A number without its conditions is not a measurement.

    That is already the perf ledger's rule for the simulator; this applies it
    to the instrument. Load average and the pair-to-pair spread go in the
    output and into every recorded row.
    """

    def test_the_load_average_is_carried_through(self):
        with mock.patch.object(speed_ab, "run_once",
                               lambda b, s, o: a_run(1.0, 100)), \
             mock.patch.object(speed_ab, "load_average", lambda: 7.5):
            result = speed_ab.compare(Path("/x/a"), Path("/x/b"), [1, 2],
                                      speed_ab.DEFAULTS)
        self.assertEqual(result["load"]["peak"], 7.5)
        self.assertEqual(result["load"]["start"], 7.5)

    def test_a_run_too_noisy_for_its_budget_says_so(self):
        """⚠ The half of the honesty that matters. A green verdict out of a run
        whose own pairs disagree by more than the budget is "not seen", not
        "not there", and the log has to distinguish those."""
        noisy = a_result([a_pair(1, 100.0, 100.0, 100),
                          a_pair(2, 100.0, 130.0, 100),
                          a_pair(3, 100.0, 70.0, 100),
                          a_pair(4, 100.0, 125.0, 100)])
        said = speed_ab.dispersion(noisy, budget=1.0)
        self.assertIn("WIDER THAN", said)
        self.assertIn("not seen", said)

    def test_a_tight_run_makes_no_such_excuse(self):
        tight = a_result([a_pair(seed, 100.0, 100.1, 100) for seed in range(5)])
        said = speed_ab.dispersion(tight, budget=8.0)
        self.assertNotIn("WIDER THAN", said)
        self.assertIn("resolves", said)

    def test_one_wild_pair_moves_the_confidence_and_not_the_verdict(self):
        """⚠ The two halves pull in opposite directions and both are wanted.

        The VERDICT must ignore a contended pair — that is why it is a median.
        The CONFIDENCE must not: at five pairs, one reading at +90% genuinely
        does mean this run could not have resolved eight percent, and a
        resolution line that shrugged that off would be the over-claim the
        line exists to prevent. So the median is unmoved and the sigma is not.
        """
        clean = [0.1, 0.0, -0.1, 0.05, 0.02]
        wild = clean[:-1] + [90.0]
        self.assertAlmostEqual(speed_ab.robust_sigma(clean), 0.0, delta=0.5)
        self.assertGreater(speed_ab.robust_sigma(wild), 5.0)
        self.assertAlmostEqual(
            a_result([a_pair(i, 100.0, 100.0 * (1 + d / 100), 100)
                      for i, d in enumerate(wild)])["median_pct"],
            0.05, delta=0.06)


class TheVerdictIsNotOverstated(unittest.TestCase):
    def _result(self, base, cand, mismatched=False):
        return a_result([a_pair(1, base, cand, 100, agree=not mismatched)])

    def test_a_change_inside_the_floor_is_not_a_result(self):
        self.assertIn("NOISE", speed_ab.verdict(self._result(100.0, 100.1)))
        self.assertIn("NOISE", speed_ab.verdict(self._result(100.0, 99.9)))

    def test_a_change_outside_the_floor_is_reported_as_one(self):
        self.assertIn("-11.", speed_ab.verdict(self._result(100.0, 89.0)))

    def test_the_floor_can_be_widened_for_a_noisier_host(self):
        """A hosted runner does not resolve a tenth of a percent, and printing
        one as a result there trains the reader to ignore the line."""
        said = speed_ab.verdict(self._result(100.0, 100.5), floor=1.0)
        self.assertIn("NOISE", said)

    def test_disagreeing_arms_beat_any_overhead_claim(self):
        """A change that alters behaviour has no overhead measurement at all,
        however large or clean the timing difference looks.

        ⚠ CHANGED 2026-08-22, AND THE HALF THAT CHANGED IS NAMED HERE. This
        test used to assert `assertNotIn("-50", said)` — that the percentage
        is withheld entirely when the arms disagree. The claim above it is
        correct and is kept intact below. Withholding the NUMBER is what could
        not survive: a promoted feature changes play by construction, so the
        reports differ by construction, and #2059 — six times slower, the
        event `docs/SIMULATOR_PERFORMANCE.md` wrote the standing rule after —
        would have been answered with a refusal and no six.

        So both statements are made, and they are different statements: this
        is not overhead and no optimization claim survives it, AND this is
        what the changed behaviour costs.
        """
        said = speed_ab.verdict(self._result(100.0, 50.0, mismatched=True))
        self.assertIn("NOT a measure of overhead", said)
        self.assertIn("no optimization claim", said)
        self.assertIn("-50.00%", said)

    def test_disagreeing_arms_exit_nonzero(self):
        with mock.patch.object(speed_ab, "run_once",
                               lambda b, s, o: a_run(1.0, 100, Path(b).name)), \
             mock.patch.object(speed_ab, "civvis_processes", lambda: 0), \
             mock.patch.object(Path, "is_file", lambda self: True):
            code = speed_ab.main(["--baseline", "/x/a", "--candidate", "/x/b",
                                  "--games", "2"])
        self.assertEqual(code, 1)


class TheHostIsWatched(unittest.TestCase):
    def test_windows_workers_can_have_quoted_paths_and_exe_suffixes(self):
        lines = r'''
"C:\CI build\gene_screen.exe" --games 2
"C:\CI build\gene_screen.exe" --analyze report.jsonl
"C:\CI build\Civvis.EXE" site-bench --turns 10
C:\CI\ai_eval.exe advanced
python.exe speed_ab.py --baseline C:\CI\gene_screen.exe --games 1
'''
        with mock.patch.object(speed_ab.subprocess, "run", return_value=mock.Mock(stdout=lines)):
            self.assertEqual(speed_ab.civvis_processes(), 3)

    def test_tournament_workers_count_once_without_the_launcher_or_analyzer(self):
        lines = ("  /tmp/bin/gene_screen --games 1 --quiet\n"
                 "gene_screen --quiet --games 625 --jobs 1\n"
                 "/tmp/gene_screen --analyze games.jsonl\n"
                 "python3 tools/speed_ab.py --baseline /tmp/gene_screen --games 2\n")
        with mock.patch.object(speed_ab.subprocess, "run", return_value=mock.Mock(stdout=lines)):
            self.assertEqual(speed_ab.civvis_processes(), 2)

    def test_other_civvis_games_are_counted(self):
        lines = ("civvis simulate --seed 1\n"
                 "/usr/bin/python3 something_else.py\n"
                 "target/ci/ai_eval advanced advanced_v1\n")
        with mock.patch.object(speed_ab.subprocess, "run",
                               lambda *a, **k: mock.Mock(stdout=lines)):
            self.assertEqual(speed_ab.civvis_processes(), 2)

    def test_an_unremarkable_process_table_is_quiet(self):
        with mock.patch.object(speed_ab.subprocess, "run",
                               lambda *a, **k: mock.Mock(stdout="zsh\nFinder\n")):
            self.assertEqual(speed_ab.civvis_processes(), 0)


class TheBudgetIsWhatMakesItAGate(unittest.TestCase):
    """`--budget` is the whole reason this harness can run unattended.

    Without it the exit code is non-zero exactly when the reports disagree —
    which is every pull request that changes how the agent plays, i.e. most of
    them. A gate wired that way is red on the ordinary case and silent on the
    dangerous one.
    """

    def _result(self, change, mismatched=False):
        return a_result([a_pair(1, 100.0, 100.0 + change, 100,
                                agree=not mismatched)])

    def test_no_budget_never_fails_on_cost(self):
        self.assertFalse(speed_ab.over_budget(self._result(900.0, True), None))

    def test_inside_the_budget_passes(self):
        self.assertFalse(speed_ab.over_budget(self._result(7.9), 8.0))

    def test_outside_the_budget_fails(self):
        self.assertTrue(speed_ab.over_budget(self._result(8.1), 8.0))

    def test_a_regression_that_also_changes_play_is_still_a_regression(self):
        """#2059 in miniature, and the only case the gate exists for."""
        self.assertTrue(speed_ab.over_budget(self._result(515.0, True), 8.0))

    def test_getting_faster_is_never_over_budget(self):
        """The boring case, which is also almost every run. A gate that fires
        here is a gate somebody turns off within a day."""
        self.assertFalse(speed_ab.over_budget(self._result(-48.7, True), 8.0))
        self.assertFalse(speed_ab.over_budget(self._result(0.0), 8.0))

    def test_an_improvement_does_not_read_as_a_regression(self):
        """It printed "done slower" for a −0.33% reading in the first
        end-to-end run of the new wording. Half of what this tool reports is
        an improvement."""
        self.assertIn("faster", speed_ab.verdict(self._result(-5.0)))
        self.assertNotIn("slower", speed_ab.verdict(self._result(-5.0)))
        self.assertIn("slower", speed_ab.verdict(self._result(+5.0)))

    def test_a_longer_game_at_the_same_cost_per_turn_is_not_over_budget(self):
        """⚠ THE WHOLE POINT OF THE NEW METRIC. Whole-game CPU here is +25%
        and the simulator did not get one instruction slower; the extra time
        is 25% more turns. `gene_screen` prices that on the play axis, and
        charging it here is how a -48.7% reading got published."""
        longer = a_result([a_pair(1, 100.0, 125.0, 1000, 1250, agree=False)])
        self.assertAlmostEqual(longer["change_pct"], 25.0, places=9)
        self.assertFalse(speed_ab.over_budget(longer, 8.0))

    def test_the_same_length_at_a_higher_cost_per_turn_is(self):
        slower = a_result([a_pair(1, 100.0, 125.0, 1000, 1000)])
        self.assertTrue(speed_ab.over_budget(slower, 8.0))


class TheGateConfirmsBeforeItBlocksAnybody(unittest.TestCase):
    """A required check that fails at random is worse than an advisory one.

    The confirmation runs a second paired block on DISJOINT seeds and the run
    fails only when both agree. It costs nothing on an ordinary pull request,
    because an ordinary pull request never reaches it.
    """

    def _main(self, cost, extra=()):
        """`cost(seed)` gives the candidate's CPU; baseline is always 100."""
        seen = []

        def fake(binary, seed, opts):
            seen.append(seed)
            base = "base" in Path(binary).name
            return a_run(100.0 if base else cost(seed), 100)

        with mock.patch.object(speed_ab, "run_once", fake), \
             mock.patch.object(speed_ab, "civvis_processes", lambda: 0), \
             mock.patch.object(Path, "is_file", lambda self: True):
            code = speed_ab.main(["--baseline", "/x/base", "--candidate",
                                  "/x/cand", "--seeds", "1", "--games", "3",
                                  "--budget", "8", *extra])
        return code, seen

    def test_a_real_regression_is_confirmed_and_fails(self):
        code, seen = self._main(lambda seed: 200.0)
        self.assertEqual(code, 1)
        self.assertEqual(sorted(set(seen)), [1, 2, 3, 4, 5, 6],
                         "the confirmation has to use a disjoint block")

    def test_one_noisy_block_alone_does_not_block_the_fleet(self):
        code, seen = self._main(lambda seed: 200.0 if seed <= 3 else 100.0)
        self.assertEqual(code, 0)
        self.assertIn(4, seen)

    def test_an_ordinary_run_never_pays_for_the_confirmation(self):
        code, seen = self._main(lambda seed: 100.0)
        self.assertEqual(code, 0)
        self.assertEqual(sorted(set(seen)), [1, 2, 3])

    def test_a_reading_is_kept_only_when_the_first_block_is_within_budget(self):
        """`speed.yml` lets a later push of the same change stand on it, so a
        regression, a cost somebody accepted and a block that needed a second
        one to clear it are each measured again."""
        with tempfile.TemporaryDirectory() as folder:
            kept = Path(folder) / "deeper" / "passed.json"
            allow = {"PR_BODY": "paired-cost: allow +100%, measured"}
            for cost, body, code in ((lambda seed: 200.0, {}, 1), (lambda seed: 200.0, allow, 0),
                                     (lambda seed: 200.0 if seed <= 3 else 100.0, {}, 0)):
                with self.subTest(body=body, code=code), mock.patch.dict(speed_ab.os.environ, body):
                    self.assertEqual(self._main(cost, ("--passed", str(kept), "--acknowledge-env", "PR_BODY"))[0], code)
                    self.assertFalse(kept.exists())
            self.assertEqual(self._main(lambda seed: 103.0, ("--passed", str(kept)))[0], 0)
            self.assertEqual(json.loads(kept.read_text(encoding="utf-8"))["median_pct"], 3.0)

    def test_no_confirm_fails_on_the_first_block(self):
        code, seen = self._main(lambda seed: 200.0, extra=("--no-confirm",))
        self.assertEqual(code, 1)
        self.assertEqual(sorted(set(seen)), [1, 2, 3])


class TheAbsoluteLedger(unittest.TestCase):
    """A relative gate cannot see drift, by construction.

    Every pull request is measured against the commit before it, so the fleet
    can lose five percent a month with every single run reading green.
    `docs/census.json` already solved this shape — record the reading, let it
    move, make the diff the signal — and this is that device for cost.
    """

    def test_a_reading_carries_the_conditions_it_was_taken_under(self):
        ledger = {"shape": {}, "readings": []}
        row = speed_ab.record_reading(
            ledger, "mbp-m5-max-128", 52.6, 600, commit="abc1234",
            note="quiet window", load={"start": 3.1, "peak": 6.4, "end": 4.0},
            spread_pct=0.31, date="2026-08-23")
        self.assertAlmostEqual(row["seconds_per_turn"], 52.6 / 600, places=6)
        self.assertEqual(row["load_peak"], 6.4)
        self.assertEqual(row["pair_spread_pct"], 0.31)
        self.assertEqual(ledger["readings"], [row])

    def test_the_newest_reading_for_a_machine_wins(self):
        ledger = {"readings": [
            {"machine": "a", "date": "2026-01-01", "seconds_per_turn": 1.0},
            {"machine": "b", "date": "2026-01-02", "seconds_per_turn": 2.0},
            {"machine": "a", "date": "2026-02-01", "seconds_per_turn": 3.0}]}
        self.assertEqual(speed_ab.newest_reading(ledger, "a")["seconds_per_turn"], 3.0)
        self.assertIsNone(speed_ab.newest_reading(ledger, "c"))

    def test_a_different_shape_is_not_drift_and_says_so(self):
        """⚠ The trap this closes: change the workflow's turn count and every
        later run silently reports a 40% "drift" against a number measured on
        a different game."""
        ledger = {"shape": {"turns": 120}, "readings": [
            {"machine": "m", "date": "2026-08-23", "seconds_per_turn": 0.088,
             "commit": "abc", "load_peak": 1.0}]}
        said = speed_ab.ledger_line(ledger, "m", 0.12, {"turns": 250},
                                    {"peak": 1.0})
        self.assertIn("NOT COMPARABLE", said)

    def test_the_same_shape_reports_drift(self):
        ledger = {"shape": {"turns": 120}, "readings": [
            {"machine": "m", "date": "2026-08-23", "seconds_per_turn": 0.100,
             "commit": "abc", "load_peak": 1.0}]}
        said = speed_ab.ledger_line(ledger, "m", 0.110, {"turns": 120},
                                    {"peak": 1.2})
        self.assertIn("+10.0%", said)

    def test_a_machine_with_no_reading_is_not_an_error(self):
        ledger = {"shape": {"turns": 120}, "readings": []}
        said = speed_ab.ledger_line(ledger, "github-ubuntu-latest", 0.1,
                                    {"turns": 120}, {"peak": 1.0})
        self.assertIn("no reading", said)

    def test_a_transcribed_reading_needs_its_provenance(self):
        """A runner measures the trunk's absolute cost on every pull request
        and cannot commit the row. Transcribing it is allowed; transcribing it
        anonymously is not."""
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "ledger.json"
            with self.assertRaises(SystemExit):
                speed_ab.main(["--baseline", "/x/a", "--candidate", "/x/b",
                               "--ledger", str(path), "--record-ledger",
                               "--ledger-machine", "github-ubuntu-latest",
                               "--ledger-cpu", "300.0", "--ledger-turns", "600"])
            code = speed_ab.main([
                "--baseline", "/x/a", "--candidate", "/x/b",
                "--ledger", str(path), "--record-ledger",
                "--ledger-machine", "github-ubuntu-latest",
                "--ledger-cpu", "300.0", "--ledger-turns", "600",
                "--ledger-commit", "5205a424", "--note", "from PR #2328 run 1"])
            self.assertEqual(code, 0)
            written = json.loads(path.read_text())
        self.assertEqual(written["readings"][0]["seconds_per_turn"], 0.5)
        self.assertEqual(written["shape"]["turns"], speed_ab.GATE_SHAPE["turns"])

    def test_recording_without_a_machine_is_refused(self):
        with mock.patch.object(Path, "is_file", lambda self: True), \
             self.assertRaises(SystemExit):
            speed_ab.main(["--baseline", "/x/a", "--candidate", "/x/b",
                           "--record-ledger"])


class TheCommittedLedgerIsWellFormed(unittest.TestCase):
    """The file itself, not the code that writes it.

    `docs/census.json`'s discipline: the number is free to move, and it cannot
    move without somebody choosing to record it. What has to hold is that every
    row says what it measured and under what conditions.
    """

    @classmethod
    def setUpClass(cls):
        cls.ledger = json.loads(speed_ab.LEDGER.read_text(encoding="utf-8"))

    def test_it_exists_and_has_readings(self):
        self.assertTrue(speed_ab.LEDGER.is_file(), speed_ab.LEDGER)
        self.assertTrue(self.ledger["readings"], "an empty ledger measures nothing")

    def test_every_reading_is_self_consistent(self):
        for row in self.ledger["readings"]:
            with self.subTest(row=row.get("date"), machine=row.get("machine")):
                self.assertGreater(row["turns"], 0)
                self.assertAlmostEqual(row["seconds_per_turn"],
                                       row["cpu_seconds"] / row["turns"],
                                       places=5)

    def test_every_reading_carries_its_conditions(self):
        """⚠ Measured 2026-08-23: the same binary at the same shape read
        0.1134 s/turn at load 6 and 0.1761 at load 94 on the same Mac. An
        absolute with no load average on it is not comparable to anything."""
        for row in self.ledger["readings"]:
            with self.subTest(row=row.get("date"), machine=row.get("machine")):
                self.assertTrue(row["machine"])
                self.assertTrue(row["commit"])
                self.assertGreater(len(row["note"]), 10,
                                   "a row nobody can source is not a baseline")
                self.assertIsNotNone(row["load_peak"])
                dt.date.fromisoformat(row["date"])

    def test_readings_are_in_the_order_they_were_taken(self):
        for machine in {row["machine"] for row in self.ledger["readings"]}:
            dates = [row["date"] for row in self.ledger["readings"]
                     if row["machine"] == machine]
            self.assertEqual(dates, sorted(dates), machine)


class TheGateIsActuallyWired(unittest.TestCase):
    """AGENTS.md: "a guard you add runs in the same change that adds it".

    `test_ci_wiring.py` checks that a tool claiming CI is *named* by some
    workflow. That is not enough here — naming it without `--budget` would run
    the harness and then ignore its verdict, the same defect one level down.
    """

    def test_a_workflow_runs_the_harness_with_a_budget(self):
        # ⚠ Anchored on `python3 …`, not on the bare path. The first draft
        # matched `- 'tools/speed_ab.py'` in the workflow's own `paths:` filter
        # and read the trailing quote as the argument list — a check that
        # passed by finding the file's NAME while the step that runs it could
        # have been deleted. Verified by deleting the step: it now fails.
        argv = gate_invocation()
        self.assertTrue(argv, "tools/speed_ab.py is named in a workflow but "
                              "never executed")
        self.assertIn("--budget", argv,
                      "the harness runs but nothing reads its verdict")

    def test_the_budget_is_tight_enough_to_be_worth_running(self):
        """#2289 shipped `--budget 50`, which cannot see the 5-10% creep that
        actually accumulates. The paired delta survived a load average of 94
        inside ±0.6%, so there is no defence left for fifty."""
        budget = float(gate_flags()["budget"])
        self.assertLessEqual(budget, 10.0)
        self.assertGreater(budget, 1.0, "below the host noise this is a "
                                        "coin-flip gate, which is worse than none")


class TheWorkflowMeasuresTheScreensShape(unittest.TestCase):
    """The gate's shape is data in two files, and they have to be one shape.

    #2301: 87% of `precise_evacuation`'s bill is on minor seats, so the
    city-state count is the leg that decides whether this gate can see the
    cost that dominates the fleet's compute. #2289 measured six of them; the
    screen plays nine.
    """

    def test_the_map_row_is_the_screens_own(self):
        flags = gate_flags()
        self.assertEqual(flags["width"], "74")
        self.assertEqual(flags["height"], "46")
        self.assertEqual(flags["city-states"], "9")
        self.assertEqual(flags["players"], "6")
        self.assertEqual(flags["speed"], "online")
        self.assertEqual(flags["map"], "continents")
        # ⚠⚠ The sixth leg. Without it `simulate` defaults to a GLOBE
        # (`MapTopology::Planet`) while the screen plays `MapTopology::default()`
        # — Flat — so every reading this gate ever took was of a different game
        # than the batch it protects.
        self.assertEqual(flags["shape"], "flat")

    def test_the_screen_constants_say_the_same_thing(self):
        """Read from `gene_screen.rs`, so moving the screen moves this gate or
        turns it red. A hand-copied shape is right on the day it is written."""
        source = (REPO / "src" / "bin" / "gene_screen.rs").read_text(encoding="utf-8")
        constants = dict(re.findall(
            r"const SCREEN_(\w+):\s*\w+\s*=\s*([A-Za-z:]+|\d+)\s*;", source))
        flags = gate_flags()
        self.assertEqual(constants["PLAYERS"], flags["players"])
        self.assertEqual(constants["WIDTH"], flags["width"])
        self.assertEqual(constants["HEIGHT"], flags["height"])
        self.assertEqual(constants["CITY_STATES"], flags["city-states"])
        self.assertEqual(constants["MAP"], "MapScript::Continents")

    def test_the_topology_is_derived_from_the_source_not_pinned_here(self):
        """★★★ THE LEG THAT WAS NEVER READ. `gene_screen` builds its world
        through `GameOptions`, which names no topology, so it plays the enum's
        own `#[default]`; `civvis simulate` defaults the other way. There is one
        derivation of that in the tree — `profile_civvis.screen_topology` — and
        this gate's literal has to agree with it, or the two performance
        instruments measure two different programs again.
        """
        import profile_civvis
        derived = profile_civvis.screen_topology(REPO)
        self.assertEqual(derived, speed_ab.GATE_SHAPE["shape"])
        self.assertEqual(derived, gate_flags()["shape"])

    def test_the_measured_command_carries_the_topology(self):
        """A shape leg that never reaches argv is a comment. This is the check
        that the flag is actually passed to the binary."""
        source = (Path(speed_ab.__file__)).read_text(encoding="utf-8")
        self.assertIn('"--shape", opts["shape"]', source)

    def test_the_tools_defaults_are_the_workflows_arguments(self):
        """Two places holding one shape is one place too many unless something
        compares them."""
        flags = gate_flags()
        for name, value in speed_ab.GATE_SHAPE.items():
            with self.subTest(leg=name):
                self.assertEqual(flags[name.replace("_", "-")], str(value))
        self.assertEqual(int(flags["seeds"]), speed_ab.GATE_SEEDS)
        self.assertEqual(int(flags["games"]), speed_ab.GATE_GAMES)
        self.assertEqual(int(flags["interleaves"]), speed_ab.GATE_INTERLEAVES)

    def test_the_committed_ledger_measures_that_same_shape(self):
        """⚠ THE DEFECT THIS EXISTS FOR, and `main` took the same species of
        it on 2026-08-23: `17a27004` landed a generated ranking out of step
        with its generator and failed six tests every PR inherits (#2336). An
        absolute cost recorded at one shape and a gate running another is that
        defect with no test in front of it — the drift line would compare two
        different games and call the difference regression."""
        ledger = json.loads(speed_ab.LEDGER.read_text(encoding="utf-8"))
        flags = gate_flags()
        expected = speed_ab.ledger_shape(
            int(flags["seeds"]), int(flags["games"]), int(flags["interleaves"]),
            {name: type(value)(flags[name.replace("_", "-")])
             for name, value in speed_ab.GATE_SHAPE.items()})
        self.assertEqual(ledger["shape"], expected)

    def test_enough_pairs_for_the_median_to_mean_something(self):
        """A median of two is a mean, and a spread of two pairs is a guess."""
        pairs = int(gate_flags()["games"]) * int(gate_flags()["interleaves"])
        self.assertGreaterEqual(pairs, 4)


class TheCheckAlwaysReportsAVerdict(unittest.TestCase):
    """What has to be true before `paired-cost` can ever become required.

    `required_check_state` in `tools/civvis_collab.py` reads a required check
    with no run as *pending* and a `skipped` conclusion as a failure. So a
    `paths:` filter, or a job-level `if:`, turns promotion into a fleet-wide
    hang on every documentation-only pull request. The scope decision lives in
    the first step instead, which always succeeds.

    Two heads are let off, and `LET_OFF` is the only condition allowed. The
    empty claim commit that opens a task's pull request changes no file, so it
    is never shipped, and `cargo-test` has long been skipped on it too. A
    draft is measured when it is marked ready, and until then `NAME` keeps its
    skipped job from being read as the verdict.
    """

    DRAFT = "github.event.pull_request.draft"
    EXPERIMENT = "startsWith(github.event.pull_request.title, 'Experiment')"
    LET_OFF = ("    if: (github.event.action != 'opened' || github.event.pull_request.changed_files > 0) "
               f"&& (!{DRAFT} || {EXPERIMENT})\n")
    NAME = (f"    name: ${{{{ {DRAFT} && !{EXPERIMENT} "
            "&& '%s waits until the pull request is ready' || '%s' }}\n")

    @classmethod
    def setUpClass(cls):
        cls.raw = (WORKFLOWS / "speed.yml").read_text(encoding="utf-8")
        cls.body = "\n".join(line.partition("#")[0]
                             for line in cls.raw.splitlines())
        # The scope decision both jobs take, since there are two of them.
        cls.scope = (REPO / ".github" / "actions" / "paired-cost-scope"
                     / "action.yml").read_text(encoding="utf-8")

    def test_the_trigger_has_no_paths_filter(self):
        trigger = self.body.split("jobs:")[0]
        self.assertNotIn("paths:", trigger)

    def test_a_pull_request_is_measured_when_it_is_ready_and_once(self):
        """Every task PR here opens as a draft and `ship` marks it ready,
        seconds after it pushes. While the push and the transition both
        measured, the push's run was cancelled and begun again (39 of the 60
        pull requests merged before 2026-12-13). Now the transition measures
        and the push of a draft does not, so both halves are held here: with
        the transition gone no draft would ever get its reading, and with
        drafts measured again a head would be measured twice.
        """
        trigger = self.body.split("jobs:")[0]
        self.assertEqual(self.body.count(self.LET_OFF), 2)
        types = re.search(r"pull_request:\n\s+types: \[([^\]]*)\]", trigger)
        self.assertIsNotNone(types, "the types are named, in one list")
        self.assertEqual(sorted(name.strip() for name in types.group(1).split(",")),
                         ["opened", "ready_for_review", "reopened", "synchronize"],
                         "naming any type drops the defaults; name them all")
        self.assertNotIn("edited", trigger,
                         "a ten-minute job on every body edit is how "
                         "overwrite-guard ends up cancelled half the time")

    def test_the_job_is_never_skipped_wholesale(self):
        job = self.body.split("paired-cost:")[1].split("steps:")[0]
        self.assertEqual(job.count(self.LET_OFF), 1)
        self.assertNotIn("if:", job.replace(self.LET_OFF, ""),
                         "a skipped job reports `skipped`, which "
                         "required_check_state reads as a failure")

    def test_a_drafts_skipped_job_is_not_called_by_the_required_name(self):
        """GitHub shows a skipped job by its name's expression, unevaluated
        (#10001, 2026-12-25), and counts a skipped check as satisfied. Neither
        that text nor what it would say on a draft is a check `ship` knows, so
        the check is absent, and `ship` waits; and it keeps a draft's gate run
        without it."""
        sys.path.insert(0, str(REPO / "tools"))
        import civvis_collab as collab  # noqa: PLC0415

        self.assertIn("paired-cost", collab.STARTED_BY_READY)
        self.assertLessEqual(collab.STARTED_BY_READY, set(collab.REQUIRED_CHECKS))
        known = {*collab.REQUIRED_CHECKS, *collab.FOLDED_CHECKS, *collab.ADVISORY_CHECKS}
        for name in ("paired-cost", "paired-cost-baseline"):
            line = self.NAME % (name, name)
            with self.subTest(job=name):
                self.assertEqual(self.body.count(line), 1)
                shown = line.split("${{ ")[1].split(" }}")[0]
                self.assertNotIn(shown, known)
                self.assertNotIn(re.findall(r"'([^']*)'", shown)[1], known)
        # What `ship` makes of such a head: not a pass, and not a failure.
        rows = [{"name": name, "status": "COMPLETED", "conclusion": "SUCCESS", "startedAt": "2026-12-25T19:00:00Z"}
                for name in collab.REQUIRED_CHECKS if name != "paired-cost"]
        rows.append({"name": shown, "status": "COMPLETED", "conclusion": "SKIPPED", "startedAt": "2026-12-25T19:01:00Z"})
        self.assertEqual(collab.required_check_state(rows), ("pending", ["paired-cost"]))

    def test_the_scope_step_gates_the_expensive_part(self):
        self.assertIn("steps.scope.outputs.measure == 'true'", self.body)
        self.assertIn('run: python3 tools/engine_change.py "$BASELINE" >> "$GITHUB_OUTPUT"\n', self.scope)
        self.assertIn("value: ${{ steps.verdict.outputs.measure }}", self.scope)
        # Every step that compiles, transfers or measures is behind it, in
        # both jobs: only the checkout (and the git objects it starts from)
        # and the decision itself always run.
        for step in self.body.split("\n      - ")[1:]:
            first = step.splitlines()[0]
            if first in ("uses: actions/checkout@v4", "id: objects") or "Is there anything to measure?" in first:
                continue
            with self.subTest(step=first):
                self.assertIn("if: steps.scope.outputs.measure == 'true'", step)

    def test_both_jobs_take_the_one_scope_decision(self):
        self.assertEqual(
            self.body.count("uses: ./.github/actions/paired-cost-scope"), 2)
        self.assertNotIn("grep -qE", self.body)
        # A workflow's own `run:` has no `pipefail`; a composite action's
        # `shell: bash` does, and under it `grep -q` leaving early can turn a
        # match into "nothing to measure".
        self.assertNotIn("shell: bash\n", self.scope)
        self.assertEqual(self.scope.count("shell: bash -e {0}\n"), 3)

    def test_a_change_that_passed_is_kept_and_read_under_one_name(self):
        """Kept only by a run within its budget, read by both jobs through the
        one scope step, and never by a partial name: `restore-keys` would take
        another change's pass for this one's."""
        kept = self.body.split("uses: actions/cache/save@v4\n")
        self.assertEqual(len(kept), 2)
        self.assertIn("hashFiles('target/paired-cost-passed.json') != ''", kept[0].splitlines()[-2])
        read = self.scope.split("uses: actions/cache/restore@v4\n")
        self.assertEqual(len(read), 2)
        for part in (kept[1], read[1]):
            lines = [line.strip() for line in part.splitlines()[:3]]
            self.assertEqual(lines, ["with:", "path: target/paired-cost-passed.json",
                                     "key: paired-cost-passed-${{ steps.scope.outputs.change }}"])
        self.assertNotIn("restore-keys", self.scope)
        self.assertEqual(gate_flags()["passed"], "target/paired-cost-passed.json")

    def test_what_the_scope_step_decides(self):
        """The last step's own script, run on each pair of answers."""
        script = self.scope.split("      id: verdict\n")[1].split("run: |\n")[1]
        with tempfile.TemporaryDirectory() as folder:
            (Path(folder) / "target").mkdir()
            (Path(folder) / "target/paired-cost-passed.json").write_text('{"median_pct": 0.4}\n', encoding="utf-8")
            for measure, passed, expected in (("true", "true", "false"), ("true", "", "true"), ("true", "false", "true"),
                                              ("false", "", "false"), ("false", "true", "false")):
                with self.subTest(measure=measure, passed=passed):
                    out = Path(folder) / "out"
                    out.write_text("", encoding="utf-8")
                    done = subprocess.run(["bash", "-e", "-c", script], cwd=folder, capture_output=True, text=True,
                                          env={"PATH": "/usr/bin:/bin", "MEASURE": measure, "PASSED": passed,
                                               "GITHUB_OUTPUT": str(out)})
                    self.assertEqual((done.returncode, out.read_text(encoding="utf-8")), (0, f"measure={expected}\n"))
                    self.assertEqual("median_pct" in done.stdout, (measure, passed) == ("true", "true"))

    def test_the_baseline_is_built_beside_the_candidate_and_read_before_use(self):
        """`paired-cost` is the required name, so it waits on no other job;
        it reads the baseline job's verdict itself, then takes its binary."""
        sys.path.insert(0, str(REPO / "tools"))
        import civvis_collab as collab  # noqa: PLC0415

        jobs = self.body.split("\n  paired-cost-baseline:\n")
        self.assertEqual(len(jobs), 2)
        candidate, baseline = jobs
        candidate = candidate.split("\n  paired-cost:\n")[1]
        for name, job in (("paired-cost", candidate), ("paired-cost-baseline", baseline)):
            with self.subTest(job=name):
                self.assertNotIn("\n    needs:", "\n" + job)
                self.assertNotIn("\n    if:", "\n" + job.replace(self.LET_OFF, "", 1))
                self.assertNotIn("\n    name:", "\n" + job.replace(self.NAME % (name, name), "", 1))
                self.assertIn("cargo build --profile ci --bin civvis --locked", job)
                self.assertIn("ref: ${{ github.sha }}", job)
        self.assertIn('git checkout --detach "$BASELINE"', baseline)
        self.assertNotIn("git checkout --detach", candidate)
        # Both are the program of the raced commands (`tools/speed_program.py`),
        # by one tool, the candidate's, and at the same settings: two builds
        # that differ in more than their source race more than the source.
        built = [job.index("speed_program.py") for job in (candidate, baseline)]
        self.assertTrue(all(at < job.index("cargo build --profile ci") for at, job in zip(built, (candidate, baseline))))
        self.assertLess(baseline.index('cp tools/speed_program.py "$RUNNER_TEMP/speed_program.py"'),
                        baseline.index('git checkout --detach "$BASELINE"'))
        self.assertIn('python3 "$RUNNER_TEMP/speed_program.py" "$PWD"\n', baseline)
        self.assertEqual([re.findall(r"RUSTFLAGS: (.*)", job) for job in (candidate, baseline)],
                         [["--cap-lints allow"]] * 2)
        settings = [re.findall(r"(?m)^ +(CARGO_(?:PROFILE_\w+|INCREMENTAL): .*)$", job) for job in (candidate, baseline)]
        self.assertEqual(settings, [["CARGO_INCREMENTAL: 0", 'CARGO_PROFILE_CI_LTO: "off"']] * 2)
        order = [candidate.index(marker) for marker in (
            "- name: Build the candidate",
            "run: python3 tools/ci_gate.py --needs paired-cost-baseline",
            "- uses: actions/download-artifact@v4",
            "diff <(rustc -Vv) /tmp/paired-cost-baseline/civvis.rustc",
            "python3 tools/speed_ab.py")]
        self.assertEqual(order, sorted(order))
        self.assertIn("rustc -Vv > target/ci/civvis.rustc", baseline)
        self.assertRegex(candidate, r"permissions:\n      contents: read\n\s+actions: read")
        # One artifact name on both sides, and a missing binary is an error.
        self.assertEqual(self.body.count("name: paired-cost-baseline"), 2)
        self.assertIn("if-no-files-found: error", baseline)
        self.assertEqual(collab.FOLDED_CHECKS.get("paired-cost-baseline"), "paired-cost")

    def test_only_a_main_that_does_not_compile_leaves_nothing_to_compare(self):
        """The baseline's own script, with programs that answer as told: the
        pull request that repairs `main` is let through, and no other fault of
        a build is taken for `main`'s."""
        script = self.body.split("- name: Build the baseline")[1].split("run: |\n")[1].split("\n      - ")[0]
        refused = "error: could not compile `civvis-world` (lib) due to 1 previous error"
        killed = "error: could not compile `civvis` (bin)\n\nCaused by:\n  (signal: 9, SIGKILL: kill)"
        cases = (("it builds", 0, 0, "", 0, "civvis.rustc"),
                 ("main is refused", 101, 101, refused, 0, "main-does-not-compile"),
                 ("only the rewritten program is refused", 101, 0, "", 1, None),
                 ("the runner killed the compiler", 101, 101, killed, 1, None))
        for name, build, check, said, status, left in cases:
            with self.subTest(name), tempfile.TemporaryDirectory() as folder:
                tools = Path(folder) / "bin"
                tools.mkdir()
                (Path(folder) / "tools").mkdir()
                (Path(folder) / "tools/speed_program.py").write_text("", encoding="utf-8")
                (Path(folder) / "target/ci").mkdir(parents=True)
                for program, text in (
                        ("git", "exit 0"), ("python3", "exit 0"), ("rustc", "echo rustc"),
                        ("cargo", f'if [ "$1" = build ]; then exit {build}; fi\n'
                                  f"text='{said}'\n"
                                  # Coloured unless told not to, as on a runner.
                                  '[[ "$*" == *"--color never"* ]] || text="${text/error:/$(printf "\\033[1merror\\033[0m:")}"\n'
                                  f'echo "$text" >&2\nexit {check}')):
                    (tools / program).write_bytes(f"#!/bin/bash\n{text}\n".encode())
                    (tools / program).chmod(0o755)
                # Set PATH inside bash. Git Bash prepends the real git to an
                # inherited PATH, and a drive letter splits at the colon.
                body = 'export PATH="$PWD/bin:/usr/bin:/bin"\n' + script
                done = subprocess.run(["bash", "-e", "-c", body], cwd=folder, capture_output=True, text=True,
                                      env={"PATH": "/usr/bin:/bin", "BASELINE": "main",
                                           "RUNNER_TEMP": folder})
                self.assertEqual(done.returncode, status, done.stdout + done.stderr)
                self.assertEqual([file.name for file in (Path(folder) / "target/ci").iterdir()],
                                 [left] if left else [])

    def test_a_main_without_a_speed_is_said_and_skips_only_the_comparison(self):
        step = self.body.split("- name: Does main compile?\n")[1]
        script = step.split("run: |\n")[1].split("\n      - ")[0]
        for broken in (False, True):
            with self.subTest(broken=broken), tempfile.TemporaryDirectory() as folder:
                if broken:
                    (Path(folder) / "main-does-not-compile").write_text("error\n", encoding="utf-8")
                out = Path(folder) / "out"
                done = subprocess.run(["bash", "-e", "-c", script], capture_output=True, text=True,
                                      env={"PATH": "/usr/bin:/bin", "BASELINE": "abc", "BUILT": folder,
                                           "GITHUB_OUTPUT": str(out)})
                self.assertEqual((done.returncode, out.read_text(encoding="utf-8")),
                                 (0, f"compiles={'false' if broken else 'true'}\n"))
                self.assertEqual("was not measured" in done.stdout, broken)
        asked = "steps.main.outputs.compiles == 'true'"
        self.assertEqual([part.splitlines()[0] for part in self.body.split("\n      - name: ")[1:] if asked in part],
                         ["Put the baseline beside the candidate",
                          "Paired cost against the main this pull request is merged with"])

    def test_it_is_required_and_this_file_knows_it(self):
        """⚠ Advisory, it could not do the job it exists for.

        `ship` waits on `REQUIRED_CHECKS` and merges without reading anything
        else, so #2059 would have merged again with a red advisory X beside
        it. The three properties that make requiring it safe are each pinned
        by a test in this class: it always reports, its verdict is a median
        confirmed on a second disjoint block, and an intended cost can be
        acknowledged in the pull request body.
        """
        sys.path.insert(0, str(REPO / "tools"))
        import civvis_collab as collab  # noqa: PLC0415

        self.assertIn("paired-cost", collab.REQUIRED_CHECKS)
        self.assertNotIn("paired-cost", collab.ADVISORY_CHECKS)


class TheRequiredGateHasAWayToSayYes(unittest.TestCase):
    """A promoted feature is a performance event by definition.

    So a blocking cost gate WILL fire on an intended cost, and one with no way
    to accept that cost is a gate somebody deletes the first Friday it is
    inconvenient. `tools/overwrite_guard.py` already established the shape of
    the answer here: a line in the pull request body. The reason is mandatory,
    because that sentence — the number, and why it is worth paying — is exactly
    the one #2059 never wrote.
    """

    def test_a_reason_is_an_acknowledgement(self):
        self.assertEqual(
            speed_ab.acknowledged(
                "## What changed\nthing\n\npaired-cost: allow +31%/turn, the "
                "envelope cache is the point\n"),
            "+31%/turn, the envelope cache is the point")

    def test_a_bare_marker_is_not(self):
        """A token anybody can paste without thinking gates nothing."""
        self.assertIsNone(speed_ab.acknowledged("paired-cost: allow\n"))
        self.assertIsNone(speed_ab.acknowledged("paired-cost: allow   \n"))

    def test_an_unmarked_body_is_not(self):
        self.assertIsNone(speed_ab.acknowledged("we made it faster, honest"))
        self.assertIsNone(speed_ab.acknowledged(None))

    def test_a_body_that_only_discusses_the_marker_is_not(self):
        """Writing about a switch must not flip it.

        The original pattern anchored with `^[ \t]*`, which permits arbitrary
        indentation — and four spaces is a Markdown code block. Every body here
        carries the marker with a reason, so each one acknowledged the gate
        before #2341; each is documentation, not a decision.
        """
        for body in (
            "the `paired-cost: allow <reason>` line accepts an intended cost",
            "Add:\n\n    paired-cost: allow +31%, the cache is the point\n",
            "Add:\n\n```\npaired-cost: allow +31%, the cache is the point\n```\n",
            "~~~text\npaired-cost: allow +31%, the cache is the point\n~~~\n",
            "> paired-cost: allow +31%, the cache is the point\n",
            "<!-- paired-cost: allow left in the template -->\n",
        ):
            with self.subTest(body=body.splitlines()[0][:40]):
                self.assertIn("paired-cost: allow", body,
                              "fixture no longer carries the marker")
                self.assertIsNone(speed_ab.acknowledged(body))

    def test_a_list_bullet_is_still_an_acknowledgement(self):
        """The ownership block this line joins is a bulleted list."""
        self.assertEqual(
            speed_ab.acknowledged("- paired-cost: allow +31%, the cache\n"),
            "+31%, the cache")

    def test_an_acknowledged_cost_passes_without_a_second_measurement(self):
        seen = []

        def fake(binary, seed, opts):
            seen.append(seed)
            return a_run(100.0 if "base" in Path(binary).name else 300.0, 100)

        with mock.patch.object(speed_ab, "run_once", fake), \
             mock.patch.object(speed_ab, "civvis_processes", lambda: 0), \
             mock.patch.object(Path, "is_file", lambda self: True), \
             mock.patch.dict(speed_ab.os.environ,
                             {"PR_BODY": "paired-cost: allow +200%, measured"}):
            code = speed_ab.main(["--baseline", "/x/base", "--candidate",
                                  "/x/cand", "--seeds", "1", "--games", "3",
                                  "--budget", "8", "--acknowledge-env", "PR_BODY"])
        self.assertEqual(code, 0)
        self.assertEqual(sorted(set(seen)), [1, 2, 3],
                         "an acknowledged cost should not pay for a "
                         "confirmation block it cannot change")

    def test_without_the_marker_the_same_run_fails(self):
        with mock.patch.object(
                speed_ab, "run_once",
                lambda b, s, o: a_run(100.0 if "base" in Path(b).name else 300.0, 100)), \
             mock.patch.object(speed_ab, "civvis_processes", lambda: 0), \
             mock.patch.object(Path, "is_file", lambda self: True), \
             mock.patch.dict(speed_ab.os.environ, {"PR_BODY": "no marker here"}):
            code = speed_ab.main(["--baseline", "/x/base", "--candidate",
                                  "/x/cand", "--seeds", "1", "--games", "3",
                                  "--budget", "8", "--acknowledge-env", "PR_BODY"])
        self.assertEqual(code, 1)

    def test_the_workflow_offers_the_hatch(self):
        """A required gate whose escape hatch is not wired is a required gate
        with no escape hatch."""
        argv = gate_invocation()
        self.assertIn("--acknowledge-env", argv)
        variable = argv[argv.index("--acknowledge-env") + 1]
        raw = (WORKFLOWS / "speed.yml").read_text(encoding="utf-8")
        self.assertRegex(raw, rf"{variable}: \$\{{\{{ github.event.pull_request.body")


SITE_REPORT = """[{total}s]
[turns 1-10: 10 frames, 54.0 ms a frame, 111 KB a document; majors {majors}s, \
city-states and barbarians 0.050s, documents 0.320s]
[all: majors {majors}s, city-states and barbarians 0.050s, documents 0.320s]
checkpoint 11: save {save}, document 00000000deadbeef
No winner: turn 11 of 500, and no enabled victory was achieved
  1. Rome  score 12
"""


class TheSiteWorkloadPlaysTheSitesWorld(unittest.TestCase):
    """The gate's world is the gene screen's. A visitor's browser runs another
    one, and a change that only that world pays for read as noise here."""

    def test_it_runs_the_site_bench_and_no_screen_shape(self):
        binary = Path("/x/civvis")
        command = speed_ab.game_command(binary, 7, dict(speed_ab.DEFAULTS, workload="site"))
        self.assertEqual(command, [str(binary), "site-bench", "--seed", "7",
                                   "--turns", str(speed_ab.DEFAULTS["turns"])])

    def test_the_gate_still_plays_the_screens_shape(self):
        """`compare` is handed `DEFAULTS` with no workload in it by every
        caller written before this one, and must keep meaning the screen."""
        for opts in (speed_ab.DEFAULTS, dict(speed_ab.DEFAULTS, workload="screen")):
            command = speed_ab.game_command(Path("/x/civvis"), 7, opts)
            self.assertEqual(command[1], "simulate")
            for flag in ("--players", "--width", "--height", "--city-states",
                         "--speed", "--map", "--shape", "--jobs"):
                self.assertIn(flag, command)
        self.assertNotIn("--workload", gate_invocation(),
                         "the CI gate measures the screen's shape")

    def test_the_gate_keeps_the_ai_its_budget_was_learned_on(self):
        """`simulate` seats the shipped AI unless asked for the bare one. A build from
        before it could be asked seats no other, and refuses the option."""
        with tempfile.TemporaryDirectory() as folder:
            for text, seats in ((b"--jobs --genome", ["--genome", "stock"]), (b"--jobs", [])):
                binary = Path(folder) / f"civvis{len(seats)}"
                binary.write_bytes(text)
                command = speed_ab.game_command(binary, 7, speed_ab.DEFAULTS)
                self.assertEqual(command[command.index("--shape") + 2:], seats)

    def test_a_site_report_hashes_its_game_and_not_its_clock(self):
        fast = SITE_REPORT.format(total="1.000", majors="0.200", save="aa")
        slow = SITE_REPORT.format(total="9.000", majors="7.000", save="aa")
        other = SITE_REPORT.format(total="1.000", majors="0.200", save="ab")
        self.assertEqual(speed_ab.report_digest(fast), speed_ab.report_digest(slow))
        self.assertNotEqual(speed_ab.report_digest(fast),
                            speed_ab.report_digest(other),
                            "a different checkpoint is a different game")
        self.assertEqual(speed_ab.turns_played(fast), 11)

    def test_every_line_the_engine_times_is_a_line_this_tool_strips(self):
        """The engine's half of that contract, read from its source: a line of
        `site-bench` output that carries a time and did not match
        `TIMING_LINE` would make two runs of one binary disagree."""
        source = (REPO / "src" / "main.rs").read_text(encoding="utf-8")
        body = source[source.index("fn site_bench_command"):]
        body = body[:body.index("\n}\n")]
        formats = [re.sub(r"\\\n\s*", "", literal) for literal in
                   re.findall(r'(?<![a-z])println!\(\s*"((?:[^"\\]|\\[\s\S])*)"', body)]
        self.assertGreaterEqual(len(formats), 4, formats)
        timed = [text for text in formats if "s" in text and "{:.3}" in text]
        self.assertGreaterEqual(len(timed), 3, formats)
        for text in timed:
            self.assertTrue(speed_ab.TIMING_LINE.match(text), text)
        # Anything else in brackets is a count that differs between two
        # builds playing one game, and has to be stripped with the times.
        for text in formats:
            if text not in timed:
                self.assertTrue(text.startswith("checkpoint ")
                                or speed_ab.TIMING_LINE.match(text), text)

    def test_a_binary_older_than_the_command_is_recognised(self):
        """`civvis nonsense` prints the usage line and exits 0, so an old base
        commit would otherwise be timed playing nothing."""
        usage = mock.Mock(returncode=0, stdout="usage: civvis <simulate|soak>\n")
        real = mock.Mock(returncode=0, stdout=SITE_REPORT.format(
            total="1.000", majors="0.200", save="aa"))
        with mock.patch.object(speed_ab.subprocess, "run", return_value=usage):
            self.assertFalse(speed_ab.knows_site_bench(Path("/x/old")))
        with mock.patch.object(speed_ab.subprocess, "run", return_value=real):
            self.assertTrue(speed_ab.knows_site_bench(Path("/x/new")))
        with mock.patch.object(speed_ab.subprocess, "run",
                               side_effect=OSError("not executable")):
            self.assertFalse(speed_ab.knows_site_bench(Path("/x/broken")))

    def test_the_gate_prints_a_site_reading_and_never_judges_by_it(self):
        """Advisory: the reading is a sentence in the log. A site workload
        that reads three times slower leaves the gate's exit code alone."""
        asked = []

        def fake_compare(baseline, candidate, seeds, opts, interleaves=1):
            asked.append(opts.get("workload", "screen"))
            slow = 3.0 if opts.get("workload") == "site" else 1.0
            return a_result([a_pair(seed, 1.0, slow, 100) for seed in seeds])

        with tempfile.TemporaryDirectory() as scratch:
            binaries = [Path(scratch) / name for name in ("base", "cand")]
            for binary in binaries:
                binary.write_text("")
            with mock.patch.object(speed_ab, "compare", fake_compare), \
                    mock.patch.object(speed_ab, "knows_site_bench",
                                      lambda binary: True), \
                    mock.patch("sys.stdout", new_callable=io.StringIO) as out:
                code = speed_ab.main(["--baseline", str(binaries[0]),
                                      "--candidate", str(binaries[1]),
                                      "--budget", "8"])
        self.assertEqual(code, 0, out.getvalue())
        self.assertEqual(asked, ["screen", "site"])
        self.assertIn("site workload (advisory", out.getvalue())
        self.assertIn("+200.00%", out.getvalue())

    def test_a_base_commit_without_the_command_is_said_not_guessed(self):
        with mock.patch.object(speed_ab, "knows_site_bench", lambda binary: False):
            lines = speed_ab.site_advisory(Path("/x/a"), Path("/x/b"))
        self.assertEqual(len(lines), 1)
        self.assertIn("predates", lines[0])

    def test_a_failed_site_run_is_a_sentence_not_a_failed_job(self):
        def broken(*args, **kwargs):
            raise SystemExit("/x/b exited 101 on seed 7")

        with mock.patch.object(speed_ab, "knows_site_bench", lambda binary: True), \
                mock.patch.object(speed_ab, "compare", broken):
            lines = speed_ab.site_advisory(Path("/x/a"), Path("/x/b"))
        self.assertIn("exited 101", lines[0])

    def test_a_site_reading_is_not_written_into_the_screens_ledger(self):
        with self.assertRaises(SystemExit) as refused:
            speed_ab.main(["--baseline", "/x/a", "--candidate", "/x/b",
                           "--workload", "site", "--record-ledger",
                           "--ledger-machine", "here"])
        self.assertIn("ledger holds the screen's shape", str(refused.exception))


class TournamentWorkload(unittest.TestCase):
    def setUp(self):
        self.opts = dict(speed_ab.DEFAULTS, players=2, turns=250, workload="tournament")
        self.seed = 8
        self.header = {k: self.opts[k] for k in speed_ab.DEFAULTS if k != "shape"}
        self.header.update(kind="header", design="independent", all_seats=True,
                           randomize_civs=True, start_seed=self.seed, rivals="",
                           genes=["g", "h"], prior=[0.25, 0.75],
                           victories="science,culture,religious,diplomatic,domination,score",
                           victory_mask="cycle:none,diplomatic,diplomatic+religious",
                           victory_mask_games={"diplomatic+religious": 1},
                           build=dict(genes_sha256="registry", binary_sha256="old"))
        self.rows = [dict(kind="game", game=0, seed=self.seed, seat=i, genome="01",
                          win=i == 1, winner=1, victory="culture", turn=198,
                          player_target="religion", victories_off=["diplomatic", "religious"],
                          score=12, cpu_secs=5.0, secs=6.0) for i in range(2)]

    def write(self, path, rows):
        path.write_text("".join(json.dumps(r) + "\n" for r in [self.header, *rows]),
                        encoding="utf-8")

    def read(self, rows):
        with tempfile.TemporaryDirectory() as root:
            path = Path(root) / "rows.jsonl"
            self.write(path, rows)
            return speed_ab.tournament_report(path, self.seed, self.opts)

    def test_only_clocks_build_identity_and_row_order_can_vary(self):
        first, turns = self.read(self.rows)
        self.assertEqual(turns, 198)
        self.header["build"].update(binary_sha256="new", commit="different",
                                    commit_source="git", dirty=True)
        self.rows[0].update(cpu_secs=4.0, secs=8.0)
        self.assertEqual(self.read(self.rows[::-1])[0], first)
        for change in [dict(score=13), dict(genome="10"), dict(player_target="science"),
                       dict(extra_stat=1)]:
            self.assertNotEqual(self.read([self.rows[0], dict(self.rows[1], **change)])[0], first)
        self.header["prior"][0] = 0.05
        self.assertNotEqual(self.read(self.rows)[0], first)
        self.header["prior"][0] = 0.25
        self.header["build"]["genes_sha256"] = "other"
        self.assertNotEqual(self.read(self.rows)[0], first)

    def test_all_masks_are_checked_even_if_both_builds_write_the_same_error(self):
        for seed, mask in enumerate(["none", "diplomatic", "diplomatic+religious"], start=9):
            self.seed = seed
            self.header.update(start_seed=seed, victory_mask_games={mask: 1})
            for row in self.rows:
                row.update(seed=seed)
                if mask == "none":
                    row.pop("victories_off")
                else:
                    row.update(victories_off=mask.split("+"))
            self.assertEqual(self.read(self.rows)[1], 198)
            with self.assertRaisesRegex(SystemExit, "invalid gene_screen"):
                self.read([dict(row, victories_off=["score"]) for row in self.rows])

    def test_missing_duplicate_inconsistent_and_invalid_seats_are_refused(self):
        a, b = self.rows
        bad = [[], [a], [b, b], [a, b, a]]
        bad.extend([dict(a, **change), b] for change in [
            dict(game=1), dict(seed=0), dict(kind="header"), dict(seat=3), dict(turn=196),
            dict(win=True), dict(winner=0), dict(genome="xx"), dict(genome="0"),
            dict(victory="score"), dict(score=float("nan"))])
        bad.extend([dict(row, **change) for row in self.rows] for change in [
            dict(turn=251), dict(turn=0), dict(victory="religious"), dict(victory="")])
        for rows in bad:
            with self.subTest(rows=rows), self.assertRaisesRegex(SystemExit, "invalid gene_screen"):
                self.read(rows)

    def test_lobby_must_match_the_requested_world(self):
        for key, wrong in dict(start_seed=3, turns=120, map="other", randomize_civs=False,
                               all_seats=False, design="paired", rivals="fixed",
                               victory_mask_games={"none": 1}, prior=[]).items():
            with self.subTest(key=key), mock.patch.dict(self.header, {key: wrong}), \
                    self.assertRaisesRegex(SystemExit, "invalid gene_screen"):
                self.read(self.rows)

    def test_fresh_output_is_removed_even_after_bad_json(self):
        paths = []

        def worker(cmd, **kwargs):
            for key, value in [("--games", "1"), ("--jobs", "1"), ("--start-seed", "8"),
                               ("--turns", "250"), ("--victory-mask", self.header["victory_mask"])]:
                self.assertEqual(cmd[cmd.index(key) + 1], value)
            path = Path(cmd[cmd.index("--out") + 1])
            self.assertFalse(path.exists())
            paths.append(path)
            if len(paths) == 1:
                self.write(path, self.rows)
            else:
                path.write_text("{")
            return 1.0, mock.Mock(returncode=0, stdout="", stderr="")

        with mock.patch.object(speed_ab, "timed_command", worker):
            binary = Path("gene_screen")
            self.assertEqual(speed_ab.run_once(binary, self.seed, self.opts)[2], 198)
            with self.assertRaisesRegex(SystemExit, "invalid gene_screen"):
                speed_ab.run_once(binary, self.seed, self.opts)
        self.assertEqual(len(set(paths)), 2)
        self.assertFalse(any(path.parent.exists() for path in paths))

    def test_tournament_turn_limit_and_ledger_isolation(self):
        args = ["--baseline", __file__, "--candidate", __file__, "--games", "1"]
        tournament = args + ["--workload", "tournament"]
        with mock.patch.object(speed_ab, "civvis_processes", return_value=0), \
                mock.patch.object(speed_ab, "run_once", return_value=a_run(1.0, 10)) as play, \
                mock.patch("sys.stdout", new_callable=io.StringIO):
            for argv, turns in [(args, 120), (tournament, 250), (tournament + ["--turns", "72"], 72)]:
                self.assertEqual(speed_ab.main(argv), 0)
                self.assertEqual(play.call_args[0][2]["turns"], turns)
        for flags in [["--ledger-machine", "here"], ["--record-ledger"],
                      ["--ledger-turns", "20"], ["--ledger-cpu", "1"]]:
            with self.assertRaisesRegex(SystemExit, "ledger"):
                speed_ab.main(tournament + flags)
        with self.assertRaisesRegex(SystemExit, "shape flat"):
            speed_ab.game_command(Path("gene_screen"), self.seed, dict(self.opts, shape="globe"),
                                  rows=Path("out"))


class TheDeityWorkloadPlaysTheDeityScreensGame(unittest.TestCase):
    def setUp(self):
        self.opts = dict(speed_ab.DEFAULTS, turns=250, workload="deity")
        self.seed = 951000100
        self.header = dict(kind="header", start_seed=self.seed, players=6, turns=250,
                           rival_mod="rhai-5-live", genes=["g", "h"],
                           build=dict(genes_sha256="registry", binary_sha256="old"))
        self.rows = [dict(kind="rival" if seat else "game", game=0, seed=self.seed, seat=seat,
                          turn=169, winner=3, victory="science", win=seat == 3, score=400 + seat,
                          cpu_secs=9.0, secs=9.2) for seat in range(6)]

    def read(self, rows, header=None):
        with tempfile.TemporaryDirectory() as root:
            path = Path(root) / "rows.jsonl"
            path.write_text("".join(json.dumps(line) + "\n"
                                    for line in [header or self.header, *rows]), encoding="utf-8")
            return speed_ab.deity_report(path, self.seed, self.opts)

    def test_the_command_is_the_screens_own_words_and_the_live_rules(self):
        import deity_gene_screen
        field = list(deity_gene_screen.PROFILES[speed_ab.DEITY_PROFILE].gene_screen_args)
        self.assertIn("--rival-mod", field)
        command = speed_ab.game_command(Path("gene_screen"), self.seed, self.opts,
                                        rows=Path("rows"), rules=Path("rules"))
        said = " ".join(command)
        self.assertIn(" ".join(field), said)
        for words in ("--games 1", "--jobs 1", f"--start-seed {self.seed}", "--out rows",
                      "--deployment-genome --live-genome rules"):
            self.assertIn(words, said)
        short = speed_ab.game_command(Path("gene_screen"), self.seed, dict(self.opts, turns=72),
                                      rows=Path("rows"), rules=Path("rules"))
        self.assertEqual([short[i + 1] for i, word in enumerate(short) if word == "--turns"], ["72"])
        self.assertEqual(len(short), len(command))
        for missing in (dict(rows=Path("rows")), dict(rules=Path("rules"))):
            with self.assertRaisesRegex(SystemExit, "fresh output path and the live rules"):
                speed_ab.game_command(Path("gene_screen"), self.seed, self.opts, **missing)

    def test_the_rules_are_the_ones_a_live_seat_plays(self):
        import deity_gene_screen
        with tempfile.TemporaryDirectory() as root:
            written = speed_ab.write_live_rules(Path(root) / "rules.txt").read_text(encoding="utf-8")
        live = deity_gene_screen.baseline_genome("live")[0]
        self.assertEqual(written.splitlines(), live)
        self.assertGreater(len(live), len(deity_gene_screen.load_baseline_genome()))

    def test_only_clocks_the_builds_name_and_row_order_can_vary(self):
        first, turns = self.read(self.rows)
        self.assertEqual(turns, 169)
        self.header["build"].update(binary_sha256="new", commit="other", commit_source="git",
                                    dirty=True)
        self.rows[2].update(cpu_secs=4.0, secs=8.0)
        self.assertEqual(self.read(self.rows[::-1])[0], first)
        for seat, change in [(0, dict(score=1)), (4, dict(score=1)), (5, dict(extra_stat=1))]:
            rows = [dict(row, **change) if row["seat"] == seat else row for row in self.rows]
            self.assertNotEqual(self.read(rows)[0], first)
        self.header["build"]["genes_sha256"] = "other"
        self.assertNotEqual(self.read(self.rows)[0], first)

    def test_a_game_that_is_not_one_whole_deity_game_is_refused(self):
        ours, rival = self.rows[0], self.rows[1]
        bad = [[], self.rows[:5], [*self.rows, rival], [dict(ours, kind="rival"), *self.rows[1:]],
               [ours, dict(rival, kind="game"), *self.rows[2:]]]
        bad.extend([ours, dict(rival, **change), *self.rows[2:]] for change in [
            dict(game=1), dict(seed=7), dict(turn=168), dict(kind="header")])
        bad.extend([dict(row, turn=turn) for row in self.rows] for turn in (0, 251, 169.0))
        for rows in bad:
            with self.subTest(rows=rows), self.assertRaisesRegex(SystemExit, "invalid gene_screen"):
                self.read(rows)
        for change in (dict(start_seed=7), dict(rival_mod=""), dict(kind="game")):
            with self.subTest(change=change), self.assertRaisesRegex(SystemExit, "invalid gene_screen"):
                self.read(self.rows, dict(self.header, **change))

    def test_each_run_writes_fresh_rows_beside_the_live_rules_and_leaves_nothing(self):
        import deity_gene_screen
        seen = []

        def worker(cmd, **kwargs):
            path = Path(cmd[cmd.index("--out") + 1])
            rules = Path(cmd[cmd.index("--live-genome") + 1])
            self.assertFalse(path.exists())
            self.assertEqual(rules.read_text(encoding="utf-8").splitlines(),
                             deity_gene_screen.baseline_genome("live")[0])
            seen.append(path)
            path.write_text("".join(json.dumps(line) + "\n" for line in [self.header, *self.rows]),
                            encoding="utf-8")
            return 1.0, mock.Mock(returncode=0, stdout="",
                                  stderr="  123456 instructions retired\n  99 cycles elapsed\n")

        with mock.patch.object(speed_ab, "timed_command", worker):
            first = speed_ab.run_once(Path("gene_screen"), self.seed, self.opts)
            second = speed_ab.run_once(Path("gene_screen"), self.seed, self.opts)
        self.assertEqual(first[1:3], second[1:3])
        self.assertEqual(first[2], 169)
        self.assertEqual(len(set(seen)), 2)
        self.assertFalse(any(path.parent.exists() for path in seen))

    def test_the_game_is_250_turns_and_stays_off_the_ledger(self):
        args = ["--baseline", __file__, "--candidate", __file__, "--games", "1",
                "--workload", "deity"]
        with mock.patch.object(speed_ab, "civvis_processes", return_value=0), \
                mock.patch.object(speed_ab, "run_once", return_value=a_run(1.0, 10)) as play, \
                mock.patch("sys.stdout", new_callable=io.StringIO) as said:
            for argv, turns in [(args, 250), (args + ["--turns", "72"], 72)]:
                self.assertEqual(speed_ab.main(argv), 0)
                self.assertEqual(play.call_args[0][2]["turns"], turns)
                self.assertEqual(play.call_args[0][2]["workload"], "deity")
        self.assertIn(f"--profile {speed_ab.DEITY_PROFILE}", said.getvalue())
        for flags in [["--ledger-machine", "here"], ["--record-ledger"],
                      ["--ledger-turns", "20"], ["--ledger-cpu", "1"]]:
            with self.assertRaisesRegex(SystemExit, "ledger"):
                speed_ab.main(args + flags)


class TheLateGameSliceIsolatesPostGateTurns(unittest.TestCase):
    """`--from-turn` and `--late-slice` subtract the 1..TURN prefix so a
    post-turn-120 regression is not diluted by 120 cheap early turns."""

    def test_subtracts_prefix_cpu_turns_and_hardware_counters(self):
        # Early 1..120t is identical (10.0s, 120t, 1000 inst, 500 cyc).
        # Full 1..220t has candidate 20% slower strictly after turn 120
        # (baseline +20.0s over 100 late turns = 0.20 s/turn; candidate +24.0s
        # over 100 late turns = 0.24 s/turn -> +20.0%, vs +13.3% pooled whole-game).
        def fake_run(binary, seed, opts):
            if opts["turns"] == 120:
                return (10.0, f"p-{seed}", 120, {"instructions": 1000, "cycles": 500})
            if binary.name == "base":
                return (30.0, f"f-{seed}", 220, {"instructions": 3000, "cycles": 1500})
            return (34.0, f"f-{seed}", 220, {"instructions": 3400, "cycles": 1700})

        with mock.patch.object(speed_ab, "run_once", side_effect=fake_run):
            result = speed_ab.compare(
                Path("base"), Path("cand"), [1, 2, 3],
                dict(speed_ab.DEFAULTS, turns=250, from_turn=120))
        self.assertEqual(result["from_turn"], 120)
        self.assertEqual(result["turns"], {"baseline": 300, "candidate": 300})
        self.assertAlmostEqual(result["median_pct"], 20.0, places=4)
        self.assertEqual(result["mismatched"], [])
        self.assertIn("instructions +20.00%", speed_ab.counted(result))
        self.assertIn("cycles +20.00%", speed_ab.counted(result))

    def test_omits_seeds_that_finish_before_the_slice_while_preserving_divergence(self):
        # Seed 1 finishes by turn 110 in both arms (omitted from late ratio).
        # Seed 2 finishes by turn 110 with different digests (still flagged mismatched!).
        # Seed 3 reaches turn 200 and measures the late slice cleanly.
        def fake_run(binary, seed, opts):
            if seed == 1:
                return (8.0, "same-1", 110, {})
            if seed == 2:
                return (8.0, f"{binary.name}-diff", 110, {})
            if opts["turns"] == 120:
                return (10.0, "p-3", 120, {})
            return (26.0 if binary.name == "base" else 24.4, "f-3", 200, {})

        with mock.patch.object(speed_ab, "run_once", side_effect=fake_run):
            result = speed_ab.compare(
                Path("base"), Path("cand"), [1, 2, 3],
                dict(speed_ab.DEFAULTS, turns=250, from_turn=120))
        self.assertEqual(len(result["pairs"]), 1)
        self.assertEqual(result["skipped_early_seeds"], [1, 2])
        self.assertEqual(result["mismatched"], [2])
        self.assertAlmostEqual(result["median_pct"], -10.0, places=4)

    def test_late_slice_cli_defaults_and_bounds_and_ledger_refusal(self):
        args = ["--baseline", __file__, "--candidate", __file__, "--games", "1",
                "--late-slice"]
        seen_turns = []

        def fake_run(binary, seed, opts):
            seen_turns.append(opts["turns"])
            played = 120 if opts["turns"] == 120 else 210
            return (1.0 if played == 120 else 3.0, "same", played, {})

        with mock.patch.object(speed_ab, "civvis_processes", return_value=0), \
                mock.patch.object(speed_ab, "run_once", side_effect=fake_run), \
                mock.patch("sys.stdout", new_callable=io.StringIO) as said:
            self.assertEqual(speed_ab.main(args), 0)
        self.assertEqual(sorted(seen_turns), [120, 120, 250, 250])
        self.assertIn("turns 121..250", said.getvalue())
        for bad in (["--from-turn", "-1"], ["--from-turn", "120", "--turns", "120"],
                    ["--from-turn", "150", "--turns", "120"]):
            with self.assertRaisesRegex(SystemExit, "--from-turn"):
                speed_ab.main(["--baseline", __file__, "--candidate", __file__, *bad])
        for ledger_flag in (["--ledger-machine", "here"], ["--record-ledger"]):
            with self.assertRaisesRegex(SystemExit, "ledger"):
                speed_ab.main([*args, *ledger_flag])


if __name__ == "__main__":
    unittest.main()

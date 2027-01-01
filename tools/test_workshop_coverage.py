"""Catch release evidence mixed between builds and missing real seat comparisons."""
from copy import deepcopy
import hashlib
import io
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
import workshop_coverage as checks  # noqa: E402
import workshop_trial as trial  # noqa: E402

TESTED = dict(package_sha256="a" * 64, native_sha256="b" * 64)
MODULE = "f" * 64


def sample(lineup="site", ruleset=trial.RULESETS[0], *, late=False, live=False, traced=True, modes=()):
    size = "MAPSIZE_LARGE" if lineup == "site" else "MAPSIZE_DUEL"
    seats = trial.seats(size, lineup)
    board = (dict(origin=208, walled=True, map="InlandSea.lua", start_era="ERA_INFORMATION") if late else
             dict(origin=1, walled=False, map="Continents.lua", start_era="ERA_ANCIENT"))
    board.update(quick_turns=False, speed="GAMESPEED_ONLINE", players=trial.SIZES[size],
                 victories={"conquest": True, "culture": False})
    n = len(seats) * 2
    game = dict(tested=TESTED.copy(), module=MODULE, ruleset=ruleset, lineup=lineup, live_rules=live,
                modes=sorted(modes), board=board, seats=seats, size=size, first=board["origin"],
                last=board["origin"] + 1, turns=n, decisions=n + 1, replans=1, reported_applied=9,
                seen=12, refused=2, queued=2, queue_released=1, queue_applied=1, queue_refused=0)
    if lineup == "site":
        game["draw"] = ",".join(f"{s}={p}" for s, p in zip(seats, checks.rivals.site_ranks(), strict=True))
    if traced:
        # In live play ForwardSettle and JackOfAllTrades share one lane.
        strategies = len(set(checks.solo.planner_lanes().values())) if live and lineup == "site" else len(seats)
        game["replay"] = dict(instrumented_lab_copy=True, frames=n + 1, replans=1, strategies=strategies,
                              rows=18, by_kind=dict(unit=18), replies_sha256="c" * 64,
                              dispatch=dict(frames=n + 1, rows=17, government_held=1, sha256="d" * 64))
    else:
        del game["tested"]["native_sha256"]
    return game


def examples():
    cases = [sample(), sample(live=True), sample("forward", late=True), sample("siege", trial.RULESETS[1]),
             sample("siege", trial.RULESETS[2]), sample("split", traced=False)]
    cases[0]["resume"] = deepcopy(cases[0])
    return cases


class TrialCoverage(unittest.TestCase):
    def check(self, games, **kwargs):
        return checks.coverage(games, TESTED, MODULE, **kwargs)

    def test_planner_unchanged_but_controller_or_binary_changed(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "civvis_orders"
            path.write_bytes(b"native")
            files = {"planner": "1" * 64, "controller": "2" * 64}
            with patch.object(trial, "verify", return_value={"payload_sha256": files}):
                first = trial.tested_files(path.parent, path)
                self.assertEqual(first["native_sha256"], hashlib.sha256(b"native").hexdigest())
                files["controller"] = "3" * 64
                second = trial.tested_files(path.parent, path)
                self.assertNotEqual(first["package_sha256"], second["package_sha256"])
                path.write_bytes(b"another")
                self.assertNotEqual(second, trial.tested_files(path.parent, path))
        for i, key in ((0, "package_sha256"), (1, "native_sha256"), (5, "package_sha256")):
            games = examples()
            games[i]["tested"][key] = "0" * 64
            with self.assertRaisesRegex(ValueError, "another Workshop"):
                self.check(games)

    def test_full_roster_and_reload(self):
        result = self.check(examples())
        self.assertTrue(result["complete"])
        self.assertEqual((result["games"], result["reloads"]), (6, 1))
        self.assertEqual(result["decisions_compared"], 3 * 19 + 3 * 3)
        self.assertEqual(result["rows_dispatched"], 6 * 17)
        self.assertEqual(result["replans_compared"], 6)

    def test_split_can_be_traced_but_cannot_stand_in_for_a_ranked_draw(self):
        split = sample("split")
        split.update(size="MAPSIZE_TINY", seats=[1, 3], turns=4, decisions=5, draw="1=tourist,3=moonshot")
        split["board"]["players"] = 4
        split["replay"].update(frames=5, strategies=2)
        split["replay"]["dispatch"]["frames"] = 5
        split["resume"] = deepcopy(split)
        self.assertTrue(self.check([*examples(), split])["complete"])
        self.assertIn("ranked draw", self.check([*examples()[1:], split])["missing"])
        split["resume"]["draw"] = "1=moonshot,3=tourist"
        with self.assertRaisesRegex(ValueError, "reload"):
            self.check([*examples(), split])

    def test_each_full_draw_needs_a_real_replan_even_with_equal_decisions(self):
        def opening_only(run):
            run["decisions"] = run["turns"]
            run["replans"] = 0
            run["replay"].update(frames=run["turns"], replans=0)
            run["replay"]["dispatch"]["frames"] = run["turns"]

        for i, group in enumerate(("ranked", "experimental")):
            games = examples()
            opening_only(games[i])
            result = self.check(games)
            self.assertFalse(result["complete"])
            self.assertEqual(result["missing"], [group + " replan"])
            # An uneventful first game is fine if a different full draw replans.
            games.append(sample(live=bool(i), late=True))
            self.assertTrue(self.check(games)["complete"])
        games = examples()
        for run in (games[2], games[0]["resume"]):
            opening_only(run)
        self.assertTrue(self.check(games)["complete"])

    def test_shortened_turns_cannot_qualify_the_default_game(self):
        for quick in (None, True, 0):
            games = examples()
            games[2]["board"]["quick_turns"] = quick
            with self.assertRaises(ValueError):
                self.check(games)

    def test_cli_rejects_incomplete_evidence(self):
        with tempfile.TemporaryDirectory() as tmp, patch.object(trial, "tested_files", return_value=TESTED):
            stage = Path(tmp)
            (stage / "CivvisPlanner.lua").write_text('local image={module="' + MODULE + '"}\n')
            argv = ["coverage", str(stage), "worker"]
            for i, report in enumerate(examples()):
                path = stage / f"{i}.json"
                path.write_text(json.dumps(report))
                argv.append(str(path))
            with patch.object(sys, "argv", argv), patch.object(sys, "stdout", new_callable=io.StringIO) as out:
                self.assertEqual(checks.main(), 0)
                self.assertEqual(json.loads(out.getvalue())["games"], 6)
                argv.append("--require-modes")
                self.assertEqual(checks.main(), 1)
                del argv[-2:]
                self.assertEqual(checks.main(), 1)

    def test_native_rebuild_while_playing_invalidates_the_result(self):
        with tempfile.TemporaryDirectory() as tmp:
            worker = Path(tmp) / "worker"
            worker.write_bytes(b"rebuilt")
            game = trial.Trial(Path(tmp), "MAPSIZE_DUEL", "siege", trial.RULESETS[0], 2, native=worker)
            game.tested = TESTED
            with patch.object(game, "play", return_value="turn 3"), patch.object(game, "report", return_value={}), \
                    patch.object(game, "stop"), patch("workshop_live_replay.verify", return_value={}):
                with self.assertRaisesRegex(ValueError, "native worker changed"):
                    game.exercise()

    def test_one_case_cannot_fill_a_different_gap(self):
        for slot, item in enumerate(("ranked draw", "experimental draw", "later start",
                                     trial.RULESETS[1], trial.RULESETS[2], "unmodified game")):
            games = examples()
            games.pop(slot)
            result = self.check(games)
            self.assertFalse(result["complete"])
            self.assertIn(item, result["missing"])
        games = examples()
        games[2] = sample("forward")
        self.assertEqual(self.check(games)["missing"], ["later start", "map with edges"])
        games.append(sample("forward"))
        with self.assertRaisesRegex(ValueError, "duplicate"):
            self.check(games)

    def test_a_claimed_strategy_count_does_not_prove_a_ranked_draw(self):
        games = examples()
        games[1]["draw"] = ",".join(f"{s}=jack" for s in games[1]["seats"])
        with self.assertRaisesRegex(ValueError, "missing ranked strategy"):
            self.check(games)

    def test_cannot_omit_or_mix_resumed_comparisons(self):
        games = examples()
        del games[0]["resume"]
        self.assertEqual(self.check(games)["missing"], ["native reload"])
        for key, value in (("module", "d" * 64), ("tested", {}), ("draw", "1=jack"), ("live_rules", True),
                           ("queue_applied", 0), ("first", 2), ("decisions", 16)):
            games = examples()
            games[0]["resume"][key] = value
            with self.subTest(key=key), self.assertRaises(ValueError):
                self.check(games)
        games = examples()
        del games[0]["resume"]["replay"]
        with self.assertRaisesRegex(ValueError, "native comparison"):
            self.check(games)

    def test_refusals_are_allowed_but_lost_order_rows_are_not(self):
        games = examples()
        games[2]["replay"]["dispatch"]["rows"] -= 1
        with self.assertRaisesRegex(ValueError, "dispatcher"):
            self.check(games)

    def test_impossible_counts_fail_even_when_totals_balance(self):
        bad = [
            {"refused": -1}, {"seen": 10}, {"reported_applied": True},
            {"queue_applied": -1, "queue_released": 3}, {"queued": 0, "queue_released": 0, "queue_applied": 0},
        ]
        for change in bad:
            games = examples()
            games[-1].update(change)
            with self.subTest(change=change), self.assertRaises(ValueError):
                self.check(games)
        games = examples()
        games[1]["replay"]["by_kind"] = dict(unit=19, produce=-1)
        with self.assertRaises(ValueError):
            self.check(games)
        games = examples()
        games[1]["replay"]["dispatch"].update(rows=19, government_held=-1)
        with self.assertRaises(ValueError):
            self.check(games)

    def test_joint_mode_game_cannot_stand_in_for_individual_modes(self):
        games = examples() + [sample("siege", modes=trial.MODES)]
        self.assertTrue(self.check(games)["complete"])
        result = self.check(games, modes=True)
        self.assertFalse(result["complete"])
        self.assertEqual(result["missing_modes"], sorted(trial.MODES))
        games.extend(sample("siege", modes=[m]) for m in trial.MODES)
        self.assertTrue(self.check(games, modes=True)["complete"])


if __name__ == "__main__":
    unittest.main()

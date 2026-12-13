"""Regression tests for paired Science and Culture observations."""

import copy
import json
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))

import victory_gene_recovery as study  # noqa: E402


def row(seed=1, tag="A", lane="science", victory="science", ours=False):
    result = dict(turn=148, our_alive=True, victory=victory, ours=ours,
                  seat=int(ours), our_culture={"percent": 30})
    mark = dict(alive=True, cities=3, pop=12, production=49, culture=15, faith=12,
                science=37, techs=22, campuses=2, tourism=30, theaters=1,
                culture_race=dict(percent=5, tourists=3, target=60))
    return dict(seed=seed, commit="source", civs=["Egypt", "Japan"], seat=1,
                arm=dict(label=tag, hash=tag, victory=lane, refused=[]),
                shape="2p Continents 74x46 cs9 online 200", field={"name": "calibrated"},
                difficulty="deity", barbarians="deity", victories="science,culture",
                play_on=lane == "science", eliminated=False, finish=None,
                turn_end=200 if lane == "science" else result["turn"],
                first_victory=result, won=ours, won_science=ours and victory == "science",
                won_culture=ours and victory == "culture",
                marks={"100": [{}, mark], "150": [{}, copy.deepcopy(mark)]})


def rows(*games):
    return {g["seed"]: g for g in games}


class PlanTest(unittest.TestCase):
    @staticmethod
    def snapshot(active, forced=()):
        return dict(victory_target="science",
                    genome_treatments=dict(treatments=active, forced=list(forced)))

    def test_reconstructs_only_the_defaults_that_changed_and_preserves_order(self):
        before = self.snapshot(["x", "kept", "z", "y"], ["y", "z"])
        self.assertEqual(study.historical(before, {"kept", "new"}), (["x", "y", "z"], ["new"]))
        with self.assertRaisesRegex(ValueError, "empty"):
            study.historical(self.snapshot([]), set())

    def test_isolate_selected_versions_before_resolving_the_arm(self):
        current = ["other", "a-2", "b", "b-3", "last"]
        defaults = {"keep", "a-3", "b"}
        self.assertEqual(study.replacements(current, defaults, {"a", "b"}),
                         (["other", "b", "last", "a"], ["a-3"]))
        with self.assertRaisesRegex(ValueError, "one version"):
            study.replacements(current, defaults, {"a-2", "a-3"})
        with self.assertRaisesRegex(ValueError, "one gene name"):
            study.replacements(current, defaults, {"a,b"})

    def test_replays_reported_treatments_and_detects_a_shadowed_version(self):
        def decider(cmd):
            self.assertIn("--strict-arm", cmd)
            self.assertIn("--arm", cmd)

            def tags(flag):
                return Path(cmd[cmd.index(flag) + 1]).read_text().split() if flag in cmd else []

            active = {"default"}
            for t in tags("--with"):
                if t in ("version", "version-2"):
                    active -= {"version", "version-2"}
                if t == "one-way-2":
                    active.discard("one-way")
                active.add(t)
            active.difference_update(tags("--without"))
            return json.dumps(dict(active=sorted(active), treatments=len(active),
                                   hash=",".join(sorted(active)), refused=[]))

        snapshots = dict(pre=self.snapshot(["default", "version", "absent"], ["version"]),
                         post=self.snapshot(["default"]))
        with tempfile.TemporaryDirectory() as tmp, \
                patch.object(study.subprocess, "check_output", side_effect=decider), \
                patch.object(study.lane_force, "LANE_FORCE_DIR", Path(tmp) / "lane-force-on"):
            root = Path(tmp)
            (root / "live-force-on.txt").write_text("version,version-2\n")
            result = study.plan(Path("race"), root / "arms", snapshots, ("version",))
            self.assertEqual(result["missing"], ["absent", "version"])
            self.assertEqual(result["displaced"], ["version-2"])
            self.assertEqual(result["hashes"]["full"], "absent,default,version")
            self.assertEqual(result["hashes"]["withdraw"], "default,version-2")
            self.assertEqual(result["hashes"]["selected"], "default,version")
            self.assertEqual(result["selected"]["displaced"], ["version-2"])
            snapshots["pre"] = self.snapshot(["version", "version-2"])
            with self.assertRaisesRegex(ValueError, "cannot be reconstructed"):
                study.plan(Path("race"), root / "conflict", snapshots)
            # Earlier forced lists could report a version a later setter
            # cleared. Opting in to resolution keeps both claims inspectable.
            current = study.plan(Path("race"), root / "resolved", snapshots,
                                 resolve_current=True)
            self.assertEqual(current["dropped"], ["version-2"])
            self.assertEqual(current["missing"], [])
            self.assertEqual(current["fallback"], ["version"])
            self.assertEqual(current["resolution"], {
                "recorded_dropped": ["version", "version-2"],
                "differences": {"pre": {"snapshot_only": ["version"], "build_only": []}},
            })
            snapshots["pre"]["victory_target"] = "culture"
            with self.assertRaisesRegex(ValueError, "same Science or Culture"):
                study.plan(Path("race"), root / "mixed", snapshots)
            # Both fields were active in this order. The current host
            # requests the same names in reverse and plays only version two.
            (root / "live-force-on.txt").write_text("one-way,one-way-2\n")
            order = ["one-way-2", "one-way"]
            snapshots["pre"] = self.snapshot(["default", *order], order)
            stacked = study.plan(Path("race"), root / "joint", snapshots)
            self.assertEqual(stacked["missing"], ["one-way"])
            self.assertEqual(stacked["hashes"]["full"], "default,one-way,one-way-2")
            self.assertEqual(stacked["hashes"]["withdraw"], "default")

    def test_current_resolution_still_requires_a_valid_arm(self):
        refused = json.dumps(dict(active=[], treatments=0, hash="abc", refused=["with:unknown"]))
        with tempfile.TemporaryDirectory() as tmp, \
                patch.object(study.subprocess, "check_output", return_value=refused):
            snapshots = dict(pre=self.snapshot(["unknown"]), post=self.snapshot(["known"]))
            with self.assertRaisesRegex(ValueError, "unresolved arm"):
                study.plan(Path("race"), Path(tmp) / "out", snapshots, resolve_current=True)


class ComparisonTest(unittest.TestCase):
    def test_paired_by_seed_first_result_and_capped_landing(self):
        a, b, c = row(), row(2, ours=True), row(3)
        a["finish"] = 160  # played on after the rival won
        b["finish"] = 148
        c.update(eliminated=True, first_victory=None)
        x, y, z = row(tag="B", ours=True), row(2, "B"), row(3, "B", victory="culture", ours=True)
        x["finish"] = 148
        y["first_victory"]["our_alive"] = False
        report = study.compare(rows(a, b, c), rows(y, x, z))
        self.assertEqual(report["n"], 3)
        effect = report["outcomes"]["won_science"].copy()
        low, high = effect.pop("conservative_ci95_pp")
        self.assertLess(low, 0)
        self.assertAlmostEqual(low, -high)
        self.assertEqual(effect, dict(
            base=1, trial=1, delta_pp=0, gained=1, lost=1, exact_p=1))
        self.assertEqual(report["outcomes"]["won"]["gained"], 2)
        landing = report["metrics"]["landing_capped"]
        self.assertEqual(landing["base"], (160 + 148 + 201) / 3)
        self.assertEqual(landing["trial"], (148 + 201 + 201) / 3)
        self.assertEqual(report["outcomes"]["survived_decision"]["lost"], 1)
        self.assertEqual(report["outcomes"]["survived_decision"]["gained"], 1)

    def test_culture_progress_excludes_post_decision_and_dead_marks(self):
        a = row(lane="culture")
        b = row(tag="B", lane="culture", victory="culture", ours=True)
        a["first_victory"]["our_alive"] = False
        a["milestones"] = {"humanism": 101}
        b["milestones"] = {"humanism": 100, "cold_war": 145}
        b["first_victory"]["our_culture"]["percent"] = 100
        b["marks"]["100"][1]["culture_race"]["tourists"] = 7
        out = study.compare(rows(a), rows(b))
        self.assertEqual(out["outcomes"]["won_culture"]["gained"], 1)
        self.assertEqual(out["outcomes"]["survived_decision"]["gained"], 1)
        self.assertEqual(out["outcomes"]["cold_war_by_145"]["gained"], 1)
        self.assertEqual(out["outcomes"]["humanism_by_100"]["base"], 0)
        self.assertEqual(out["outcomes"]["targeted_tourism_by_155"]["gained"], 0)
        metrics = out["metrics"]
        self.assertNotIn("landing_capped", metrics)
        self.assertNotIn("percent_150", metrics)
        self.assertEqual(metrics["tourist_pct_at_decision"]["delta"], 70)
        self.assertEqual(metrics["tourists_100"]["delta"], 4)
        self.assertIsNone(metrics["tourists_100"]["ci95"])
        a["marks"]["100"][1]["alive"] = False
        self.assertEqual(study.compare(rows(a), rows(b))["metrics"]["tourists_100"]["n"], 0)

    def test_an_early_stop_cannot_be_counted_as_a_loss(self):
        stopped = row(tag="B")
        stopped.update(first_victory=None, turn_end=125)
        with self.assertRaisesRegex(ValueError, "incomplete game"):
            study.compare(rows(row()), rows(stopped))
        stopped["turn_end"] = 201
        self.assertEqual(study.compare(rows(row()), rows(stopped))["outcomes"]["won"]["trial"], 0)

    def test_first_winner_does_not_make_an_aborted_flight_complete(self):
        stopped = row(tag="B")
        stopped["turn_end"] = 160
        with self.assertRaisesRegex(ValueError, "incomplete play-on"):
            study.compare(rows(row()), rows(stopped))
        stopped["eliminated"] = True
        report = study.compare(rows(row()), rows(stopped))
        self.assertEqual(report["metrics"]["landing_capped"]["trial"], 201)

    def test_no_milestones_after_first_decision_even_during_play_on(self):
        late = row(tag="B")
        late["milestones"] = {"rocketry": 149}
        with self.assertRaisesRegex(ValueError, "decision timeline"):
            study.compare(rows(row()), rows(late))
        late["milestones"]["rocketry"] = 148
        late["turn_end"] = 147
        late["eliminated"] = True
        with self.assertRaisesRegex(ValueError, "decision timeline"):
            study.compare(rows(row()), rows(late))

    def test_discordance_and_paired_interval(self):
        self.assertEqual(study.sign_p(0, 0), 1)
        self.assertEqual(study.sign_p(6, 0), 2 / 64)
        self.assertEqual(study.sign_p(1, 5), 14 / 64)
        low, high = study.paired([(5, 6), (25, 28)])["ci95"]
        self.assertAlmostEqual(low, 0.04)
        self.assertAlmostEqual(high, 3.96)

    def test_tied_maps_still_allow_a_gain_or_loss(self):
        outcome = study.binary([(False, False), (True, True)] * 24)
        lo, hi = outcome["conservative_ci95_pp"]
        self.assertAlmostEqual(hi, 100 * (1 - 0.0125 ** (1 / 48)))
        self.assertAlmostEqual(lo, -hi)
        self.assertEqual(outcome["exact_p"], 1)

    def test_discordance_bounds_respect_symmetry_and_scale(self):
        lo, hi = study.discordance_interval(1, 2)
        self.assertAlmostEqual(lo, 1 - 0.9875 ** 0.5)
        self.assertAlmostEqual(hi, 0.9875 ** 0.5)
        self.assertEqual(study.discordance_interval(4096, 4096)[1], 1)
        pairs = [(False, True)] * 40 + [(True, False)] * 2 + [(False, False)] * 58
        a, b = study.binary(pairs)["conservative_ci95_pp"]
        c, d = study.binary([(y, x) for x, y in pairs])["conservative_ci95_pp"]
        self.assertTrue(0 < a < 38 < b < 100)
        self.assertAlmostEqual(c, -b)
        self.assertAlmostEqual(d, -a)

    def test_duplicate_seed_and_empty_input(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "games.jsonl"
            for text in ("", (json.dumps(row()) + "\n") * 2):
                path.write_text(text)
                with self.assertRaises(ValueError):
                    study.read(path)

    def test_changed_conditions_and_inconsistent_result_rejected(self):
        a = rows(row(), row(2))
        with self.assertRaisesRegex(ValueError, "seed set"):
            study.compare(a, rows(row(tag="B")))
        with self.assertRaisesRegex(ValueError, "identical"):
            study.compare(a, a)
        changes = dict(commit="other", field={"name": "oldguard"}, civs=["Japan", "Egypt"],
                       shape="2p Continents 74x46 cs9 online 250", play_on=False,
                       difficulty="immortal", seat=0, barbarians="prince", victories="culture",
                       won_science=True, won=True)
        for key, value in changes.items():
            with self.subTest(key=key):
                b = rows(row(tag="B"), row(2, "B"))
                for game in b.values():
                    game[key] = value
                with self.assertRaises(ValueError):
                    study.compare(a, b)
        b = rows(row(tag="B"), row(2, "C"))
        with self.assertRaisesRegex(ValueError, "mixed"):
            study.compare(a, b)
        for r in b.values():
            r["arm"]["refused"] = ["with:missing"]
        with self.assertRaisesRegex(ValueError, "unresolved"):
            study.compare(a, b)


if __name__ == "__main__":
    unittest.main()

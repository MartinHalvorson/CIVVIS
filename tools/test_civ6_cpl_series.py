"""Offline private RHAI series checks using synthetic receipts and no game installation."""

import copy
import json
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_cpl_series as series  # noqa: E402
from test_civ6_cpl_match import PRESET, BUILD  # noqa: E402

LOCK = dict(presets={"premier": PRESET}, build=BUILD, scripts="test",
            mods={"BBG": "pinned"}, rhai={"id": "test-rhai", "digest": "123"})


class SeriesTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.campaign = series.plan("Trial", 2, 2, [], False, LOCK)
        self.folder = self.root / "plan"
        self.key = series.save(self.folder, self.campaign)

    def test_round_determines_maps_leaders_order_and_shares_without_a_game(self):
        loaded = series.load(self.folder, self.key)
        self.assertEqual(loaded, self.campaign)
        first, other = loaded["fixtures"]
        self.assertEqual([first["share"], other["share"]], [1, 2])
        self.assertNotEqual(first["seed"], other["seed"])
        self.assertEqual(first["draft"], series.match.choose(first["name"])[1])
        prior = [[job["draft"] for job in series.plan("Warmup", 5, 1, [], False, LOCK)["fixtures"]]]
        next_round = series.plan("Trial2", 2, 1, prior, True, LOCK)
        expected = series.match.cpl_draft.rotation(prior)
        for job in next_round["fixtures"]:
            series.match.cpl_draft.validate(job["draft"], expected)

    def test_changed_plan_and_draft_cannot_be_substituted(self):
        with self.assertRaisesRegex(ValueError, "fingerprint"):
            series.load(self.folder, "000")
        with self.assertRaises(FileExistsError):
            series.save(self.folder, self.campaign)
        (self.folder / "Trial-001.json").write_text("{}")
        with self.assertRaisesRegex(ValueError, "changed draft"):
            series.load(self.folder, self.key)
        self.campaign["fixtures"].reverse()
        (self.folder / "series.json").write_text(json.dumps(self.campaign))
        with self.assertRaisesRegex(ValueError, "unreproducible"):
            series.load(self.folder, series.fingerprint(self.campaign))

    def test_shared_rules_are_locked_for_every_pair_without_relabeling_old_plans(self):
        lock = dict(LOCK, rhai_balance=series.match.cpl_rhai.receipt())
        jobs = series.plan("Trial", 2, 2, [], False, lock)["fixtures"]
        for old, new in zip(self.campaign["fixtures"], jobs, strict=True):
            self.assertEqual(old["seed"], new["seed"])
            self.assertEqual(old["draft"], new["draft"])
            self.assertNotEqual(old["request"], new["request"])
        lock["rhai_balance"]["script"] = "old"
        with self.assertRaisesRegex(ValueError, "balance"):
            series.plan("Trial", 2, 2, [], False, lock)

    def test_reject_colliding_names_empty_shares_and_wrong_counts(self):
        for name, count, shares in [("../campaign", 1, 1), ("abc", 0, 1), ("abc", True, 1),
                                     ("abc", 2, 3), ("abc", 2, 0), ("abc", 1000, 2)]:
            with self.assertRaises(ValueError):
                series.plan(name, count, shares, [], True, LOCK)

    @patch.object(series.subprocess, "run")
    def test_play_verifies_local_inputs_and_calls_only_the_paired_host(self, launch):
        immediate = series.plan("Trial", 2, 2, [], True, LOCK)
        with patch.object(series, "ROOT", self.root), patch.object(series, "local", return_value=LOCK):
            series.play(self.folder, immediate, 1, 733)
            argv = launch.call_args.args[0]
            self.assertIn("Trial-001", argv)
            self.assertIn("--immediate-gold", argv)
            self.assertIn("--pair", argv)
            self.assertNotIn("--stock", argv)
            with patch.object(series, "local", return_value=dict(LOCK, build="other")):
                with self.assertRaisesRegex(ValueError, "controller"):
                    series.play(self.folder, immediate, 2, 733)
            (self.root / "Trial-001").mkdir()
            with self.assertRaisesRegex(ValueError, "existing fixture"):
                series.play(self.folder, immediate, 1, 733)
        launch.assert_called_once()

    @patch.object(series.subprocess, "run")
    def test_restricted_round_is_pinned_and_does_not_redraw_the_map(self, launch):
        restricted = series.plan("Trial", 2, 2, [], False, LOCK, domestic=True)
        self.assertNotIn("domestic_amani", self.campaign)
        self.assertEqual(series.review(self.campaign, [])["amani_policy"], "standard")
        self.assertEqual(series.review(restricted, [])["amani_policy"], "domestic")
        for normal, variant in zip(self.campaign["fixtures"], restricted["fixtures"]):
            self.assertNotEqual(normal["request"], variant["request"])
            self.assertEqual(normal["draft"], variant["draft"])
            self.assertEqual(normal["seed"], variant["seed"])
        folder = self.root / "restricted"
        key = series.save(folder, restricted)
        self.assertNotEqual(self.key, key)
        self.assertEqual(series.load(folder, key), restricted)
        with patch.object(series, "local", return_value=LOCK), patch.object(series, "ROOT", self.root):
            series.play(folder, restricted, 1, 733)
            self.assertIn("--domestic-amani", launch.call_args.args[0])
            series.play(self.folder, self.campaign, 1, 733)
            self.assertNotIn("--domestic-amani", launch.call_args.args[0])
        with self.assertRaisesRegex(ValueError, "invalid Amani policy"):
            series.plan("Trial", 2, 2, [], False, LOCK, domestic=1)

    def test_restricted_and_ordinary_database_proofs_are_not_interchangeable(self):
        _, game = self.receipts()
        variant = series.plan("Trial", 2, 2, [], False, LOCK, domestic=True)
        with self.assertRaisesRegex(ValueError, "Amani policy"):
            series.arm(self.root, variant, variant["fixtures"][0], False)
        game["inputs"]["database"]["amani_policy"] = "domestic"
        (self.root / "inputs.json").write_text(json.dumps(game["inputs"]))
        (self.root / "match.json").write_text(json.dumps(game))
        with self.assertRaisesRegex(ValueError, "Amani policy"):
            series.arm(self.root, self.campaign, self.campaign["fixtures"][0], False)
        with self.assertRaisesRegex(ValueError, "settings or seed"):
            series.arm(self.root, variant, variant["fixtures"][0], False)

    def test_every_missing_partial_and_duplicate_is_retained(self):
        (self.root / "Trial-001").mkdir()
        other = self.root / "other"
        report = series.review(self.campaign, [self.root, other])
        self.assertEqual(report["counts"], {"unverified": 1, "missing": 1})
        self.assertFalse(report["complete"])
        (other / "Trial-001").mkdir(parents=True)
        report = series.review(self.campaign, [self.root, other])
        self.assertEqual(report["counts"], {"duplicate": 1, "missing": 1})

    def test_verified_pairs_with_different_conditions_cannot_complete_a_series(self):
        for job in self.campaign["fixtures"]:
            (self.root / job["name"]).mkdir()
        base = dict(status="verified", conditions="a", active_together=False)
        for other, acceptable in [(base, True), (dict(base, conditions="b"), False),
                                  (dict(base, active_together=True), False), (dict(base, status="review"), False)]:
            with patch.object(series, "inspect_pair", side_effect=[base, other]):
                self.assertEqual(series.review(self.campaign, [self.root])["complete"], acceptable)

    def receipts(self):
        job = self.campaign["fixtures"][0]
        draft = job["draft"]
        request = series.match.setup(job["name"], draft["map"], PRESET, draft)
        request.update(CaptureGrid=True, ImmediateGold=False)
        source = dict(presets=LOCK["presets"], mods=LOCK["mods"], rhai=LOCK["rhai"],
                      host="test", draft=draft, practice_vote_policy="all_no", database=dict(
                          stock_disabled=True, rhai_disabled=155, base_ai=series.match.RHAI,
                          victories={"profile": "bbg_default"}, gold_policy="monitored"))
        audit = dict(requested=request, side="civvis", build=BUILD, outcome={"turn": 121},
                     ending="won on turn 121", last_turn=121, errors=[], technical_review=[])
        game = dict(**audit, inputs=source, conduct={"incomplete": [], "review": []},
                    turn_saves=dict(saved=121, first=1, last=121, missing=[]))
        (self.root / "turns").mkdir()
        series.write(self.root / "turns/index.json", [{"turn": i} for i in range(1, 122)])
        series.write(self.root / "inputs.json", source)
        series.write(self.root / "match.json", game)
        return audit, game

    def test_current_series_needs_the_pinned_runner_in_both_records(self):
        audit, game = self.receipts()
        job = self.campaign["fixtures"][0]
        lock = self.campaign["lock"].copy()
        lock.update(runner_profile=series.cpl_provenance.PROFILE, scripts="a" * 64)
        current = dict(self.campaign, lock=lock)
        with self.assertRaisesRegex(ValueError, "runner"):
            series.arm(self.root, current, job, False)
        source = game["inputs"]
        owl = series.match.cpl_art.OWL in source["draft"]["seats"]
        source.update(runner=lock["scripts"],
                      skipped_expansion_art_actions=dict(FrontEndActions=16, InGameActions=19 if owl else 20))
        (self.root / "inputs.json").write_text(json.dumps(source))
        with (patch.object(series.match, "audit", return_value=audit),
              patch.object(series.match.cpl_board, "archive"),
              patch.object(series.match.cpl_conduct.Review, "run", return_value=game["conduct"])):
            for value in ("a" * 64, "b" * 64, ""):
                game["observed"] = {"runner": value}
                (self.root / "match.json").write_text(json.dumps(game))
                if value == lock["scripts"]:
                    self.assertEqual(series.arm(self.root, current, job, False)["side"], "civvis")
                else:
                    with self.assertRaisesRegex(ValueError, "runner"):
                        series.arm(self.root, current, job, False)

    def test_recheck_every_derived_result_and_refuse_hidden_drift(self):
        audit, game = self.receipts()
        job = self.campaign["fixtures"][0]
        with patch.object(series.match, "audit", return_value=audit), \
                patch.object(series.match.cpl_board, "archive") as board, \
                patch.object(series.match.cpl_conduct.Review, "run", return_value=game["conduct"]) as review:
            self.assertEqual(series.arm(self.root, self.campaign, job, False)["side"], "civvis")
            self.assertTrue(board.call_args.kwargs["verify"])
            review.assert_called_once()
            for field, value in [("outcome", {"turn": 120}), ("conduct", {"review": []}),
                                 ("turn_saves", {}), ("inputs", {}), ("build", "stale")]:
                (self.root / "match.json").write_text(json.dumps(dict(game, **{field: value})))
                with self.assertRaises(ValueError):
                    series.arm(self.root, self.campaign, job, False)

    def test_one_post_victory_boundary_save_is_not_an_extra_turn(self):
        audit, game = self.receipts()
        job = self.campaign["fixtures"][0]
        with patch.object(series.match, "audit", return_value=audit), \
                patch.object(series.match.cpl_board, "archive"), \
                patch.object(series.match.cpl_conduct.Review, "run", return_value=game["conduct"]):
            def checked(turns):
                game["turn_saves"].update(saved=len(turns), first=turns[0], last=turns[-1])
                (self.root / "match.json").write_text(json.dumps(game))
                (self.root / "turns/index.json").write_text(json.dumps([{"turn": t} for t in turns]))
                return series.arm(self.root, self.campaign, job, False)
            full = list(range(1, 123))
            self.assertEqual(checked(full)["outcome"]["turn"], 121)
            for invalid in [full + [123], full + [122], full[:110] + full[111:], full[:-3]]:
                with self.assertRaisesRegex(ValueError, "autosave"):
                    checked(invalid)

    def test_reject_changed_seed_gold_or_stock_even_if_both_receipts_agree(self):
        _, game = self.receipts()
        for key, value in [("base_ai", "stock"), ("gold_policy", "immediate"), ("stock_disabled", False)]:
            other = copy.deepcopy(game)
            other["inputs"]["database"][key] = value
            (self.root / "inputs.json").write_text(json.dumps(other["inputs"]))
            (self.root / "match.json").write_text(json.dumps(other))
            with self.assertRaisesRegex(ValueError, "unverified base"):
                series.arm(self.root, self.campaign, self.campaign["fixtures"][0], False)
        game["requested"]["GameSeed"] += 1
        (self.root / "inputs.json").write_text(json.dumps(game["inputs"]))
        (self.root / "match.json").write_text(json.dumps(game))
        with self.assertRaisesRegex(ValueError, "settings or seed"):
            series.arm(self.root, self.campaign, self.campaign["fixtures"][0], False)

    def test_conduct_holds_suppress_outcomes_and_cannot_be_overridden_by_pair_json(self):
        games = [dict(side="civvis", inputs={"host": "test"}, opening={"sha256": "aaa"},
                      opposing_teams_active_together=False, conduct={"review": ["check"], "incomplete": []}),
                 dict(side="control", conduct={"review": [], "incomplete": []})]
        pair = dict(errors=[], conduct_review=["civvis"], outcomes=None)
        series.write(self.root / "pair.json", pair)
        with patch.object(series, "arm", side_effect=games * 2), patch.object(series.match, "paired_report", return_value=pair):
            result = series.inspect_pair(self.root, self.campaign, self.campaign["fixtures"][0])
            self.assertEqual(result["status"], "review")
            self.assertNotIn("outcomes", result)
            (self.root / "pair.json").write_text(json.dumps(dict(pair, outcomes=[{}, {}])))
            with self.assertRaisesRegex(ValueError, "pair differs"):
                series.inspect_pair(self.root, self.campaign, self.campaign["fixtures"][0])


if __name__ == "__main__":
    unittest.main()

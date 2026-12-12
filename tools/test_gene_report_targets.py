import json
from pathlib import Path
import tempfile
import unittest

from gene_report_targets import analyze


class TargetReportTests(unittest.TestCase):
    def report(self, rows, gene="victory-portfolio", *, by_mask=False):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "rows.jsonl"
            records = [{"kind": "header", "genes": ["victory-portfolio"]}, *rows]
            path.write_text("".join(json.dumps(row) + "\n" for row in records))
            return analyze([path], gene, by_mask=by_mask)

    def row(self, seed, seat, on, win, target="civvis", **extra):
        return dict(kind="game", seed=seed, seat=seat, genome=str(int(on)),
                    win=win, player_target=target, turn=200, victory="science", **extra)

    def test_adaptive_and_fixed_contracts_are_separate(self):
        rows = [self.row(1, 0, True, True), self.row(1, 1, False, False),
                self.row(2, 0, True, False, "science"), self.row(2, 1, False, True, "science")]
        result = self.report(rows)
        self.assertEqual(result["targets"]["civvis"]["gene_contrast"]["win_difference_pp"], 100)
        self.assertEqual(result["targets"]["science"]["gene_contrast"]["win_difference_pp"], -100)

    def test_missing_targets_are_not_silently_adaptive(self):
        result = self.report([self.row(1, 0, True, True, "")])
        self.assertIn("unknown", result["targets"])
        self.assertNotIn("civvis", result["targets"])

    def test_mask_split_retains_the_original_assignment_and_pooled_report(self):
        rows = [self.row(1, 0, True, True, "diplomacy"),
                self.row(1, 1, False, False, "diplomatic", victories_off=[]),
                self.row(2, 0, True, False, "diplomatic", victories_off=["religious", "diplomatic"]),
                self.row(2, 1, False, True, "diplomatic", victories_off=["diplomacy", "religion"]),
                self.row(2, 2, False, False, victories_off=["diplomatic", "religious"])]
        pooled = self.report(rows)
        split = self.report(rows, by_mask=True)
        masks = split.pop("by_mask")
        # The temp paths can differ between calls.
        self.assertEqual(pooled["targets"], split["targets"])
        self.assertNotIn("by_mask", pooled)
        self.assertEqual(set(masks), {"none", "diplomatic+religious"})
        open_game = masks["none"]
        closed = masks["diplomatic+religious"]
        self.assertEqual((open_game["games"], open_game["seats"]), (1, 2))
        self.assertEqual((closed["games"], closed["seats"]), (1, 3))
        self.assertEqual(closed["targets"]["civvis"]["seats"], 1)
        for group, delta in [(open_game, 100), (closed, -100)]:
            contrast = group["targets"]["diplomatic"]["gene_contrast"]
            self.assertEqual(contrast["win_difference_pp"], delta)
            self.assertIsNone(contrast["cluster_se_pp"])

    def test_mask_contrasts_keep_clusters_and_use_each_headers_gene_order(self):
        rows = [self.row(1, 0, True, True, victories_off=["diplomatic"]),
                self.row(1, 1, False, False, victories_off=["diplomatic"]),
                {"kind": "header", "genes": ["other", "victory-portfolio"]},
                dict(self.row(2, 0, True, False, victories_off=["diplomatic"]), genome="01"),
                dict(self.row(2, 1, False, True, victories_off=["diplomatic"]), genome="10")]
        masked = self.report(rows, by_mask=True)["by_mask"]["diplomatic"]
        contrast = masked["targets"]["civvis"]["gene_contrast"]
        self.assertEqual(contrast["games"], 2)
        self.assertEqual(contrast["win_difference_pp"], 0)
        self.assertAlmostEqual(contrast["cluster_se_pp"], 100)
        rows[2]["genes"] = ["other"]
        with self.assertRaisesRegex(ValueError, "active header"):
            self.report(rows, by_mask=True)

    def test_one_game_cannot_land_in_two_masks(self):
        rows = [self.row(9, 0, True, True),
                self.row(9, 1, False, False, victories_off=["diplomatic"])]
        with self.assertRaisesRegex(ValueError, "inconsistent victory masks"):
            self.report(rows, by_mask=True)
        rows[1]["arm"] = 1
        masks = self.report(rows, gene=None, by_mask=True)["by_mask"]
        self.assertEqual(set(masks), {"none", "diplomatic"})
        self.assertNotIn("gene_contrast", masks["none"]["targets"]["civvis"])

    def test_invalid_mask_cannot_be_misread_as_a_list_of_characters(self):
        for invalid in ["diplomatic", [None], ["diplomatic+religious"], ["none"], [""]]:
            with self.subTest(invalid=invalid), self.assertRaisesRegex(ValueError, "victories_off"):
                self.report([self.row(9, 0, True, True, victories_off=invalid)], by_mask=True)

    def test_shared_winners_use_game_clusters(self):
        rows = [self.row(1, 0, True, True), self.row(1, 1, False, False),
                self.row(2, 0, True, False), self.row(2, 1, False, True)]
        contrast = self.report(rows)["targets"]["civvis"]["gene_contrast"]
        self.assertEqual(contrast["games"], 2)
        self.assertAlmostEqual(contrast["cluster_se_pp"], 100)

    def test_single_game_and_missing_arm_have_no_precision_claim(self):
        result = self.report([self.row(1, 0, True, True)])
        contrast = result["targets"]["civvis"]["gene_contrast"]
        self.assertIsNone(contrast["win_difference_pp"])
        self.assertIsNone(contrast["cluster_se_pp"])

    def test_constant_outcomes_do_not_claim_zero_uncertainty(self):
        rows = [self.row(seed, seat, seat == 0, False)
                for seed in (1, 2) for seat in (0, 1)]
        contrast = self.report(rows)["targets"]["civvis"]["gene_contrast"]
        self.assertEqual(contrast["win_difference_pp"], 0)
        self.assertIsNone(contrast["interval_95_pp"])

    def test_missing_telemetry_is_counted_as_missing(self):
        diagnostics = self.report([self.row(1, 0, True, True)])["targets"]["civvis"]["diagnostics"]
        self.assertEqual(diagnostics["missing_seats"], 1)
        self.assertIsNone(diagnostics["primary_switches_mean"])

    def test_losses_are_censored_for_finish_error(self):
        telemetry = {"committed_turn": 100, "primary_switches": 2,
                     "trace": [{"turn": 100, "primary": "science", "expected_finish": 180}]}
        rows = [self.row(1, 0, True, True, victory_portfolio=telemetry),
                self.row(1, 1, False, False, victory_portfolio=telemetry)]
        diagnostics = self.report(rows)["targets"]["civvis"]["diagnostics"]
        self.assertEqual(diagnostics["realized_same_lane_forecasts"], 1)
        self.assertEqual(diagnostics["realized_finish_error_turns_mean"], 20)

    def test_first_and_latest_forecast_errors_remain_distinct(self):
        telemetry = {"trace": [
            {"turn": 100, "primary": "science", "expected_finish": 180},
            {"turn": 190, "primary": "science", "expected_finish": 205},
            {"turn": 200, "primary": "science", "expected_finish": 200},
        ]}
        rows = [self.row(1, 0, True, True, victory_portfolio=telemetry)]
        diagnostics = self.report(rows)["targets"]["civvis"]["diagnostics"]
        self.assertEqual(diagnostics["realized_finish_error_turns_mean"], 20)
        self.assertEqual(diagnostics["realized_latest_finish_error_turns_mean"], -5)
        self.assertEqual(diagnostics["realized_latest_finish_error_turns_mae"], 5)

    def test_zero_first_error_and_empty_last_allocation_survive_trace_reduction(self):
        telemetry = {"first_commitment_turn": 52, "primary_switches": 2, "dropped_trace_points": 4,
                     "trace": [
                         {"turn": 80, "phase": "buildup", "primary": "science",
                          "expected_finish": 200, "production_allocation": {"primary": 8}},
                         {"turn": 90, "phase": "finish", "primary": "science",
                          "expected_finish": 202, "production_allocation": {}},
                         {"turn": 100, "phase": "recovery", "cities": 2, "science": 32,
                          "bottleneck": "power"}]}
        rows = [self.row(1, 0, True, True, victory_portfolio=telemetry),
                self.row(2, 0, False, False, victory_portfolio={})]
        target = self.report(rows, by_mask=True)["by_mask"]["none"]["targets"]["civvis"]
        metrics = target["diagnostics"]
        self.assertEqual(metrics["measured_seats"], 2)
        self.assertEqual(metrics["trace_points"], 3)
        self.assertEqual(metrics["dropped_trace_points"], 4)
        self.assertEqual(metrics["last_bottlenecks"], {"power": 1})
        self.assertEqual(metrics["last_observed_means"], {"science": 32})
        self.assertEqual(metrics["last_developed_allocation_shares"], {})
        self.assertEqual(metrics["realized_finish_error_turns_mean"], 0)
        self.assertEqual(metrics["realized_latest_finish_error_turns_mean"], -2)
        self.assertEqual(target["diagnostics_by_treatment"]["on"]["commitment_turn_median"], 52)

    def test_allocation_uses_one_developed_snapshot_per_seat(self):
        def point(primary, growth):
            return dict(phase="finish", production_allocation=dict(
                primary=primary, secondary=0, other=growth, idle=0,
                settlers_and_builders=growth))
        rows = [self.row(1, 0, True, False, victory_portfolio={
                    "trace": [point(0, 10), point(8, 2)]}),
                self.row(2, 0, True, False, victory_portfolio={
                    "trace": [point(4, 6)]})]
        diagnostics = self.report(rows)["targets"]["civvis"]["diagnostics"]
        self.assertAlmostEqual(diagnostics["last_developed_allocation_shares"]["primary"], 0.6)
        self.assertAlmostEqual(diagnostics["last_developed_allocation_shares"]["settlers_and_builders"], 0.4)

    def test_duplicate_seats_are_rejected(self):
        row = self.row(1, 0, True, True)
        with self.assertRaisesRegex(ValueError, "duplicate seat"):
            self.report([row, row])

    def test_absent_gene_is_rejected(self):
        with self.assertRaisesRegex(ValueError, "not in the active header"):
            self.report([self.row(1, 0, True, True)], "absent")

    def test_empty_input_is_an_error(self):
        with self.assertRaisesRegex(ValueError, "no measured"):
            self.report([])


if __name__ == "__main__":
    unittest.main()

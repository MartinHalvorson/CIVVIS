import gzip
import io
import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch
from civ6_transfer_calibration import finite, live_samples, native_samples, quantiles, summarize


class CalibrationTests(unittest.TestCase):
    def native_rows(self, rows):
        with tempfile.TemporaryDirectory() as directory:
            file = Path(directory) / "batch.jsonl"
            file.write_text("".join(json.dumps(row) + "\n" for row in rows))
            return list(native_samples([file]))

    def test_reserved_chairs_supply_the_opponent_distribution(self):
        header = {"kind": "header", "rivals": "firaxis-faithful", "rival_chairs": 2,
                  "handicap": "rivals", "rival_mod": "rhai-5", "target_mix": "science"}
        measured = {"kind": "game", "seed": 14, "seat": 1, "player_target": "science",
                    "trajectory": [{"turn": 50, "cities": 2}]}
        rival = {"kind": "rival", "seed": 14, "seat": 0, "player_target": "",
                 "rival_target": "culture", "trajectory": [{"turn": 50, "cities": 8}],
                 "victory_portfolio": {"trace": [{"turn": 1, "primary": "science"}]}}
        other = dict(rival, seat=2, rival_target="own-choice",
                     trajectory=[{"turn": 50, "cities": 10}, {"turn": 75, "alive": False}],
                     victory_portfolio={"trace": [{"turn": 5, "primary": "culture"}]})
        samples = self.native_rows([header, rival, measured, other])
        self.assertEqual({row["seat"] for row in samples}, {0, 2})
        cohort, = summarize(samples)["cohorts"]
        self.assertEqual(cohort["native_games"], 1)
        self.assertEqual(cohort["metrics"]["cities"]["native"]["median"], 9)
        self.assertEqual(set(cohort["native_targets"]), {"culture", "own-choice"})
        self.assertEqual(cohort["rival_openings"], {"culture": {"science": 1},
                                                     "own-choice": {"unrecorded": 1}})

    def test_single_rival_before_the_chair_count_and_plain_self_play(self):
        measured = {"kind": "game", "seed": 25, "seat": 0, "player_target": "culture",
                    "trajectory": [{"turn": 50, "cities": 2}]}
        other = dict(measured, seat=1, player_target="science")
        plain = self.native_rows([{"kind": "header", "rivals": ""}, measured, other])
        self.assertEqual([r["target"] for r in plain], ["culture", "science"])
        self.assertNotIn("rival_openings", summarize(plain)["cohorts"][0])
        legacy = self.native_rows([{"kind": "header", "rivals": "firaxis-mix"},
                                   measured, dict(other, kind="rival", player_target="")])
        self.assertEqual([(r["seat"], r["target"]) for r in legacy], [(1, "unrecorded")])

    def test_cannot_mix_rivals_with_measured_players_or_other_pace_settings(self):
        header = {"kind": "header", "rivals": "firaxis-faithful", "rival_chairs": 1,
                  "rival_mod": "rhai-5", "rival_lanes": "culture:40,science:60"}
        for change in ({"rival_mod": "rhai-5-live"}, {"rival_pace": True},
                       {"rival_lanes": "culture:20,science:80"}, {"rival_no_era_boosts": True},
                       {"rival_rung": "-2"}, {"rivals": "", "rival_chairs": 0}):
            with self.subTest(change=change), self.assertRaisesRegex(ValueError, "rival fields"):
                self.native_rows([header, dict(header, **change)])

    def test_an_incomplete_rival_field_cannot_fall_back_to_the_measured_seat(self):
        header = {"kind": "header", "rivals": "firaxis-faithful", "rival_chairs": 2}
        measured = {"kind": "game", "seed": 31, "seat": 0, "trajectory": [{"turn": 25}]}
        rival = dict(measured, kind="rival", seat=1)
        with self.assertRaisesRegex(ValueError, "31.*2 rival"):
            self.native_rows([header, measured, rival, rival])

    def test_ledger_runs_can_supply_the_same_readings_compressed(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "summary.json").write_text('{"configured": true}')
            event = {"kind": "state", "turn": 25, "rivals": [{"player": 1, "science": 19}]}
            with gzip.open(root / "events.jsonl.gz", "wt") as stream:
                stream.write(json.dumps(event))
            self.assertEqual(list(live_samples(root))[0]["values"], {"science": 19})
            event["rivals"][0]["science"] = 30
            (root / "events.jsonl").write_text(json.dumps(event))
            self.assertEqual(list(live_samples(root))[0]["values"], {"science": 30})

    def test_rival_counts_may_vary_by_shard_but_conflicting_openings_cannot_be_hidden(self):
        header = {"kind": "header", "rivals": "firaxis-faithful",
                  "rival_games": {"firaxis-faithful": 1}}
        more = dict(header, rival_games={"firaxis-faithful": 2})
        rival = {"kind": "rival", "seed": 17, "seat": 1, "rival_target": "culture",
                 "trajectory": [{"turn": 25, "cities": 3}],
                 "victory_portfolio": {"trace": [{"turn": 1, "primary": "science"}]}}
        samples = self.native_rows([header, rival, more, rival, dict(rival, seed=18)])
        cohort, = summarize(samples)["cohorts"]
        self.assertEqual(cohort["rival_openings"], {"culture": {"science": 2}})
        self.assertNotIn("rival_games", cohort["rival_field"])
        for second in [header, more]:
            with self.subTest(second=second), self.assertRaisesRegex(ValueError, "conflicting observations"):
                summarize(self.native_rows([header, rival, second, dict(rival, victory_portfolio=None)]))

    def test_rivals_cannot_supply_a_tournament_mixture(self):
        from civ6_transfer_calibration import main
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "summary.json").write_text('{"configured": true}')
            (root / "events.jsonl").touch()
            file = root / "batch.jsonl"
            rows = [{"kind": "header", "rivals": "firaxis-faithful"},
                    {"kind": "rival", "seat": 1, "seed": 5, "rival_target": "science",
                     "trajectory": [{"turn": 25, "cities": 2}]}]
            file.write_text("\n".join(map(json.dumps, rows)))
            args = ["calibration", "--live", directory, "--native", str(file), "--fit-target-mix"]
            with patch("sys.argv", args), patch("sys.stdout", new_callable=io.StringIO) as output:
                self.assertEqual(main(), 0)
            result = json.loads(output.getvalue())["target_mix_calibration"]
            self.assertEqual(result["status"], "insufficient_evidence")
            self.assertIn("--target-mix", result["reason"])

    def comparison_rows(self):
        profile = {"map": "continents", "width": 74, "height": 46, "players": 6,
                   "city_states": 9, "ruleset": "RULESET_EXPANSION_2", "modes": [], "native_competitions": True}
        return [{"cohort": ("online", "emperor", 100), "source": source,
                 "run": source, "seat": 0, "target": "science", "model_build": "build",
                 "profile": dict(profile), "values": {"techs": value}}
                for source, value in (("live", 20), ("native", 30))]

    def test_only_complete_matching_profiles_can_report_a_pace_gap(self):
        rows = self.comparison_rows()
        cohort = summarize(rows)["cohorts"][0]
        self.assertEqual(cohort["status"], "comparable_pace")
        self.assertEqual(cohort["metrics"]["techs"]["median_gap"], 10)
        for key, mismatch in (("map", "pangaea"), ("width", 60), ("players", 4),
                              ("city_states", 0), ("ruleset", "RULESET_STANDARD"),
                              ("modes", ["monopolies"]), ("native_competitions", False)):
            with self.subTest(key=key):
                rows = self.comparison_rows()
                rows[1]["profile"][key] = mismatch
                cohorts = summarize(rows)["cohorts"]
                self.assertEqual(len(cohorts), 2)
                self.assertTrue(all(c["status"] == "unmatched_cohort" for c in cohorts))
                self.assertTrue(all(c["metrics"]["techs"]["median_gap"] is None for c in cohorts))

    def test_missing_profile_or_unidentified_build_is_not_comparable(self):
        rows = self.comparison_rows()
        for row in rows: row["profile"].pop("players")
        self.assertEqual(summarize(rows)["cohorts"][0]["status"], "incomplete_profile")
        rows = self.comparison_rows()
        rows[1].pop("model_build")
        self.assertEqual(summarize(rows)["cohorts"][0]["status"], "unidentified_or_mixed_native_builds")

    def test_duplicate_continuation_observations_cannot_inflate_a_cohort(self):
        rows = self.comparison_rows()
        self.assertEqual(summarize(rows), summarize(rows + rows))
        duplicate = dict(rows[0], values={"techs": 99})
        with self.assertRaisesRegex(ValueError, "conflicting observations"):
            summarize(rows + [duplicate])

    def test_mode_order_is_irrelevant_but_native_build_identity_is_not(self):
        rows = self.comparison_rows()
        rows[0]["profile"]["modes"] = ["a", "b"]
        rows[1]["profile"]["modes"] = ["b", "a"]
        self.assertEqual(len(summarize(rows)["cohorts"]), 1)
        rows.append(dict(rows[1], model_build="other-build"))
        cohort = summarize(rows)["cohorts"][0]
        self.assertEqual(cohort["status"], "unidentified_or_mixed_native_builds")
        self.assertIsNone(cohort["metrics"]["techs"]["median_gap"])

    def test_deliberate_action_probes_are_not_opponent_calibration_data(self):
        with tempfile.TemporaryDirectory() as directory:
            (Path(directory) / "summary.json").write_text(json.dumps(
                {"configured": True, "isolated_action_probes": True}))
            with self.assertRaisesRegex(ValueError, "diagnostic game"):
                list(live_samples(directory))

    def test_different_information_contracts_cannot_be_pooled(self):
        with tempfile.TemporaryDirectory() as directory:
            file = Path(directory) / "epochs.jsonl"
            file.write_text('\n'.join(json.dumps({"kind": "header", "player_contract": contract})
                                      for contract in ("legacy", "observed-player-v1")))
            with self.assertRaisesRegex(ValueError, "mix player contracts"):
                list(native_samples([file]))

    def test_different_target_mixtures_cannot_supply_one_reference_distribution(self):
        with tempfile.TemporaryDirectory() as directory:
            file = Path(directory) / "mixtures.jsonl"
            file.write_text('\n'.join(json.dumps({"kind": "header", "player_contract": "observed-player-v1", "target_mix": mix})
                                      for mix in ("science,culture", "science,science")))
            with self.assertRaisesRegex(ValueError, "target mixtures"):
                list(native_samples([file]))

    def test_repeated_inputs_deduplicate_without_erasing_other_difficulties(self):
        with tempfile.TemporaryDirectory() as directory:
            files = []
            for difficulty in ("prince", "emperor"):
                file = Path(directory) / f"{difficulty}.jsonl"
                header = {"kind": "header", "speed": "online", "difficulty": difficulty,
                          "build": {"binary_sha256": "same-build"}}
                rows = [header, {"kind": "game", "seed": 1, "seat": 0,
                                 "player_target": "science", "trajectory": [{"turn": 25, "cities": 3}]}]
                file.write_text("".join(json.dumps(row) + "\n" for row in rows))
                files.append(file)
            samples = list(native_samples(files + files))
        self.assertEqual(len(samples), 2)
        self.assertEqual({s["cohort"][1] for s in samples}, {"prince", "emperor"})
        self.assertEqual(len({s["run"] for s in samples}), 2)

    def test_missing_values_are_not_zero(self):
        self.assertEqual(quantiles([]), {"n": 0})
        for missing in (None, -1, float("nan"), float("inf"), True):
            self.assertFalse(finite(missing))
        self.assertTrue(finite(0))

    def test_eliminated_seats_are_not_zero_pace_live_opponents(self):
        with tempfile.TemporaryDirectory() as directory:
            file = Path(directory) / "rows.jsonl"
            rows = [{"kind": "header"}, {"kind": "game", "seed": 1, "seat": 0,
                    "trajectory": [{"turn": 25, "alive": True, "cities": 1},
                                   {"turn": 50, "alive": False, "cities": 0}]}]
            file.write_text("\n".join(map(json.dumps, rows)))
            samples = list(native_samples([file]))
            self.assertEqual(len(samples), 1)
            self.assertEqual(samples[0]["cohort"][2], 25)

    def test_percentiles_include_tails(self):
        self.assertEqual(quantiles([0, 10, 20]), {"n": 3, "p10": 2., "median": 10., "p90": 18.})

    def test_difficulty_is_not_fitted_away(self):
        rows = [{"cohort": ("online", difficulty, 100), "source": source,
                 "run": source, "seat": 0, "target": "science", "values": {"techs": 40}}
                for source, difficulty in (("native", "prince"), ("live", "emperor"))]
        report = summarize(rows)
        self.assertEqual(len(report["cohorts"]), 2)
        self.assertTrue(all(c["status"] == "unmatched_cohort" for c in report["cohorts"]))
        self.assertTrue(all(c["metrics"]["techs"]["median_gap"] is None for c in report["cohorts"]))

    def test_all_six_seats_contribute_not_only_the_winner(self):
        rows = [{"cohort": ("online", "prince", 100), "source": "native", "run": "game",
                 "seat": seat, "target": "culture", "values": {"techs": seat}} for seat in range(6)]
        cohort = summarize(rows)["cohorts"][0]
        self.assertEqual(cohort["metrics"]["techs"]["native"]["n"], 6)
        self.assertEqual(cohort["native_games"], 1)


if __name__ == "__main__": unittest.main()

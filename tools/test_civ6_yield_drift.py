"""Hermetic tests for the yield-fidelity instrument.

No binary, no run directory: these pin the pure comparison and episode logic
on synthetic host/model records, the way the instrument reads them.
"""

import json
import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))

import civ6_yield_drift as drift  # noqa: E402


def yields(**values):
    base = {k: 0.0 for k in drift.YIELDS}
    base.update(values)
    return base


class YieldDeltaTest(unittest.TestCase):
    def test_delta_is_model_minus_host_per_yield(self):
        delta = drift.yield_delta(yields(food=5, gold=2.5), yields(food=6, gold=2.5, faith=1))
        self.assertEqual(delta["food"], 1.0)
        self.assertEqual(delta["gold"], 0.0)
        self.assertEqual(delta["faith"], 1.0)
        self.assertEqual(delta["science"], 0.0)

    def test_single_precision_host_noise_rounds_away(self):
        # The mod prints single-precision floats (5.85156 for 6.5 * 0.9).
        delta = drift.yield_delta(yields(science=5.85156), yields(science=5.85))
        self.assertEqual(delta["science"], 0.0)


class CityComparisonTest(unittest.TestCase):
    def test_cities_pair_by_host_coordinates_and_skip_exports_without_yields(self):
        state = {"cities": [
            {"name": "Rome", "x": 5, "y": 4, "yields": yields(food=10), "housing": 8,
             "amenities": 3},
            {"name": "Antium", "x": 9, "y": 9},  # older mod: no yields
        ]}
        dump = {"cities": [
            {"name": "Rome", "x": 5, "y": 4, "model_yields": yields(food=12),
             "model_housing": 9.5, "model_amenities": 5},
            {"name": "Antium", "x": 9, "y": 9, "model_yields": yields(food=1)},
        ]}
        records = drift.city_comparisons(state, dump)
        self.assertEqual([r["name"] for r in records], ["Rome"])
        self.assertEqual(records[0]["delta"]["food"], 2.0)
        # 9.5 floors to the 9 the host would show, one above its 8.
        self.assertEqual(records[0]["housing_delta"], 1.0)
        self.assertEqual(records[0]["amenities_delta"], 2)

    def test_the_mods_could_not_read_sentinel_is_not_a_housing_claim(self):
        state = {"cities": [{"name": "Rome", "x": 5, "y": 4, "yields": yields(),
                             "housing": -1, "amenities": -1}]}
        dump = {"cities": [{"name": "Rome", "x": 5, "y": 4, "model_yields": yields(),
                            "model_housing": 4.0, "model_amenities": 2}]}
        record = drift.city_comparisons(state, dump)[0]
        self.assertNotIn("housing_delta", record)
        self.assertNotIn("amenities_delta", record)


class TileDiffTest(unittest.TestCase):
    def test_disagreeing_worked_plots_are_named_with_the_mirrors_plot(self):
        host = {"x": 5, "y": 4, "worked": [
            {"x": 5, "y": 4, "yields": yields(food=3)},            # centre: skipped
            {"x": 6, "y": 4, "yields": yields(food=4, production=1)},
            {"x": 7, "y": 4, "yields": yields(food=2)},
            {"x": 5, "y": 5, "yields": yields()},                   # district plot: no model tile
        ]}
        model = {"ledger": {"tiles": [
            {"x": 6, "y": 4, "yields": yields(food=2)},
            {"x": 7, "y": 4, "yields": yields(food=2)},
        ]}}
        plots = {(6, 4): {"t": "grassland", "f": "volcanic_soil"}}
        diffs = drift.tile_diffs(host, model, plots)
        self.assertEqual(len(diffs), 1)
        self.assertEqual((diffs[0]["x"], diffs[0]["y"]), (6, 4))
        self.assertEqual(diffs[0]["delta"]["food"], -2.0)
        self.assertEqual(diffs[0]["delta"]["production"], -1.0)
        self.assertEqual(diffs[0]["plot"]["f"], "volcanic_soil")

    def test_an_export_without_plot_yields_reports_nothing(self):
        host = {"x": 5, "y": 4, "worked": [{"x": 6, "y": 4}]}
        model = {"ledger": {"tiles": [{"x": 6, "y": 4, "yields": yields(food=2)}]}}
        self.assertEqual(drift.tile_diffs(host, model), [])


class SuzerainCardTest(unittest.TestCase):
    """The host pays these cards on the empire total, CIVVIS in each city."""

    STATE = {
        "policies": ["POLICY_COLLECTIVE_ACTIVISM"],
        "minors": [{"suzerain": 0}, {"suzerain": 0}, {"suzerain": 3}, {"suzerain": -1}],
        "cities": [{"x": 1, "y": 2, "yields": yields(culture=100.0, science=50.0)}],
    }

    def test_a_held_card_is_shared_out_to_the_cities(self):
        dump = {"cities": [{"x": 1, "y": 2, "model_yields": yields(culture=110.0, science=50.0)}]}
        row, = drift.city_comparisons(self.STATE, dump)
        self.assertEqual(row["delta"]["culture"], 0.0)
        self.assertEqual(row["delta"]["science"], 0.0)
        self.assertEqual(row["host"]["yields"]["culture"], 100.0)

    def test_suzerain_cards_use_the_player_who_observed_the_turn(self):
        def observation(turn):
            return dict(self.STATE, kind="state", turn=turn,
                        policies=["POLICY_COLLECTIVE_ACTIVISM", "POLICY_INTERNATIONAL_SPACE_AGENCY"])

        records = [
            observation(1),
            {"kind": "seat", "local_player": 3},
            observation(2),
            {"kind": "seat", "local_player": 1},
            observation(3),
            {"kind": "seat", "local_player": -1},
            observation(4),
        ]
        with tempfile.TemporaryDirectory() as root:
            (Path(root) / "events.jsonl").write_text(
                "".join(json.dumps(r) + "\n" for r in records), encoding="utf-8"
            )
            states = drift.load_states(root)
        for turn, held in [(1, 2), (2, 1), (3, 0), (4, 0)]:
            state = states[turn]
            raw = state["cities"][0]["yields"]
            adjusted = drift.host_city_yields(state, raw)
            self.assertAlmostEqual(adjusted["culture"], 100 + 5 * held)
            self.assertAlmostEqual(adjusted["science"], 50 + 2.5 * held)
            self.assertEqual(raw, yields(culture=100.0, science=50.0))

    def test_without_the_card_the_city_is_compared_as_exported(self):
        dump = {"cities": [{"x": 1, "y": 2, "model_yields": yields(culture=110.0, science=50.0)}]}
        row, = drift.city_comparisons(dict(self.STATE, policies=[]), dump)
        self.assertEqual(row["delta"]["culture"], 10.0)


class DefaultBinaryTest(unittest.TestCase):
    """The published cache went stale in August 2026 and was still the answer."""

    def test_the_newer_live_build_is_taken(self):
        with tempfile.TemporaryDirectory() as raw:
            home = Path(raw)
            published = home / ".cache/civvis/live-game-runtime/published/b212a3c7/civvis_orders"
            checkout = home / "CIVVIS/target/release/civvis_orders"
            with mock.patch.object(drift, "REPO", home / "no-build-here"), \
                 mock.patch.object(drift.Path, "home", return_value=home):
                self.assertIsNone(drift.default_binary())
                for path, written in ((published, 1_000), (checkout, 2_000)):
                    path.parent.mkdir(parents=True)
                    path.write_text("")
                    os.utime(path, (written, written))
                    self.assertEqual(drift.default_binary(), str(path))
                os.utime(published, (3_000, 3_000))
                self.assertEqual(drift.default_binary(), str(published))


class EpisodeTest(unittest.TestCase):
    def test_runs_split_on_a_change_of_delta_and_on_gaps_in_turns(self):
        series = {("Rome", "gold"): {10: 1.0, 11: 1.0, 12: 1.0, 13: 2.0, 14: 2.0,
                                     16: 2.0, 17: 0.0, 18: -0.9, 19: -0.9, 20: -0.9}}
        found = drift.episodes(series, min_len=3)
        spans = [(e["start"], e["end"], e["delta"], e["persistent"]) for e in found]
        self.assertEqual(spans, [
            (10, 12, 1.0, True),
            (13, 14, 2.0, False),
            (16, 16, 2.0, False),
            (18, 20, -0.9, True),
        ])

    def test_zero_deltas_never_form_an_episode(self):
        series = {("Rome", "food"): {1: 0.0, 2: 0.0, 3: 0.01}}
        self.assertEqual(drift.episodes(series), [])


class StateChangeTest(unittest.TestCase):
    def test_names_city_and_empire_changes_between_two_states(self):
        before = {"policies": ["POLICY_A"], "techs": ["TECH_X"], "government": "G1",
                  "resolutions": [],
                  "cities": [{"name": "Rome", "buildings": ["BUILDING_MONUMENT"],
                              "districts": [], "worked": [{"x": 1, "y": 1}], "pop": 3}]}
        after = {"policies": ["POLICY_B"], "techs": ["TECH_X", "TECH_Y"], "government": "G1",
                 "resolutions": [{"type": "WC_RES_TRADE_TREATY", "option": 1, "target": "0"}],
                 "cities": [{"name": "Rome",
                             "buildings": ["BUILDING_MONUMENT", "BUILDING_GRANARY"],
                             "pillaged_buildings": ["BUILDING_MONUMENT"],
                             "districts": [], "worked": [{"x": 1, "y": 2}], "pop": 4}]}
        lines = drift.state_changes(before, after, "Rome")
        joined = "\n".join(lines)
        self.assertIn("city.pop: 3 -> 4", joined)
        self.assertIn("BUILDING_GRANARY", joined)
        self.assertIn("city.pillaged_buildings", joined)
        self.assertIn("worked: -[(1, 1)] +[(1, 2)]", joined)
        self.assertIn("state.policies: -['POLICY_A'] +['POLICY_B']", joined)
        self.assertIn("state.techs: -[] +['TECH_Y']", joined)
        self.assertIn("state.resolutions: -[] +[{'option': 1, 'target': '0', "
                      "'type': 'WC_RES_TRADE_TREATY'}]", joined)
        self.assertNotIn("government", joined)

    def test_first_turn_has_nothing_to_compare(self):
        self.assertEqual(drift.state_changes(None, {}, "Rome"), ["(first turn compared)"])


class YieldSourceParserTest(unittest.TestCase):
    def test_amount_and_label_rows_survive_and_headers_drop(self):
        text = "+12.4 Science per turn\n\n+4.0 from Districts\n+3 from Buildings\n" \
               "+3.5 from Citizens\n-10% from Amenities\nSomething without a number"
        rows = drift.parse_yield_sources(text)
        self.assertEqual(rows, [
            (12.4, "Science per turn"),
            (4.0, "from Districts"),
            (3.0, "from Buildings"),
            (3.5, "from Citizens"),
            (-10.0, "from Amenities"),
        ])

    def test_empty_or_missing_text_is_no_rows(self):
        self.assertEqual(drift.parse_yield_sources(""), [])
        self.assertEqual(drift.parse_yield_sources(None), [])


class PlayerFaithTest(unittest.TestCase):
    """The empire-level Faith figure: the host's `faith_per_turn` against the
    model's cities + unused Great Person points + founder beliefs."""

    def test_the_host_rate_wins_and_the_balance_is_the_older_exports_fallback(self):
        states = {
            10: {"faith": 100, "faith_per_turn": 61.5},
            11: {"faith": 160},
            12: {"faith": 40},        # a purchase: nothing can be read at 11
            13: {"faith": 45},
        }
        self.assertEqual(drift.host_faith_income(states, 10), (61.5, "faith_per_turn"))
        self.assertEqual(drift.host_faith_income(states, 11), (None, None))
        self.assertEqual(drift.host_faith_income(states, 12), (5.0, "balance"))
        self.assertEqual(drift.host_faith_income(states, 13), (None, None))

    def test_the_model_is_split_into_cities_unused_points_and_beliefs(self):
        states = {
            230: {
                "faith": 500, "faith_per_turn": 113.0,
                "faith_sources": "+49 from Cities\n+60 from Other",
                "great_person_points_per_turn": {
                    "GREAT_PERSON_CLASS_SCIENTIST": 30, "GREAT_PERSON_CLASS_PROPHET": 4,
                },
            },
        }
        dump = {
            "model_empire_yields": yields(faith=114.6),
            "player_extras": yields(faith=66.0),
            "unused_great_person_faith": 66.0,
            "unused_great_person_classes": ["prophet", "scientist"],
            "great_person_points_per_turn": {"scientist": 31.0, "prophet": 4.0},
        }
        record = drift.player_comparison(states, 230, dump)
        self.assertEqual(record["source"], "faith_per_turn")
        self.assertEqual(record["delta"], 1.6)
        self.assertEqual(record["cities"], 48.6)
        self.assertEqual(record["unused_gpp"], 66.0)
        self.assertEqual(record["beliefs"], 0.0)
        self.assertEqual(record["gpp_host"], {"scientist": 30.0, "prophet": 4.0})
        self.assertEqual(record["gpp_model"], {"scientist": 31.0, "prophet": 4.0})
        self.assertIn("from Other", record["sources"])
        # A dump older than the split still compares the totals.
        self.assertIsNone(drift.player_comparison(states, 230, {}))

    def test_a_balance_read_cannot_resolve_below_one_faith(self):
        states = {50: {"faith": 45}, 51: {"faith": 48}}
        dump = {"model_empire_yields": yields(faith=2.9), "player_extras": yields(faith=2.0),
                "unused_great_person_faith": 2.0}
        record = drift.player_comparison(states, 50, dump)
        self.assertEqual(record["source"], "balance")
        self.assertEqual(record["delta"], 0.0)
        dump["model_empire_yields"] = yields(faith=1.0)
        self.assertEqual(drift.player_comparison(states, 50, dump)["delta"], -2.0)

    def test_the_report_returns_only_persistent_episodes(self):
        rows = {t: {"host": 10.0, "source": "faith_per_turn", "model": 12.0, "delta": 2.0,
                    "cities": 8.0, "unused_gpp": 4.0, "beliefs": 0.0,
                    "unused_classes": ["prophet"], "gpp_model": {}}
                for t in range(1, 6)}
        rows[6] = dict(rows[5], delta=0.0, model=10.0)
        rows[7] = None
        persistent = drift.report_player_faith(rows, 3)
        self.assertEqual(len(persistent), 1)
        self.assertEqual((persistent[0]["start"], persistent[0]["end"]), (1, 5))
        self.assertEqual(drift.report_player_faith({}, 3), [])


if __name__ == "__main__":
    unittest.main()

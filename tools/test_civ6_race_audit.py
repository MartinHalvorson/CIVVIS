import gzip
import json
import tempfile
import unittest
from pathlib import Path

import civ6_ladder
import civ6_race_audit as audit


class RaceAuditTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)

    def write_events(self, rows, name="events.jsonl"):
        path = self.root / name
        text = "\n".join(json.dumps(row) for row in rows) + "\n{"
        if name.endswith(".gz"):
            path.write_bytes(gzip.compress(text.encode()))
        else:
            path.write_text(text)
        return path

    def test_milestones_require_completed_unpillaged_districts_and_exact_checkpoints(self):
        pad = {"type": "DISTRICT_SPACEPORT", "complete": False}
        rows = [{"kind": "state", "turn": 99, "cities": [{"id": 7, "districts": [pad]}]},
                {"kind": "state", "turn": 101, "techs": ["TECH_ROCKETRY"],
                 "cities": [{"id": 7, "districts": [{**pad, "complete": True, "pillaged": True}]}]},
                {"kind": "state", "turn": 102, "cities": [
                    {"id": 7, "districts": [{**pad, "complete": True}]}]}]
        result = audit.race_totals(self.write_events(rows, "events.jsonl.gz"))
        self.assertNotIn("100", result["checkpoints"])
        self.assertEqual(result["milestones"]["spaceport"]["observed_turn"], 102)
        self.assertEqual(result["missing_turns"], 1)
        self.assertFalse(result["milestones"]["rocketry"]["present_at_first_frame"])

    def test_boosts_survive_completion_and_midturn_frames_do_not_double_count(self):
        rows = [{"kind": "state", "turn": 1, "techs": [], "cities": []},
                {"kind": "state", "turn": 2, "techs": [], "boosted_techs": ["TECH_WRITING"],
                 "cities": [{"id": 7, "producing": None}]},
                {"kind": "state", "turn": 2, "frame": 1, "techs": ["TECH_WRITING"],
                 "boosted_techs": [], "cities": [{"id": 7, "producing": None}]}]
        result = audit.race_totals(self.write_events(rows))
        self.assertEqual(result["idle_city_turns"], 1)
        self.assertEqual(len(result["boost_audit"]["techs"]), 1)
        self.assertTrue(result["boost_audit"]["techs"][0]["boost_observed"])

    def test_resume_does_not_invent_completion_time_or_earn_a_checkpoint(self):
        result = audit.race_totals(self.write_events([
            {"kind": "state", "turn": 175, "techs": ["TECH_ROCKETRY"], "cities": []}]))
        self.assertTrue(result["milestones"]["rocketry"]["present_at_first_frame"])
        self.assertEqual(result["checkpoints"], {})

    def test_empty_nonstate_stream_is_unknown(self):
        self.assertIsNone(audit.race_totals(self.write_events([{"kind": "orders"}])))

    def test_culture_opening_and_native_visitor_gap_use_the_observed_frame(self):
        district = {"type": "DISTRICT_ACROPOLIS", "complete": True}
        building = "BUILDING_AMPHITHEATER"
        city = {"id": 9, "districts": [district], "buildings": [building]}
        cold = {"kind": "state", "turn": 150, "techs": ["TECH_FLIGHT", "TECH_RADIO"],
                "civics": ["CIVIC_DRAMA_POETRY", "CIVIC_COLD_WAR"],
                "foreign_tourists": 3, "culture_tourists_required": 98,
                "faith": 275, "tourism_per_turn": 24, "cities": [city]}
        rows = [{"kind": "state", "turn": 100,
                 "cities": [{**city, "districts": [{**district, "pillaged": True}]}]},
                {"kind": "state", "turn": 149,
                 "cities": [{**city, "pillaged_buildings": [building]}]},
                cold, {**cold, "faith": 1, "foreign_tourists": 100},
                {"kind": "state", "turn": 130, "foreign_tourists": 1}]
        reading = audit.race_totals(self.write_events(rows, "events.jsonl.gz"))
        for name in ("amphitheater", "flight", "radio", "drama_poetry", "cold_war", "first_visitor"):
            self.assertEqual(reading["milestones"][name]["observed_turn"], 150)
        self.assertEqual(reading["cities"]["9"]["theater_observed_turn"], 149)
        self.assertEqual(reading["checkpoints"]["100"]["theaters"], 0)
        self.assertEqual(reading["checkpoints"]["150"]["amphitheaters"], 1)
        self.assertEqual(reading["checkpoints"]["150"]["visitors_short"], 95)
        self.assertEqual(reading["culture_race"]["at_cold_war"]["faith"], 275)
        self.assertEqual(reading["culture_race"]["latest"]["visitors_short"], 0)

    def test_partial_culture_readings_never_guess_a_target_from_met_opponents(self):
        rows = [{"kind": "state", "turn": 180, "civics": ["CIVIC_COLD_WAR"],
                 "foreign_tourists": -1, "culture_tourists_required": 0,
                 "tourism_per_turn": False, "faith": float("inf")},
                {"kind": "state", "turn": 190, "foreign_tourists": 0,
                 "rivals": [{"domestic_tourists": 73}]}]
        result = audit.race_totals(None, rows=iter(rows))
        self.assertTrue(result["milestones"]["cold_war"]["present_at_first_frame"])
        self.assertNotIn("first_visitor", result["milestones"])
        culture = result["culture_race"]
        for field in ("foreign_tourists", "culture_tourists_required", "visitors_short",
                      "faith", "tourism_per_turn", "faith_per_turn"):
            self.assertIsNone(culture["at_cold_war"][field])
        self.assertEqual(culture["latest"]["foreign_tourists"], 0)
        self.assertIsNone(culture["latest"]["visitors_short"])
        self.assertIsNone(culture["concert_tourism_observed"])

    def test_concert_receipts_and_waits_ignore_orders_repeats_stale_turns_and_gaps(self):
        band = {"kind": "UNIT_ROCK_BAND", "id": 8}
        frame = {"kind": "state", "turn": 151, "units": [band, {**band, "id": 9}]}
        receipt = {"kind": "rock_band_concert", "turn": 155, "owner": 0,
                   "unit": 8, "tourism": 2500}
        rows = [frame, frame, {**frame, "turn": 153}, {**receipt, "turn": 152},
                {**receipt, "kind": "concert_deferred", "unit": 9},
                {**receipt, "kind": "concert_released", "unit": 9},
                {**receipt, "kind": "order_refused", "unit": 9},
                {**receipt, "unit": True}, {**receipt, "owner": -1},
                {**frame, "turn": 155}, receipt, receipt, {**frame, "turn": 156, "units": []},
                {**receipt, "turn": 156, "tourism": 0, "dies": True},
                {**receipt, "turn": 156, "unit": 17, "tourism": -1}]
        result = audit.race_totals(self.write_events(rows))
        self.assertEqual(result, audit.race_totals(None, rows=rows))
        self.assertEqual(result["milestones"]["rock_band"]["observed_turn"], 151)
        self.assertEqual(result["milestones"]["concert"]["observed_turn"], 155)
        culture = result["culture_race"]
        self.assertEqual(culture["bands_observed"], 2)
        self.assertEqual(culture["bands_observed_without_concert"], 1)
        self.assertEqual(culture["bands_performed"], 2)
        self.assertEqual(culture["band_turns_before_first_concert"], 5)
        self.assertEqual(culture["longest_observed_wait"], 3)
        self.assertEqual(culture["concerts_observed"], 3)
        self.assertEqual(culture["concert_tourism_readings"], 2)
        self.assertEqual(culture["concert_tourism_observed"], 2500)

    def test_a_highlight_under_a_named_band_is_an_opportunity_once_per_turn(self):
        band = {"kind": "UNIT_ROCK_BAND", "id": 8, "moves": 0.5, "x": 3, "y": 5,
                "concert_plots": [{"x": 3, "y": 5}], "rock_band_name": "Band 8",
                "promotions": ["PROMOTION_GLAM_ROCK"]}
        frame = {"kind": "state", "turn": 175, "units": [band, {**band, "id": 9, "moves": 0},
                 {**band, "id": 10, "concert_plots": None}, {**band, "id": 11, "y": 4},
                 {**band, "id": 12, "rock_band_name": "LOC_UNIT_ROCK_BAND_NAME"}]}
        rows = [frame, frame, {**frame, "turn": 176},
                {"kind": "rock_band_concert", "turn": 176, "unit": 8, "owner": 0}]
        reading = audit.race_totals(self.write_events(rows))["culture_race"]
        self.assertEqual(reading["band_turns_on_offered_venue"], 2)
        self.assertEqual(reading["band_turns_on_offer_without_concert"], 1)
        self.assertEqual(reading["concerts_observed"], 1)
        self.assertIsNone(reading["concert_tourism_observed"])

    @staticmethod
    def queue_board(turn, head, paid, saved, city=7):
        other = "UNIT_TRADER" if head == "BUILDING_LIBRARY" else "BUILDING_LIBRARY"
        return {"kind": "state", "turn": turn, "cities": [{
            "id": city, "producing": head, "production_progress": paid,
            "production_cost": 45, "buildable": [{"t": other, "pr": saved}]}]}

    @staticmethod
    def verified(turn, item, city=7):
        return {"kind": "order_verified", "order_kind": "produce",
                "turn": turn, "subject": city, "verb": item}

    def thebes(self):
        # Receipts for a turn arrive *after* the next turn's first board.
        library, trader = "BUILDING_LIBRARY", "UNIT_TRADER"
        return [self.queue_board(53, library, 7, 0),
                self.queue_board(54, trader, 5, 7), self.verified(53, trader),
                self.queue_board(55, library, 14, 5), self.verified(54, library),
                self.queue_board(56, trader, 12, 14), self.verified(55, trader)]

    def test_production_reversals_count_each_return_and_identify_the_longest_run(self):
        rows = self.thebes()
        rows.insert(1, self.queue_board(53, "UNIT_TRADER", 0, 7))
        rows.insert(4, self.queue_board(51, "UNIT_TRADER", 2, 7))
        rows.extend(rows[-2:])  # repeated board and receipt
        path = self.write_events(rows, "events.jsonl.gz")
        reading = audit.race_totals(path)["production_reversals"]
        self.assertEqual(reading, audit.race_totals(path, rows=iter(rows))["production_reversals"])
        self.assertEqual(reading, {
            "paid_switches": 3, "reversals": 2,
            "pairs": [{"items": ["BUILDING_LIBRARY", "UNIT_TRADER"], "reversals": 2}],
            "longest": {"first_turn": 53, "city": 7, "switches": 3,
                        "items": ["BUILDING_LIBRARY", "UNIT_TRADER"]}})
        self.assertEqual(audit.race_totals(path)["last_turn"], 56)

    def test_both_production_changes_need_the_right_city_item_and_verified_receipt(self):
        for edit in ({"subject": 8}, {"subject": True}, {"verb": "BUILDING_WALLS"},
                     {"kind": "order_failed"}, {"order_kind": "purchase"}, {"turn": 52}):
            with self.subTest(edit=edit):
                rows = self.thebes()
                rows[4].update(edit)
                result = audit.race_totals(self.write_events(rows))["production_reversals"]
                self.assertEqual(result["reversals"], 0)
                self.assertIsNone(result["longest"])
                self.assertEqual(result["pairs"], [])

    def test_production_reversals_exclude_missing_turns_completed_items_and_lost_work(self):
        for edit in ({"id": 8}, {"production_progress": 0}, {"production_progress": 45},
                     {"production_progress": False}, {"production_cost": None},
                     {"buildable": []}, {"buildable": [{"t": "BUILDING_LIBRARY", "pr": 6}]},
                     {"buildable": [None, {"t": "BUILDING_LIBRARY", "pr": float("nan")}]}):
            with self.subTest(edit=edit):
                rows = self.thebes()[:5]
                rows[1]["cities"][0].update(edit)
                result = audit.race_totals(self.write_events(rows))["production_reversals"]
                self.assertEqual(result["reversals"], 0)
        rows = self.thebes()[:5]
        rows[3]["cities"][0]["production_progress"] = 7  # never resumed
        self.assertEqual(audit.race_totals(self.write_events(rows))["production_reversals"]["reversals"], 0)
        rows[3]["turn"] += 1
        rows[3]["cities"][0]["production_progress"] = 14
        self.assertEqual(audit.race_totals(self.write_events(rows))["production_reversals"]["paid_switches"], 1)

    def test_missing_production_receipts_or_unreadable_progress_stays_unknown(self):
        boards = [row for row in self.thebes() if row["kind"] == "state"]
        self.assertIsNone(audit.race_totals(self.write_events(boards))["production_reversals"])
        rows = [self.verified(1, "UNIT_TRADER"), {"kind": "state", "turn": 2, "cities": []}]
        self.assertIsNone(audit.race_totals(self.write_events(rows))["production_reversals"])

    def test_a_second_city_can_add_a_return_without_extending_the_first_run(self):
        rows = self.thebes()
        for row in rows[:]:
            if row["kind"] == "state":
                row["cities"].append({**row["cities"][0], "id": 11})
            elif row["turn"] != 55:
                rows.append({**row, "subject": 11})
        result = audit.race_totals(self.write_events(rows))["production_reversals"]
        self.assertEqual(result["paid_switches"], 5)
        self.assertEqual(result["reversals"], 3)
        self.assertEqual(result["longest"]["city"], 7)
        self.assertEqual(result["longest"]["switches"], 3)
        self.assertEqual(result["pairs"][0]["reversals"], 3)

    def test_economy_uses_first_frame_and_preserves_missing_evidence(self):
        result = audit.race_totals(self.write_events([
            {"kind": "state", "turn": 99},
            {"kind": "state", "turn": 100, "gold": 0, "gold_per_turn": -12,
             "military": 50, "cities": []},
            {"kind": "state", "turn": 100, "gold": 500, "gold_per_turn": 2},
            {"kind": "state", "turn": 101, "gold": 20, "gold_per_turn": -12}]))
        self.assertEqual(result["empty_treasury_deficit_turns"], 1)
        self.assertEqual(result["economy_observed_turns"], 2)
        self.assertEqual(result["checkpoints"]["100"]["military"], 50)

    def test_continuations_group_but_capture_free_attempts_do_not(self):
        self.assertEqual(audit.game_key({"tag": "civvis-20260901T000000Z-cont8"}),
                         "civvis-20260901T000000Z")
        self.assertNotEqual(audit.game_key({"tag": "x-capture-free-1"}),
                            audit.game_key({"tag": "x-capture-free-2"}))

    def test_unfinished_or_changed_controller_games_are_excluded(self):
        runs = []
        for index, revision in enumerate(("a", "b")):
            run = self.root / str(index)
            run.mkdir()
            (run / "summary.json").write_text(json.dumps({
                "tag": "game" + ("-cont1" if index else ""),
                "decider_revisions": [revision], "configured": True,
                "outcome": {"kind": "defeat", "ours": False}}))
            runs.append(run)
        result = audit.report(runs)
        self.assertEqual(result["game_count"], 1)
        self.assertEqual(result["eligible_games"], 0)
        self.assertIn("settings_or_controller_changed", result["games"][0]["exclusions"])
        self.assertIn("no_game_outcome", result["games"][0]["exclusions"])

    def test_automatic_record_persists_race_and_genome_identity(self):
        run = self.root / "game"
        run.mkdir()
        summary = {"tag": "game", "genome_treatments": {"treatments": ["science"]},
                   "boosts": {"techs_boosted": 3}}
        path = run / "summary.json"
        path.write_text(json.dumps(summary))
        rows = [{"kind": "state", "turn": 1, "techs": [], "cities": []},
                *self.thebes(),
                {"kind": "state", "turn": 57, "cities": [],
                 "foreign_tourists": 0, "culture_tourists_required": 1}]
        (run / "events.jsonl").write_text("".join(json.dumps(row) + "\n" for row in rows))
        ledger = self.root / "ladder.json"
        ledger.write_text('{"attempts": [], "wins": {}}')
        self.assertTrue(civ6_ladder.record_summary(path, ledger))
        entry = json.loads(ledger.read_text())["attempts"][0]
        self.assertEqual(entry["race"]["first_turn"], 1)
        self.assertEqual(entry["race"]["production_reversals"]["reversals"], 2)
        self.assertEqual(entry["race"]["culture_race"]["latest"]["visitors_short"], 1)
        self.assertEqual(entry["game_id"], "game")
        self.assertEqual(entry["genome_treatments"], summary["genome_treatments"])
        self.assertEqual(entry["boosts"], summary["boosts"])

    def test_complete_fixed_controller_cohorts_count_games_and_real_winners(self):
        runs = []
        for index, (revision, outcome) in enumerate([
                ("a", {"kind": "victory", "won": True}),
                ("a", {"kind": "victory", "won": False}),
                ("a", None), ("b", {"kind": "victory", "won": False})]):
            run = self.root / str(index)
            run.mkdir()
            summary = {key: "verified" for key in (
                "difficulty", "ruleset", "speed", "map_size", "max_turns",
                "victory_target", "modes", "genome_treatments", "mod_arms")}
            summary.update(tag=str(index), configured=True, outcome=outcome,
                           seat={key: "verified" for key in
                                 ("leader", "map", "players", "victories")},
                           decider_revisions=[revision],
                           decider_binaries=[{"binary_sha256": revision}],
                           race={"first_turn": 1})
            (run / "summary.json").write_text(json.dumps(summary))
            runs.append(run)
        result = audit.report(runs)
        self.assertEqual(result["eligible_games"], 3)
        self.assertEqual(len(result["cohorts"]), 2)
        first = next(c for c in result["cohorts"].values()
                     if c["identity"]["revisions"] == ["a"])
        self.assertEqual((first["wins"], first["losses"], first["excluded_games"]), (1, 1, 1))
        self.assertEqual(first["win_rate"], 0.5)


if __name__ == "__main__":
    unittest.main()

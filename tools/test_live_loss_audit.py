"""Victory attribution on verified cohorts, resumes, and native turn evidence."""

import gzip
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

import live_loss_audit as audit


def run(tag, outcome, victory=None, *, players=6, turns=120, **fields):
    return {"tag": tag, "difficulty": "DIFFICULTY_DEITY", "civ": "CIVILIZATION_OURS",
            "players": players, "map": "Continents.lua" if players == 6 else "Pangaea.lua",
            "outcome": outcome, "victory": victory, "turns": turns, "utc": "2026-12-01T12:00:00Z", **fields}


def summary(**victories):
    return {"seat": {"victories": victories, "speed": "GAMESPEED_ONLINE", "ruleset": "RULESET_EXPANSION_2",
                     "max_turns": 250, "size": "MAPSIZE_DUEL"}}


def scan(rows, by_tag, setup="continents", n=1):
    return audit.audit(rows, by_tag, setup, 8, None, [], n)


class Cohorts(unittest.TestCase):
    def test_enabled_rate_counts_wins_and_other_losses_not_disabled_or_unknown_games(self):
        tech = "VICTORY_TECHNOLOGY"
        rows = [run("a-20261201T000000Z", "rival_victory", tech),
                run("a-20261201T010000Z", "win", "VICTORY_CULTURE"),
                run("a-20261201T020000Z", "defeat"),
                run("a-20261201T030000Z", "rival_victory", tech),
                run("a-20261201T040000Z", "abandoned")]
        values = {r["tag"]: summary(technology=True, culture=True) for r in rows[:3]}
        values[rows[3]["tag"]] = summary(technology=False, culture=True)
        answer, _ = scan(rows, values)
        enabled, *others = answer["cohorts"]
        science = enabled["findings"]["Science"]
        self.assertEqual((science["enabled_games"], science["per_game"], science["share_of_losses"]), (3, .3333, .5))
        self.assertEqual(enabled["findings"]["Culture"]["per_game"], 0)
        self.assertEqual(enabled["findings"]["Eliminated"]["losses"], 1)
        self.assertTrue(all(c["findings"]["Science"]["per_game"] is None for c in others))
        self.assertEqual(sum(c["switch_conflicts"] for c in others), 1)
        self.assertEqual(sum(c["findings"]["Conceded"]["losses"] for c in others), 1)

    def test_counts_canonical_ending_and_uses_its_summary_not_latest_attempt(self):
        root = "a-20261201T000000Z"
        rows = [run(root, "unfinished"), run(root + "-cont1", "defeat", turns=12),
                run(root + "-cont2", "rival_victory", "VICTORY_CULTURE")]
        once, cases = scan(rows, {root + "-cont1": summary(technology=True) | {
            "outcome": {"turn": 131}, "tech_marks": {"100": {"techs": 34}}}})
        self.assertEqual(once["games"], 1)
        self.assertEqual((cases[0]["tag"], cases[0]["loss"], cases[0]["metrics"]["end_turn"]),
                         (root + "-cont1", "Eliminated", 131))
        self.assertIsNone(cases[0]["metrics"]["own_techs_at_or_after_100"])
        self.assertEqual(once["cohorts"][0]["findings"]["Culture"]["losses"], 0)

    def test_duels_are_separate_and_require_all_verified_switches(self):
        rows = [run("a-20261201T000000Z", "rival_victory", "VICTORY_CONQUEST", players=2),
                run("a-20261201T010000Z", "rival_victory", "VICTORY_CONQUEST", players=2),
                run("a-20261201T020000Z", "rival_victory", "VICTORY_CONQUEST")]
        result, _ = scan(rows, {rows[0]["tag"]: summary(**audit.DUEL_SWITCHES),
                                rows[1]["tag"]: summary(conquest=True, score=True)}, "duel")
        self.assertEqual(result["games"], 2)
        self.assertEqual(sum(c["verified_duel"] for c in result["cohorts"]), 1)
        self.assertEqual(scan(rows, {})[0]["games"], 1)

    def test_sample_spans_fast_and_slow_losses(self):
        candidates = [{"game": str(t), "metrics": {"end_turn": t}} for t in (2, 14, 17, 22, 30)]
        self.assertEqual([g["game"] for g in audit.sample_losses(candidates, 3)], ["2", "17", "30"])

    def test_treatment_is_read_from_decider_genome_not_requested_flags(self):
        rows = [run(f"a-20261201T0{i}0000Z", "defeat") for i in range(3)]
        base = summary(technology=True)
        readbacks = [base | {"genome_treatments": {"treatments": ["test-gene"]}},
                     base | {"genome_treatments": {"treatments": [], "forced": ["test-gene"]}},
                     base | {"genome_treatments": {"forced": ["test-gene"]}}]
        report, _ = audit.audit(rows, dict(zip((r["tag"] for r in rows), readbacks)),
                                "continents", 8, None, [], 0, "test-gene")
        self.assertEqual({c["gene_enabled"]: c["games"] for c in report["cohorts"]}, {True: 1, False: 1, None: 1})


class Replays(unittest.TestCase):
    def test_terminal_winner_not_highest_score_and_landed_disruption_readback(self):
        row = run("a", "rival_victory", "VICTORY_TECHNOLOGY")
        seat = {"kind": "seat", "players": 6, "local_player": 0}
        other = {"player": 1, "civ": "CIVILIZATION_HIGH_SCORE", "score": 2000}
        winner = {"player": 3, "team": 8, "civ": "CIVILIZATION_FAST_SHIP", "score": 900,
                  "tech_names": ["TECH_ROCKETRY"],
                  "science_projects": ["PROJECT_LAUNCH_EARTH_SATELLITE"]}
        state = {"kind": "state", "turn": 150, "rivals": [other, winner],
                 "cities": [{"id": 123, "original_owner": 0, "original_capital": True}]}
        result = audit.replay([seat, state, {"kind": "spy_mission_result", "ours": True, "turn": 150,
            "succeeded": True, "target_player": 1, "operation": "UNITOPERATION_SPY_DISRUPT_ROCKETRY"},
            {"kind": "spy_mission_result", "ours": False, "succeeded": True,
             "target_player": 0, "operation": "UNITOPERATION_SPY_DISRUPT_ROCKETRY"},
            state | {"cities": []}, {"kind": "victory", "won": False, "local_team": 0, "local_player": 0,
                                    "team": 8, "victory_type": "VICTORY_TECHNOLOGY"},
            state | {"turn": 151}], row, {})
        self.assertEqual(result["winner"], winner["civ"])
        self.assertEqual(result["winner_basis"], "reported team")
        self.assertEqual(result["first_board_missing_original_capital"], 150)
        self.assertEqual(result["last"]["own_cities"], 0)
        self.assertEqual(result["marks"]["150"]["own_cities"], 1)
        self.assertNotIn("100", result["marks"])
        self.assertEqual(result["observed_own_spy_missions"], 1)
        self.assertTrue(result["disrupt_rocketry_results"][0]["succeeded"])
        self.assertFalse(result["disrupt_rocketry_results"][0]["targeted_winner"])

    def test_unidentified_winner_and_missing_readbacks_stay_unknown(self):
        state = {"kind": "state", "turn": 150, "rivals": [{"player": 2, "score": 999}]}
        victory = {"kind": "victory", "won": False, "team": 2, "victory_type": "VICTORY_CULTURE"}
        result = audit.replay([state, victory], run("a", "rival_victory", "VICTORY_CULTURE"), {})
        self.assertIsNone(result["winner"])
        self.assertIsNone(result["last"]["winner"])
        self.assertIsNone(result["last"]["own"]["score"])

    def test_cli_reads_gzipped_local_terminal_log(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory)
            tag = "a-20261201T000000Z"
            r = run(tag, "rival_victory", "VICTORY_SCORE", players=2)
            (path / "results.jsonl").write_text(json.dumps(r) + "\n")
            (path / tag).mkdir()
            (path / tag / "summary.json").write_text(json.dumps(summary(**audit.DUEL_SWITCHES)))
            fixture = [{"kind": "state", "turn": 251, "rivals": [{"player": 1, "civ": "RIVAL"}]},
                       {"kind": "victory", "won": False, "team": 1, "victory_type": "VICTORY_SCORE"}]
            with gzip.open(path / tag / "events.jsonl.gz", "wt") as handle:
                for e in fixture:
                    handle.write(json.dumps(e, separators=(",", ":")) + "\n")
            command = [sys.executable, audit.__file__, "--json", "--setup", "duel", "--since", "all",
                       "--ledger", str(path / "results.jsonl"), "--runs", str(path)]
            result = json.loads(subprocess.check_output(command))
            f = result["cohorts"][0]["findings"]["Score"]
            self.assertEqual((f["per_game"], f["replays_read"]), (1, 1))
            self.assertTrue(f["replay_cases"][0]["replay"]["terminal_observed"])


if __name__ == "__main__":
    unittest.main()

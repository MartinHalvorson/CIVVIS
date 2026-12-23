"""Unit tests for the uncertainty-driven scoreboard cell scheduler."""

from __future__ import annotations

import argparse
import io
import json
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import civ6_civvis_climb as climb  # noqa: E402
import civ6_play  # noqa: E402
import scoreboard_scheduler as sched  # noqa: E402


def _make_cell(elo: float, margin: float, games: int, wins: int, *, bound: str = "", baseline: bool = False) -> dict:
    cell = {"elo": elo, "margin": margin, "bound": bound, "games": games, "wins": wins}
    if baseline:
        cell["baseline"] = True
    return cell


def _sample_scoreboard() -> dict:
    """Realistic snapshot matching `.civvis-scoreboard-live.json` schema."""
    cols = ["continents6", "continents6_no_diplo", "continents6_no_diplo_religion", "pangaea2_domination"]
    return {
        "columns": [{"key": c, "games": 500, "rated": 500, "days": 30, "to": "2026-12-22T20:55:32Z", "self": None} for c in cols],
        "baseline": 4,
        "days": 30,
        "rows": [
            # CIVVIS agents (mix of heavily saturated and lightly tested)
            {
                "kind": "agent", "id": "moonshot", "name": "MoonshotMaven", "note": "Science", "cheat": 0,
                "elo": {
                    "continents6": _make_cell(1990.3, 353, 302, 185),
                    "continents6_no_diplo": _make_cell(1866.4, 348, 221, 60),
                    "continents6_no_diplo_religion": _make_cell(1434.8, 305, 194, 41),
                    "pangaea2_domination": _make_cell(1497.8, 402, 27, 16),
                },
            },
            {
                "kind": "agent", "id": "holy", "name": "HolyRoller", "note": "Religion", "cheat": 0,
                "elo": {
                    "continents6": _make_cell(1938.6, 358, 78, 39),
                    "continents6_no_diplo": _make_cell(2006.1, 354, 298, 101),
                    "continents6_no_diplo_religion": _make_cell(1588.2, 327, 46, 12),
                    "pangaea2_domination": _make_cell(1571.3, 401, 23, 14),
                },
            },
            {
                "kind": "agent", "id": "siege", "name": "SiegeTheDay", "note": "Domination", "cheat": 0,
                "elo": {
                    "continents6": _make_cell(1714.2, 385, 22, 16),
                    "continents6_no_diplo": _make_cell(1836.2, 412, 11, 6),
                    "continents6_no_diplo_religion": _make_cell(1503.6, 312, 19, 6),
                    "pangaea2_domination": _make_cell(1578.3, 349, 493, 88),
                },
            },
            {
                "kind": "agent", "id": "jack", "name": "JackOfAllTrades", "note": "Balanced", "cheat": 0,
                "elo": {
                    "continents6": _make_cell(1843.6, 400, 19, 14),
                    "continents6_no_diplo": _make_cell(1952.4, 403, 16, 9),
                    "continents6_no_diplo_religion": _make_cell(1514.9, 324, 22, 7),
                    "pangaea2_domination": _make_cell(1490.5, 413, 15, 8),
                },
            },
            {
                "kind": "agent", "id": "tourist", "name": "TouristTrap", "note": "Culture", "cheat": 0,
                "elo": {
                    "continents6": _make_cell(1744.2, 370, 52, 27),
                    "continents6_no_diplo": _make_cell(1814.2, 392, 23, 15),
                    "continents6_no_diplo_religion": _make_cell(1346.5, 326, 158, 18),
                    "pangaea2_domination": _make_cell(1578.0, 407, 18, 9),
                },
            },
            {
                "kind": "agent", "id": "swing", "name": "SwingVote", "note": "Diplomacy", "cheat": 0,
                "elo": {
                    "continents6": _make_cell(1959.2, 403, 17, 12),
                    "continents6_no_diplo": _make_cell(1920.7, 405, 21, 17),
                    "continents6_no_diplo_religion": _make_cell(1513.0, 325, 19, 6),
                    "pangaea2_domination": _make_cell(1616.9, 399, 20, 9),
                },
            },
            # Firaxis AI Lv 4-8 (Lv 9/10 omitted so synthesis is exercised)
            {
                "kind": "level", "level": 4, "name": "Firaxis AI", "note": "Lv 4 Prince", "cheat": 0,
                "elo": {c: _make_cell(1000.0, 0, 30, 30, baseline=True) for c in cols},
            },
            {
                "kind": "level", "level": 5, "name": "Firaxis AI", "note": "Lv 5 King", "cheat": 1,
                "elo": {
                    "continents6": _make_cell(1430.7, 383, 29, 24),
                    "continents6_no_diplo": _make_cell(1480.0, 370, 30, 21),
                    "continents6_no_diplo_religion": _make_cell(898.8, 402, 10, 9),
                    "pangaea2_domination": _make_cell(1315.6, 396, 21, 18),
                },
            },
            {
                "kind": "level", "level": 8, "name": "Firaxis AI", "note": "Lv 8 Deity", "cheat": 4,
                "elo": {
                    "continents6": _make_cell(1790.6, 354, 188, 63),
                    "continents6_no_diplo": _make_cell(2008.7, 355, 270, 34),
                    "continents6_no_diplo_religion": _make_cell(1820.0, 346, 229, 3),
                    "pangaea2_domination": _make_cell(2092.2, 365, 220, 10),
                },
            },
            # Mods: lower-bounded, upper-bounded, and interior wide-margin rows
            {
                "kind": "mod", "id": "rhai-5", "level": 6, "name": "RHAI v5.222 Beta", "note": "Lv 6 Emperor", "cheat": 4,
                "elo": {
                    "continents6": _make_cell(1858.3, 451, 6, 1),
                    "continents6_no_diplo": _make_cell(2107.0, 503, 8, 0, bound="lower"),
                    "continents6_no_diplo_religion": _make_cell(1657.3, 463, 7, 0, bound="lower"),
                    "pangaea2_domination": _make_cell(2058.1, 496, 13, 0, bound="lower"),
                },
            },
            {
                "kind": "mod", "id": "real-strategy", "level": 4, "name": "Real Strategy v2.3.1", "note": "Lv 4 Prince", "cheat": 0,
                "elo": {
                    "continents6": _make_cell(1348.5, 438, 13, 12),
                    "continents6_no_diplo": _make_cell(1177.7, 499, 16, 16, bound="upper"),
                    "continents6_no_diplo_religion": _make_cell(833.1, 397, 13, 12),
                    "pangaea2_domination": _make_cell(1060.0, 498, 17, 17, bound="upper"),
                },
            },
            {
                "kind": "mod", "id": "ai-plus", "level": 5, "name": "AI+ (2019-03-15)", "note": "Lv 5 King", "cheat": 1,
                "elo": {
                    "continents6": _make_cell(1101.9, 504, 9, 9, bound="upper"),
                    "continents6_no_diplo": _make_cell(1195.6, 509, 11, 11, bound="upper"),
                    "continents6_no_diplo_religion": _make_cell(988.6, 414, 6, 5),
                    "pangaea2_domination": _make_cell(1082.0, 506, 14, 14, bound="upper"),
                },
            },
            # Human / centaur rows must be skipped cleanly by unattended scheduling
            {
                "kind": "person", "id": "dev", "name": "Dev", "note": "", "cheat": 0,
                "elo": {c: _make_cell(2182.3, 399, 4, 4, bound="lower") for c in cols},
            },
            {
                "kind": "centaur", "id": "dev-48-jack", "name": "dev-48-jackofalltrades", "note": "Balanced", "cheat": 0,
                "elo": {"continents6": _make_cell(1593.0, 977, 1, 1, bound="lower"), "continents6_no_diplo": None,
                        "continents6_no_diplo_religion": None, "pangaea2_domination": None},
            },
        ],
    }


class ScoreboardSchedulerMathTest(unittest.TestCase):
    def test_plackett_luce_and_fisher_information_invariants(self):
        # Equal Elo against 1 rival is 50%; against 5 rivals is 1/6.
        self.assertAlmostEqual(sched.plackett_luce_win_prob(1500.0, 1500.0, 1), 0.5, places=6)
        self.assertAlmostEqual(sched.plackett_luce_win_prob(1500.0, 1500.0, 5), 1.0 / 6.0, places=6)
        # Fisher info peaks at p = 0.5 (us == rival in 2P duel).
        at_even = sched.expected_fisher_info(1500.0, 1500.0, 1, 0.0)
        at_gap = sched.expected_fisher_info(1500.0, 2100.0, 1, 0.0)
        self.assertGreater(at_even, at_gap)
        self.assertAlmostEqual(at_even, 0.25 * sched.LN * sched.LN, places=10)
        # Posterior uncertainty raises expected info when mean elo is far off-center.
        uncertain = sched.expected_fisher_info(1500.0, 2100.0, 1, 250.0)
        self.assertGreater(uncertain, at_gap)

    def test_information_metrics_shrink_smoothly_for_saturated_cells(self):
        floor = 345.0
        v_unplayed, v_floor, _ = sched.own_variance_and_margin(None, floor)
        v_low, _, _ = sched.own_variance_and_margin(_make_cell(1700.0, 460, 6, 3), floor)
        v_sat, _, _ = sched.own_variance_and_margin(_make_cell(1700.0, 349, 400, 100), floor)
        self.assertGreater(v_unplayed, v_low)
        self.assertGreater(v_low, v_sat)
        fisher = 0.25 * sched.LN * sched.LN
        eig_u, drop_u = sched.information_metrics(v_unplayed, v_floor, fisher)
        eig_l, drop_l = sched.information_metrics(v_low, v_floor, fisher)
        eig_s, drop_s = sched.information_metrics(v_sat, v_floor, fisher)
        self.assertGreater(drop_u, drop_l)
        self.assertGreater(drop_l, drop_s)
        self.assertGreater(eig_u, eig_l)
        self.assertGreater(eig_l, eig_s)
        self.assertLess(drop_s, 1.0)


class ScoreboardSchedulerRankingTest(unittest.TestCase):
    def setUp(self) -> None:
        self.board = _sample_scoreboard()

    def test_unplayed_lv9_10_and_bounded_wide_cells_outrank_saturated_cells(self):
        ranked = sched.score_scoreboard(self.board)
        self.assertGreater(len(ranked), 20)
        # Human / centaur / baseline rows are never scheduled.
        self.assertFalse(any(c.kind in ("person", "centaur") for c in ranked))
        self.assertFalse(any(c.kind == "level" and c.difficulty_level == 4 for c in ranked))

        # Top picks lead with 0-game Lv 9/10 cells (★★★★★ / ★★★★★★).
        self.assertEqual(ranked[0].status, "unplayed")
        self.assertEqual(ranked[0].kind, "level")
        self.assertIn(ranked[0].difficulty_level, (9, 10))
        self.assertIn(ranked[0].cheat_level, (5, 6))
        self.assertEqual(ranked[0].firaxis_cheat_level, ranked[0].cheat_level)
        self.assertFalse(ranked[0].single_player_supported)

        # Bounded wide-margin cells sit far above saturated 200-500 game cells.
        by_key = {(c.column, c.target_id): idx for idx, c in enumerate(ranked)}
        self.assertLess(by_key[("continents6_no_diplo", "rhai-5-lv6")], by_key[("pangaea2_domination", "siege")])
        self.assertLess(by_key[("continents6_no_diplo", "ai-plus-lv5")], by_key[("continents6", "moonshot")])
        self.assertLess(by_key[("continents6_no_diplo", "real-strategy-lv4")], by_key[("continents6_no_diplo", "firaxis-lv8")])

        # Saturated 493-game SiegeTheDay duel cell is near the very bottom.
        siege_duel = next(c for c in ranked if c.column == "pangaea2_domination" and c.target_id == "siege")
        self.assertLess(siege_duel.expected_margin_drop, 0.5)
        self.assertGreater(by_key[("pangaea2_domination", "siege")], len(ranked) - 8)

    def test_single_player_only_and_cheat_filters(self):
        sp = sched.score_scoreboard(self.board, single_player_only=True)
        self.assertTrue(all(c.single_player_supported for c in sp))
        self.assertFalse(any(c.kind == "level" and c.difficulty_level >= 9 for c in sp))

        fair = sched.score_scoreboard(self.board, max_cheat=0)
        self.assertTrue(all(c.cheat_level == 0 for c in fair))
        self.assertGreater(len(fair), 0)

        only_duel = sched.score_scoreboard(self.board, column_filter="pangaea2_domination")
        self.assertTrue(all(c.column == "pangaea2_domination" for c in only_duel))

    def test_lower_bound_picks_enabled_strong_agent_and_never_picks_disabled_lane(self):
        ranked = sched.score_scoreboard(self.board)
        rhai_no_diplo = next(c for c in ranked if c.column == "continents6_no_diplo" and c.target_id == "rhai-5-lv6")
        # HolyRoller is the strongest enabled agent in continents6_no_diplo (2006 Elo).
        self.assertEqual(rhai_no_diplo.recommended_agent, "holy")
        self.assertEqual(rhai_no_diplo.recommended_victory, "religious")

        # In continents6_no_diplo_religion, neither swing (diplomatic) nor holy (religious)
        # is picked as the pairing partner for an opponent cell.
        for cell in ranked:
            if cell.column == "continents6_no_diplo_religion" and cell.kind in ("level", "mod"):
                self.assertNotIn(cell.recommended_agent, ("swing", "holy"))
            if cell.column == "pangaea2_domination" and cell.kind in ("level", "mod"):
                self.assertIn(cell.recommended_agent, ("jack", "siege"))

    def test_emitted_policy_is_accepted_by_climb_operator_seat_and_civ6_play(self):
        ranked = sched.score_scoreboard(self.board, single_player_only=True)
        with tempfile.TemporaryDirectory() as tmp:
            policy_file = Path(tmp) / "policy"
            for cell in ranked[:6]:
                lines = sched.policy_lines(cell)
                policy_file.write_text("\n".join(lines) + "\n", encoding="utf-8")
                warnings: list[str] = []
                ns = argparse.Namespace(
                    leader="LEADER_TRAJAN", difficulty="DIFFICULTY_DEITY", victory="science",
                    map="Continents.lua", map_size="MAPSIZE_SMALL", players=None, rival_mods=[],
                    load_save=None,
                )
                applied = climb.operator_seat(ns, path=policy_file, warn=warnings.append)
                # Only the informational "seat policy ..." summary line may appear, no malformed-key warnings.
                self.assertEqual(len(warnings), 1, warnings)
                self.assertIn("seat policy", warnings[0])
                self.assertEqual(applied["map"], sched.COLUMN_SPECS[cell.column]["map"])
                self.assertEqual(applied["map_size"], sched.COLUMN_SPECS[cell.column]["map_size"])
                self.assertEqual(applied["players"], sched.COLUMN_SPECS[cell.column]["players"])
                self.assertEqual(applied["victory"], cell.recommended_victory)
                expected_mods = [cell.opponent_mod] if cell.opponent_mod else []
                self.assertEqual(applied["rival_mods"], expected_mods)
                self.assertEqual(
                    civ6_play.victories_off_policy(policy_file),
                    list(sched.COLUMN_SPECS[cell.column]["victories_off"]),
                )

    def test_cli_report_next_policy_json_and_errors(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "board.json"
            path.write_text(json.dumps(self.board), encoding="utf-8")

            with redirect_stdout(io.StringIO()) as out:
                self.assertEqual(sched.main(["--scoreboard", str(path), "--report", "--top", "10"]), 0)
            text = out.getvalue()
            self.assertIn("Scoreboard Uncertainty Scheduler", text)
            self.assertIn("★★★★★", text)
            self.assertIn("Most saturated cells", text)

            with redirect_stdout(io.StringIO()) as out:
                self.assertEqual(sched.main(["--scoreboard", str(path), "--next-policy"]), 0)
            policy_text = out.getvalue()
            self.assertIn("CIVVIS_SEAT_DIFFICULTY_MIX=DIFFICULTY_DEITY", policy_text)
            self.assertIn("--firaxis-cheat-level", policy_text)

            with redirect_stdout(io.StringIO()) as out:
                self.assertEqual(sched.main(["--scoreboard", str(path), "--next-policy", "--single-player-only"]), 0)
            sp_text = out.getvalue()
            self.assertIn("CIVVIS_SEAT_VICTORY_MIX=", sp_text)
            self.assertNotIn("--firaxis-cheat-level", sp_text)

            with redirect_stdout(io.StringIO()) as out:
                self.assertEqual(sched.main(["--scoreboard", str(path), "--json", "--top", "5"]), 0)
            parsed = json.loads(out.getvalue())
            self.assertEqual(len(parsed["top"]), 5)
            self.assertIn("next_policy", parsed)

            with redirect_stderr(io.StringIO()):
                self.assertEqual(sched.main(["--scoreboard", str(path), "--column", "not_a_col"]), 2)
                self.assertEqual(sched.main(["--scoreboard", str(path), "--min-cheat", "99"]), 1)


if __name__ == "__main__":
    unittest.main()

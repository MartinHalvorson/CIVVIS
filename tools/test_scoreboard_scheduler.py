"""Unit tests for the uncertainty-driven scoreboard cell scheduler."""

from __future__ import annotations

import argparse
import datetime
import io
import json
import os
import re
import shlex
import shutil
import subprocess
import sys
import tempfile
import time
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import civ6_civvis_climb as climb  # noqa: E402
import civ6_hotseat as hotseat  # noqa: E402
import hotseat_options  # noqa: E402
import civ6_play  # noqa: E402
import scoreboard_scheduler as sched  # noqa: E402


def _make_cell(elo: float, margin: float, games: int, wins: int, *, bound: str = "", baseline: bool = False) -> dict:
    cell = {"elo": elo, "margin": margin, "bound": bound, "games": games, "wins": wins}
    if baseline:
        cell["baseline"] = True
    return cell


def _sample_scoreboard(snapshot_utc: str | None = None) -> dict:
    """Realistic snapshot matching `.civvis-scoreboard-live.json` schema."""
    stamp = snapshot_utc or datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    cols = ["continents6", "continents6_no_diplo", "continents6_no_diplo_religion", "pangaea2_domination"]
    return {
        "columns": [{"key": c, "games": 500, "rated": 500, "days": 30, "to": stamp, "self": None} for c in cols],
        "baseline": 4,
        "days": 30,
        "rows": [
            # CIVVIS agents (mix of heavily saturated and lightly tested)
            {
                "kind": "agent", "id": "moonshot", "name": "MoonshotFactory", "note": "Science", "cheat": 0,
                "elo": {
                    "continents6": _make_cell(1990.3, 353, 302, 185),
                    "continents6_no_diplo": _make_cell(1866.4, 348, 221, 60),
                    "continents6_no_diplo_religion": _make_cell(1434.8, 305, 194, 41),
                    "pangaea2_domination": _make_cell(1497.8, 402, 27, 16),
                },
            },
            {
                "kind": "agent", "id": "holy", "name": "LeapOfFaith", "note": "Religion", "cheat": 0,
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
                "kind": "agent", "id": "tourist", "name": "CultureShock", "note": "Culture", "cheat": 0,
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
        # LeapOfFaith is the strongest enabled agent in continents6_no_diplo (2006 Elo).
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


class PolicyConductorAndValidationTest(unittest.TestCase):
    def setUp(self) -> None:
        self.board = _sample_scoreboard()

    def test_validate_and_merge_policy_preserves_host_keys_and_clears_block_schedule(self):
        ranked = sched.score_scoreboard(self.board, single_player_only=True)
        chosen = ranked[0]
        block = "\n".join(sched.policy_lines(chosen)) + "\n"
        parsed = sched.validate_policy_block(block)
        self.assertEqual(parsed["CIVVIS_SEAT_VICTORY_MIX"], chosen.recommended_victory)
        self.assertEqual(parsed["CIVVIS_SEAT_RIVAL_MODS"], chosen.opponent_mod)

        existing = "\n".join([
            "# Operator host settings",
            "CIVVIS_TAG_PREFIX=civvis-t10-",
            "CIVVIS_SEAT_LEADER=random",
            "CIVVIS_LANE_FORCE=0",
            "CIVVIS_SEAT_DIFFICULTY_SCHEDULE=blocks",
            "CIVVIS_SEAT_DIFFICULTY_MIX=DIFFICULTY_PRINCE:50,DIFFICULTY_DEITY:50",
            "CIVVIS_SEAT_MAP=Pangaea.lua",
            "CIVVIS_SEAT_MAP_SIZE=MAPSIZE_DUEL",
            "CIVVIS_SEAT_PLAYERS=2",
            "CIVVIS_SEAT_VICTORY_MIX=domination",
            "CIVVIS_VICTORIES_OFF=VICTORY_TECHNOLOGY",
            "CIVVIS_SEAT_RIVAL_MODS=",
            "# Scoreboard scheduler pick: old pick",
            "# Status: old status",
        ]) + "\n"

        with tempfile.TemporaryDirectory() as tmp:
            policy_file = Path(tmp) / "policy"
            policy_file.write_text(existing, encoding="utf-8")
            applied = sched.apply_policy_atomically(policy_file, block)
            self.assertEqual(applied, parsed)
            updated = policy_file.read_text(encoding="utf-8")

            # Unrelated operator keys & comments remain intact.
            self.assertIn("# Operator host settings", updated)
            self.assertIn("CIVVIS_TAG_PREFIX=civvis-t10-", updated)
            self.assertIn("CIVVIS_SEAT_LEADER=random", updated)
            self.assertIn("CIVVIS_LANE_FORCE=0", updated)
            # Stale block schedule & old conductor header lines are cleared.
            self.assertNotIn("CIVVIS_SEAT_DIFFICULTY_SCHEDULE", updated)
            self.assertNotIn("old pick", updated)
            self.assertNotIn("old status", updated)
            # Every managed key appears exactly once and parses cleanly via operator_seat.
            for key in sched.CONDUCTOR_MANAGED_KEYS:
                self.assertEqual(updated.count(f"{key}="), 1, key)

            warnings: list[str] = []
            ns = argparse.Namespace(
                leader="LEADER_TRAJAN", difficulty="DIFFICULTY_DEITY", victory="science",
                map="Continents.lua", map_size="MAPSIZE_SMALL", players=None, rival_mods=[],
                load_save=None,
            )
            seat_applied = climb.operator_seat(ns, path=policy_file, warn=warnings.append)
            self.assertEqual(len(warnings), 1, warnings)
            self.assertEqual(seat_applied["leader"], "random")
            self.assertEqual(seat_applied["victory"], chosen.recommended_victory)
            self.assertEqual(
                civ6_play.victories_off_policy(policy_file),
                list(sched.COLUMN_SPECS[chosen.column]["victories_off"]),
            )

    def test_validate_policy_block_rejects_malformed_or_unsafe_content_without_mutating(self):
        valid = "\n".join(sched.policy_lines(
            sched.score_scoreboard(self.board, single_player_only=True)[0]
        )) + "\n"

        def replace_key(key: str, new_val: str) -> str:
            mutated, count = re.subn(
                rf"^{re.escape(key)}=.*$", f"{key}={new_val}", valid, flags=re.MULTILINE
            )
            self.assertEqual(count, 1, f"expected {key} in valid policy")
            return mutated

        bad_cases = [
            replace_key("CIVVIS_SEAT_MAP", "Continents.lua;rm -rf /"),
            replace_key("CIVVIS_SEAT_PLAYERS", "99"),
            replace_key("CIVVIS_SEAT_DIFFICULTY_MIX", "BOGUS"),
            replace_key("CIVVIS_SEAT_VICTORY_MIX", "notalane"),
            replace_key("CIVVIS_VICTORIES_OFF", "VICTORY_FAKE"),
            replace_key("CIVVIS_SEAT_RIVAL_MODS", "../etc/passwd"),
            "\n".join(line for line in valid.splitlines() if not line.startswith("CIVVIS_SEAT_MAP=")),
            valid + "CIVVIS_UNKNOWN_KEY=1\n",
            valid + "CIVVIS_SEAT_PLAYERS=6\n",
            valid + "\x00",
        ]
        with tempfile.TemporaryDirectory() as tmp:
            policy_file = Path(tmp) / "policy"
            original = "CIVVIS_SEAT_LEADER=LEADER_TRAJAN\n"
            policy_file.write_text(original, encoding="utf-8")
            for idx, bad in enumerate(bad_cases):
                with self.subTest(case=idx):
                    with self.assertRaises(ValueError):
                        sched.apply_policy_atomically(policy_file, bad)
                    self.assertEqual(policy_file.read_text(encoding="utf-8"), original)

    def test_cli_apply_policy_updates_atomically_and_rejects_bad_scoreboard(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            board_path = root / "board.json"
            policy_path = root / "policy"
            board_path.write_text(json.dumps(self.board), encoding="utf-8")
            policy_path.write_text("CIVVIS_TAG_PREFIX=civvis-t9-\n", encoding="utf-8")

            with redirect_stdout(io.StringIO()) as out:
                rc = sched.main([
                    "--scoreboard", str(board_path),
                    "--next-policy", "--single-player-only",
                    "--apply-policy", str(policy_path),
                ])
            self.assertEqual(rc, 0)
            self.assertIn("# Scoreboard scheduler pick:", out.getvalue())
            content = policy_path.read_text(encoding="utf-8")
            self.assertIn("CIVVIS_TAG_PREFIX=civvis-t9-", content)
            self.assertIn("CIVVIS_SEAT_VICTORY_MIX=", content)
            # No leftover temp files in directory.
            self.assertEqual(sorted(p.name for p in root.iterdir()), ["board.json", "policy"])

            # Corrupt scoreboard fails without mutating policy.
            before = content
            board_path.write_text("{broken", encoding="utf-8")
            with redirect_stderr(io.StringIO()):
                rc_bad = sched.main([
                    "--scoreboard", str(board_path),
                    "--next-policy", "--single-player-only",
                    "--apply-policy", str(policy_path),
                ])
            self.assertEqual(rc_bad, 2)
            self.assertEqual(policy_path.read_text(encoding="utf-8"), before)

    def test_supervisor_scoreboard_conductor_is_strictly_opt_in_and_atomic(self):
        if not shutil.which("zsh"):
            self.skipTest("requires zsh")
        repo = Path(__file__).resolve().parent.parent
        supervisor = (repo / "tools" / "ops" / "civvis-game-supervisor.sh").read_text(encoding="utf-8")

        def slice_block(begin: str, end: str) -> str:
            i = supervisor.index(begin)
            return supervisor[i:supervisor.index(end, i)]

        conductor_fn = slice_block("# >>> scoreboard conductor\n", "# <<< scoreboard conductor\n")
        conductor_call = slice_block(
            "  # >>> scoreboard conductor boundary\n",
            "  # <<< scoreboard conductor boundary\n",
        )
        # Ensure the boundary hook actually lives inside the main loop before DIFFICULTY resolution.
        self.assertLess(
            supervisor.index("# >>> scoreboard conductor boundary"),
            supervisor.index("DIFFICULTY=$EXPLICIT_DIFFICULTY"),
        )

        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            board_file = root / "scoreboard.json"
            policy_file = root / "policy"
            optin_file = root / "conductor-auto"
            sup_log = root / "sup.log"
            board_file.write_text(json.dumps(self.board), encoding="utf-8")
            initial_policy = "CIVVIS_TAG_PREFIX=civvis-t10-\nCIVVIS_SEAT_LEADER=random\n"
            policy_file.write_text(initial_policy, encoding="utf-8")

            def run_zsh(extra_env: dict[str, str], *, forbid_python: bool = False) -> subprocess.CompletedProcess:
                lines = [
                    "set -u",
                    f"HEAD_REPO={repo}",
                    f"REPO={repo}",
                    f"SUP={sup_log}",
                    'say() { print -r -- "say $*" }',
                ]
                if forbid_python:
                    lines.append('python3() { print "UNEXPECTED_PYTHON3"; return 99 }')
                lines += [conductor_fn, conductor_call]
                env = {
                    **os.environ,
                    "CIVVIS_VERIFICATION_POLICY": str(policy_file),
                    "CIVVIS_SCOREBOARD_CONDUCTOR_FILE": str(optin_file),
                    "CIVVIS_SCOREBOARD_LIVE_FILE": str(board_file),
                }
                env.pop("CIVVIS_SCOREBOARD_CONDUCTOR_AUTO", None)
                env.update(extra_env)
                return subprocess.run(
                    ["zsh", "-c", "\n".join(lines)],
                    capture_output=True, text=True, check=True, timeout=15, env=env,
                )

            # 1. Default (no env var, no control file): strictly OFF, zero python3 forks, policy untouched.
            res_default = run_zsh({}, forbid_python=True)
            self.assertEqual(res_default.stdout.strip(), "")
            self.assertEqual(policy_file.read_text(encoding="utf-8"), initial_policy)

            # 2. Control file containing "off" or "0": stays OFF.
            optin_file.write_text("off\n", encoding="utf-8")
            res_file_off = run_zsh({}, forbid_python=True)
            self.assertEqual(res_file_off.stdout.strip(), "")
            self.assertEqual(policy_file.read_text(encoding="utf-8"), initial_policy)

            # 3. Control file present (empty or "1"), but explicit env kill-switch =0: stays OFF.
            optin_file.write_text("1\n", encoding="utf-8")
            res_kill = run_zsh({"CIVVIS_SCOREBOARD_CONDUCTOR_AUTO": "0"}, forbid_python=True)
            self.assertEqual(res_kill.stdout.strip(), "")
            self.assertEqual(policy_file.read_text(encoding="utf-8"), initial_policy)

            # 4. Capture-free lane ignores conductor even when opted in.
            res_cf = run_zsh({"CIVVIS_SCOREBOARD_CONDUCTOR_AUTO": "1", "CAPTURE_FREE": "1"}, forbid_python=True)
            self.assertEqual(res_cf.stdout.strip(), "")
            self.assertEqual(policy_file.read_text(encoding="utf-8"), initial_policy)

            # 5. Opt-in via control file: calls scoreboard_scheduler, updates policy atomically, logs pick.
            res_file_on = run_zsh({})
            self.assertIn("say scoreboard conductor: selected", res_file_on.stdout)
            self.assertIn("EIG=", res_file_on.stdout)
            updated = policy_file.read_text(encoding="utf-8")
            self.assertIn("CIVVIS_TAG_PREFIX=civvis-t10-", updated)
            self.assertIn("CIVVIS_SEAT_LEADER=random", updated)
            self.assertIn("CIVVIS_SEAT_VICTORY_MIX=", updated)
            self.assertNotIn("--firaxis-cheat-level", updated)

            # 6. Opt-in via env var (without control file) works the same way.
            optin_file.unlink()
            policy_file.write_text(initial_policy, encoding="utf-8")
            res_env_on = run_zsh({"CIVVIS_SCOREBOARD_CONDUCTOR_AUTO": "1"})
            self.assertIn("say scoreboard conductor: selected", res_env_on.stdout)
            self.assertIn("CIVVIS_SEAT_DIFFICULTY_MIX=", policy_file.read_text(encoding="utf-8"))

            # 7. Corrupt scoreboard leaves existing policy untouched and logs cleanly.
            saved = policy_file.read_text(encoding="utf-8")
            board_file.write_text("{corrupt", encoding="utf-8")
            res_corrupt = run_zsh({"CIVVIS_SCOREBOARD_CONDUCTOR_AUTO": "1"})
            self.assertIn("keeping existing policy", res_corrupt.stdout)
            self.assertEqual(policy_file.read_text(encoding="utf-8"), saved)

            # 8. Freshness guard: stale snapshot refuses overwrite when opted in; stays off when opted out.
            stale_board = _sample_scoreboard("2020-01-01T00:00:00Z")
            board_file.write_text(json.dumps(stale_board), encoding="utf-8")
            res_stale_off = run_zsh({"CIVVIS_SCOREBOARD_MAX_AGE_S": "3600"}, forbid_python=True)
            self.assertEqual(res_stale_off.stdout.strip(), "")
            self.assertEqual(policy_file.read_text(encoding="utf-8"), saved)

            res_stale_on = run_zsh({
                "CIVVIS_SCOREBOARD_CONDUCTOR_AUTO": "1",
                "CIVVIS_SCOREBOARD_MAX_AGE_S": "3600",
            })
            self.assertIn("scoreboard snapshot stale", res_stale_on.stdout)
            self.assertIn("keeping existing policy", res_stale_on.stdout)
            self.assertEqual(policy_file.read_text(encoding="utf-8"), saved)

            # 9. Invalid CIVVIS_SCOREBOARD_MAX_AGE_S fails closed without mutating policy.
            res_bad_age = run_zsh({
                "CIVVIS_SCOREBOARD_CONDUCTOR_AUTO": "1",
                "CIVVIS_SCOREBOARD_MAX_AGE_S": "notanumber",
            }, forbid_python=True)
            self.assertIn("invalid CIVVIS_SCOREBOARD_MAX_AGE_S", res_bad_age.stdout)
            self.assertEqual(policy_file.read_text(encoding="utf-8"), saved)

            # 10. CIVVIS_SCOREBOARD_MAX_AGE_S=0 explicitly disables freshness guard.
            policy_file.write_text(initial_policy, encoding="utf-8")
            res_age_zero = run_zsh({
                "CIVVIS_SCOREBOARD_CONDUCTOR_AUTO": "1",
                "CIVVIS_SCOREBOARD_MAX_AGE_S": "0",
            })
            self.assertIn("say scoreboard conductor: selected", res_age_zero.stdout)
            self.assertIn("CIVVIS_SEAT_DIFFICULTY_MIX=", policy_file.read_text(encoding="utf-8"))

            # 11. CIVVIS_SCOREBOARD_REFRESH_CMD refreshes a stale/missing snapshot and applies cleanly.
            policy_file.write_text(initial_policy, encoding="utf-8")
            board_file.unlink()
            fresh_json = json.dumps(_sample_scoreboard())
            refresher = root / "refresh_board.py"
            refresher.write_text(
                "import os, pathlib, sys\n"
                f"pathlib.Path(os.environ['CIVVIS_SCOREBOARD_PATH']).write_text({fresh_json!r}, encoding='utf-8')\n",
                encoding="utf-8",
            )
            res_refreshed = run_zsh({
                "CIVVIS_SCOREBOARD_CONDUCTOR_AUTO": "1",
                "CIVVIS_SCOREBOARD_MAX_AGE_S": "3600",
                "CIVVIS_SCOREBOARD_REFRESH_CMD": f"{shlex.quote(sys.executable)} {shlex.quote(str(refresher))}",
            })
            self.assertIn("say scoreboard conductor: selected", res_refreshed.stdout)
            self.assertTrue(board_file.is_file())
            self.assertIn("CIVVIS_SEAT_DIFFICULTY_MIX=", policy_file.read_text(encoding="utf-8"))


class ScoreboardFreshnessGuardTest(unittest.TestCase):
    def test_stale_mtime_and_stale_embedded_timestamp_refuse_apply_policy(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            board_path = root / "board.json"
            policy_path = root / "policy"
            original = "CIVVIS_TAG_PREFIX=civvis-t10-\nCIVVIS_SEAT_LEADER=LEADER_TRAJAN\n"
            policy_path.write_text(original, encoding="utf-8")

            # Case 1: Fresh embedded timestamp, but file mtime is 48 hours old -> fail closed.
            board_path.write_text(json.dumps(_sample_scoreboard()), encoding="utf-8")
            old_mtime = time.time() - 48 * 3600
            os.utime(board_path, (old_mtime, old_mtime))
            with redirect_stderr(io.StringIO()) as err:
                rc = sched.main([
                    "--scoreboard", str(board_path),
                    "--next-policy", "--single-player-only",
                    "--apply-policy", str(policy_path),
                ])
            self.assertEqual(rc, sched.EXIT_STALE_SCOREBOARD)
            self.assertIn("file mtime", err.getvalue())
            self.assertEqual(policy_path.read_text(encoding="utf-8"), original)

            # Case 2: Brand-new file mtime, but embedded columns[].to is 48 hours old -> fail closed.
            old_iso = datetime.datetime.fromtimestamp(
                time.time() - 48 * 3600, datetime.timezone.utc
            ).strftime("%Y-%m-%dT%H:%M:%SZ")
            board_path.write_text(json.dumps(_sample_scoreboard(old_iso)), encoding="utf-8")
            with redirect_stderr(io.StringIO()) as err:
                rc = sched.main([
                    "--scoreboard", str(board_path),
                    "--next-policy", "--single-player-only",
                    "--apply-policy", str(policy_path),
                ])
            self.assertEqual(rc, sched.EXIT_STALE_SCOREBOARD)
            self.assertIn("columns[].to", err.getvalue())
            self.assertEqual(policy_path.read_text(encoding="utf-8"), original)

            # Case 3: Top-level generated_utc overrides older column watermarks when fresh.
            fresh_iso = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
            board_with_gen = _sample_scoreboard(old_iso)
            board_with_gen["generated_utc"] = fresh_iso
            board_path.write_text(json.dumps(board_with_gen), encoding="utf-8")
            with redirect_stdout(io.StringIO()) as out:
                rc = sched.main([
                    "--scoreboard", str(board_path),
                    "--next-policy", "--single-player-only",
                    "--apply-policy", str(policy_path),
                ])
            self.assertEqual(rc, 0)
            self.assertIn("# Scoreboard scheduler pick:", out.getvalue())
            self.assertIn("CIVVIS_SEAT_DIFFICULTY_MIX=", policy_path.read_text(encoding="utf-8"))

            # Case 4: --max-scoreboard-age-s 0 explicitly disables the freshness guard.
            policy_path.write_text(original, encoding="utf-8")
            board_path.write_text(json.dumps(_sample_scoreboard(old_iso)), encoding="utf-8")
            os.utime(board_path, (old_mtime, old_mtime))
            with redirect_stdout(io.StringIO()):
                rc = sched.main([
                    "--scoreboard", str(board_path),
                    "--max-scoreboard-age-s", "0",
                    "--next-policy", "--single-player-only",
                    "--apply-policy", str(policy_path),
                ])
            self.assertEqual(rc, 0)
            self.assertIn("CIVVIS_SEAT_DIFFICULTY_MIX=", policy_path.read_text(encoding="utf-8"))

    def test_stdin_without_embedded_timestamp_fails_closed_when_enforced(self):
        unstamped = _sample_scoreboard()
        for col in unstamped["columns"]:
            col.pop("to", None)
        info = sched.inspect_scoreboard_freshness("-", unstamped, max_age_s=3600, now=1_700_000_000.0)
        self.assertFalse(info["fresh"])
        self.assertTrue(any("no file mtime or embedded timestamp" in r for r in info["reasons"]))

    def test_refresh_cmd_recovers_stale_and_fails_closed_on_error_or_persistent_staleness(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            board_path = root / "board.json"
            policy_path = root / "policy"
            original = "CIVVIS_TAG_PREFIX=civvis-t10-\n"
            policy_path.write_text(original, encoding="utf-8")

            stale_iso = "2020-01-01T00:00:00Z"
            board_path.write_text(json.dumps(_sample_scoreboard(stale_iso)), encoding="utf-8")
            fresh_json = json.dumps(_sample_scoreboard())

            # 1. Working refresh hook using {scoreboard} token updates snapshot and applies cleanly.
            ok_script = root / "ok_refresh.py"
            ok_script.write_text(
                "import pathlib, sys\n"
                f"pathlib.Path(sys.argv[1]).write_text({fresh_json!r}, encoding='utf-8')\n",
                encoding="utf-8",
            )
            with redirect_stdout(io.StringIO()) as out:
                rc = sched.main([
                    "--scoreboard", str(board_path),
                    "--max-scoreboard-age-s", "3600",
                    "--refresh-cmd", f"{shlex.quote(sys.executable)} {shlex.quote(str(ok_script))} {{scoreboard}}",
                    "--next-policy", "--single-player-only",
                    "--apply-policy", str(policy_path),
                    "--json",
                ])
            self.assertEqual(rc, 0)
            parsed = json.loads(out.getvalue())
            self.assertTrue(parsed["scoreboard_freshness"]["fresh"])
            self.assertTrue(parsed["scoreboard_freshness"]["refreshed"])
            self.assertIn("CIVVIS_SEAT_VICTORY_MIX=", policy_path.read_text(encoding="utf-8"))

            # 2. Failing refresh hook (exit 1) leaves policy untouched.
            policy_path.write_text(original, encoding="utf-8")
            board_path.write_text(json.dumps(_sample_scoreboard(stale_iso)), encoding="utf-8")
            fail_cmd = f"{shlex.quote(sys.executable)} -c 'import sys; sys.stderr.write(\"boom\\n\"); sys.exit(7)'"
            with redirect_stderr(io.StringIO()) as err:
                rc = sched.main([
                    "--scoreboard", str(board_path),
                    "--max-scoreboard-age-s", "3600",
                    "--refresh-cmd", fail_cmd,
                    "--next-policy", "--single-player-only",
                    "--apply-policy", str(policy_path),
                ])
            self.assertEqual(rc, sched.EXIT_STALE_SCOREBOARD)
            self.assertIn("exited 7", err.getvalue())
            self.assertEqual(policy_path.read_text(encoding="utf-8"), original)

            # 3. No-op refresh hook (exits 0 but leaves snapshot stale) still fails closed.
            noop_cmd = f"{shlex.quote(sys.executable)} -c 'pass'"
            with redirect_stderr(io.StringIO()) as err:
                rc = sched.main([
                    "--scoreboard", str(board_path),
                    "--max-scoreboard-age-s", "3600",
                    "--refresh-cmd", noop_cmd,
                    "--next-policy", "--single-player-only",
                    "--apply-policy", str(policy_path),
                ])
            self.assertEqual(rc, sched.EXIT_STALE_SCOREBOARD)
            self.assertIn("even after --refresh-cmd succeeded", err.getvalue())
            self.assertEqual(policy_path.read_text(encoding="utf-8"), original)


class HotseatBatchPlannerTest(unittest.TestCase):
    def setUp(self) -> None:
        self.board = _sample_scoreboard()

    def test_hotseat_batch_covers_all_unrated_lv9_10_cells_ordered_by_fisher_info_per_hour(self):
        steps = sched.plan_hotseat_batch(self.board)
        # 4 columns x 2 levels (Lv 9 ★★★★★, Lv 10 ★★★★★★) = 8 unrated cells.
        self.assertEqual(len(steps), 8)
        self.assertTrue(all(s.difficulty_level in (9, 10) for s in steps))
        self.assertTrue(all(s.firaxis_cheat_level in (5, 6) for s in steps))
        self.assertTrue(all(s.status_before == "unplayed" for s in steps))
        # Every (column, level) pair covered exactly once in first 8 games.
        covered = {(s.column, s.difficulty_level) for s in steps}
        self.assertEqual(len(covered), 8)
        # Strictly non-increasing Fisher info/hr across all 8 unrated cells.
        fi_rates = [s.fisher_info_per_hour for s in steps]
        self.assertEqual(fi_rates, sorted(fi_rates, reverse=True))
        # On the realistic sample board, continents6 Lv 9 (~1988 Elo vs 1990-Elo
        # MoonshotFactory) has far higher Bayesian Fisher info/hr than a massive
        # ~787-Elo mismatch on pangaea2_domination Lv 10.
        self.assertEqual(steps[0].column, "continents6")
        self.assertEqual(steps[0].difficulty_level, 9)
        self.assertGreater(steps[0].fisher_info_per_hour, steps[-1].fisher_info_per_hour)

        # At equal Elo parity across all 4 columns, 2P Duel domination (10m/game
        # + 2P Plackett-Luce p(1-p) peak) strictly leads on Fisher info/hr, while
        # 24m 6P Continents (no diplo/rel) ranks last.
        cols = list(sched.COLUMN_SPECS)
        equal_board = {
            "columns": [{"key": c, "games": 100, "rated": 100} for c in cols],
            "baseline": 4,
            "days": 30,
            "rows": [
                {
                    "kind": "agent", "id": "jack", "name": "JackOfAllTrades", "note": "Balanced", "cheat": 0,
                    "elo": {c: _make_cell(2000.0, 350, 100, 50) for c in cols},
                },
                {
                    "kind": "level", "level": 4, "name": "Firaxis AI", "note": "Lv 4 Prince", "cheat": 0,
                    "elo": {c: _make_cell(1000.0, 0, 30, 30, baseline=True) for c in cols},
                },
                {
                    "kind": "level", "level": 8, "name": "Firaxis AI", "note": "Lv 8 Deity", "cheat": 4,
                    "elo": {c: _make_cell(1800.0, 350, 100, 30) for c in cols},
                },
            ],
        }
        eq_steps = sched.plan_hotseat_batch(equal_board)
        self.assertEqual(len(eq_steps), 8)
        self.assertEqual(eq_steps[0].column, "pangaea2_domination")
        self.assertEqual(eq_steps[1].column, "pangaea2_domination")
        self.assertEqual(eq_steps[-1].column, "continents6_no_diplo_religion")

    def test_sequential_posterior_update_and_budget_and_filters(self):
        # 12 games: first 8 cover every unrated cell, games 9..12 allocate to highest
        # marginal Fisher info/hr with shrunk posterior variance.
        steps12 = sched.plan_hotseat_batch(self.board, games=12)
        self.assertEqual(len(steps12), 12)
        self.assertEqual(len({(s.column, s.difficulty_level) for s in steps12[:8]}), 8)
        self.assertTrue(all(s.status_before == "planned" and s.prior_games >= 1 for s in steps12[8:]))
        # Repeated cell has strictly smaller expected_margin_drop than its first scheduled game.
        first_by_key = {(s.column, s.difficulty_level): s for s in steps12[:8]}
        for extra in steps12[8:]:
            orig = first_by_key[(extra.column, extra.difficulty_level)]
            self.assertLess(extra.expected_margin_drop, orig.expected_margin_drop)

        # Budget hours caps total estimated minutes cleanly.
        budgeted = sched.plan_hotseat_batch(self.board, budget_hours=1.0)
        self.assertGreaterEqual(len(budgeted), 2)
        self.assertLessEqual(sum(s.est_minutes for s in budgeted), 60.0 + 1e-9)

        # Min-cheat=6 filters to Lv 10 (★★★★★★) only across 4 columns.
        lv10_only = sched.plan_hotseat_batch(self.board, min_cheat=6)
        self.assertEqual(len(lv10_only), 4)
        self.assertTrue(all(s.difficulty_level == 10 and s.firaxis_cheat_level == 6 for s in lv10_only))

        # Partially rated board: remaining 0-game cells always rank ahead of already-played cells.
        partial = json.loads(json.dumps(self.board))
        partial["rows"].append({
            "kind": "level", "level": 9, "name": "Firaxis AI", "note": "Lv 9", "cheat": 5,
            "elo": {
                "pangaea2_domination": _make_cell(2250.0, 460, 4, 1),
                "continents6": None,
                "continents6_no_diplo": None,
                "continents6_no_diplo_religion": None,
            },
        })
        unrated_plan = sched.plan_hotseat_batch(partial, unrated_only=True)
        self.assertEqual(len(unrated_plan), 7)
        self.assertFalse(any(s.column == "pangaea2_domination" and s.difficulty_level == 9 for s in unrated_plan))

    def test_emitted_hotseat_commands_validate_against_civ6_hotseat_cli(self):
        steps = sched.plan_hotseat_batch(self.board, games=8)
        for step in steps:
            self.assertEqual(step.command[:2], ("python3", "tools/civ6_hotseat.py"))
            argv = list(step.command[2:])
            # Validate flags directly with civ6_hotseat.py's argument parser & level validators
            # without touching Civ VI (use --status early exit check + cheat level validation).
            self.assertIn("--civvis-seats", argv)
            self.assertIn("--firaxis-cheat-level", argv)
            self.assertIn("--fast-turns", argv)
            # Parse & validate every option value against hotseat's own helpers.
            idx = lambda flag: argv[argv.index(flag) + 1]
            players = int(idx("--players"))
            civvis_seats = int(idx("--civvis-seats"))
            cheat_levels = hotseat_options.read_agent_cheat_levels(idx("--firaxis-cheat-level"))
            ns = argparse.Namespace(
                players=players,
                civvis_seats=civvis_seats,
                firaxis_seats=0,
                difficulty=idx("--difficulty"),
                firaxis_cheat_level=cheat_levels,
                agent_cheat_level=None,
            )
            self.assertIn(idx("--difficulty"), civ6_play.LADDER)
            self.assertIn(idx("--speed"), hotseat.SPEED_TURNS)
            self.assertIn(idx("--agents"), hotseat.AGENT_LANES)
            raised = hotseat.firaxis_cheat_levels(ns)
            self.assertEqual(len(raised), players - civvis_seats)
            self.assertTrue(all(lvl == step.firaxis_cheat_level for lvl in raised.values()))
            if "--victories-off" in argv:
                for vic in idx("--victories-off").split(","):
                    self.assertIn(vic, civ6_play.VICTORY_TYPES)

    def test_cli_hotseat_batch_and_hotseat_plan_text_and_json(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "board.json"
            path.write_text(json.dumps(self.board), encoding="utf-8")

            with redirect_stdout(io.StringIO()) as out:
                rc = sched.main(["--scoreboard", str(path), "--hotseat-batch", "--games", "4"])
            self.assertEqual(rc, 0)
            text = out.getvalue()
            self.assertIn("Hot Seat Lv 9/10 Unrated Cell Planner", text)
            self.assertIn("★★★★★", text)
            self.assertIn("python3 tools/civ6_hotseat.py", text)
            self.assertIn("--firaxis-cheat-level", text)
            self.assertIn("--fast-turns", text)

            # --hotseat-plan alias + --json + --no-fast-turns.
            with redirect_stdout(io.StringIO()) as out_json:
                rc_json = sched.main([
                    "--scoreboard", str(path), "--hotseat-plan",
                    "--games", "3", "--no-fast-turns", "--json",
                ])
            self.assertEqual(rc_json, 0)
            parsed = json.loads(out_json.getvalue())
            self.assertEqual(parsed["total_games"], 3)
            self.assertEqual(len(parsed["schedule"]), 3)
            self.assertGreater(parsed["estimated_hours"], 0.0)
            for item in parsed["schedule"]:
                self.assertIn("fisher_info_per_hour", item)
                self.assertIn("shell_command", item)
                self.assertNotIn("--fast-turns", item["command"])


class RefreshScoreboardSnapshotTest(unittest.TestCase):
    """Hermetic tests for `tools/refresh_scoreboard_snapshot.py` and end-to-end unblocking."""

    def setUp(self) -> None:
        self.board = _sample_scoreboard("2026-12-20T00:00:00Z")

    def test_refresh_stamps_generated_utc_atomically_from_raw_and_elo_envelope(self):
        import refresh_scoreboard_snapshot as refresher  # noqa: PLC0415

        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            raw_src = root / "raw_board.json"
            env_src = root / "elo_envelope.json"
            out_path = root / "scoreboard-live.json"

            raw_src.write_text(json.dumps(self.board), encoding="utf-8")
            env_src.write_text(json.dumps({"scoreboard": self.board, "unlisted": []}), encoding="utf-8")

            fixed_now = 1_790_000_000.0
            summary = refresher.refresh_snapshot(output_path=out_path, source_json=raw_src, now=fixed_now)
            self.assertTrue(summary["written"])
            self.assertEqual(summary["columns"], 4)
            self.assertEqual(summary["rows"], len(self.board["rows"]))
            written = json.loads(out_path.read_text(encoding="utf-8"))
            self.assertEqual(written["generated_utc"], refresher._format_utc(fixed_now))
            self.assertEqual(len(written["columns"]), 4)
            # Zero temp files left behind.
            self.assertEqual(
                sorted(p.name for p in root.iterdir()),
                ["elo_envelope.json", "raw_board.json", "scoreboard-live.json"],
            )

            # Idempotent re-run from an elo_page envelope advances generated_utc cleanly.
            later = fixed_now + 600.0
            summary2 = refresher.refresh_snapshot(output_path=out_path, source_json=env_src, now=later)
            self.assertEqual(summary2["generated_utc"], refresher._format_utc(later))
            written2 = json.loads(out_path.read_text(encoding="utf-8"))
            self.assertEqual(written2["generated_utc"], refresher._format_utc(later))
            self.assertNotIn("unlisted", written2)

            # --check-only validates without writing or modifying output.
            out_path.unlink()
            with redirect_stdout(io.StringIO()) as out:
                rc = refresher.main(["--source-json", str(env_src), "--output", str(out_path), "--check-only", "--json"])
            self.assertEqual(rc, 0)
            self.assertFalse(json.loads(out.getvalue())["written"])
            self.assertFalse(out_path.exists())

    def test_refresh_failure_preserves_prior_valid_snapshot_and_exits_nonzero(self):
        import refresh_scoreboard_snapshot as refresher  # noqa: PLC0415

        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            out_path = root / "scoreboard-live.json"
            prior_payload = refresher.stamp_generated_utc(self.board, now=1_789_999_000.0)
            prior_bytes = json.dumps(prior_payload, indent=2) + "\n"
            out_path.write_text(prior_bytes, encoding="utf-8")

            bad_json = root / "bad.json"
            bad_json.write_text("{corrupt", encoding="utf-8")
            empty_cols = root / "empty_cols.json"
            empty_cols.write_text(json.dumps({"columns": [], "rows": self.board["rows"]}), encoding="utf-8")
            unknown_cols = root / "unknown_cols.json"
            unknown_cols.write_text(
                json.dumps({"columns": [{"key": "bogus_col"}], "rows": self.board["rows"]}),
                encoding="utf-8",
            )
            missing_rows = root / "missing_rows.json"
            missing_rows.write_text(json.dumps({"columns": self.board["columns"], "rows": []}), encoding="utf-8")

            fail_cmd = f"{shlex.quote(sys.executable)} -c 'import sys; sys.stderr.write(\"export failed\\n\"); sys.exit(9)'"
            bad_stdout_cmd = f"{shlex.quote(sys.executable)} -c 'print(\"not-json\")'"

            for argv in (
                ["--source-json", str(bad_json), "--output", str(out_path)],
                ["--source-json", str(empty_cols), "--output", str(out_path)],
                ["--source-json", str(unknown_cols), "--output", str(out_path)],
                ["--source-json", str(missing_rows), "--output", str(out_path)],
                ["--source-json", str(root / "does-not-exist.json"), "--output", str(out_path)],
                ["--source-cmd", fail_cmd, "--output", str(out_path)],
                ["--source-cmd", bad_stdout_cmd, "--output", str(out_path)],
            ):
                with self.subTest(argv=argv), redirect_stderr(io.StringIO()) as err:
                    rc = refresher.main(argv)
                self.assertEqual(rc, 1)
                self.assertIn("refresh_scoreboard_snapshot:", err.getvalue())
                # Prior valid snapshot is byte-for-byte untouched and no temp files remain.
                self.assertEqual(out_path.read_text(encoding="utf-8"), prior_bytes)
                self.assertFalse(any(p.name.endswith(".tmp") for p in root.iterdir()))

    def test_end_to_end_stale_to_refreshed_unblocks_scoreboard_scheduler(self):
        repo = Path(__file__).resolve().parent.parent
        refresher_script = repo / "tools" / "refresh_scoreboard_snapshot.py"

        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            source_file = root / "upstream_elo.json"
            board_path = root / "scoreboard-live.json"
            policy_path = root / "policy"
            original_policy = "CIVVIS_TAG_PREFIX=civvis-t10-\nCIVVIS_SEAT_LEADER=random\n"
            policy_path.write_text(original_policy, encoding="utf-8")

            # Upstream export has old columns[].to (simulating a quiet day) inside an elo_page envelope.
            stale_iso = "2020-01-01T00:00:00Z"
            source_file.write_text(
                json.dumps({"scoreboard": _sample_scoreboard(stale_iso)}),
                encoding="utf-8",
            )
            # Local snapshot is stale both in mtime and embedded timestamp -> blocked (exit 3).
            board_path.write_text(json.dumps(_sample_scoreboard(stale_iso)), encoding="utf-8")
            old_mtime = time.time() - 72 * 3600
            os.utime(board_path, (old_mtime, old_mtime))

            with redirect_stderr(io.StringIO()):
                rc_stale = sched.main([
                    "--scoreboard", str(board_path),
                    "--max-scoreboard-age-s", "3600",
                    "--next-policy", "--single-player-only",
                    "--apply-policy", str(policy_path),
                ])
            self.assertEqual(rc_stale, sched.EXIT_STALE_SCOREBOARD)
            self.assertEqual(policy_path.read_text(encoding="utf-8"), original_policy)

            # Now invoke scoreboard_scheduler with refresh_scoreboard_snapshot.py as --refresh-cmd!
            refresh_cmd = (
                f"{shlex.quote(sys.executable)} {shlex.quote(str(refresher_script))} "
                f"--source-json {shlex.quote(str(source_file))} --output {{scoreboard}}"
            )
            with redirect_stdout(io.StringIO()) as out:
                rc_ok = sched.main([
                    "--scoreboard", str(board_path),
                    "--max-scoreboard-age-s", "3600",
                    "--refresh-cmd", refresh_cmd,
                    "--next-policy", "--single-player-only",
                    "--apply-policy", str(policy_path),
                    "--json",
                ])
            self.assertEqual(rc_ok, 0)
            payload = json.loads(out.getvalue())
            self.assertTrue(payload["scoreboard_freshness"]["fresh"])
            self.assertTrue(payload["scoreboard_freshness"]["refreshed"])
            self.assertEqual(payload["scoreboard_freshness"]["embedded_source"], "generated_utc")
            refreshed_board = json.loads(board_path.read_text(encoding="utf-8"))
            self.assertIn("generated_utc", refreshed_board)
            updated_policy = policy_path.read_text(encoding="utf-8")
            self.assertIn("CIVVIS_TAG_PREFIX=civvis-t10-", updated_policy)
            self.assertIn("CIVVIS_SEAT_VICTORY_MIX=", updated_policy)

            # Also verify --source-cmd exporter mode works end-to-end via CIVVIS_SCOREBOARD_PATH (no {scoreboard} token).
            board_path.unlink()
            policy_path.write_text(original_policy, encoding="utf-8")
            exporter = root / "emit_elo.py"
            exporter.write_text(
                f"import pathlib; print(pathlib.Path({str(source_file)!r}).read_text(encoding='utf-8'))\n",
                encoding="utf-8",
            )
            source_cmd = f"{shlex.quote(sys.executable)} {shlex.quote(str(exporter))}"
            refresh_via_cmd = (
                f"{shlex.quote(sys.executable)} {shlex.quote(str(refresher_script))} "
                f"--source-cmd {shlex.quote(source_cmd)}"
            )
            with redirect_stdout(io.StringIO()) as out2:
                rc_cmd = sched.main([
                    "--scoreboard", str(board_path),
                    "--max-scoreboard-age-s", "3600",
                    "--refresh-cmd", refresh_via_cmd,
                    "--next-policy", "--single-player-only",
                    "--apply-policy", str(policy_path),
                    "--json",
                ])
            self.assertEqual(rc_cmd, 0)
            self.assertTrue(json.loads(out2.getvalue())["scoreboard_freshness"]["refreshed"])
            self.assertTrue(board_path.is_file())


if __name__ == "__main__":
    unittest.main()

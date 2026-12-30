#!/usr/bin/env python3
"""Hermetic unit tests for `tools/hotseat_batch_runner.py` (never launches Civ VI)."""

from __future__ import annotations

import datetime
import io
import json
import subprocess
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path

TOOLS = Path(__file__).resolve().parent
sys.path.insert(0, str(TOOLS))

import hotseat_batch_runner as runner  # noqa: E402
import scoreboard_scheduler as sched  # noqa: E402
import self_play_hour  # noqa: E402


def _make_cell(elo: float, margin: float, games: int, wins: int, *, bound: str = "", baseline: bool = False) -> dict:
    cell = {"elo": elo, "margin": margin, "bound": bound, "games": games, "wins": wins}
    if baseline:
        cell["baseline"] = True
    return cell


def _sample_scoreboard(*, lv9_games: dict[str, int] | None = None) -> dict:
    stamp = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    cols = list(sched.COLUMN_SPECS)
    rows = [
        {
            "kind": "agent", "id": "moonshot", "name": "MoonshotFactory", "note": "Science", "cheat": 0,
            "elo": {c: _make_cell(1950.0, 355, 120, 60) for c in cols},
        },
        {
            "kind": "agent", "id": "jack", "name": "JackOfAllTrades", "note": "Balanced", "cheat": 0,
            "elo": {c: _make_cell(1880.0, 375, 40, 20) for c in cols},
        },
        {
            "kind": "agent", "id": "siege", "name": "SiegeTheDay", "note": "Domination", "cheat": 0,
            "elo": {c: _make_cell(1800.0, 360, 80, 35) for c in cols},
        },
        {
            "kind": "level", "level": 4, "name": "Firaxis AI", "note": "Lv 4 Prince", "cheat": 0,
            "elo": {c: _make_cell(1000.0, 0, 30, 30, baseline=True) for c in cols},
        },
        {
            "kind": "level", "level": 8, "name": "Firaxis AI", "note": "Lv 8 Deity", "cheat": 4,
            "elo": {c: _make_cell(1850.0, 355, 160, 40) for c in cols},
        },
    ]
    if lv9_games:
        rows.append({
            "kind": "level", "level": 9, "name": "Firaxis AI", "note": "Lv 9", "cheat": 5,
            "elo": {
                c: (_make_cell(2050.0, 460, lv9_games[c], 0, bound="lower") if c in lv9_games else None)
                for c in cols
            },
        })
    return {
        "columns": [{"key": c, "games": 200, "rated": 200, "days": 30, "to": stamp} for c in cols],
        "baseline": 4,
        "days": 30,
        "rows": rows,
    }


def _ledger_row(tag: str, column: str, cheat: int, *, result_kind: str = "victory", person: str | None = None) -> dict:
    spec = sched.COLUMN_SPECS[column]
    row = {
        "tag": tag,
        "players": spec["players"],
        "civvis_seats": 1,
        "firaxis_seats": spec["rivals"],
        "map": spec["map"],
        "map_size": spec["map_size"],
        "speed": spec["speed"],
        "difficulty": "DIFFICULTY_DEITY",
        "victories_off": list(spec["victories_off"]),
        "firaxis_cheat_levels": {str(i): cheat for i in range(1, spec["players"])},
        "result_kind": result_kind,
    }
    if person:
        row["person"] = person
    return row


class HotseatPlanLoadingAndLedgerCountTest(unittest.TestCase):
    def test_load_hotseat_plan_wraps_scoreboard_scheduler_json(self):
        with tempfile.TemporaryDirectory() as tmp:
            board_path = Path(tmp) / "board.json"
            board_path.write_text(json.dumps(_sample_scoreboard()), encoding="utf-8")
            plan = runner.load_hotseat_plan(scoreboard_path=board_path, games=4)
            self.assertEqual(plan["total_games"], 4)
            self.assertEqual(len(plan["schedule"]), 4)
            self.assertTrue(all(s["difficulty_level"] in (9, 10) for s in plan["schedule"]))
            fi_rates = [s["fisher_info_per_hour"] for s in plan["schedule"]]
            self.assertEqual(fi_rates, sorted(fi_rates, reverse=True))

    def test_ledger_and_runs_dir_counting_deduplicates_and_filters_non_rating_games(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            ledger = root / "hotseat_testing.jsonl"
            runs_dir = root / "runs"
            rows = [
                _ledger_row("hs-1", "continents6", 5),
                _ledger_row("hs-2", "continents6", 5, result_kind="defeat"),
                _ledger_row("hs-3", "pangaea2_domination", 6),
                # Person game must be ignored.
                _ledger_row("hs-person", "continents6", 5, person="dev"),
                # Unfinished game must be ignored.
                _ledger_row("hs-abort", "continents6", 5, result_kind="aborted"),
                # Rival mod game must be ignored for stock Firaxis Lv 9/10 cells.
                {**_ledger_row("hs-mod", "continents6", 5), "rival_mods": ["rhai-5"]},
            ]
            ledger.write_text("\n".join(json.dumps(r) for r in rows) + "\n", encoding="utf-8")

            # Duplicate tag in runs_dir does not double-count; new valid tag DOES count.
            for tag, payload in (
                ("hs-1", {
                    "tag": "hs-1", "players": 6, "civvis_seats": [0], "map": "Continents.lua",
                    "map_size": "MAPSIZE_SMALL", "victories_off": [],
                    "firaxis_cheat_levels": {"1": 5, "2": 5, "3": 5, "4": 5, "5": 5},
                    "result": {"kind": "victory"},
                }),
                ("hs-local-new", {
                    "tag": "hs-local-new", "players": 2, "civvis_seats": [0], "map": "Pangaea.lua",
                    "map_size": "MAPSIZE_DUEL",
                    "victories_off": ["VICTORY_TECHNOLOGY", "VICTORY_CULTURE", "VICTORY_RELIGIOUS", "VICTORY_DIPLOMATIC"],
                    "firaxis_cheat_levels": {"1": 6},
                    "result": {"kind": "defeat"},
                }),
                ("hs-fault", {
                    "tag": "hs-fault", "players": 2, "civvis_seats": [0], "map": "Pangaea.lua",
                    "map_size": "MAPSIZE_DUEL",
                    "victories_off": ["VICTORY_TECHNOLOGY", "VICTORY_CULTURE", "VICTORY_RELIGIOUS", "VICTORY_DIPLOMATIC"],
                    "firaxis_cheat_levels": {"1": 6},
                    "setup_fault": "wrong map",
                    "result": {"kind": "defeat"},
                }),
            ):
                d = runs_dir / tag
                d.mkdir(parents=True)
                (d / "summary.json").write_text(json.dumps(payload), encoding="utf-8")

            counts = runner.count_ledger_cell_games(ledger_path=ledger, runs_dir=runs_dir)
            self.assertEqual(counts[("continents6", 9)], 2)
            self.assertEqual(counts[("pangaea2_domination", 10)], 2)


class HotseatBatchRunnerExecutionTest(unittest.TestCase):
    def test_dry_run_skips_already_satisfied_cells_and_enforces_max_games_and_budget(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            board_path = root / "board.json"
            ledger_path = root / "hotseat_testing.jsonl"
            # Scoreboard already has 1 game on continents6 Lv 9.
            board_path.write_text(json.dumps(_sample_scoreboard(lv9_games={"continents6": 1})), encoding="utf-8")
            # Ledger already recorded 1 game on pangaea2_domination Lv 9 (not yet in scoreboard).
            ledger_path.write_text(
                json.dumps(_ledger_row("hs-duel-1", "pangaea2_domination", 5)) + "\n",
                encoding="utf-8",
            )

            plan = runner.load_hotseat_plan(scoreboard_path=board_path, games=8)
            invoked: list[list[str]] = []
            hold_calls: list[str] = []

            report = runner.run_batch(
                plan,
                runner.BatchRunnerConfig(
                    scoreboard_path=board_path,
                    ledger_path=ledger_path,
                    target_games_per_cell=1,
                    max_games=3,
                    budget_hours=2.0,
                    dry_run=True,
                    coordinate_hold=True,
                    hold_file=root / "hold.json",
                ),
                executor=lambda cmd, cwd: invoked.append(cmd),
                hold_acquire=lambda *a, **kw: hold_calls.append("acquire"),
            )
            self.assertEqual(invoked, [])
            self.assertEqual(hold_calls, [])
            self.assertFalse(report["hold"]["acquired"])
            self.assertEqual(report["totals"]["dry_run"], 3)
            self.assertEqual(report["stopped_reason"], "max_games_reached")
            skipped = {(s["column"], s["difficulty_level"]) for s in report["steps"] if s["status"] == "skipped"}
            self.assertIn(("pangaea2_domination", 9), skipped)

            # Markdown and text formatters render cleanly.
            md = runner.format_markdown(report)
            self.assertIn("## Hot Seat Lv 9 / Lv 10 Batch Summary (dry-run)", md)
            self.assertIn("`dry_run`", md)
            self.assertIn("`skipped`", md)
            txt = runner.format_text(report)
            self.assertIn("[DRY-RUN]", txt)

    def test_live_mode_coordinates_hold_rechecks_ledger_between_cells_and_honors_stop_file(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            board_path = root / "board.json"
            ledger_path = root / "hotseat_testing.jsonl"
            stop_file = root / "stop.flag"
            hold_file = root / "reserved-hold.json"
            board_path.write_text(json.dumps(_sample_scoreboard()), encoding="utf-8")
            ledger_path.write_text("", encoding="utf-8")

            plan = runner.load_hotseat_plan(scoreboard_path=board_path, games=8)
            # Identify step 2's cell so our fake step 1 can also simulate an external
            # completion on step 2's cell before step 2 starts!
            step2 = plan["schedule"][1]
            step2_col = step2["column"]
            step2_cheat = step2["firaxis_cheat_level"]

            now = [1_750_000_000.0]
            executed_cmds: list[list[str]] = []
            hold_events: list[str] = []

            def fake_clock() -> float:
                return now[0]

            def fake_wait(state_dir, **kwargs):
                hold_events.append("wait_civ6_idle")
                # Hold must ALREADY be active on disk while waiting for Civ VI!
                self.assertIsNotNone(self_play_hour.active_hold(hold_file))
                return {"civ6_waited_s": 12.5, "governor_waited_s": 0.0}

            def fake_exec(cmd: list[str], cwd: Path):
                executed_cmds.append(cmd)
                now[0] += 600.0  # 10 min game
                if len(executed_cmds) == 1:
                    # Simulate another process finishing step 2's cell in the ledger before step 2 starts!
                    with ledger_path.open("a", encoding="utf-8") as fh:
                        fh.write(json.dumps(_ledger_row("hs-ext-2", step2_col, step2_cheat)) + "\n")
                elif len(executed_cmds) == 2:
                    # Drop the stop file during game #2 so game #3 never launches.
                    stop_file.write_text("operator pause\n", encoding="utf-8")
                return subprocess.CompletedProcess(cmd, 0, stdout="ok\n", stderr="")

            report = runner.run_batch(
                plan,
                runner.BatchRunnerConfig(
                    scoreboard_path=board_path,
                    ledger_path=ledger_path,
                    target_games_per_cell=1,
                    dry_run=False,
                    stop_file=stop_file,
                    coordinate_hold=True,
                    hold_file=hold_file,
                    respect_operator_halt=False,
                ),
                executor=fake_exec,
                wait_civ6=fake_wait,
                clock=fake_clock,
            )

            # Hold was acquired, waited cleanly, and released in finally (no stale file left behind!).
            self.assertEqual(hold_events, ["wait_civ6_idle"])
            self.assertTrue(report["hold"]["acquired"])
            self.assertTrue(report["hold"]["released"])
            self.assertEqual(report["hold"]["civ6_waited_s"], 12.5)
            self.assertFalse(hold_file.exists())

            # Step 1 ran, step 2 was skipped by dynamic pre-cell ledger re-check, step 3 ran, then stop-file halted!
            self.assertEqual(len(executed_cmds), 2)
            self.assertEqual([s["status"] for s in report["steps"]], ["executed", "skipped", "executed"])
            self.assertEqual(report["totals"]["executed"], 2)
            self.assertEqual(report["totals"]["skipped"], 1)
            self.assertEqual(report["totals"]["remaining"], 5)
            self.assertTrue(report["stopped_reason"].startswith("stop_file_present:"))

    def test_failed_command_releases_hold_and_stops_on_error(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            board_path = root / "board.json"
            hold_file = root / "hold.json"
            board_path.write_text(json.dumps(_sample_scoreboard()), encoding="utf-8")
            plan = runner.load_hotseat_plan(scoreboard_path=board_path, games=3)

            def failing_exec(cmd: list[str], cwd: Path):
                return subprocess.CompletedProcess(cmd, 2, stdout="", stderr="setup failed\n")

            report = runner.run_batch(
                plan,
                runner.BatchRunnerConfig(
                    scoreboard_path=board_path,
                    dry_run=False,
                    coordinate_hold=True,
                    hold_file=hold_file,
                    respect_operator_halt=False,
                ),
                executor=failing_exec,
                wait_civ6=lambda *a, **kw: {"civ6_waited_s": 0.0},
            )
            self.assertEqual(report["totals"]["failed"], 1)
            self.assertEqual(report["totals"]["remaining"], 2)
            self.assertIn("command_failed", report["stopped_reason"])
            self.assertTrue(report["hold"]["released"])
            self.assertFalse(hold_file.exists())

    def test_operator_halt_blocks_live_run_before_acquiring_hold(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            board_path = root / "board.json"
            hold_file = root / "hold.json"
            board_path.write_text(json.dumps(_sample_scoreboard()), encoding="utf-8")
            plan = runner.load_hotseat_plan(scoreboard_path=board_path, games=2)

            report = runner.run_batch(
                plan,
                runner.BatchRunnerConfig(
                    scoreboard_path=board_path,
                    dry_run=False,
                    coordinate_hold=True,
                    hold_file=hold_file,
                    respect_operator_halt=True,
                ),
                halt_check=lambda: "the game is explicitly halted",
            )
            self.assertTrue(report["stopped_reason"].startswith("operator_halt:"))
            self.assertFalse(report["hold"]["acquired"])
            self.assertFalse(hold_file.exists())

    def test_cli_dry_run_json_markdown_and_summary_out(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            board_path = root / "board.json"
            summary_out = root / "summary.json"
            board_path.write_text(json.dumps(_sample_scoreboard()), encoding="utf-8")

            with redirect_stdout(io.StringIO()) as out:
                rc = runner.main([
                    "--scoreboard", str(board_path),
                    "--dry-run", "--max-games", "2", "--budget-hours", "1.0",
                    "--json", "--summary-out", str(summary_out),
                ])
            self.assertEqual(rc, 0)
            payload = json.loads(out.getvalue())
            self.assertEqual(payload["schema"], runner.SCHEMA)
            self.assertEqual(payload["totals"]["dry_run"], 2)
            self.assertTrue(summary_out.is_file())
            self.assertEqual(json.loads(summary_out.read_text(encoding="utf-8")), payload)

            with redirect_stdout(io.StringIO()) as md_out:
                rc_md = runner.main([
                    "--scoreboard", str(board_path),
                    "--dry-run", "--max-games", "2", "--markdown",
                ])
            self.assertEqual(rc_md, 0)
            self.assertIn("| # | Column | Target |", md_out.getvalue())

            # Stale scoreboard enforcement forwarded via --max-scoreboard-age-s fails cleanly.
            stale = _sample_scoreboard()
            for col in stale["columns"]:
                col["to"] = "2020-01-01T00:00:00Z"
            board_path.write_text(json.dumps(stale), encoding="utf-8")
            with redirect_stderr(io.StringIO()) as err:
                rc_stale = runner.main([
                    "--scoreboard", str(board_path),
                    "--max-scoreboard-age-s", "3600",
                    "--dry-run",
                ])
            self.assertEqual(rc_stale, 2)
            self.assertIn("stale", err.getvalue().lower())


if __name__ == "__main__":
    unittest.main()

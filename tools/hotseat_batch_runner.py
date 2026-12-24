#!/usr/bin/env python3
"""Sequential Hot Seat Lv 9 / Lv 10 batch runner driven by scoreboard_scheduler.

Wraps ``tools/scoreboard_scheduler.py --hotseat-batch --json`` to execute
unattended Hot Seat handicap cells (Firaxis Lv 9 ``★★★★★`` / Lv 10 ``★★★★★★``)
one at a time, prioritized by Bayesian Fisher information per host hour.

    python3 tools/hotseat_batch_runner.py --dry-run
    python3 tools/hotseat_batch_runner.py --dry-run --max-games 4 --budget-hours 1.5 --markdown
    python3 tools/hotseat_batch_runner.py --coordinate-hold --target-games-per-cell 2 --stop-file /tmp/stop-hotseat
    python3 tools/hotseat_batch_runner.py --scoreboard PATH --ledger hotseat_testing.jsonl --json

Before each cell, the runner re-inspects the scoreboard snapshot (and optional
``hotseat_testing.jsonl`` ledger / local hotseat runs directory) and **skips**
any ``(column, difficulty_level)`` cell that has already reached
``--target-games-per-cell``.

With ``--coordinate-hold``, live runs acquire the atomic PID+TTL between-game
hold shared with ``tools/self_play_hour.py`` and
``tools/ops/civvis-game-supervisor.sh``, wait cleanly for any in-flight
Civilization VI verification game to finish without interrupting it, refresh
the hold TTL before each Hot Seat game, and always release the hold on exit.
"""

from __future__ import annotations

import argparse
import dataclasses
import datetime
import json
import math
import os
import shlex
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from typing import Any, Callable

HERE = Path(__file__).resolve().parent
REPO = HERE.parent
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))
if str(HERE / "civ6_control") not in sys.path:
    sys.path.insert(0, str(HERE / "civ6_control"))

import scoreboard_scheduler as sched  # noqa: E402
import self_play_hour  # noqa: E402

SCHEMA = "civvis_hotseat_batch_run/v1"
FINISHED_KINDS = frozenset({"victory", "defeat", "time"})
DEFAULT_TARGET_GAMES_PER_CELL = 1
DEFAULT_HOLD_BUFFER_SECONDS = 600.0
DEFAULT_STEP_TTL_FLOOR_SECONDS = 3600.0


def _utc(epoch: float) -> str:
    return datetime.datetime.fromtimestamp(epoch, datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def _atomic_write_text(path: Path, text: str) -> None:
    target = path.expanduser()
    target.parent.mkdir(parents=True, exist_ok=True)
    temporary: str | None = None
    try:
        with tempfile.NamedTemporaryFile(
            "w",
            encoding="utf-8",
            dir=target.parent,
            prefix=f".{target.name}.",
            suffix=".tmp",
            delete=False,
        ) as handle:
            temporary = handle.name
            handle.write(text)
            handle.flush()
            os.fsync(handle.fileno())
        os.replace(temporary, target)
    except OSError:
        if temporary:
            Path(temporary).unlink(missing_ok=True)
        raise


def column_for_table(
    *,
    players: Any,
    map_name: Any,
    map_size: Any,
    victories_off: Any,
    rival_mods: Any = None,
) -> str | None:
    """Map a Hot Seat table setup to its `scoreboard_scheduler.COLUMN_SPECS` key."""
    if rival_mods:
        return None
    try:
        player_count = int(players)
    except (TypeError, ValueError):
        return None
    off_norm = tuple(sorted(str(v).strip() for v in (victories_off or ()) if str(v).strip()))
    map_str = str(map_name or "").strip()
    size_str = str(map_size or "").strip()
    for key, spec in sched.COLUMN_SPECS.items():
        spec_off = tuple(sorted(spec["victories_off"]))
        if (
            int(spec["players"]) == player_count
            and str(spec["map"]) == map_str
            and str(spec["map_size"]) == size_str
            and spec_off == off_norm
        ):
            return key
    return None


def _uniform_firaxis_lv9_10_level(raw_levels: Any) -> int | None:
    """Return Lv 9 / Lv 10 difficulty level when every Firaxis seat shares cheat 5 or 6."""
    if not isinstance(raw_levels, dict) or not raw_levels:
        return None
    cheats: set[int] = set()
    for val in raw_levels.values():
        if isinstance(val, bool) or not isinstance(val, int):
            try:
                val = int(val)
            except (TypeError, ValueError):
                return None
        cheats.add(val)
    if len(cheats) != 1:
        return None
    cheat = next(iter(cheats))
    if cheat < 5:
        return None
    return 4 + cheat


def count_scoreboard_cell_games(board_data: dict[str, Any] | None, column: str, difficulty_level: int) -> int:
    """Observed game count for `(column, Firaxis Lv N)` in a scoreboard snapshot dict."""
    if not isinstance(board_data, dict):
        return 0
    for row in board_data.get("rows") or ():
        if not isinstance(row, dict):
            continue
        if row.get("kind") != "level":
            continue
        if row.get("level") != difficulty_level:
            continue
        cell = (row.get("elo") or {}).get(column)
        if isinstance(cell, dict):
            try:
                return max(0, int(cell.get("games") or 0))
            except (TypeError, ValueError):
                return 0
    return 0


def _classify_hotseat_record(record: dict[str, Any]) -> tuple[str, int] | None:
    """Return `(column, difficulty_level)` for a finished unattended stock Lv 9/10 Hot Seat game."""
    if not isinstance(record, dict):
        return None
    if record.get("person") or record.get("person_seat") is not None:
        return None
    if record.get("setup_fault"):
        return None

    # Support both `hotseat_testing.jsonl` rows (`result_kind`) and `summary.json` (`result.kind`).
    result_kind = record.get("result_kind")
    if result_kind is None and isinstance(record.get("result"), dict):
        result_kind = record["result"].get("kind")
    if result_kind not in FINISHED_KINDS:
        return None

    civvis_seats = record.get("civvis_seats")
    if isinstance(civvis_seats, list):
        seat_count = len(civvis_seats)
    elif isinstance(civvis_seats, int) and not isinstance(civvis_seats, bool):
        seat_count = civvis_seats
    else:
        return None
    if seat_count != 1:
        return None

    level = _uniform_firaxis_lv9_10_level(record.get("firaxis_cheat_levels"))
    if level is None:
        return None

    column = column_for_table(
        players=record.get("players"),
        map_name=record.get("map"),
        map_size=record.get("map_size"),
        victories_off=record.get("victories_off"),
        rival_mods=record.get("rival_mods"),
    )
    if column is None:
        return None
    return (column, level)


def count_ledger_cell_games(
    *,
    ledger_path: Path | None = None,
    runs_dir: Path | None = None,
) -> dict[tuple[str, int], int]:
    """Count finished unattended Hot Seat Lv 9/10 games from JSONL ledger and/or runs dir."""
    seen_tags: dict[str, tuple[str, int]] = {}
    anonymous_counts: dict[tuple[str, int], int] = {}

    if ledger_path is not None:
        resolved = ledger_path.expanduser()
        if resolved.is_file():
            for line in resolved.read_text(encoding="utf-8").splitlines():
                line = line.strip()
                if not line:
                    continue
                try:
                    row = json.loads(line)
                except ValueError:
                    continue
                cell = _classify_hotseat_record(row)
                if cell is None:
                    continue
                tag = str(row.get("tag") or "").strip()
                if tag:
                    seen_tags[tag] = cell
                else:
                    anonymous_counts[cell] = anonymous_counts.get(cell, 0) + 1

    if runs_dir is not None:
        resolved_dir = runs_dir.expanduser()
        if resolved_dir.is_dir():
            for summary_path in sorted(resolved_dir.glob("*/summary.json")):
                try:
                    summary = json.loads(summary_path.read_text(encoding="utf-8"))
                except (OSError, ValueError):
                    continue
                cell = _classify_hotseat_record(summary)
                if cell is None:
                    continue
                tag = str(summary.get("tag") or summary_path.parent.name).strip()
                if tag:
                    seen_tags[tag] = cell
                else:
                    anonymous_counts[cell] = anonymous_counts.get(cell, 0) + 1

    counts = dict(anonymous_counts)
    for cell in seen_tags.values():
        counts[cell] = counts.get(cell, 0) + 1
    return counts


def inspect_cell_games(
    column: str,
    difficulty_level: int,
    *,
    scoreboard_path: Path | None = None,
    ledger_path: Path | None = None,
    runs_dir: Path | None = None,
    session_completed: int = 0,
    initial_baseline: int | None = None,
) -> dict[str, int]:
    """Inspect current scoreboard + ledger/runs + session count for `(column, difficulty_level)`."""
    scoreboard_games = 0
    if scoreboard_path is not None:
        resolved = scoreboard_path.expanduser()
        if resolved.is_file():
            try:
                board_data = json.loads(resolved.read_text(encoding="utf-8"))
                scoreboard_games = count_scoreboard_cell_games(board_data, column, difficulty_level)
            except (OSError, ValueError):
                scoreboard_games = 0

    ledger_counts = count_ledger_cell_games(ledger_path=ledger_path, runs_dir=runs_dir)
    ledger_games = ledger_counts.get((column, difficulty_level), 0)
    base = max(scoreboard_games, ledger_games)
    if initial_baseline is not None:
        effective = max(base, initial_baseline + session_completed)
    else:
        effective = base + session_completed
    return {
        "scoreboard_games": scoreboard_games,
        "ledger_games": ledger_games,
        "session_completed": session_completed,
        "effective_games": effective,
    }


def load_hotseat_plan(
    *,
    scoreboard_path: Path | None = None,
    plan_json_path: Path | None = None,
    games: int | None = None,
    budget_hours: float | None = None,
    column: str | None = None,
    min_cheat: int | None = None,
    max_cheat: int | None = None,
    unrated_only: bool = False,
    no_fast_turns: bool = False,
    max_scoreboard_age_s: float | None = None,
    scheduler_path: Path | None = None,
    subprocess_run: Callable[..., subprocess.CompletedProcess] = subprocess.run,
) -> dict[str, Any]:
    """Load a Hot Seat Lv 9/10 plan JSON via `scoreboard_scheduler.py --hotseat-batch --json`
    or from a precomputed `--plan-json` file."""
    if plan_json_path is not None:
        payload = json.loads(plan_json_path.expanduser().read_text(encoding="utf-8"))
    else:
        scheduler = scheduler_path or (HERE / "scoreboard_scheduler.py")
        board = scoreboard_path or sched.DEFAULT_SCOREBOARD
        argv = [
            sys.executable,
            str(scheduler),
            "--scoreboard",
            str(board.expanduser()),
            "--hotseat-batch",
            "--json",
        ]
        if games is not None:
            argv += ["--games", str(games)]
        if budget_hours is not None:
            argv += ["--budget-hours", str(budget_hours)]
        if column:
            argv += ["--column", column]
        if min_cheat is not None:
            argv += ["--min-cheat", str(min_cheat)]
        if max_cheat is not None:
            argv += ["--max-cheat", str(max_cheat)]
        if unrated_only:
            argv.append("--unrated-only")
        if no_fast_turns:
            argv.append("--no-fast-turns")
        if max_scoreboard_age_s is not None:
            argv += ["--max-scoreboard-age-s", str(max_scoreboard_age_s)]
        completed = subprocess_run(argv, capture_output=True, text=True, check=False)
        if completed.returncode != 0:
            detail = (completed.stderr or completed.stdout or "").strip()
            raise RuntimeError(
                f"scoreboard_scheduler --hotseat-batch failed (exit {completed.returncode})"
                + (f": {detail}" if detail else "")
            )
        payload = json.loads(completed.stdout)

    if not isinstance(payload, dict) or not isinstance(payload.get("schedule"), list):
        raise ValueError("hotseat batch plan must be a JSON object with a 'schedule' list")
    for idx, step in enumerate(payload["schedule"], 1):
        if not isinstance(step, dict):
            raise ValueError(f"plan step #{idx} is not a JSON object")
        for key in ("column", "difficulty_level", "command"):
            if key not in step:
                raise ValueError(f"plan step #{idx} missing required field {key!r}")
        if not isinstance(step["command"], list) or not all(isinstance(arg, str) for arg in step["command"]):
            raise ValueError(f"plan step #{idx} command must be a list of strings")
    return payload


@dataclasses.dataclass
class BatchRunnerConfig:
    scoreboard_path: Path | None = None
    ledger_path: Path | None = None
    runs_dir: Path | None = None
    target_games_per_cell: int = DEFAULT_TARGET_GAMES_PER_CELL
    max_games: int | None = None
    budget_hours: float | None = None
    dry_run: bool = False
    stop_file: Path | None = None
    coordinate_hold: bool = False
    hold_file: Path | None = None
    wait_civ6_minutes: float = self_play_hour.DEFAULT_WAIT_CIV6_MINUTES
    wait_poll_seconds: float = self_play_hour.DEFAULT_WAIT_POLL_SECONDS
    stop_on_error: bool = True
    respect_operator_halt: bool = True
    workdir: Path = REPO


def _default_executor(command: list[str], cwd: Path) -> subprocess.CompletedProcess:
    # Always invoke with the current Python interpreter when command starts with "python3".
    argv = [sys.executable, *command[1:]] if command and command[0] == "python3" else list(command)
    return subprocess.run(argv, cwd=str(cwd), capture_output=True, text=True, check=False)


def _check_operator_halt() -> str | None:
    try:
        from civ6_control import gamelock  # noqa: PLC0415
    except ImportError:
        return None
    return gamelock.operator_halt_description()


def run_batch(
    plan: dict[str, Any],
    config: BatchRunnerConfig,
    *,
    executor: Callable[[list[str], Path], Any] | None = None,
    inspect_cell: Callable[[str, int, int, int | None], dict[str, int]] | None = None,
    hold_acquire: Callable[..., dict[str, Any]] | None = None,
    hold_refresh: Callable[..., dict[str, Any] | None] | None = None,
    hold_release: Callable[..., bool] | None = None,
    wait_civ6: Callable[..., dict[str, Any]] | None = None,
    halt_check: Callable[[], str | None] | None = None,
    clock: Callable[[], float] = time.time,
) -> dict[str, Any]:
    """Execute (or dry-run) a planned Hot Seat Lv 9/10 batch sequentially."""
    if config.target_games_per_cell < 1:
        raise ValueError("target_games_per_cell must be >= 1")
    if config.max_games is not None and config.max_games < 1:
        raise ValueError("max_games must be >= 1")
    if config.budget_hours is not None and (not math.isfinite(config.budget_hours) or config.budget_hours <= 0.0):
        raise ValueError("budget_hours must be a positive finite number")

    run_cmd = executor or _default_executor
    probe_halt = halt_check or _check_operator_halt
    acquire_fn = hold_acquire or self_play_hour.acquire_hold
    refresh_fn = hold_refresh or self_play_hour.refresh_hold
    release_fn = hold_release or self_play_hour.release_hold
    wait_fn = wait_civ6 or self_play_hour.wait_for_civ6_idle

    def _inspect(column: str, level: int, session_done: int, baseline: int | None) -> dict[str, int]:
        if inspect_cell is not None:
            return inspect_cell(column, level, session_done, baseline)
        return inspect_cell_games(
            column,
            level,
            scoreboard_path=config.scoreboard_path,
            ledger_path=config.ledger_path,
            runs_dir=config.runs_dir,
            session_completed=session_done,
            initial_baseline=baseline,
        )

    schedule = list(plan.get("schedule") or [])
    t_start = clock()
    budget_seconds = config.budget_hours * 3600.0 if config.budget_hours is not None else None
    stop_path = config.stop_file.expanduser() if config.stop_file is not None else None

    hold_info: dict[str, Any] = {
        "requested": bool(config.coordinate_hold),
        "acquired": False,
        "released": False,
        "hold_file": str(self_play_hour.hold_path(config.hold_file)) if config.coordinate_hold else None,
        "civ6_waited_s": 0.0,
    }

    steps_out: list[dict[str, Any]] = []
    session_completed: dict[tuple[str, int], int] = {}
    initial_baselines: dict[tuple[str, int], int] = {}
    simulated_seconds = 0.0
    stopped_reason = "completed"
    games_started = 0
    executed_ok = 0
    dry_run_count = 0
    skipped_count = 0
    failed_count = 0

    def _stop_file_present() -> bool:
        return stop_path is not None and stop_path.exists()

    def _remaining_steps(from_index: int) -> int:
        return max(0, len(schedule) - from_index)

    # Pre-flight stop-file and operator-halt checks before acquiring any hold.
    if _stop_file_present():
        stopped_reason = f"stop_file_present:{stop_path}"
        return _build_report(
            plan=plan,
            config=config,
            t_start=t_start,
            t_end=clock(),
            stopped_reason=stopped_reason,
            hold_info=hold_info,
            steps_out=steps_out,
            executed_ok=0,
            dry_run_count=0,
            skipped_count=0,
            failed_count=0,
            remaining=len(schedule),
        )

    if not config.dry_run and config.respect_operator_halt:
        halt_msg = probe_halt()
        if halt_msg:
            stopped_reason = f"operator_halt:{halt_msg}"
            return _build_report(
                plan=plan,
                config=config,
                t_start=t_start,
                t_end=clock(),
                stopped_reason=stopped_reason,
                hold_info=hold_info,
                steps_out=steps_out,
                executed_ok=0,
                dry_run_count=0,
                skipped_count=0,
                failed_count=0,
                remaining=len(schedule),
            )

    hold_target = self_play_hour.hold_path(config.hold_file) if config.coordinate_hold else None
    try:
        if config.coordinate_hold and not config.dry_run:
            est_total_s = sum(float(step.get("est_minutes") or 18.0) * 60.0 for step in schedule)
            cap_s = min(est_total_s, budget_seconds) if budget_seconds is not None else est_total_s
            wait_s = max(0.0, float(config.wait_civ6_minutes) * 60.0)
            initial_ttl = max(DEFAULT_STEP_TTL_FLOOR_SECONDS, wait_s + cap_s + DEFAULT_HOLD_BUFFER_SECONDS)
            acquire_fn(
                hold_target,
                ttl_seconds=initial_ttl,
                minutes=round(cap_s / 60.0, 1),
                reason="hotseat Lv 9/10 rating batch",
            )
            hold_info["acquired"] = True
            waited = wait_fn(
                REPO,
                wait_civ6_seconds=wait_s,
                wait_governor_seconds=0.0,
                poll_seconds=config.wait_poll_seconds,
            )
            hold_info["civ6_waited_s"] = float((waited or {}).get("civ6_waited_s") or 0.0)

        for idx, step in enumerate(schedule):
            if _stop_file_present():
                stopped_reason = f"stop_file_present:{stop_path}"
                break

            if config.max_games is not None and games_started >= config.max_games:
                stopped_reason = "max_games_reached"
                break

            column = str(step["column"])
            level = int(step["difficulty_level"])
            cheat_level = int(step.get("cheat_level") or max(0, level - 4))
            est_minutes = float(step.get("est_minutes") or sched.COLUMN_SPECS.get(column, {}).get("est_minutes", 18.0))
            cell_key = (column, level)

            if cell_key not in initial_baselines:
                probe0 = _inspect(column, level, 0, None)
                initial_baselines[cell_key] = max(
                    int(probe0.get("scoreboard_games") or 0),
                    int(probe0.get("ledger_games") or 0),
                )

            counts = _inspect(
                column,
                level,
                session_completed.get(cell_key, 0),
                initial_baselines[cell_key],
            )
            observed = int(counts.get("effective_games") or 0)
            command = list(step["command"])
            base_record: dict[str, Any] = {
                "step": int(step.get("step") or (idx + 1)),
                "column": column,
                "target_id": str(step.get("target_id") or f"firaxis-lv{level}"),
                "target_name": str(step.get("target_name") or f"{sched.LEVEL_NOTES.get(level, f'Lv {level}')} Firaxis"),
                "difficulty_level": level,
                "cheat_level": cheat_level,
                "cheat_stars": str(step.get("cheat_stars") or sched.cheat_stars(cheat_level)),
                "recommended_agent": str(step.get("recommended_agent") or ""),
                "est_minutes": est_minutes,
                "fisher_info_per_hour": step.get("fisher_info_per_hour"),
                "observed_before": observed,
                "scoreboard_games": int(counts.get("scoreboard_games") or 0),
                "ledger_games": int(counts.get("ledger_games") or 0),
                "target_games": config.target_games_per_cell,
                "command": command,
                "shell_command": shlex.join(command),
            }

            if observed >= config.target_games_per_cell:
                skipped_count += 1
                steps_out.append({
                    **base_record,
                    "status": "skipped",
                    "reason": (
                        f"cell ({column}, Lv {level}) already has {observed} "
                        f">= target {config.target_games_per_cell} game(s)"
                    ),
                    "duration_s": 0.0,
                    "returncode": None,
                })
                continue

            step_est_s = est_minutes * 60.0
            elapsed_s = simulated_seconds if config.dry_run else max(0.0, clock() - t_start)
            if budget_seconds is not None and (elapsed_s + step_est_s > budget_seconds + 1e-6):
                stopped_reason = "budget_exhausted"
                break

            if config.dry_run:
                games_started += 1
                dry_run_count += 1
                simulated_seconds += step_est_s
                session_completed[cell_key] = session_completed.get(cell_key, 0) + 1
                steps_out.append({
                    **base_record,
                    "status": "dry_run",
                    "reason": "would run Hot Seat command",
                    "duration_s": 0.0,
                    "returncode": None,
                })
                continue

            if config.coordinate_hold and hold_info["acquired"]:
                step_ttl = max(DEFAULT_STEP_TTL_FLOOR_SECONDS, step_est_s * 3.0 + DEFAULT_HOLD_BUFFER_SECONDS)
                refresh_fn(hold_target, ttl_seconds=step_ttl)

            games_started += 1
            step_t0 = clock()
            started_utc = _utc(step_t0)
            completed = run_cmd(command, config.workdir)
            step_t1 = clock()
            duration_s = round(max(0.0, step_t1 - step_t0), 2)
            returncode = int(getattr(completed, "returncode", 1))
            stderr_text = str(getattr(completed, "stderr", "") or "").strip()
            stderr_tail = stderr_text.splitlines()[-1] if stderr_text else ""

            if returncode == 0:
                executed_ok += 1
                session_completed[cell_key] = session_completed.get(cell_key, 0) + 1
                steps_out.append({
                    **base_record,
                    "status": "executed",
                    "reason": "completed",
                    "started_utc": started_utc,
                    "finished_utc": _utc(step_t1),
                    "duration_s": duration_s,
                    "returncode": 0,
                })
            else:
                failed_count += 1
                steps_out.append({
                    **base_record,
                    "status": "failed",
                    "reason": f"command exited {returncode}" + (f": {stderr_tail}" if stderr_tail else ""),
                    "started_utc": started_utc,
                    "finished_utc": _utc(step_t1),
                    "duration_s": duration_s,
                    "returncode": returncode,
                })
                if config.stop_on_error:
                    stopped_reason = f"command_failed:step_{base_record['step']}:exit_{returncode}"
                    break
        else:
            stopped_reason = "completed"
    finally:
        if hold_info["acquired"]:
            hold_info["released"] = bool(release_fn(hold_target))

    processed = len(steps_out)
    return _build_report(
        plan=plan,
        config=config,
        t_start=t_start,
        t_end=clock(),
        stopped_reason=stopped_reason,
        hold_info=hold_info,
        steps_out=steps_out,
        executed_ok=executed_ok,
        dry_run_count=dry_run_count,
        skipped_count=skipped_count,
        failed_count=failed_count,
        remaining=_remaining_steps(processed),
    )


def _build_report(
    *,
    plan: dict[str, Any],
    config: BatchRunnerConfig,
    t_start: float,
    t_end: float,
    stopped_reason: str,
    hold_info: dict[str, Any],
    steps_out: list[dict[str, Any]],
    executed_ok: int,
    dry_run_count: int,
    skipped_count: int,
    failed_count: int,
    remaining: int,
) -> dict[str, Any]:
    planned_total = len(plan.get("schedule") or [])
    return {
        "schema": SCHEMA,
        "dry_run": bool(config.dry_run),
        "started_utc": _utc(t_start),
        "finished_utc": _utc(t_end),
        "elapsed_seconds": round(max(0.0, t_end - t_start), 2),
        "stopped_reason": stopped_reason,
        "target_games_per_cell": config.target_games_per_cell,
        "max_games": config.max_games,
        "budget_hours": config.budget_hours,
        "scoreboard_freshness": plan.get("scoreboard_freshness"),
        "hold": hold_info,
        "totals": {
            "planned": planned_total,
            "executed": executed_ok,
            "dry_run": dry_run_count,
            "skipped": skipped_count,
            "failed": failed_count,
            "remaining": remaining,
        },
        "steps": steps_out,
    }


def format_markdown(report: dict[str, Any]) -> str:
    """Render a clean Markdown progress summary for logs or PR/issue updates."""
    totals = report["totals"]
    mode = "dry-run" if report["dry_run"] else "live"
    lines = [
        f"## Hot Seat Lv 9 / Lv 10 Batch Summary ({mode})",
        "",
        f"- **Stopped reason:** `{report['stopped_reason']}`",
        f"- **Window:** `{report['started_utc']}` → `{report['finished_utc']}` ({report['elapsed_seconds']:.1f}s)",
        f"- **Target games/cell:** {report['target_games_per_cell']}"
        + (f" | **Max games:** {report['max_games']}" if report.get("max_games") is not None else "")
        + (f" | **Budget:** {report['budget_hours']}h" if report.get("budget_hours") is not None else ""),
        f"- **Totals:** planned={totals['planned']}, executed={totals['executed']}, "
        f"dry_run={totals['dry_run']}, skipped={totals['skipped']}, "
        f"failed={totals['failed']}, remaining={totals['remaining']}",
    ]
    hold = report.get("hold") or {}
    if hold.get("requested"):
        lines.append(
            f"- **Hold coordination:** acquired={hold.get('acquired')}, "
            f"released={hold.get('released')}, civ6_waited={hold.get('civ6_waited_s', 0.0):.1f}s"
        )
    lines.append("")
    if not report.get("steps"):
        lines.append("_No steps processed._")
        return "\n".join(lines)
    lines += [
        "| # | Column | Target | Cheat | Agent | Observed/Target | FI/hr (e-6) | Status | Note |",
        "|---:|---|---|---|---|---:|---:|---|---|",
    ]
    for step in report["steps"]:
        fi = step.get("fisher_info_per_hour")
        fi_cell = f"{fi * 1e6:.2f}" if isinstance(fi, (int, float)) else "-"
        lines.append(
            f"| {step['step']} | `{step['column']}` | {step['target_name']} | {step['cheat_stars']} | "
            f"`{step['recommended_agent']}` | {step['observed_before']}/{step['target_games']} | "
            f"{fi_cell} | `{step['status']}` | {step['reason']} |"
        )
    return "\n".join(lines)


def format_text(report: dict[str, Any]) -> str:
    """Concise terminal progress summary."""
    totals = report["totals"]
    mode = "DRY-RUN" if report["dry_run"] else "LIVE"
    lines = [
        f"Hot Seat Lv 9/10 Batch Runner [{mode}] — stopped_reason={report['stopped_reason']} "
        f"(planned={totals['planned']} executed={totals['executed']} dry_run={totals['dry_run']} "
        f"skipped={totals['skipped']} failed={totals['failed']} remaining={totals['remaining']})",
    ]
    for step in report.get("steps") or ():
        lines.append(
            f"  [{step['step']}] {step['status']:<8} {step['column']:<29} "
            f"Lv {step['difficulty_level']} {step['cheat_stars']:<6} "
            f"agent={step['recommended_agent']:<8} obs={step['observed_before']}/{step['target_games']} "
            f"— {step['reason']}"
        )
    return "\n".join(lines)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument(
        "--scoreboard",
        type=Path,
        default=sched.DEFAULT_SCOREBOARD,
        help="path to scoreboard JSON snapshot (default: ~/.civvis-scoreboard-live.json)",
    )
    parser.add_argument(
        "--plan-json",
        type=Path,
        default=None,
        help="optional pre-generated `scoreboard_scheduler.py --hotseat-batch --json` file",
    )
    parser.add_argument(
        "--ledger",
        type=Path,
        default=None,
        help="optional `hotseat_testing.jsonl` ledger file inspected before each cell",
    )
    parser.add_argument(
        "--runs-dir",
        type=Path,
        default=None,
        help="optional local Hot Seat runs directory containing `<tag>/summary.json` files",
    )
    parser.add_argument(
        "--target-games-per-cell",
        type=int,
        default=DEFAULT_TARGET_GAMES_PER_CELL,
        help=f"skip any cell that already has >= N games (default: {DEFAULT_TARGET_GAMES_PER_CELL})",
    )
    parser.add_argument(
        "--games",
        type=int,
        default=None,
        help="number of games to ask `scoreboard_scheduler.py --hotseat-batch` to plan",
    )
    parser.add_argument(
        "--max-games",
        type=int,
        default=None,
        help="maximum number of Hot Seat games to execute (or dry-run) in this invocation",
    )
    parser.add_argument(
        "--budget-hours",
        type=float,
        default=None,
        help="wall-clock budget ceiling in hours for planning and execution",
    )
    parser.add_argument("--column", default=None, help="restrict batch to one scoreboard column")
    parser.add_argument("--min-cheat", type=int, default=None, help="restrict to Firaxis cheat >= N (5=Lv 9, 6=Lv 10)")
    parser.add_argument("--max-cheat", type=int, default=None, help="restrict to Firaxis cheat <= N")
    parser.add_argument("--unrated-only", action="store_true", help="ask scheduler for currently 0-game cells only")
    parser.add_argument("--no-fast-turns", action="store_true", help="omit --fast-turns from Hot Seat commands")
    parser.add_argument(
        "--max-scoreboard-age-s",
        type=float,
        default=None,
        help="optional freshness cap forwarded to scoreboard_scheduler.py (seconds; 0 disables)",
    )
    parser.add_argument(
        "--dry-run",
        action="store_true",
        help="plan and evaluate skips/budget/stop-file without taking holds or launching Civilization VI",
    )
    parser.add_argument(
        "--stop-file",
        type=Path,
        default=None,
        help="graceful stop marker path checked before each cell",
    )
    parser.add_argument(
        "--coordinate-hold",
        action="store_true",
        help="acquire the between-game self-play/supervisor hold and wait for active Civ VI games to finish",
    )
    parser.add_argument(
        "--hold-file",
        type=Path,
        default=None,
        help="override hold file path (default: $CIVVIS_SELF_PLAY_RESERVED_FILE or ~/.civvis-self-play-reserved.json)",
    )
    parser.add_argument(
        "--wait-civ6-minutes",
        type=float,
        default=self_play_hour.DEFAULT_WAIT_CIV6_MINUTES,
        help="maximum minutes to wait for an in-flight Civ VI game before refusing to interrupt it",
    )
    parser.add_argument(
        "--wait-poll-seconds",
        type=float,
        default=self_play_hour.DEFAULT_WAIT_POLL_SECONDS,
        help="poll interval (seconds) while waiting for Civ VI to exit",
    )
    parser.add_argument(
        "--continue-on-error",
        action="store_true",
        help="continue to remaining cells after a failed Hot Seat invocation instead of stopping immediately",
    )
    parser.add_argument(
        "--ignore-operator-halt",
        action="store_true",
        help="skip checking gamelock operator halt marker",
    )
    fmt = parser.add_mutually_exclusive_group()
    fmt.add_argument("--json", action="store_true", help="emit JSON progress summary")
    fmt.add_argument("--markdown", action="store_true", help="emit Markdown progress summary")
    parser.add_argument(
        "--summary-out",
        type=Path,
        default=None,
        help="optionally write the JSON progress summary atomically to PATH",
    )
    args = parser.parse_args(argv)

    if args.target_games_per_cell < 1:
        parser.error("--target-games-per-cell must be >= 1")
    if args.games is not None and args.games < 1:
        parser.error("--games must be >= 1")
    if args.max_games is not None and args.max_games < 1:
        parser.error("--max-games must be >= 1")
    if args.budget_hours is not None and (not math.isfinite(args.budget_hours) or args.budget_hours <= 0.0):
        parser.error("--budget-hours must be a positive number")

    try:
        plan = load_hotseat_plan(
            scoreboard_path=args.scoreboard,
            plan_json_path=args.plan_json,
            games=args.games,
            budget_hours=args.budget_hours,
            column=args.column,
            min_cheat=args.min_cheat,
            max_cheat=args.max_cheat,
            unrated_only=args.unrated_only,
            no_fast_turns=args.no_fast_turns,
            max_scoreboard_age_s=args.max_scoreboard_age_s,
        )
        config = BatchRunnerConfig(
            scoreboard_path=args.scoreboard,
            ledger_path=args.ledger,
            runs_dir=args.runs_dir,
            target_games_per_cell=args.target_games_per_cell,
            max_games=args.max_games,
            budget_hours=args.budget_hours,
            dry_run=args.dry_run,
            stop_file=args.stop_file,
            coordinate_hold=args.coordinate_hold,
            hold_file=args.hold_file,
            wait_civ6_minutes=args.wait_civ6_minutes,
            wait_poll_seconds=args.wait_poll_seconds,
            stop_on_error=not args.continue_on_error,
            respect_operator_halt=not args.ignore_operator_halt,
        )
        report = run_batch(plan, config)
    except (OSError, ValueError, RuntimeError, TimeoutError) as error:
        print(f"hotseat_batch_runner: {error}", file=sys.stderr)
        return 2

    if args.summary_out is not None:
        _atomic_write_text(args.summary_out, json.dumps(report, indent=2, sort_keys=True) + "\n")

    if args.json:
        print(json.dumps(report, indent=2, sort_keys=True))
    elif args.markdown:
        print(format_markdown(report))
    else:
        print(format_text(report))

    if report["totals"]["failed"] > 0 or report["stopped_reason"].startswith("operator_halt:"):
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

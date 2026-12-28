"""Check a set of trusted workshop_trial.py reports for one Single Player build.

    python3 tools/workshop_coverage.py STAGE/content target/release/civvis_orders trials/*.json

Use default turns for qualification. Include at least one fresh, full
ranked draw and one experimental draw that each replan during a turn.
Use --require-modes to include each game mode and their combination.
Keep the original reports from the lab. Aggregate counts cannot establish
authenticity or certify outcomes in Civ VI.
"""
from __future__ import annotations

import argparse
import json
from pathlib import Path
import re
from typing import Iterable

import workshop_game
import workshop_trial as trial
from civ6_control import rivals, solo
from civ6_control.rivals.verify import START_ERAS
from workshop_live_replay import expected_plans


def counts(*values: int) -> bool:
    """JSON booleans also compare equal to zero and one in Python."""
    return all(type(v) is int and v >= 0 for v in values)


def check_run(run: dict, module: str, traced: bool) -> set[str]:
    """Validate the parts counted below. The trial itself compared each request and response."""
    first, last, seats = run["first"], run["last"], run["seats"]
    board = run["board"]
    trial.board_rules(board, run["size"])
    if (run["module"] != module or run["ruleset"] not in trial.RULESETS
            or board.get("quick_turns") is not False
            or seats != trial.seats(run["size"], run["lineup"]) or first < board["origin"]
            or board["start_era"] not in START_ERAS or not board["map"]
            or (board["origin"] == 1) != (board["start_era"] == "ERA_ANCIENT")
            or not isinstance(board["walled"], bool) or not isinstance(run["live_rules"], bool)
            or not set(run["modes"]).issubset(trial.MODES)):
        raise ValueError("different planner, seats or setup")
    if (not counts(first, last, board["origin"], run["turns"], run["decisions"], run["replans"],
                   run["seen"], run["reported_applied"], run["refused"], run["queued"], run["queue_applied"],
                   run["queue_refused"], run["queue_released"])
            or first < 1 or last < first or run["turns"] != (last - first + 1) * len(seats)
            or run["decisions"] != run["turns"] + run["replans"]
            or not 0 < run["reported_applied"] <= run["seen"] - run["refused"]
            or run["queued"] < run["seen"] - run["reported_applied"] - run["refused"]
            or run["queued"] != run["queue_applied"] + run["queue_refused"] + run["queue_released"]):
        raise ValueError("incomplete game receipts")
    if traced != ("replay" in run):
        raise ValueError("missing or unexpected native comparison")
    if not traced:
        return set()
    replay = run["replay"]
    dispatch = replay["dispatch"]
    plans = set(expected_plans(run.get("draw"), run).values())
    if (not counts(replay["strategies"], replay["frames"], replay["replans"], replay["rows"],
                   dispatch["frames"], dispatch["rows"], dispatch["government_held"], *replay["by_kind"].values())
            or replay["instrumented_lab_copy"] is not True or replay["strategies"] != len(plans)
            or not dispatch["frames"] == replay["frames"] == run["decisions"]
            or replay["replans"] != run["replans"] or dispatch["rows"] <= 0
            or dispatch["rows"] + dispatch["government_held"] != replay["rows"]
            or replay["rows"] != sum(replay["by_kind"].values())
            or not re.fullmatch("[a-f0-9]{64}", dispatch["sha256"])
            or not re.fullmatch("[a-f0-9]{64}", replay["replies_sha256"])):
        raise ValueError("incomplete native or dispatcher comparison")
    return plans


def coverage(reports: Iterable[dict], tested: dict, module: str, *, modes: bool = False) -> dict:
    """Count each fresh game once. A repeated observation after loading is a separate comparison."""
    ranked = set(rivals.site_ranks())
    lanes = solo.planner_lanes()
    missing = {"workshop:" + name for name in lanes} | set(lanes.values())
    required = {"ranked draw", "experimental draw", "ranked replan", "experimental replan",
                "native reload", "unmodified game",
                "wrapped map", "map with edges", "ancient start", "later start", *trial.RULESETS}
    optional = {frozenset([mode]) for mode in trial.MODES} | {frozenset(trial.MODES)}
    untraced = {"package_sha256": tested["package_sha256"]}
    games = reloads = decisions = replans = delivered = 0
    seen = set()
    for game in reports:
        traced = "replay" in game
        if game["tested"] != (tested if traced else untraced):
            raise ValueError("trial used another Workshop package or native worker")
        if game["first"] != game["board"]["origin"] or game["last"] <= game["first"]:
            raise ValueError("expected at least two rounds from a fresh game")
        key = json.dumps(game, sort_keys=True)
        if key in seen:
            raise ValueError("duplicate trial")
        seen.add(key)
        games += 1
        plans = check_run(game, module, traced)
        runs = [game]
        if "resume" in game:
            resume = game["resume"]
            fields = ("tested", "seats", "board", "lineup", "ruleset", "size", "modes", "draw", "live_rules", "last")
            if resume["first"] != game["last"] - 1 or any(resume.get(k) != game.get(k) for k in fields):
                raise ValueError("different setup or turns on reload")
            check_run(resume, module, traced)
            runs.append(resume)
            reloads += 1
        if not traced:
            required.discard("unmodified game")
            continue
        decisions += sum(run["decisions"] for run in runs)
        replans += sum(run["replans"] for run in runs)
        delivered += sum(run["replay"]["dispatch"]["rows"] for run in runs)
        if "resume" in game:
            required.discard("native reload")
        required.discard(game["ruleset"])
        board = game["board"]
        required.discard("map with edges" if board["walled"] else "wrapped map")
        required.discard("ancient start" if board["start_era"] == "ERA_ANCIENT" else "later start")
        if game["ruleset"] == "RULESET_EXPANSION_2":
            optional.discard(frozenset(game["modes"]))
            missing.difference_update(plans)
            if game["lineup"] == "site" and len(game["seats"]) >= len(ranked):
                group = "experimental" if game["live_rules"] else "ranked"
                required.discard(group + " draw")
                # A quiet game can still contribute. A suite of opening-only
                # decisions cannot establish that the live replan loop ran.
                if game["replans"]:
                    required.discard(group + " replan")
    untested = sorted("+".join(sorted(combo)) for combo in optional)
    return dict(**tested, module=module, games=games, reloads=reloads, decisions_compared=decisions,
                replans_compared=replans, rows_dispatched=delivered,
                missing=sorted(required | missing), missing_modes=untested,
                complete=not required and not missing and not (modes and optional))


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("content", type=Path)
    parser.add_argument("native", type=Path)
    parser.add_argument("reports", nargs="+", type=Path)
    parser.add_argument("--require-modes", action="store_true", help="require each optional mode and all together")
    args = parser.parse_args()
    try:
        tested = trial.tested_files(args.content, args.native)
        loader = (args.content / "CivvisPlanner.lua").read_text(encoding="utf-8")
        module, = workshop_game.IMAGE.findall(loader)
        reports = [json.loads(path.read_bytes()) for path in args.reports]
        result = coverage(reports, tested, module, modes=args.require_modes)
    except (KeyError, TypeError, ValueError, OSError) as exc:
        parser.error(f"invalid trial inputs ({exc})")
    print(json.dumps(result, indent=2))
    return 0 if result["complete"] else 1


if __name__ == "__main__":
    raise SystemExit(main())

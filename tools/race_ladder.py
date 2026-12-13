#!/usr/bin/env python3
"""Test assigned Science and Culture against five calibrated rivals at levels 4–8.

    python3 tools/race_ladder.py --out /tmp/races --start-seed 1234 --games 16 --jobs 4
    python3 tools/race_ladder.py --read /tmp/races

The control resolves the repository live list plus each lane's additions.
The recommended trial uses deployment defaults for Science and those
defaults plus the focused Culture list. Use --trial deployment or --trial
focused to compare the same approach on both assignments.
Each cell retains its ordinary science_race log for independent comparison.
These simulations never enter the live ledger or the roster rating history.
"""
from __future__ import annotations

import argparse
import json
import os
from pathlib import Path
import subprocess
import sys

import lane_force
import victory_gene_recovery as recovery

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "beta"))
import elo_page  # noqa: E402

LEVELS = ("prince", "king", "emperor", "immortal", "deity")
LANES = ("science", "culture")
VICTORIES = "science,culture,domination,score"
RECOMMENDED = {"science": "deployment", "culture": "focused"}


def settings(lane: str, profile: str) -> list[str]:
    deploy = ROOT / "deploy"
    if profile == "recommended":
        profile = RECOMMENDED[lane]
    if profile == "deployment":
        return []
    if profile == "focused":
        return lane_force.parse((deploy / "race" / f"{lane}.txt").read_text())
    if profile != "live":
        raise ValueError(f"unknown profile {profile}")
    shared = lane_force.parse((deploy / "live-force-on.txt").read_text())
    extra, _ = lane_force.additions(lane_force.read(lane), shared)
    return shared + extra


def play(out: Path, profile: str, start: int, games: int, jobs: int) -> None:
    if games < 1 or jobs < 1 or start < 0:
        raise ValueError("need positive games and jobs and a nonnegative seed")
    out.mkdir(parents=True, exist_ok=False)
    out = out.resolve()
    build = subprocess.check_output(
        ["cargo", "build", "--locked", "--profile", "ci", "--features", "developer-tools",
         "--bin", "science_race", "--message-format=json-render-diagnostics"], cwd=ROOT)
    binary, = [event["executable"] for event in map(json.loads, build.splitlines())
               if event.get("executable") and event["target"]["name"] == "science_race"]
    revision = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    env = dict(os.environ, CIVVIS_COMMIT=revision)
    plan = dict(start=start, games=games, commit=revision, trial=profile)
    (out / "plan.json").write_text(json.dumps(plan, indent=2) + "\n")
    for lane in LANES:
        for arm, name in (("base", "live"), ("trial", profile)):
            tags = settings(lane, name)
            path = out / f"{arm}-{lane}.txt"
            path.write_text(",".join(tags) + "\n")
            label = RECOMMENDED[lane] if name == "recommended" else name
            cmd = [binary, "--strict-arm", "--label", label, "--victory", lane]
            if tags:
                cmd.extend(["--with", path])
            manifest = json.loads(subprocess.check_output([*cmd, "--arm"], env=env))
            path.with_suffix(".json").write_text(json.dumps(manifest, indent=2) + "\n")
            for level in LEVELS:
                dest = out / f"{arm}-{lane}-{level}.jsonl"
                subprocess.run([*cmd, "--field", "calibrated", "--difficulty", level,
                                "--victories", VICTORIES, "--stop-at-first-victory",
                                "--start-seed", str(start), "--games", str(games),
                                "--jobs", str(jobs), "--out", dest],
                               env=env, check=True, stdout=sys.stderr)


def report(directory: Path) -> dict:
    """Fit all matched tables together. Five rivals share each level's rating."""
    tables, cells = [], {}
    plan = json.loads((directory / "plan.json").read_text())
    seeds = set(range(plan["start"], plan["start"] + plan["games"]))
    field = None
    for lane in LANES:
        hashes = {arm: json.loads((directory / f"{arm}-{lane}.json").read_text())["hash"]
                  for arm in ("base", "trial")}
        cells[lane] = {}
        for level in LEVELS:
            pair = {}
            for arm in ("base", "trial"):
                rows = recovery.read(directory / f"{arm}-{lane}-{level}.jsonl")
                pair[arm] = rows
                first = next(iter(rows.values()))
                if field is None:
                    field = first["field"]
                actual = first["arm"]
                if (rows.keys() != seeds or first["commit"] != plan["commit"] or first["field"] != field
                        or field["name"] != "calibrated" or first["difficulty"] != level
                        or first["barbarians"] != level or first["seat"] != 0
                        or first["shape"] != "6p Continents 74x46 cs9 online 250"
                        or first["victories"] != VICTORIES or first["play_on"]
                        or actual["victory"] != lane
                        or hashes[arm] != actual["hash"]):
                    raise ValueError(f"mismatched ladder settings or seeds in {arm} {lane} {level}")
                for row in rows.values():
                    if len(row["civs"]) != 6:
                        raise ValueError("the ladder requires six seats")
                    player, rivals = (arm, lane), ("level", level)
                    tables.append(([(player, 1), (rivals, 5)], player if row["won"] else rivals))
            # Reject partial games, changed civilizations, unresolved or
            # identical arms and contradictions in the first-victory record.
            cmp = recovery.compare(pair["base"], pair["trial"])
            cells[lane][level] = dict(games=cmp["n"], hashes=hashes,
                                      outcomes=cmp["outcomes"])
    ratings, _ = elo_page.fit_tables(tables, ("level", "prince"))
    return dict(plan=plan, field=field, victories=VICTORIES,
                seeds=sorted(seeds), cells=cells,
                simulated_elo={f"{kind}-{name}": round(value, 1)
                               for (kind, name), (value, _) in ratings.items()})


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    action = parser.add_mutually_exclusive_group(required=True)
    action.add_argument("--out", type=Path, help="new directory for the matched games")
    action.add_argument("--read", type=Path, help="rate an existing directory")
    parser.add_argument("--trial", choices=("recommended", "deployment", "focused"),
                        default="recommended")
    parser.add_argument("--start-seed", type=int, default=613585001)
    parser.add_argument("--games", type=int, default=16, help="games per level, arm and target")
    parser.add_argument("--jobs", type=int, default=1)
    args = parser.parse_args()
    try:
        if args.out:
            play(args.out, args.trial, args.start_seed, args.games, args.jobs)
        print(json.dumps(report(args.out or args.read), indent=2, allow_nan=False))
    except (OSError, ValueError, KeyError, TypeError, IndexError, subprocess.CalledProcessError) as exc:
        parser.error(str(exc))


if __name__ == "__main__":
    main()

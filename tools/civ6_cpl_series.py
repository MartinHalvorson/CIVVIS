#!/usr/bin/env python3
"""Predeclare RHAI pairs, play one reserved start, or reconcile offline fleet archives."""

from __future__ import annotations

import argparse
from collections import Counter
import hashlib
import json
from pathlib import Path
import re
import subprocess
import sys

import civ6_cpl_match as match

FORMAT = "private-premier-rhai-series-1"
HERE = Path(__file__).resolve().parent
ROOT = match.lab.LAB / "out" / "cpl"


def require(ok, message):
    if not ok:
        raise ValueError(message)


def encoded(value):
    return json.dumps(value, sort_keys=True, separators=(",", ":"), allow_nan=False).encode()


def fingerprint(value):
    return hashlib.sha256(encoded(value)).hexdigest()


def read(file):
    return json.loads(file.read_text(encoding="utf-8"))


def write(file, obj):
    with file.open("x", encoding="utf-8") as stream:
        json.dump(obj, stream, sort_keys=True, indent=2, allow_nan=False)
        stream.write("\n")


def local():
    """Compare content, independent of local paths and unrelated commits."""
    rival = match.rival_mods.REGISTRY[match.RHAI]
    content = match.cpl.checked(match.cpl.cache())
    scripts = [HERE / "civ6_cpl_match.py", HERE / "civ6_lab.py", match.cpl_draft.CATALOG]
    scripts.extend(p for p in (HERE / "civ6_control").glob("cpl*")
                   if p.suffix in {".lua", ".py"} and not p.name.endswith("_test.lua"))
    code = {p.name: hashlib.sha256(p.read_bytes()).hexdigest() for p in scripts}
    return dict(**content, build=match.rivals.build_id(match.rivals.own_ai()), scripts=fingerprint(code),
                rhai_balance=match.cpl_rhai.receipt(),
                rhai=dict(id=rival.mod_id, digest=rival.digest, release=rival.release))


def plan(name, count, shards, history, immediate, lock, *, domestic=False):
    """Commit the next round's maps, bans, leaders and settings together."""
    require(isinstance(name, str) and re.fullmatch(r"[a-zA-Z0-9][a-zA-Z0-9_-]{0,39}", name),
            "invalid series name")
    require(type(count) is int and 1 <= count <= 999, "expected 1 to 999 pairs")
    require(type(shards) is int and 1 <= shards <= count, "invalid number of shares")
    require(type(immediate) is bool, "invalid gold policy")
    require(type(domestic) is bool, "invalid Amani policy")
    exclusions = match.cpl_draft.rotation(history)
    fixtures = []
    seeds = set()
    for index in range(count):
        start = f"{name}-{index + 1:03d}"
        draft = match.cpl_draft.generate(start, exclusions)
        request = match.setup(start, draft["map"], lock["presets"]["premier"], draft)
        request.update(CaptureGrid=True, ImmediateGold=immediate)
        if "rhai_balance" in lock:
            require(lock["rhai_balance"] == match.cpl_rhai.receipt(), "unknown Premier RHAI balance")
            request["RhaiBalance"] = match.cpl_rhai.PROFILE
        if domestic:
            request["DomesticAmani"] = True
        require(request["MapSeed"] not in seeds, "repeated map seed")
        seeds.add(request["MapSeed"])
        fixtures.append(dict(index=index + 1, share=index % shards + 1, name=start,
                             draft=draft, seed=request["MapSeed"], request=fingerprint(request)))
    # Ordinary rounds retain the original plan format and fingerprints.
    series = dict(format=FORMAT, name=name, count=count, shards=shards, history=history,
                  immediate_gold=immediate, lock=lock, fixtures=fixtures)
    if domestic:
        series["domestic_amani"] = True
    return series


def save(folder, series):
    folder.mkdir(mode=0o700, parents=True, exist_ok=False)
    for job in series["fixtures"]:
        write(folder / (job["name"] + ".json"), job["draft"])
    write(folder / "series.json", series)
    return fingerprint(series)


def load(folder, expected):
    series = read(folder / "series.json")
    require(fingerprint(series) == expected, "wrong series fingerprint")
    rebuilt = plan(series["name"], series["count"], series["shards"], series["history"],
                   series["immediate_gold"], series["lock"], domestic=series.get("domestic_amani", False))
    require(encoded(rebuilt) == encoded(series), "unreproducible series")
    for job in series["fixtures"]:
        require(encoded(read(folder / (job["name"] + ".json"))) == encoded(job["draft"]),
                f"changed draft for {job['name']}")
    return series


def play(folder, series, index, home):
    require(1 <= index <= series["count"] and home > 0, "invalid fixture or lab home")
    job = series["fixtures"][index - 1]
    require(not (ROOT / job["name"]).exists(), "existing fixture, retain the original evidence")
    require(encoded(local()) == encoded(series["lock"]), "different controller, host scripts, RHAI or league mods")
    command = [sys.executable, str(HERE / "civ6_cpl_match.py"), job["name"],
               "--home", str(home), "--draft", str(folder / (job["name"] + ".json")), "--pair"]
    if series["immediate_gold"]:
        command.append("--immediate-gold")
    if series.get("domestic_amani"):
        command.append("--domestic-amani")
    return subprocess.run(command, check=False).returncode


def arm(path, series, job, control):
    """Recompute checks from the game logs, grid and every turn save."""
    game = read(path / "match.json")
    lock = series["lock"]
    source = read(path / "inputs.json")
    require(encoded(source) == encoded(game["inputs"]), "different input receipts")
    for key in ("rhai", "mods", "presets"):
        require(encoded(source[key]) == encoded(lock[key]), f"different {key}")
    require(source["practice_vote_policy"] == "all_no" and source["host"], "unknown host or vote policy")
    require(encoded(source["draft"]) == encoded(job["draft"]), "unexpected draft")
    database = source["database"]
    require(database.get("rhai_balance") == lock.get("rhai_balance"), "different Premier RHAI rules")
    require(database["stock_disabled"] is True and database["rhai_disabled"] > 0
            and database["base_ai"] == match.RHAI and database["victories"]["profile"] == "bbg_default"
            and database["gold_policy"] == ("immediate" if series["immediate_gold"] else "monitored"),
            "unverified base game, victory rules, gold or handicap policy")
    domestic = series.get("domestic_amani", False)
    require(database.get("amani_policy") == ("domestic" if domestic else None),
            "Amani policy differs from the plan")
    require(fingerprint(game["requested"]) == job["request"], "settings or seed differ from plan")
    rebuilt = match.audit(path, game["requested"], control, lock["build"], game["ending"], 250)
    for key, value in rebuilt.items():
        require(key in game and encoded(game[key]) == encoded(value), f"changed {key}")
    require(not rebuilt["errors"] and not rebuilt["technical_review"] and rebuilt["outcome"],
            "incomplete game or start under review")
    victory = rebuilt["outcome"]["turn"]
    require(rebuilt["ending"] == f"won on turn {victory}" and rebuilt["last_turn"] in (victory - 1, victory),
            "victory and turn records disagree")
    turns = [row["turn"] for row in read(path / "turns/index.json")]
    # An end-of-turn win can flush a save for the next boundary. It
    # was observed twice on turn 186. A boundary save never counts as
    # another played turn or replaces any earlier save.
    last = rebuilt["last_turn"]
    require(turns and all(type(turn) is int for turn in turns)
            and turns[0] in (0, 1) and last - 1 <= turns[-1] <= last + 1
            and turns == list(range(turns[0], turns[-1] + 1))
            and game["turn_saves"] == dict(saved=len(turns), first=turns[0], last=turns[-1], missing=[]),
            "unexpected autosave receipt")
    match.cpl_board.archive(path, game, verify=True)
    # The full audit independently reopens the save index and all turn files.
    current = match.cpl_conduct.Review(path).run()
    require(encoded(current) == encoded(game["conduct"]), "conduct or turn evidence changed")
    return game


def inspect_pair(folder, series, job):
    first = arm(folder / "civvis", series, job, False)
    other = arm(folder / "control", series, job, True)
    pair = match.paired_report(first, other)
    require(encoded(pair) == encoded(read(folder / "pair.json")), "pair differs from both games")
    require(not pair["errors"], "different starts, settings or inputs")
    source = first["inputs"]
    comparison = fingerprint({k: val for k, val in source.items() if k != "draft"})
    summary = dict(host=source["host"], opening=first["opening"]["sha256"],
                   active_together=first["opposing_teams_active_together"], conditions=comparison)
    if pair["conduct_review"]:
        flags = {g["side"]: g["conduct"]["review"] + g["conduct"]["incomplete"] for g in (first, other)}
        return dict(**summary, status="review", flags=flags)
    require(pair["outcomes"], "missing result")
    return dict(**summary, status="verified", outcomes=pair["outcomes"])


def review(series, roots):
    results = []
    seen = set()
    for job in series["fixtures"]:
        identity = {key: job[key] for key in ("index", "name", "share", "seed")}
        identity["map"] = job["draft"]["map"]
        copies = [root / job["name"] for root in roots if (root / job["name"]).exists()]
        if not copies:
            result = dict(status="missing")
        elif len(copies) > 1:
            result = dict(status="duplicate")
        else:
            try:
                result = inspect_pair(copies[0] / identity["map"], series, job)
            except (OSError, TypeError, ValueError, KeyError, IndexError, AttributeError) as exc:
                reason = "missing archive file" if isinstance(exc, OSError) else str(exc)
                result = dict(status="unverified", reason=reason)
        if "conditions" in result:
            seen.add((result["conditions"], result["active_together"]))
        results.append(dict(**identity, **result))
    counts = dict(Counter(row["status"] for row in results))
    complete = len(seen) == 1 and counts == {"verified": series["count"]}
    return dict(series=fingerprint(series), counts=counts, complete=complete,
                amani_policy="domestic" if series.get("domestic_amani") else "standard",
                gold_policy="immediate" if series["immediate_gold"] else "monitored",
                mixed_conditions=len(seen) > 1, fixtures=results)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="mode", required=True)
    create = commands.add_parser("plan")
    create.add_argument("directory", type=Path)
    create.add_argument("--name", required=True)
    create.add_argument("--pairs", type=int, required=True)
    create.add_argument("--shares", type=int, default=1)
    create.add_argument("--history", type=Path, help="completed private rounds for diversity bans")
    create.add_argument("--immediate-gold", action="store_true")
    create.add_argument("--domestic-amani", action="store_true",
                        help="stricter practice only, restrict Amani to domestic cities for both teams")
    run = commands.add_parser("play", help="one complete pair in a disposable lab home")
    run.add_argument("--index", type=int, required=True)
    run.add_argument("--home", type=int, required=True)
    inspect = commands.add_parser("review")
    inspect.add_argument("--root", type=Path, action="append", help="one private archive root per returning host")
    for command in (run, inspect):
        command.add_argument("directory", type=Path)
        command.add_argument("--expect", required=True, help="fingerprint recorded before play")
    args = parser.parse_args()
    try:
        if args.mode == "plan":
            series = plan(args.name, args.pairs, args.shares, read(args.history) if args.history else [],
                          args.immediate_gold, local(), domestic=args.domestic_amani)
            print(save(args.directory, series))
            return 0
        series = load(args.directory, args.expect)
        if args.mode == "play":
            return play(args.directory, series, args.index, args.home)
        report = review(series, args.root or [ROOT])
        print(json.dumps(report, indent=2, sort_keys=True))
        return int(not report["complete"])
    except (OSError, ValueError, KeyError, TypeError, AttributeError, IndexError) as exc:
        parser.error(str(exc))


if __name__ == "__main__":
    sys.exit(main())

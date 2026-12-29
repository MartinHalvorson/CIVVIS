#!/usr/bin/env python3
"""Did a change to AI fix win more of the same Civilization VI games?

    python3 tools/civ6_lab_wins.py before after --starts w1,w2,w3,w4

Give the same seats to the two builds on a map, in separate games from turn
one beside the original AI. The lab's --games both comparison exchanges seats
instead, and belongs in civ6_lab_read.py. Only an actual victory counts here.
"""

from __future__ import annotations

import argparse
import json
import math
import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import civ6_ai_fix_bench as bench  # noqa: E402
from civ6_control.rivals import TRIAL_ID  # noqa: E402
from civ6_lab_read import LAB  # noqa: E402


def build_id(lab: Path, arm: str) -> str:
    """The decision scripts identify themselves in autoplay. The .build file
    identifies the whole Workshop item, including the optional companion."""
    with (lab / "arms" / arm / "CivvisTrialRivals.lua").open(encoding="utf-8") as source:
        match = re.fullmatch(r'local build = "([0-9a-f]{12})"', source.readline().strip())
    if not match:
        raise ValueError(f"no AI fix stamp for {arm}")
    return match[1]


def read(folder: Path, expected: str) -> tuple[dict, dict]:
    """The settings and starting table, then the result. Never infer a win
    from the last turn, the first place in score or the name of a folder."""
    note = json.loads((folder / "lab.json").read_text(encoding="utf-8"))
    if note["arm"] != folder.name or not note["start"] or note["save"] or note["rest"]:
        raise ValueError("expected this arm beside Firaxis from turn one")
    if not re.fullmatch(r"(?:won on )?turn [0-9]+", note["ending"]):
        raise ValueError(note["ending"])
    info: dict[str, dict] = {}
    turns, runs = {}, set()
    with (folder / "events.jsonl").open(encoding="utf-8") as source:
        for line in source:
            event = json.loads(line)
            kind = event["kind"]
            if kind in ("seat", "autoplay", "victory"):
                runs.add(event["run"])
                if kind in info:
                    raise ValueError(f"duplicate {kind}")
                info[kind] = event
            elif kind == "turn" and event.get("self_play") is True:
                runs.add(event["run"])
                turn = event["turn"]
                if turn in turns:
                    raise ValueError(f"duplicate turn {turn}")
                turns[turn] = {m["player"]: m for m in event["majors"]}
    if "victory" not in info:
        raise ValueError("no victory")
    seat, start, end = info["seat"], info["autoplay"], info["victory"]
    if len(runs) != 1 or not seat["run"]:
        raise ValueError("mixed logs")
    if seat["local_player"] != 0 or seat["players"] != 6 or seat["rival_mods"] != [TRIAL_ID]:
        raise ValueError("expected the trial alone on a six-player map")
    if start["seat"] != 0 or start["started"] is not True or start["turn"] != 1 or start.get("ai_fix_rest"):
        raise ValueError("expected autoplay from turn one beside Firaxis")
    if start["ai_fix_trial"] is not True or start["ai_fix_build"] != expected:
        raise ValueError(f"expected trial {expected}, saw {start.get('ai_fix_build')}")
    if start["ai_fix_seats"] != note["seats"]:
        raise ValueError("assigned seats differ from the job")
    seats = tuple(int(i) for i in note["seats"].split(","))
    game = dict(seats=seats, turns=turns, build=expected, ended=True, rest=())
    problem = bench.comparison_problem(game) or bench.fault(game)
    if problem:
        raise ValueError(problem)
    for asked, got in (("MapSeed", "map_seed"), ("GameSeed", "game_seed"), ("Difficulty", "difficulty")):
        if note["setup"][asked] != seat[got]:
            raise ValueError(f"{got} differs from the job")
    roster = sorted((m["player"], m["leader"], m["civ"], m["team"]) for m in start["majors"])
    if ([m[0] for m in roster] != [0, *bench.COMPUTER_SEATS] or len({m[3] for m in roster}) != len(roster)
            or any(not leader or not civ or team < 0 for _, leader, civ, team in roster)):
        raise ValueError("expected six independent players")
    winner = next((p for p, _, _, team in roster if team == end["team"]), None)
    if winner is None or not end["victory_type"]:
        raise ValueError("unknown victory or winner")
    match = {key: seat[key] for key in ("difficulty", "map_seed", "game_seed", "map", "size", "ruleset",
                                         "speed", "max_turns", "modes", "victories")}
    if any(value is None for value in match.values()) or not start["ai_fix_lineup"]:
        raise ValueError("unknown settings")
    match.update(start=note["start"], roster=roster, seats=seats, lineup=start["ai_fix_lineup"])
    # A failed order is evidence about this build. Keep the game and report it.
    faults = sorted({m["fix_fault"] for row in turns.values() for m in row.values() if m.get("fix_fault")})
    return match, dict(winner=winner, won=winner in seats, victory=end["victory_type"], turn=end["turn"], faults=faults)


def sign_test(gains: int, losses: int) -> float:
    """Exact two-sided paired sign test on the maps where the result changed."""
    changed = gains + losses
    tail = sum(math.comb(changed, i) for i in range(min(gains, losses) + 1))
    return min(1.0, 2 * tail / (1 << changed))


def tally(pairs: list[dict]) -> dict:
    gains = sum(p["arm"]["won"] and not p["base"]["won"] for p in pairs)
    losses = sum(p["base"]["won"] and not p["arm"]["won"] for p in pairs)
    totals = dict(maps=len(pairs), gains=gains, losses=losses, p=sign_test(gains, losses))
    for side in ("base", "arm"):
        totals[side] = dict(wins=sum(p[side]["won"] for p in pairs),
                            slot_zero=sum(p[side]["winner"] == 0 for p in pairs),
                            faults=sum(bool(p[side]["faults"]) for p in pairs))
    return totals


def report(lab: Path, base: str, arm: str, starts: list[str]) -> dict:
    if not starts or len(set(starts)) != len(starts) or not all(starts):
        raise ValueError("name each start once")
    builds = {name: build_id(lab, name) for name in (base, arm)}
    if builds[base] == builds[arm]:
        raise ValueError("the two arms have the same AI fix build")

    def result(start: str, name: str) -> tuple[dict, dict]:
        try:
            return read(lab / "out" / start / name, builds[name])
        except FileNotFoundError as exc:
            raise ValueError(f"missing result for {name}") from exc
        except (KeyError, TypeError, ValueError, OSError) as exc:
            raise ValueError(f"{name}: {exc}") from exc

    pairs, skipped, seen = [], {}, set()
    for start in starts:
        try:
            one, old = result(start, base)
            two, new = result(start, arm)
            different = [key for key in one if one[key] != two[key]]
            if different:
                raise ValueError("different " + ", ".join(different))
            key = (one["map_seed"], one["game_seed"])
            if key in seen:
                raise ValueError("repeated seeds")
            seen.add(key)
            pairs.append(dict(folder=start, match=one, base=old, arm=new))
        except ValueError as exc:
            skipped[start] = str(exc)
    levels = sorted({p["match"]["difficulty"] for p in pairs})
    by_level = {level: tally([p for p in pairs if p["match"]["difficulty"] == level]) for level in levels}
    return dict(base=base, arm=arm, builds=builds, levels=by_level, total=tally(pairs), pairs=pairs, skipped=skipped)


def show(result: dict) -> str:
    base, arm = result["base"], result["arm"]
    lines = [f"{base} ({result['builds'][base]}) vs {arm} ({result['builds'][arm]}) in matched games, base first",
             "difficulty              maps    wins   slot 0    gains losses   paired p   games with faults"]
    for level, row in [*result["levels"].items(), ("all", result["total"])]:
        counts = {field: f"{row['base'][field]}/{row['arm'][field]}" for field in ("wins", "slot_zero", "faults")}
        lines.append(f"{level:23s}{row['maps']:5d}{counts['wins']:>8}{counts['slot_zero']:>9}"
                     f"{row['gains']:9d}{row['losses']:7d}{row['p']:11.4g}{counts['faults']:>12}")
    lines.extend(f"{start} left out: {why}" for start, why in result["skipped"].items())
    return "\n".join(lines)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("base")
    parser.add_argument("arm")
    parser.add_argument("--starts", required=True, help="all planned start folders, separated by commas")
    parser.add_argument("--json", action="store_true", help="include each map, lineup and outcome")
    args = parser.parse_args(argv)
    try:
        result = report(LAB, args.base, args.arm, args.starts.split(","))
    except (ValueError, OSError) as exc:
        parser.error(str(exc))
    print(json.dumps(result, indent=2) if args.json else show(result))
    return int(bool(result["skipped"]))


if __name__ == "__main__":
    raise SystemExit(main())

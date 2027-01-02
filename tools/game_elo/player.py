#!/usr/bin/env python3
"""Calibrate the offline player report on unbonused seats in real Civ VI games.

    python3 tools/game_elo/player.py take --ledger origin/ledger games.gz
    python3 tools/game_elo/player.py fit games.gz --write
    python3 tools/game_elo/player.py check games.gz --before REVISION

The controls of a no-bonus seat and the handicap of a stock opponent are
different facts. Measure the first against the fixed Firaxis scale. Estimate
how much progress at this turn changes the odds against that same opposition.
"""
from __future__ import annotations

import argparse
import gzip
import json
import math
from pathlib import Path
import subprocess
import sys

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6  # noqa: E402
from fit import PER_LOGIT, rising, sigmoid  # noqa: E402

# Two anchors for table size. The six-player games also support three
# common combinations of victory conditions. Keep a pooled fallback.
DIPLO, RELIGION = "VICTORY_DIPLOMATIC", "VICTORY_RELIGIOUS"
GROUPS = ("duel", "six", "all", "noDiplo", "neither")
TURNS = (10, 15, 20, 25, 30, 40, 50, 60, 75, 90, 105, 120, 140, 160, 180, 200)
BEGIN = "-- BEGIN calibrated by tools/game_elo/player.py\n"
END = "-- END calibrated\n"


def group(game: dict) -> str:
    if game["players"] == 2:
        return "duel"
    off = set(game["off"])
    if not off:
        return "all"
    if off == {DIPLO}:
        return "noDiplo"
    return "neither" if off == {DIPLO, RELIGION} else "six"


def games_at(path: Path) -> list[dict]:
    """One vote per start. A resumed game may have only its last few turns."""
    seen = {}
    with gzip.open(path, "rt", encoding="utf-8") as file:
        for line in file:
            game = json.loads(line)
            key = game.get("seed")
            if key is None:
                key = game["run"].split("-cont")[0]
            if key not in seen or len(game["samples"]) > len(seen[key]["samples"]):
                seen[key] = game
    return list(seen.values())


def rating(games: list[dict], prior: float | None = None) -> float:
    """Multiplayer Elo with the stock ladder fixed. The score equation is
    expected wins = actual wins. Pool sparse victory settings towards six.
    """
    field = np.array([civ6.LEVELS[g["level"]] + PER_LOGIT * math.log(g["players"] - 1) for g in games])
    won = sum(g["winner"] == 0 for g in games)
    low, high = 400., 3400.
    for _ in range(40):
        mid = (low + high) / 2
        score = sigmoid((mid - field) / PER_LOGIT).sum() - won
        if prior is not None:
            score += (mid - prior) * PER_LOGIT / 200**2
        if score > 0:
            high = mid
        else:
            low = mid
    return mid


def coefficients(design, weight, offset, won, ridge):
    """Monotone ridge logistic regression. More progress cannot lower the estimate."""
    def cost(b):
        z = offset + design @ b
        return weight @ (np.logaddexp(0, z) - won * z) + ridge * (b @ b) / 2

    def slope(b):
        return design.T @ (weight * (sigmoid(offset + design @ b) - won)) + ridge * b

    def curvature(b):
        p = sigmoid(offset + design @ b)
        return (design.T * (weight * p * (1 - p))) @ design + ridge * np.eye(len(b))

    return rising(slope, curvature, cost, design.shape[1])


def progress(seat):
    return [math.log(max(seat[name], 0) + floor) for name, floor in civ6.FLOORS.items()]


def fit(games: list[dict]) -> dict:
    anchors = {}
    for key in GROUPS:
        subset = [g for g in games if g["players"] == 6] if key == "six" else [g for g in games if group(g) == key]
        if key in ("six", "duel") and len({g["winner"] == 0 for g in subset}) < 2:
            raise ValueError(f"{key} needs both wins and losses")
        anchors[key] = rating(subset, anchors.get("six"))
    # Keep every game at unit weight, regardless of duration. Exclude the
    # result itself and positions for which production was never recorded.
    rows = [(i, s) for i, game in enumerate(games) for s in game["samples"]
            if 10 <= s["turn"] <= 200 and s["turn"] < game["end"]
            and s["seats"][0] and s["seats"][0]["production"] is not None]
    ids = np.array([i for i, _ in rows])
    weight = 1 / np.bincount(ids)[ids]
    turns = np.array([s["turn"] for _, s in rows])
    inputs = np.array([progress(s["seats"][0]) for _, s in rows])
    duel = np.array([games[i]["players"] == 2 for i in ids])
    baseline = np.array([anchors[group(g)] for g in games])
    opponents = np.array([civ6.LEVELS[g["level"]] + PER_LOGIT * math.log(g["players"] - 1) for g in games])
    offset = (baseline - opponents)[ids] / PER_LOGIT
    won = np.array([games[i]["winner"] == 0 for i in ids], float)

    # A normal no-bonus opening at the given speed and table size is
    # worth the measured seat rating. Learn the value of deviations.
    means = {}
    x = inputs.copy()
    for key, mask in (("duel", duel), ("six", ~duel)):
        if not set(TURNS).issubset(turns[mask]):
            raise ValueError(f"{key} has missing turn samples")
        means[key] = np.array([inputs[mask & (turns == t)].mean(0) for t in TURNS])
        for col, curve in enumerate(means[key].T):
            x[mask, col] -= np.interp(turns[mask], TURNS, curve)
    phase = np.minimum(1., turns / 160.)[:, None]
    design = np.concatenate((x * (1 - phase), x * phase), axis=1)
    coef = coefficients(design, weight, offset, won, 2.).reshape(2, -1) * PER_LOGIT
    # Human ability is unknown. Use Prince boards where neither side has
    # bonuses to decide how much evidence there is for the stronger pace.
    # Compare seats on the same turn and map. Each game has equal weight,
    # divided over its snapshots and opponents. A zero contrast is a tie.
    pairs = [(i, at, progress(seat)) for at, (i, sample) in enumerate(rows)
             if games[i]["level"] == "prince" for seat in sample["seats"][1:]
             if seat and seat["cities"] is not None and seat["production"] is not None]
    if not pairs:
        raise ValueError("no matched Prince seats")
    games_in_pairs, at, others = zip(*pairs)
    paired = inputs[list(at)] - np.array(others)
    pair_weight = 1 / np.bincount(games_in_pairs)[list(games_in_pairs)]
    evidence = coefficients(paired, pair_weight, 0., 1., 1.)
    # Centre the contrast halfway between the two reference populations.
    midpoint = np.average((x[list(at)] - paired / 2) @ evidence, weights=pair_weight)
    coef = np.vstack((coef, evidence))
    # Only the weighted means need to reach Civ VI, three numbers per turn.
    return dict(games=len(games), midpoint=round(float(midpoint), 3),
                ratings={key: round(v) for key, v in anchors.items()},
                slopes=coef.round(2).tolist(), turns=TURNS,
                **{key: (curves @ coef.T).round(2).tolist() for key, curves in means.items()})


def lua(model: dict) -> str:
    def array(row):
        return "{" + ", ".join(str(x) for x in row) + "}"

    # The joined report has little room left for top-level Lua registers.
    lines = ["local calibration = (function() return {", f"    games = {model['games']}, midpoint = {model['midpoint']},",
             "    ratings = {" + ", ".join(f"{k} = {v}" for k, v in model["ratings"].items()) + "},",
             "    turns = " + array(model["turns"]) + ","]
    for name in ("slopes", "duel", "six"):
        lines.append("    " + name + " = {")
        lines.extend("        " + array(row) + "," for row in model[name])
        lines.append("    },")
    return "\n".join(lines) + "\n} end)()\n"


def updated(source: str, model: dict) -> str:
    start = source.index(BEGIN) + len(BEGIN)
    return source[:start] + lua(model) + source[source.index(END, start):]


def reader(source):
    """Run the report itself on public snapshots. The old version returned no
    chance. Expose its intermediate probability only for the comparison."""
    from lupa.lua51 import LuaRuntime

    runtime = LuaRuntime(unpack_returned_tuples=True)
    main = source[source.index("local ladder"):source.index("-- For the table on the page:")]
    main = main.replace("own + loss, own\n", "own + loss, own, sum[3]\n")
    return runtime.execute("""
local victories = {siege="VICTORY_CONQUEST", swing="VICTORY_DIPLOMATIC",
    holy="VICTORY_RELIGIOUS", tourist="VICTORY_CULTURE", moonshot="VICTORY_TECHNOLOGY"}
local Game = {}
""" + main + """
return function(turn, level, off, size, values, alive, met, arrives)
    Game.IsVictoryEnabled = function(key) return not off(key) end
    local seats = {}
    for i = 1, size do
        local told = {}
        for j = 1, 11 do told[j] = values[i - 1][j - 1] end
        if arrives[i - 1] < math.huge then told.arrives = arrives[i - 1] end
        seats[i] = {alive=alive[i-1], met=met[i-1], plays=i==1, elo=level, told=told}
    end
    return reading(seats, turn, nil, 1)
end
""")


def evaluate(games, before, source, folds):
    """Estimate the final result from each pre-result reading. Every map
    gets equal weight, including the games that end early in a defeat."""
    data = civ6.Recorded(games)
    previous = reader(before)
    out = []
    for test in folds:
        train = [g for i, g in enumerate(games) if i not in test]
        current = reader(updated(source, fit(train)))
        for i, index in enumerate(data.game):
            if index not in test:
                continue
            game = games[index]
            if data.turn[i] < 10 or data.turn[i] >= game["end"] or not data.whole[i, 0]:
                continue
            level = civ6.LEVELS[game["level"]]
            players = game["players"]
            args = (float(data.turn[i]), level, set(game["off"]).__contains__, players,
                    data.inputs[i].tolist(), data.alive[i].tolist(), data.met[i].tolist(), data.arrives[i].tolist())
            row = [index, data.turn[i], players, level, int(game["winner"] == 0)]
            for read in (previous, current):
                rating, _, _, _, chance = read(*args)
                # Compare exactly the rating shown on the pause menu.
                rating = 10 * math.floor(max(rating, 400) / 10 + 0.5)
                expected = 1 / (1 + (players - 1) * 10 ** ((level - rating) / 400))
                row.extend((rating, expected, chance))
            out.append(row)
    return np.array(out)


def report(rows):
    """Compare the odds implied by Elo and the outcome forecast separately."""
    for size in (6, 2):
        same = rows[:, 2] == size
        for low, high in ((10, 999), (10, 50), (50, 100), (100, 999)):
            at = rows[same & (rows[:, 1] >= low) & (rows[:, 1] < high)]
            if not len(at):
                continue
            ids = at[:, 0].astype(int)
            w = 1 / np.bincount(ids)[ids]
            print(f"{size}P {low:3}-{high:3}, {len(set(ids)):3} maps, win {np.average(at[:, 4], weights=w):.3f}", end="")
            for col in (6, 9, 7, 10):
                p = np.clip(at[:, col], 1e-6, 1 - 1e-6)
                err = p - at[:, 4]
                loss = np.where(at[:, 4], -np.log(p), -np.log(1 - p))
                print(f"  {np.average(loss, weights=w):.3f}/{np.average(err**2, weights=w):.3f}", end="")
            print()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)
    take = sub.add_parser("take")
    take.add_argument("--ledger", default="origin/ledger")
    take.add_argument("games", type=Path)
    train = sub.add_parser("fit")
    train.add_argument("games", type=Path)
    train.add_argument("--write", action="store_true")
    check = sub.add_parser("check")
    check.add_argument("games", type=Path)
    check.add_argument("--before", required=True)
    check.add_argument("--since", help="hold out runs from this UTC date (YYYYMMDD) instead of five folds")
    args = parser.parse_args()
    if args.command == "take":
        civ6.take(args.ledger, args.games, player_calibration=True)
        return
    games = games_at(args.games)
    if args.command == "check":
        path = civ6.LUA.relative_to(civ6.ROOT)
        before = subprocess.check_output(["git", "show", f"{args.before}:{path}"], cwd=civ6.ROOT, text=True)
        source = civ6.LUA.read_text(encoding="utf-8")
        if args.since:
            folds = [{i for i, g in enumerate(games) if g["run"].split("-")[2][:8] >= args.since}]
            if not folds[0] or len(folds[0]) == len(games):
                parser.error("--since must split the data into two nonempty sets")
        else:
            folds = [set(range(i, len(games), 5)) for i in range(5)]
        print("Game Elo before/after, forecast before/after. Each pair is log loss/Brier.")
        report(evaluate(games, before, source, folds))
        return
    model = fit(games)
    if args.write:
        target = civ6.ROOT / "data" / "player_elo.json"
        civ6.LUA.write_text(updated(civ6.LUA.read_text(encoding="utf-8"), model), encoding="utf-8")
        target.write_text(json.dumps(model, indent=2) + "\n", encoding="utf-8")
    else:
        print(lua(model))


if __name__ == "__main__":
    main()

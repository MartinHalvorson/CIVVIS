#!/usr/bin/env python3
"""Score test games by the board at one turn, instead of by who won.

Use `gene_screen --trace --stop-at` to screen early changes cheaply.
Confirm promising changes by playing full games, especially for late wars.

    tools/score_games.py rows.jsonl                      # one version
    tools/score_games.py rows.jsonl --against base.jsonl # paired by map

The score of a game is our seat's chance to win it, from both sides' `trace`
at the turn: a logistic model per table (`score_games.json`), 0 once our seat
is dead, and the result itself for a game that ended by then. Whole games are
read at the same turn, so a file played to the end can be compared with one
that was not.

It answers "is our position better at that turn?". A rule that acts later (when
to declare the last war, when to launch) is not seen, and a rule that spends
the end of the game to look good at that turn is flattered: play those out.
How far the score can be trusted, table by table, is in docs/GENE_SCREEN.md,
"Left early, scored from the board".

`--fit` prints the weights for a table and turn from whole games. The models
follow the field they were fitted on; fit again when the field changes.
"""

from __future__ import annotations

import argparse
import json
import math
import random
import sys
from pathlib import Path

WEIGHTS = Path(__file__).with_name("score_games.json")
# A file with fewer games than this says nothing about its version.
FEW = 30


def ratio(ours: float, theirs: float, floor: float) -> float:
    """How far ahead we are, in logs; `floor` keeps an empty side finite."""
    return math.log((max(ours, 0.0) + floor) / (max(theirs, 0.0) + floor))


def amount(mark: dict, field: str) -> float:
    return float(mark.get(field) or 0)


def duel_facts(header: dict, ours: dict, rivals: list[dict]) -> dict[str, float]:
    """Two players for Domination: both sides, mark against mark."""
    theirs = rivals[0]
    facts = {"one": 1.0, "king": float(header.get("difficulty") == "king")}
    for field, floor in (
        ("production", 20), ("science", 10), ("culture", 10), ("military", 100),
        ("cities", 1), ("population", 5), ("districts", 3), ("walled", 2),
        ("fighters", 3), ("wonders", 2),
    ):
        facts[field] = ratio(amount(ours, field), amount(theirs, field), floor)
    for field, unit in (("techs", 10), ("net_gold", 100), ("amenity_balance", 20)):
        facts[field] = (amount(ours, field) - amount(theirs, field)) / unit
    facts["kills"] = ratio(amount(ours, "units_killed"), amount(ours, "units_lost_to_majors"), 5)
    facts["own_production"] = math.log1p(amount(ours, "production") / 50)
    return facts


def six_facts(header: dict, ours: dict, rivals: list[dict]) -> dict[str, float]:
    """Six players: us against the best rival, the average one, and alone."""
    lanes = str(header.get("target_mix"))
    diplomatic = float("diplomatic" in lanes)
    best = {f: max(amount(r, f) for r in rivals) for f in SIX_READ}
    mean = {f: sum(amount(r, f) for r in rivals) / len(rivals) for f in SIX_READ}
    own = {f: amount(ours, f) for f in SIX_READ}
    facts = {"one": 1.0, "diplomatic": diplomatic, "science_lane": float("science" in lanes)}
    for field, floor in (
        ("production", 20), ("science", 10), ("culture", 10), ("military", 100), ("cities", 1),
    ):
        facts[f"{field}_v_best"] = ratio(own[field], best[field], floor)
    for field, floor in (
        ("production", 20), ("science", 10), ("military", 100), ("cities", 1), ("tourism", 20),
    ):
        facts[f"{field}_v_mean"] = ratio(own[field], mean[field], floor)
    for field, unit in (
        ("cities", 1), ("production", 50), ("science", 20), ("culture", 20), ("faith", 10),
        ("wonders", 1), ("walled", 1),
    ):
        facts[f"own_{field}"] = math.log1p(max(own[field], 0.0) / unit)
    facts["techs_v_best"] = (own["techs"] - best["techs"]) / 10
    facts["civics_v_best"] = (own["civics"] - best["civics"]) / 10
    facts["techs_v_mean"] = (own["techs"] - mean["techs"]) / 10
    facts["rivals_left"] = len(rivals) / 5
    facts["best_tourism"] = math.log1p(max(best["tourism"], 0.0) / 50)
    facts["diplomatic_cities"] = diplomatic * facts["own_cities"]
    facts["diplomatic_production"] = diplomatic * facts["own_production"]
    return facts


SIX_READ = (
    "production", "science", "culture", "military", "cities", "tourism", "faith", "wonders",
    "walled", "techs", "civics",
)

# What a file must be for a model to speak about it.
TABLES = {
    "duel": {
        "facts": duel_facts,
        "players": 2,
        "difficulty": {"king", "emperor"},
        "says": "two players, King or Emperor, for Domination, against a rhai-5 rival",
    },
    "six": {
        "facts": six_facts,
        "players": 6,
        "difficulty": {"deity"},
        "says": "six players, Deity, one measured seat against five rhai-5 rivals",
    },
}


def table_of(header: dict, path: str) -> str:
    for name, table in TABLES.items():
        if (
            header.get("players") == table["players"]
            and header.get("difficulty") in table["difficulty"]
            and header.get("rival_chairs") == table["players"] - 1
            and str(header.get("rival_mod")).startswith("rhai-5")
            and (name != "duel" or header.get("target_mix") == "domination")
        ):
            return name
    known = "; ".join(table["says"] for table in TABLES.values())
    raise SystemExit(f"{path}: no model was fitted on this kind of game. There is one for: {known}")


class Game:
    """One map of a file: our row, and the rivals' rows beside it."""

    def __init__(self) -> None:
        self.ours: dict | None = None
        self.rivals: list[dict] = []

    def won(self) -> float:
        return float(bool(self.ours.get("win")))

    def over_by(self, turn: int) -> bool:
        # A game left early has no `victory`: its `turn` is where it was left.
        return bool(self.ours.get("victory")) and self.ours["turn"] <= turn

    def boards(self, turn: int) -> tuple[dict | None, list[dict]]:
        """Both sides' marks at `turn`; a side with no city left has none."""

        def mark(row: dict) -> dict | None:
            for sample in row.get("trace") or []:
                if sample["turn"] == turn:
                    return sample if sample.get("alive", True) and sample.get("cities") else None
            raise SystemExit(f"map {row['seed']}: missing trace for turn {turn}; play with --trace")

        return mark(self.ours), [board for board in map(mark, self.rivals) if board]


def read(path: str) -> tuple[dict, dict[int, Game]]:
    """The header and the games of a rows file, by map."""
    header, games = None, {}
    with open(path) as lines:
        for line in lines:
            row = json.loads(line)
            kind = row.get("kind")
            if kind == "header":
                if header is not None:
                    keys = ("players", "difficulty", "turns", "stop_at", "rival_chairs",
                            "rival_mod", "target_mix", "map", "width", "height", "speed", "victories")
                    if any(header.get(key) != row.get(key) for key in keys):
                        raise SystemExit(f"{path}: the appended batches have different settings")
                header = header or row
            elif kind == "game":
                game = games.setdefault(row["seed"], Game())
                if game.ours is not None:
                    raise SystemExit(f"{path}: map {row['seed']} has two measured seats")
                game.ours = row
            elif kind == "rival":
                games.setdefault(row["seed"], Game()).rivals.append(row)
    if header is None:
        raise SystemExit(f"{path}: not a gene_screen rows file (no header)")
    for seed, game in games.items():
        if game.ours is None or len(game.rivals) != header.get("rival_chairs"):
            raise SystemExit(f"{path}: incomplete seat rows for map {seed}")
    return header, games


def chance(weights: dict[str, float], facts: dict[str, float]) -> float:
    total = sum(weight * facts[name] for name, weight in weights.items())
    return 1 / (1 + math.exp(-max(-30.0, min(30.0, total))))


def scores(path: str, turn: int | None, models: dict) -> tuple[str, int, dict[int, tuple]]:
    """The table and turn a file is read at, and each map's score and land."""
    header, games = read(path)
    table = table_of(header, path)
    left = header.get("stop_at") or 0
    turn = turn or left or models[table]["turn"]
    if left and turn > left:
        raise SystemExit(f"{path}: its games were left at turn {left}, before turn {turn}")
    weights = models[table]["weights"].get(str(turn))
    if weights is None:
        known = ", ".join(sorted(models[table]["weights"], key=int))
        raise SystemExit(f"{path}: no {table} model for turn {turn}; there is one for {known}")
    out = {}
    for seed, game in games.items():
        land = tuple(game.ours.get("starting_land") or ())
        if game.over_by(turn):
            out[seed] = (game.won(), land)
            continue
        ours, rivals = game.boards(turn)
        if ours is None:
            score = 0.0
        elif not rivals:
            score = 1.0
        else:
            score = chance(weights, TABLES[table]["facts"](header, ours, rivals))
        out[seed] = (score, land)
    if not out:
        raise SystemExit(f"{path}: no finished game")
    return table, turn, out


def mean_and_error(values: list[float]) -> tuple[float, float]:
    n = len(values)
    mean = sum(values) / n
    spread = sum((value - mean) ** 2 for value in values) / max(1, n - 1)
    return mean, math.sqrt(spread / n)


def compare(ours: dict[int, tuple], base: dict[int, tuple]) -> tuple[list[float], int]:
    """The gain on every map both files played, and how many maps differ.

    A seed is another map after the map generator changed, so a pair counts
    only where our seat started on the same land."""
    both = sorted(set(ours) & set(base))
    same = [seed for seed in both if ours[seed][1] and ours[seed][1] == base[seed][1]]
    return [ours[seed][0] - base[seed][0] for seed in same], len(both) - len(same)


def solve(matrix: list[list[float]], values: list[float]) -> list[float]:
    """Gaussian elimination with pivoting."""
    n = len(values)
    rows = [row[:] + [value] for row, value in zip(matrix, values)]
    for i in range(n):
        pivot = max(range(i, n), key=lambda at: abs(rows[at][i]))
        rows[i], rows[pivot] = rows[pivot], rows[i]
        for t in range(i + 1, n):
            share = rows[t][i] / rows[i][i]
            rows[t] = [a - share * b for a, b in zip(rows[t], rows[i])]
    out = [0.0] * n
    for i in reversed(range(n)):
        rest = sum(rows[i][j] * out[j] for j in range(i + 1, n))
        out[i] = (rows[i][n] - rest) / rows[i][i]
    return out


def fit(samples: list[tuple[dict[str, float], float]]) -> dict[str, float]:
    """Logistic regression by Newton's method, held a little towards zero."""
    names = list(samples[0][0])
    data = [([facts[name] for name in names], won) for facts, won in samples]
    size, held = len(names), len(data) * 1e-5
    weights = [0.0] * size
    for _ in range(8):
        curve = [[held * (i == j) for j in range(size)] for i in range(size)]
        slope = [-held * weight for weight in weights]
        for facts, won in data:
            total = sum(w * x for w, x in zip(weights, facts))
            p = 1 / (1 + math.exp(-max(-30.0, min(30.0, total))))
            for i in range(size):
                slope[i] += (won - p) * facts[i]
                pull = p * (1 - p) * facts[i]
                for j in range(i, size):
                    curve[i][j] += pull * facts[j]
        for i in range(size):
            for j in range(i):
                curve[i][j] = curve[j][i]
        weights = [w + step for w, step in zip(weights, solve(curve, slope))]
    return {name: round(weight, 3) for name, weight in zip(names, weights)}


def fit_files(paths: list[str], turn: int, most: int) -> dict[str, float]:
    """The weights for `turn`, from whole games of one table still going then."""
    samples, tables = [], set()
    for path in paths:
        header, games = read(path)
        if header.get("stop_at"):
            raise SystemExit(f"{path}: its games were left early; a model is fitted on whole games")
        table = table_of(header, path)
        tables.add(table)
        for game in games.values():
            if game.over_by(turn):
                continue
            if not game.ours.get("victory"):
                raise SystemExit(f"{path}: --fit needs completed games")
            ours, rivals = game.boards(turn)
            if ours and rivals:
                samples.append((TABLES[table]["facts"](header, ours, rivals), game.won()))
    if len(tables) != 1:
        raise SystemExit(f"--fit reads one kind of game at a time, not {sorted(tables)}")
    if len({won for _, won in samples}) < 2:
        raise SystemExit(f"--fit needs games won and games lost that were still going at turn {turn}")
    random.Random(5).shuffle(samples)
    print(f"{tables.pop()}, turn {turn}: {min(most, len(samples))} of {len(samples)} games",
          file=sys.stderr)
    if len({won for _, won in samples[:most]}) < 2:
        raise SystemExit("increase --most to include both wins and losses")
    return fit(samples[:most])


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("rows", nargs="+", help="rows files of gene_screen --trace; one version")
    parser.add_argument("--against", nargs="+", metavar="ROWS", help="the other version's files")
    parser.add_argument("--turn", type=int, help="the turn to read (default: --stop-at's)")
    parser.add_argument("--fit", action="store_true", help="print weights for --turn instead")
    parser.add_argument("--most", type=int, default=20000, help="games --fit reads at most")
    args = parser.parse_args(argv)
    if args.most < 2:
        parser.error("--most must be at least 2")
    if args.fit:
        if not args.turn:
            parser.error("--fit needs --turn")
        print(json.dumps(fit_files(args.rows, args.turn, args.most), indent=1))
        return 0
    models = json.loads(WEIGHTS.read_text())
    kinds, sides = set(), []
    for paths in (args.rows, args.against or []):
        side = {}
        for path in paths:
            table, turn, found = scores(path, args.turn, models)
            kinds.add((table, turn))
            if set(found) & set(side):
                raise SystemExit(f"{path}: a map of it was read already; one version a side")
            side.update(found)
        sides.append(side)
    if len(kinds) != 1:
        raise SystemExit(f"the files are read at different turns or tables: {sorted(kinds)}")
    table, turn = kinds.pop()
    ours, base = sides
    for name, side in (("", ours), ("against ", base)):
        if side:
            mean, error = mean_and_error([100 * score for score, _ in side.values()])
            print(f"{name}{len(side)} games ({table}, turn {turn}): score {mean:.1f} ± {error:.1f}")
    if args.against:
        gains, moved = compare(ours, base)
        if moved:
            print(f"{moved} seeds left out: different or missing starting land")
        if len(gains) < FEW:
            raise SystemExit(f"only {len(gains)} maps in both; {FEW} is the least to compare on")
        mean, error = mean_and_error([100 * gain for gain in gains])
        strength = f", z {mean / error:+.1f}" if error else ""
        print(f"gain on {len(gains)} maps: {mean:+.1f} ± {error:.1f} points{strength}")
    return 0


if __name__ == "__main__":
    sys.exit(main())

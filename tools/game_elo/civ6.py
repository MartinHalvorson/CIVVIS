#!/usr/bin/env python3
"""Fit Game Elo for real games of Civilization VI, to the recorded ones.

    python3 tools/game_elo/civ6.py take --ledger origin-ledger/ledger games.jsonl.gz
    python3 tools/game_elo/civ6.py fit games.jsonl.gz --write

`take` reads the finished games of CIVVIS against the game's own AI off the `ledger`
branch: every fifth turn, what the World Rankings show of each player met. It starts no
game. `fit` makes `data/game_elo_civ6.json` of them, for the live mirror
(`src/game_elo.rs`), and the same numbers inside `PlayerElo.lua`, for the Steam mod.

The reading is `fit.py`'s and so are the functions. What differs is what is known:

* An AI has the rating of its difficulty, measured on these games (`LEVELS`). CIVVIS
  has about 2000 on that scale at every one of them, and stands in for every player
  who plays to win: at the same board it wins more often than an AI does, by the
  `person` term.
* No clock says when a player wins, so the tourists it still needs, its points in the
  Congress and its launches stand beside its size. The phase goes by the turn alone.
* A player nobody has met yet is taken for an ordinary one of its level.
"""
from __future__ import annotations

import argparse
import gzip
import json
import math
from pathlib import Path
import re
import subprocess
import sys

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))
from fit import (FOLDS, KNOTS, NEWCOMER, PER_LOGIT, PHASES, PLACE_GAIN, RAMP, WIN_GAIN,  # noqa: E402
                 ahead, change, fit_pairs, fit_play, fit_shares, fit_unsure, hat, place, shares, sigmoid)

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "data" / "game_elo_civ6.json"
LUA = ROOT / "tools" / "civ6_control" / "rivals" / "PlayerElo.lua"
#: The AI's rating at each difficulty with five of it at the table, from 824 of these
#: games (`docs/CIV6_WORKSHOP.md`), and CIVVIS's on the same scale.
LEVELS = {"prince": 1000.0, "king": 1386.0, "emperor": 1662.0, "immortal": 1866.0, "deity": 1944.0}
CIVVIS = 2000.0
#: Read as logarithms, with this added first; the rest are shares of a victory.
FLOORS = {"score": 25.0, "military": 40.0, "cities": 0.75, "techs": 5.0, "civics": 5.0, "production": 8.0,
          "gold": 10.0, "science": 5.0, "culture": 5.0, "faith": 5.0, "diplomacy": 1.0}
SHARES = ("tourists", "space")
INPUTS = [*FLOORS, *SHARES]
#: How many of them tell who builds like whom. A victory's last steps do not.
BUILDS = len(FLOORS)
#: The turn at which the coefficients are half the opening's and half the end's.
HALF_WAY = 80.0
#: How much of a difference in rating shows in who finishes ahead of whom.
PLACE_SCALE = 0.4
EVERY = 5
#: The first day whose games are read: CIVVIS was weaker in those before.
SINCE = "20261201"


# --- the recorded games --------------------------------------------------------


def number(value) -> float:
    return float(value) if isinstance(value, (int, float)) else float(len(value)) if isinstance(value, (list, dict)) else 0.0


def seat_of(row: dict, production, cities=None) -> dict:
    stats = row.get("public_stats") or {}
    made = stats.get("production")
    held = stats.get("city_count")
    return {"score": number(row.get("score")), "military": number(row.get("military")),
            "cities": held if held is not None else cities,
            "techs": number(row.get("techs")), "civics": number(row.get("civics")),
            "production": made if made is not None else production,
            "gold": number(row.get("gold_per_turn")), "science": number(row.get("science")),
            "culture": number(row.get("culture")), "faith": number(row.get("faith_per_turn")),
            "diplomacy": number(row.get("dvp")),
            "tourists": number(row.get("foreign_tourists")) / max(number(row.get("culture_tourists_required")), 1.0),
            "space": len(row.get("science_projects") or []) / 4
            + number(row.get("science_victory_points")) / max(number(row.get("science_victory_points_needed")), 1.0)}


def take(ledger: str, out: Path) -> None:
    listing = subprocess.run(["git", "ls-tree", "--name-only", f"{ledger}:runs"], capture_output=True, text=True,
                             check=True, cwd=ROOT).stdout.split()
    files = subprocess.Popen(["git", "cat-file", "--batch"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, cwd=ROOT)

    def blob(path: str) -> bytes | None:
        files.stdin.write(f"{ledger}:{path}\n".encode())
        files.stdin.flush()
        head = files.stdout.readline().split()
        if head[-1] == b"missing":
            return None
        data = files.stdout.read(int(head[2]))
        files.stdout.read(1)
        return data

    kept = 0
    with gzip.open(out, "wt", encoding="utf-8") as rows:
        for name in listing:
            day = re.fullmatch(r"civvis-t\d+-(\d{8})T.*", name)
            if not day or day[1] < SINCE:
                continue
            summary = blob(f"runs/{name}/summary.json")
            game = summary and game_of(name, json.loads(summary), blob)
            if game:
                rows.write(json.dumps(game) + "\n")
                kept += 1
    print(f"{kept} games in {out}")


def game_of(name: str, summary: dict, blob) -> dict | None:
    """One recorded game, or None where it says nothing of who wins against whom."""
    outcome, seat = summary.get("outcome") or {}, summary.get("seat") or {}
    level = str(summary.get("difficulty") or "").removeprefix("DIFFICULTY_").lower()
    players = seat.get("players") or 0
    if not (summary.get("configured") is True and outcome.get("kind") == "victory" and level in LEVELS
            and seat.get("local_player") == 0 and seat.get("isolated_action_probes") is not True
            and summary.get("speed") == "GAMESPEED_ONLINE" and 0 <= outcome.get("team", -1) < players):
        return None
    events = blob(f"runs/{name}/events.jsonl.gz")
    if not events:
        return None
    last, made = {}, {}
    for line in gzip.decompress(events).decode("utf-8", "ignore").splitlines():
        if '"major_production"' in line:
            turn = json.loads(line)
            made[turn.get("turn")] = turn.get("major_production") or {}
        elif '"kind": "state"' in line or '"kind":"state"' in line:
            # The board's own turn is the last on the line.
            told = re.match(r'"turn": ?(\d+)', line[line.rfind('"turn":'):])
            if told:
                last[int(told[1])] = line
    samples = []
    for turn in sorted(last):
        if turn % EVERY and turn != max(last):
            continue
        state = json.loads(last[turn])
        if state.get("kind") != "state" or state.get("turn") != turn:
            continue
        seats: list[dict | None] = [None] * players
        seats[0] = seat_of(state, made.get(turn, {}).get("0"), len(state.get("cities") or []))
        for rival in state.get("rivals") or []:
            if 0 < rival["player"] < players:
                seats[rival["player"]] = seat_of(rival, made.get(turn, {}).get(str(rival["player"])))
        samples.append({"turn": turn, "seats": seats})
    return {"run": name, "level": level, "players": players, "winner": outcome["team"], "end": outcome["turn"],
            "victory": outcome.get("victory_type"), "samples": samples} if samples else None


# --- the fit -------------------------------------------------------------------


class Recorded:
    def __init__(self, games: list[dict]):
        self.games = games
        self.most = max(game["players"] for game in games)
        rows = [(index, sample) for index, game in enumerate(games) for sample in game["samples"]]
        shape = (len(rows), self.most)
        self.game = np.array([index for index, _ in rows])
        self.turn = np.array([float(sample["turn"]) for _, sample in rows])
        self.level = np.array([list(LEVELS).index(game["level"]) for game in games])
        self.winner = np.array([game["winner"] for game in games])
        self.dealt = np.array([[seat < game["players"] for seat in range(self.most)] for game in games])
        self.inputs, self.met = np.full((*shape, len(INPUTS)), np.nan), np.zeros(shape, bool)
        for at, (_, sample) in enumerate(rows):
            for seat, told in enumerate(sample["seats"]):
                if told and told["production"] is not None and told["cities"] is not None:
                    self.met[at, seat] = True
                    self.inputs[at, seat] = [
                        *(math.log(max(told[name], 0.0) + floor) for name, floor in FLOORS.items()),
                        *(min(told[name], 2.0) for name in SHARES)]
        self.fill()
        self.elo = np.repeat(np.array(list(LEVELS.values()))[self.level][:, None], self.most, 1)
        self.elo[:, 0] = CIVVIS
        self.weight = 10.0 / np.bincount(self.game)[self.game]
        self.fold = np.arange(len(games)) % FOLDS
        self.phase = self.turn / (self.turn + HALF_WAY)
        self.last = np.array([np.flatnonzero(self.game == game)[-1] for game in range(len(games))])

    def fill(self) -> None:
        """An unmet player is the mean of the met ones, or of its level about then."""
        level, ten = self.level[self.game], np.round(self.turn / 10)
        dealt = self.dealt[self.game]
        rivals = self.met.copy()
        rivals[:, 0] = False
        for at in np.flatnonzero((dealt & ~self.met).any(1)):
            known = rivals[at]
            if known.sum() < 2:
                for reach in (0, 1, 2, 4, 30):
                    near = (level == level[at]) & (np.abs(ten - ten[at]) <= reach)
                    if rivals[near].sum() >= 8:
                        break
                mean = self.inputs[near][rivals[near]].mean(0)
            else:
                mean = self.inputs[at][known].mean(0)
            self.inputs[at, dealt[at] & ~self.met[at]] = mean

    def wide(self, elo: np.ndarray, person: int, rows: np.ndarray) -> np.ndarray:
        dealt = self.dealt[self.game[rows]]
        inputs = np.concatenate([(elo / PER_LOGIT)[..., None], self.inputs[rows]], -1)
        inputs = np.where(dealt[..., None], inputs, 0.0)
        middle = inputs.sum(1, keepdims=True) / dealt.sum(1)[:, None, None]
        plays = np.zeros((*dealt.shape, 1))
        plays[:, person] = 1.0
        inputs = np.concatenate([np.where(dealt[..., None], inputs - middle, 0.0), plays], -1)
        phase = self.phase[rows][:, None, None]
        return np.concatenate([inputs * (1 - phase), inputs * phase], -1)


def before(elo: np.ndarray, dealt: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
    worth = elo / PER_LOGIT
    versus = np.where(dealt[:, None, :], sigmoid((worth[:, :, None] - worth[:, None, :]) * PLACE_SCALE), np.nan)
    return np.where(dealt, shares(worth, dealt)[1], 0), place(versus)


def closing(data: Recorded, win: np.ndarray) -> np.ndarray:
    """How close to winning the last board had each player, the ratings left out."""
    half, bare = len(win) // 2, win.copy()
    bare[[0, half - 1, half, 2 * half - 1]] = 0
    worth = np.where(data.dealt, data.wide(data.elo[data.game[data.last]], 0, data.last) @ bare, np.nan)
    worth[np.arange(len(worth)), data.winner] = 1e6
    return worth


def fit_all(data: Recorded, train: np.ndarray) -> dict:
    rows = np.flatnonzero(train[data.game])
    games = data.game[rows]
    wide, dealt = data.wide(data.elo[games], 0, rows), data.dealt[games]
    win = fit_shares(wide, dealt, data.winner[games], data.weight[rows])
    final = ahead(closing(data, win))
    first, second, won, weight = [], [], [], []
    for rival in range(1, data.most):
        both = dealt[:, rival]
        first.append(wide[both, 0])
        second.append(wide[both, rival])
        won.append(final[games[both], 0, rival])
        weight.append(data.weight[rows][both] / (dealt.sum(1)[both] - 1))
    order = fit_pairs(*map(np.concatenate, (first, second, won, weight)))
    # Whoever builds like whom: in any ten turns CIVVIS weighs as much as the AIs, and
    # the AIs of one level as much as those of another.
    seen, ten = data.met[rows] & (data.turn[rows] >= KNOTS[0])[:, None], np.minimum(data.turn[rows] // 10, 20)
    even = np.zeros(seen.shape)
    for step in np.unique(ten):
        here = ten == step
        even[here, 0] = 500.0 / here.sum()
        for level in range(len(LEVELS)):
            mine = here & (data.level[games] == level)
            count = seen[mine, 1:].sum()
            even[mine, 1:] = 500.0 / len(LEVELS) / max(count, 30)
    ones = np.ones((*seen.shape, 1))
    inputs = np.concatenate([ones, data.inputs[rows][..., :BUILDS]], -1)[seen]
    turn = np.repeat(data.turn[rows][:, None], data.most, 1)[seen]
    knots = (hat(turn)[:, :, None] * inputs[:, None, :]).reshape(len(turn), -1)
    target, even = data.elo[games][seen], even[seen]
    play = fit_play(knots, target, even, 1)
    return {"win": win, "order": order, "play": play, "unsure": fit_unsure(knots, target, even, turn, play)}


def read(data: Recorded, model: dict, seat: int, rows: np.ndarray) -> dict:
    """`seat`'s reading as an unrated player who plays to win, at these rows."""
    games = data.game[rows]
    dealt, elo = data.dealt[games], data.elo[games].copy()
    others = dealt.copy()
    others[:, seat] = False
    table = (elo * others).sum(1) / others.sum(1)
    if seat:  # its rivals are the AIs of its level, not CIVVIS
        table = elo[:, seat].copy()
    inputs = np.concatenate([np.ones((len(rows), 1)), data.inputs[rows, seat, :BUILDS]], -1)
    knots = hat(data.turn[rows])
    plays = 1000 + (inputs * (knots @ model["play"].reshape(len(KNOTS), -1))).sum(1)
    error = knots @ model["unsure"]
    trust = NEWCOMER**2 / (NEWCOMER**2 + error**2)
    own = trust * plays + (1 - trust) * table
    ramp = np.clip((data.turn[rows] - 1) / RAMP, 0, 1)
    sums = np.zeros((4, len(rows)))
    for off, part in ((-1.0, 1 / 6), (0.0, 2 / 3), (1.0, 1 / 6)):
        elo[:, seat] = own + off * np.sqrt(3 * trust) * error
        chance0, stands0 = (values[:, seat] for values in before(elo, dealt))
        wide = data.wide(elo, 0, rows)
        chance = shares(wide @ model["win"], dealt)[1][:, seat]
        worth = np.where(dealt, wide @ model["order"], np.nan)
        stands = place(sigmoid(worth[:, :, None] - worth[:, None, :]))[:, seat]
        sums += part * np.stack([chance0, stands0, chance0 + ramp * (chance - chance0),
                                 stands0 + ramp * (stands - stands0)])
    chance0, stands0, chance, stands = sums
    won = (data.winner[games] == seat).astype(float)
    last = place(ahead(closing(data, model["win"])))[games, seat]
    return {"own": own, "chance": chance, "delta": change(chance, stands, chance0, stands0)[0],
            "final": change(won, last, chance0, stands0)[0]}


# --- what comes of it ----------------------------------------------------------


def held_out(data: Recorded, seat: int) -> dict:
    told = {name: np.zeros(len(data.game)) for name in ("own", "chance", "delta", "final")}
    for fold in range(FOLDS):
        model = fit_all(data, data.fold != fold)
        rows = np.flatnonzero(data.fold[data.game] == fold)
        for name, values in read(data, model, seat, rows).items():
            told[name][rows] = values
    return told


def report(data: Recorded, players: int) -> None:
    chosen = np.array([game["players"] == players for game in data.games])
    if not chosen.any():
        return
    for seat, who in ((0, "CIVVIS, read as an unrated player"), (1, "one AI at each table, read the same way")):
        told = held_out(data, seat)
        reading, won = told["own"] + told["delta"], data.winner[data.game] == seat
        level = data.level[data.game]
        print(f"\n== {players} players, {chosen.sum()} games: {who}")
        print("  turns   log loss (level alone) chance  won | by level " + " ".join(f"{name:>8}" for name in LEVELS)
              + " |  won  lost | 1st to 99th of 100")
        rate = np.array([[(won[data.last][chosen & (data.level == at) & (data.fold != fold)].sum() + 1)
                          / ((chosen & (data.level == at) & (data.fold != fold)).sum() + 2)
                          for at in range(len(LEVELS))] for fold in range(FOLDS)])[data.fold[data.game], level]
        loss = lambda chance, true: -np.where(true, np.log(np.clip(chance, 1e-3, 1)),
                                              np.log(np.clip(1 - chance, 1e-3, 1))).mean()
        mean = lambda values: values.mean() if len(values) else math.nan
        for low, high in [(10, 25), *PHASES[1:]]:
            mine = chosen[data.game] & data.met[:, seat] & (data.turn >= low) & (data.turn < high)
            print(f"  {low:3}-{high:3}  {loss(told['chance'][mine], won[mine]):7.3f} {loss(rate[mine], won[mine]):13.3f}"
                  f" {told['chance'][mine].mean():7.2f} {won[mine].mean():5.2f} |          "
                  + " ".join(f"{mean(reading[mine & (level == at)]):8.0f}" for at in range(len(LEVELS)))
                  + f" | {mean(reading[mine & won]):5.0f} {mean(reading[mine & ~won]):5.0f}"
                  f" | {np.percentile(reading[mine], 1):.0f} to {np.percentile(reading[mine], 99):.0f}")
        end = (told["own"] + told["final"])[data.last]
        for label, true in (("won", True), ("lost", False)):
            mine = chosen & (won[data.last] == true) & data.met[data.last, seat]
            print(f"  final, {label:4}  " + " ".join(f"{mean(end[mine & (data.level == at)]):8.0f}" for at in range(len(LEVELS)))
                  + f"   from {end[mine].min():.0f} to {end[mine].max():.0f}")


def rounded(values, digits: int) -> list[float]:
    return [round(float(value), digits) for value in values]


def as_lua(model: dict) -> str:
    """The model as `PlayerElo.lua` holds it, between its two marks."""
    row = lambda values: "{" + ", ".join(f"{value:g}" for value in values) + "}"
    lines = ["local model = {",
             f"    floors = {row(model['floors'].values())},"]
    for name in ("win", "order"):
        half = len(model[name]) // 2
        lines.append(f"    {name} = {{{row(model[name][:half])},\n        {row(model[name][half:])}}},")
    lines += [f"    knots = {row(model['knots'])},", f"    unsure = {row(model['unsure'])},",
              "    play = {" + ",\n        ".join(map(row, model["play"])) + "},", "}"]
    return "\n".join(lines)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    taking = commands.add_parser("take", help="read the finished games off the ledger branch")
    taking.add_argument("out", type=Path)
    taking.add_argument("--ledger", default="origin/ledger", help="the branch or commit that holds them")
    fitting = commands.add_parser("fit", help="fit the model and say how it does")
    fitting.add_argument("games", type=Path)
    fitting.add_argument("--write", action="store_true")
    args = parser.parse_args()
    if args.command == "take":
        take(args.ledger, args.out)
        return 0
    with gzip.open(args.games, "rt", encoding="utf-8") as lines:
        data = Recorded([json.loads(line) for line in lines])
    for players in (6, 2):
        report(data, players)
    whole = fit_all(data, np.ones(len(data.games), bool))
    names = ["elo", *INPUTS, "person"]
    for label in ("win", "order"):
        for half, part in zip(("opening", "end"), whole[label].reshape(2, -1)):
            print(f"{label:>6} {half:8}" + " ".join(f"{name} {value:.2f}" for name, value in zip(names, part)))
    model = {"games": len(data.games), "floors": FLOORS, "half_way": HALF_WAY, "win_gain": WIN_GAIN,
             "place_gain": PLACE_GAIN, "place_scale": PLACE_SCALE, "ramp": RAMP, "newcomer": NEWCOMER,
             "levels": LEVELS, "win": rounded(whole["win"], 3), "order": rounded(whole["order"], 3),
             "knots": KNOTS, "unsure": rounded(whole["unsure"], 0),
             "play": [rounded(row, 1) for row in whole["play"].reshape(len(KNOTS), -1)]}
    print(as_lua(model))
    if args.write:
        OUT.write_text(json.dumps(model, indent=1) + "\n", encoding="utf-8")
        print(f"wrote {OUT.relative_to(ROOT)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

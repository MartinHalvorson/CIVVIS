#!/usr/bin/env python3
"""Fit Game Elo for real games of Civilization VI, to the recorded ones.

    python3 tools/game_elo/civ6.py take --ledger origin-ledger/ledger games.jsonl.gz
    python3 tools/game_elo/civ6.py fit games.jsonl.gz --write

`take` reads the finished games of CIVVIS against the game's own AI off the `ledger`
branch: every fifth turn, what the World Rankings show of each player met. It starts no
game. `fit` writes what it makes of them into `PlayerElo.lua`, for the Steam mod, and
into `data/game_elo_civ6.json`, for a live game on the page (`src/game_elo/civ6.rs`).

The reading is `fit.py`'s and so are the functions. What differs is what is known:

* An AI has the rating of its difficulty, measured on these games (`LEVELS`). A person's
  is read from the empire they built: which level builds one like it. CIVVIS stands in
  for every person who plays to win, read the same way: it wins far more often than an
  AI with the same board, by the `person` term and, in a crowd, by `crowd` for each.
  Every rival CIVVIS plays has that term too: the forecast adds it, the fit has none.
* Whoever wins has played at least as well as the strongest player they beat, however
  small their empire was: a win is worth no less than that one's rating.
* No clock says when a player wins, so the tourists it still needs, its points in the
  Congress and its launches stand beside its size. The phase goes by the turn alone.
* The one exception is an expedition under way: the rankings show how far it is and how
  fast, and nothing short of another victory stops it. `ARRIVAL` says what it is worth.
* A rival nobody has met yet is taken for the mean of the met ones, and before anybody
  is met a reading is only what the player's own empire suggests.
* Civ VI shows nobody a rival's production, so it counts only in what the player's own
  empire suggests.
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
LUA = ROOT / "tools" / "civ6_control" / "rivals" / "PlayerElo.lua"
DATA = ROOT / "data" / "game_elo_civ6.json"
#: The AI's rating at each difficulty with five of it at the table, from 824 of these
#: games (`docs/CIV6_WORKSHOP.md`).
LEVELS = {"prince": 1000.0, "king": 1386.0, "emperor": 1662.0, "immortal": 1866.0, "deity": 1944.0}
#: Read as logarithms, with this added first; the rest are shares of a victory.
#: Civics and Faith told nothing more.
FLOORS = {"score": 25.0, "military": 40.0, "cities": 0.75, "techs": 5.0, "production": 8.0,
          "gold": 10.0, "science": 5.0, "culture": 5.0, "diplomacy": 1.0}
SHARES = ("tourists", "space")
INPUTS = [*FLOORS, *SHARES]
#: How many of them tell who builds like whom. A victory's last steps do not.
BUILDS = len(FLOORS)
#: The ones the forecast reads of everybody.
PUBLIC = [name != "production" for name in INPUTS]
#: The turn at which the coefficients are half the opening's and half the end's.
HALF_WAY = 80.0
#: How much of a difference in rating shows in who finishes ahead of whom.
PLACE_SCALE = 0.4
EVERY = 5
#: Table sizes with enough games to say how often CIVVIS wins at each level.
SIZES = (2, 6)
#: How many games one rating for CIVVIS at every level counts for beside a level's own.
START_PULL = 60.0
#: An expedition under way: how sure one arriving this turn is of the win, by how many
#: turns that wanes, and by how many the first is ahead of the next. Measured on 118
#: games of November and December 2026 that ended late, every turn of them, 89 with an
#: expedition: the log loss on those boards fell from 0.620 to 0.565 on games left out.
ARRIVAL = [0.99, 10.0, 1.0]
#: The first day whose games are read: CIVVIS was weaker in those before.
SINCE = "20261201"


# --- the recorded games --------------------------------------------------------


def number(value) -> float:
    return float(value) if isinstance(value, (int, float)) else float(len(value)) if isinstance(value, (list, dict)) else 0.0


def arrives(row: dict) -> float | None:
    """Turns until this player's expedition arrives at the speed shown, if one is under way."""
    points, needed, speed = (number(row.get(f"science_victory_points{part}")) for part in ("", "_needed", "_per_turn"))
    return math.ceil(max(needed - max(points, 0.0), 0.0) / speed) if needed > 0 and speed > 0 else None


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
            + number(row.get("science_victory_points")) / max(number(row.get("science_victory_points_needed")), 1.0),
            "arrives": arrives(row)}


def take(ledger: str, out: Path, *, player_calibration: bool = False) -> None:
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
            game = summary and game_of(name, json.loads(summary), blob, player_calibration=player_calibration)
            if game:
                rows.write(json.dumps(game) + "\n")
                kept += 1
    files.stdin.close()
    files.stdout.close()
    if files.wait():
        raise RuntimeError("git cat-file failed while extracting the games")
    print(f"{kept} games in {out}")


def game_of(name: str, summary: dict, blob, *, player_calibration: bool = False) -> dict | None:
    """One recorded game, or None where it says nothing of who wins against whom."""
    outcome, seat = summary.get("outcome") or {}, summary.get("seat") or {}
    level = str(summary.get("difficulty") or "").removeprefix("DIFFICULTY_").lower()
    players = seat.get("players") or 0
    # The player fit needs a binary result against stock opponents. An
    # elimination is a loss even when the eventual winner is unknown.
    eliminated = player_calibration and outcome.get("kind") == "defeat"
    if player_calibration and (players not in SIZES or summary.get("rival_mods_active", seat.get("rival_mods"))):
        return None
    victory = outcome.get("kind") == "victory" and 0 <= outcome.get("team", -1) < players
    if not (summary.get("configured") is True and (victory or eliminated) and level in LEVELS
            and seat.get("local_player") == 0 and seat.get("isolated_action_probes") is not True
            and summary.get("speed") == "GAMESPEED_ONLINE"):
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
    if not samples:
        return None
    game = {"run": name, "level": level, "players": players, "winner": -1 if eliminated else outcome["team"],
            "end": outcome["turn"], "victory": outcome.get("victory_type"), "samples": samples}
    if player_calibration:
        game.update(seed=seat.get("map_seed"), off=summary.get("victories_off") or [])
    return game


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
        self.arrives = np.full(shape, np.inf)
        self.whole, seen = np.zeros(shape, bool), {}
        self.out = np.zeros(shape, bool)
        for at, (index, sample) in enumerate(rows):
            for seat, told in enumerate(sample["seats"]):
                if told and told["cities"] is not None:
                    self.met[at, seat] = seen[index, seat] = True
                    self.whole[at, seat] = told["production"] is not None
                    if told.get("arrives") is not None:
                        self.arrives[at, seat] = told["arrives"]
                    self.inputs[at, seat] = [
                        *(math.log(max(told[name] or 0.0, 0.0) + floor) for name, floor in FLOORS.items()),
                        *(min(told[name], 2.0) for name in SHARES)]
                elif not told and seen.get((index, seat)):
                    self.out[at, seat] = True
        #: Somebody to compare with, and who is still in the game.
        self.alive = self.dealt[self.game] & ~self.out
        self.faced = self.met[:, 0] & (self.met & self.alive)[:, 1:].any(1)
        rivals = self.met & self.alive
        rivals[:, 0] = False
        mean = np.where(rivals[..., None], np.nan_to_num(self.inputs), 0).sum(1) / np.maximum(rivals.sum(1), 1)[:, None]
        self.inputs = np.where(self.met[..., None], self.inputs, mean[:, None])
        self.elo = np.repeat(np.array(list(LEVELS.values()))[self.level][:, None], self.most, 1)
        self.elo[:, 0] = 0.0  # `suggested` says
        self.weight = 10.0 / np.bincount(self.game)[self.game]
        self.fold = np.arange(len(games)) % FOLDS
        self.phase = self.turn / (self.turn + HALF_WAY)
        self.last = np.array([np.flatnonzero(self.game == game)[-1] for game in range(len(games))])

    def wide(self, elo: np.ndarray, person: int, rows: np.ndarray) -> np.ndarray:
        dealt = self.alive[rows]
        inputs = np.concatenate([(elo / PER_LOGIT)[..., None], self.inputs[rows][..., PUBLIC]], -1)
        inputs = np.where(dealt[..., None], inputs, 0.0)
        middle = inputs.sum(1, keepdims=True) / dealt.sum(1)[:, None, None]
        plays = np.zeros((*dealt.shape, 2))
        plays[:, person, 0] = 1.0
        plays[:, person, 1] = np.log(self.dealt[self.game[rows]].sum(1) - 1)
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
    bare[[0, half - 2, half - 1, half, 2 * half - 2, 2 * half - 1]] = 0
    worth = np.where(data.alive[data.last], data.wide(data.elo[data.game[data.last]], 0, data.last) @ bare, -1e6)
    worth = np.where(data.dealt, worth, np.nan)
    worth[np.arange(len(worth)), data.winner] = 1e6
    return worth


def fit_all(data: Recorded, train: np.ndarray) -> dict:
    # Whose empire is like whose: the AIs alone, those of one level as much as those of
    # another in any ten turns. CIVVIS wins with far smaller ones than its rating says.
    rows = np.flatnonzero(train[data.game] & (data.turn >= KNOTS[0]))
    games, seen, ten = data.game[rows], data.whole[rows], np.minimum(data.turn[rows] // 10, 20)
    seen = seen & (np.arange(data.most) > 0)
    even = np.zeros(seen.shape)
    for step in np.unique(ten):
        for level in range(len(LEVELS)):
            mine = (ten == step) & (data.level[games] == level)
            even[mine] = 1000.0 / len(LEVELS) / max(seen[mine].sum(), 30)
    inputs = np.concatenate([np.ones((*seen.shape, 1)), data.inputs[rows][..., :BUILDS]], -1)[seen]
    turn = np.repeat(data.turn[rows][:, None], data.most, 1)[seen]
    knots = (hat(turn)[:, :, None] * inputs[:, None, :]).reshape(len(turn), -1)
    target, even = data.elo[games][seen], even[seen]
    play = unshrunk(fit_play(knots, target, even, 1), knots, target, even, turn)
    model = {"play": play, "unsure": fit_unsure(knots, target, even, turn, play)}
    rows = np.flatnonzero(train[data.game] & data.faced)
    games = data.game[rows]
    # CIVVIS as a person is seen: rated by its empire. What it wins beyond that is what
    # playing to win is worth.
    elo = data.elo[games].copy()
    elo[:, 0] = suggested(data, model, 0, rows)[0]
    wide, dealt = data.wide(elo, 0, rows), data.alive[rows]
    win = fit_shares(wide, dealt, data.winner[games], data.weight[rows])
    final = ahead(closing(data, win))
    first, second, won, weight = [], [], [], []
    for rival in range(1, data.most):
        both = dealt[:, rival]
        first.append(wide[both, 0])
        second.append(wide[both, rival])
        won.append(final[games[both], 0, rival])
        weight.append(data.weight[rows][both] / (dealt.sum(1)[both] - 1))
    model["win"] = win
    model["order"] = fit_pairs(*map(np.concatenate, (first, second, won, weight)))
    return model


def suggested(data: Recorded, model: dict, seat: int, rows: np.ndarray) -> tuple:
    """The rating `seat`'s own empire suggests at these rows, how much that counts for
    beside the table it sits at, and how far off it may be."""
    games = data.game[rows]
    others = data.dealt[games].copy()
    others[:, seat] = False
    # The rivals of an AI are the AIs of its level, not CIVVIS.
    table = data.elo[games, seat] if seat else (data.elo[games] * others).sum(1) / others.sum(1)
    inputs = np.concatenate([np.ones((len(rows), 1)), data.inputs[rows, seat, :BUILDS]], -1)
    knots = hat(data.turn[rows])
    plays = 1000 + (inputs * (knots @ model["play"].reshape(len(KNOTS), -1))).sum(1)
    error = knots @ model["unsure"]
    trust = NEWCOMER**2 / (NEWCOMER**2 + error**2)
    return trust * plays + (1 - trust) * table, trust, error


def unshrunk(play, wide, elo, weight, turn) -> np.ndarray:
    """`play` made to read each level as that level on the average. Least squares draws
    everybody towards the middle of who was in the fit; the reading leans on the table
    the player sits at instead, and doing both would count the caution twice."""
    knots = hat(turn)
    both = np.concatenate([knots, knots * (elo - 1000.0)[:, None]], 1)
    line = np.linalg.solve((both * weight[:, None]).T @ both, both.T @ (weight * (wide @ play)))
    shift, slope = line[:len(KNOTS)], np.clip(line[len(KNOTS):], 0.25, 1.0)
    out = play.reshape(len(KNOTS), -1) / slope[:, None]
    out[:, 0] -= shift / slope
    return out.ravel()


def read(data: Recorded, model: dict, seat: int, rows: np.ndarray) -> dict:
    """`seat`'s reading as an unrated player who plays to win, at these rows."""
    games = data.game[rows]
    dealt, elo = data.dealt[games], data.elo[games].copy()
    own, trust, error = suggested(data, model, seat, rows)
    if seat:
        elo[:, 0] = suggested(data, model, 0, rows)[0]
    alive, ramp = data.alive[rows], np.clip((data.turn[rows] - 1) / RAMP, 0, 1) * data.faced[rows]
    sums = np.zeros((4, len(rows)))
    for off, part in ((-1.0, 1 / 6), (0.0, 2 / 3), (1.0, 1 / 6)):
        elo[:, seat] = own + off * np.sqrt(3 * trust) * error
        chance0, stands0 = (values[:, seat] for values in before(elo, dealt))
        wide = data.wide(elo, 0, rows)
        chance = shares(wide @ model["win"], alive)[1][:, seat]
        worth = np.where(dealt, np.where(alive, wide @ model["order"], -1e6), np.nan)
        stands = place(sigmoid(worth[:, :, None] - worth[:, None, :]))[:, seat]
        sums += part * np.stack([chance0, stands0, chance0 + ramp * (chance - chance0),
                                 stands0 + ramp * (stands - stands0)])
    chance0, stands0, chance, stands = sums
    won = (data.winner[games] == seat).astype(float)
    last = place(ahead(closing(data, model["win"])))[games, seat]
    best = np.where(np.arange(data.most) != seat, np.where(dealt, elo, 0), 0).max(1)

    def moved(chance, stands):
        delta, win, _ = change(chance, stands, chance0, stands0)
        return delta + chance * np.maximum(best - own - win, 0)

    return {"own": own, "chance": chance, "delta": moved(chance, stands), "final": moved(won, last)}


def arriving(arrives: np.ndarray, numbers) -> np.ndarray:
    """How sure each player is to win by the expedition it has under way."""
    sure, wanes, margin = numbers
    first = arrives.min(1, keepdims=True)
    under_way = np.isfinite(first)
    first = np.where(under_way, first, 0.0)
    near = np.where(np.isfinite(arrives), np.exp(-(arrives - first) / margin), 0.0)
    return np.where(under_way, sure * np.exp(-first / wanes) * near / np.maximum(near.sum(1, keepdims=True), 1e-300), 0.0)


# --- what comes of it ----------------------------------------------------------


def report_arrival(data: Recorded, model: dict) -> None:
    """What `ARRIVAL` makes of the boards with an expedition under way, each game as much
    as another, and the numbers that would do best."""
    rows = np.flatnonzero(np.isfinite(data.arrives).any(1) & data.faced)
    if not len(rows):
        return
    games, elo = data.game[rows], data.elo[data.game[rows]].copy()
    elo[:, 0] = suggested(data, model, 0, rows)[0]
    board = np.nan_to_num(shares(data.wide(elo, 0, rows) @ model["win"], data.alive[rows])[1])
    won, weight = data.winner[games], 1.0 / np.bincount(games)[games]

    def loss(numbers) -> float:
        due = arriving(data.arrives[rows], numbers) if numbers else np.zeros_like(board)
        chance = (due + (1 - due.sum(1, keepdims=True)) * board)[np.arange(len(rows)), won]
        return -(np.log(np.clip(chance, 1e-3, 1)) * weight).sum() / weight.sum()

    tried = [[0.99, wanes, margin] for wanes in (5.0, 7.0, 10.0, 14.0, 20.0, 30.0) for margin in (0.5, 1.0, 2.0, 4.0)]
    best = min(tried, key=loss)
    print(f"\nan expedition under way, {len(set(games))} games: log loss {loss(None):.3f} by the board alone,"
          f" {loss(ARRIVAL):.3f} with {ARRIVAL}, {loss(best):.3f} with the best tried, {best}")
    first, due = data.arrives[rows].min(1), data.arrives[rows].argmin(1)
    for low, high in ((0, 1), (2, 5), (6, 12), (13, 25)):
        mine = (first >= low) & (first <= high)
        if mine.any():
            print(f"  first due in {low:2} to {high:2} turns: it won {(won == due)[mine].mean():.2f} of {mine.sum()} boards")


def held_out(data: Recorded, seat: int) -> dict:
    told = {name: np.zeros(len(data.game)) for name in ("own", "chance", "delta", "final")}
    for fold in range(FOLDS):
        model = fit_all(data, data.fold != fold)
        rows = np.flatnonzero(data.fold[data.game] == fold)
        for name, values in read(data, model, seat, rows).items():
            told[name][rows] = values
    return told


def even(chance, players: int):
    """How far above each rival, in Elo, a player with this chance of winning is."""
    return PER_LOGIT * np.log(chance / (1 - chance) * (players - 1))


def fit_start(data: Recorded, train: np.ndarray) -> list:
    """Before a turn is played: how far CIVVIS is above one AI of each level, by the number
    of players. One rating for CIVVIS says most of it, and each level's own games the rest."""
    levels, out = np.array(list(LEVELS.values())), []
    size, won = data.dealt.sum(1), data.winner == 0
    for players in SIZES:
        games = np.array([(train & (size == players) & (data.level == at)).sum() for at in range(len(levels))])
        wins = np.array([(train & (size == players) & (data.level == at) & won).sum() for at in range(len(levels))])
        chance = lambda own: 1 / (1 + (players - 1) * np.exp((levels - own) / PER_LOGIT))
        own = max(np.arange(800.0, 2600.0, 5.0),
                  key=lambda own: (wins * np.log(chance(own)) + (games - wins) * np.log(1 - chance(own))).sum())
        out.append([players, even((wins + START_PULL * chance(own)) / (games + START_PULL), players)])
    return out


def started(start: list, level: np.ndarray, players: np.ndarray) -> np.ndarray:
    """The chance of winning CIVVIS sits down with, at these tables."""
    (few, low), (many, high) = start
    part = np.clip(np.log(players / few) / math.log(many / few), 0, 1)
    return 1 / (1 + (players - 1) * np.exp(-((1 - part) * low[level] + part * high[level]) / PER_LOGIT))


def report_start(data: Recorded) -> None:
    size, won = data.dealt.sum(1), data.winner == 0
    chance = np.zeros(len(won))
    for fold in range(FOLDS):
        mine = data.fold == fold
        chance[mine] = started(fit_start(data, ~mine), data.level[mine], size[mine])
    loss = lambda told: -np.where(won, np.log(told), np.log(1 - told)).mean()
    usual = np.array([won[size == players].mean() for players in size]).clip(0.01, 0.99)
    print(f"\n== before a turn is played: log loss {loss(chance):.3f}, by the number of players alone {loss(usual):.3f}")
    for players in SIZES:
        print(f"  {players} players, said and won: " + ", ".join(
            f"{name} {chance[mine].mean():.2f} {won[mine].mean():.2f}" for at, name in enumerate(LEVELS)
            for mine in [(size == players) & (data.level == at)]))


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
            mine = chosen[data.game] & data.whole[:, seat] & (data.turn >= low) & (data.turn < high)
            print(f"  {low:3}-{high:3}  {loss(told['chance'][mine], won[mine]):7.3f} {loss(rate[mine], won[mine]):13.3f}"
                  f" {told['chance'][mine].mean():7.2f} {won[mine].mean():5.2f} |          "
                  + " ".join(f"{mean(reading[mine & (level == at)]):8.0f}" for at in range(len(LEVELS)))
                  + f" | {mean(reading[mine & won]):5.0f} {mean(reading[mine & ~won]):5.0f}"
                  f" | {np.percentile(reading[mine], 1):.0f} to {np.percentile(reading[mine], 99):.0f}")
        end = (told["own"] + told["final"])[data.last]
        for label, true in (("won", True), ("lost", False)):
            mine = chosen & (won[data.last] == true) & data.whole[data.last, seat]
            print(f"  final, {label:4}  " + " ".join(f"{mean(end[mine & (data.level == at)]):8.0f}" for at in range(len(LEVELS)))
                  + f"   from {end[mine].min():.0f} to {end[mine].max():.0f}")


def rounded(values, digits: int) -> list[float]:
    return [round(float(value), digits) for value in values]


MARKS = "-- BEGIN fitted by tools/game_elo/civ6.py\n", "-- END fitted\n"


def as_lua(model: dict) -> str:
    """The model as `PlayerElo.lua` holds it, between its two marks."""
    row = lambda values: "{" + ", ".join(f"{value:g}" for value in values) + "}"
    halves = lambda name: ",\n        ".join(map(row, np.reshape(model[name], (2, -1))))
    lines = ["local model = (function() return {", f'    games = "{model["games"]:,}",',
             f"    -- {', '.join(model['floors'])}; then the way to a Culture and to a Science win",
             f"    floors = {row(model['floors'].values())}, halfWay = {model['half_way']:g},",
             f"    winGain = {model['win_gain']:g}, placeGain = {model['place_gain']:g}, placeScale = {model['place_scale']:g},"
             f" ramp = {model['ramp']:g}, newcomer = {model['newcomer']:g},",
             "    -- An expedition under way: how sure one arriving now is of the win, by how many turns that wanes, and the margin between two.",
             f"    arrival = {row(model['arrival'])},",
             "    -- The rating, those figures without production, playing to win, and that by the number of rivals.",
             "    -- In the opening, then at the end.",
             f"    win = {{{halves('win')}}},", f"    order = {{{halves('order')}}},",
             f"    knots = {row(model['knots'])},", f"    unsure = {row(model['unsure'])},",
             "    play = {" + ",\n        ".join(map(row, model["play"])) + "},", "} end)()"]
    return "\n".join(lines) + "\n"


def as_json(model: dict) -> str:
    """The same numbers for the page, a table to a line."""
    model = {**model, "levels": list(LEVELS.values())}
    lines = [f'"{name}": {json.dumps(value)}' for name, value in model.items()
             if name != "play"]
    rows = ",\n  ".join(map(json.dumps, model["play"]))
    return "{" + ",\n ".join([*lines, f'"play": [\n  {rows}]']) + "}\n"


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
    report_start(data)
    whole = fit_all(data, np.ones(len(data.games), bool))
    report_arrival(data, whole)
    names = ["elo", *np.array(INPUTS)[PUBLIC], "person", "crowd"]
    for label in ("win", "order"):
        for half, part in zip(("opening", "end"), whole[label].reshape(2, -1)):
            print(f"{label:>6} {half:8}" + " ".join(f"{name} {value:.2f}" for name, value in zip(names, part)))
    model = {"games": len(data.games), "floors": FLOORS, "half_way": HALF_WAY, "win_gain": WIN_GAIN,
             "place_gain": PLACE_GAIN, "place_scale": PLACE_SCALE, "ramp": RAMP, "newcomer": NEWCOMER,
             "arrival": ARRIVAL, "win": rounded(whole["win"], 3), "order": rounded(whole["order"], 3),
             "knots": KNOTS, "unsure": rounded(whole["unsure"], 0),
             "start": [[players, rounded(above, 0)] for players, above in fit_start(data, np.ones(len(data.games), bool))],
             "play": [rounded(row, 1) for row in whole["play"].reshape(len(KNOTS), -1)]}
    if not args.write:
        print(as_lua(model))
    else:
        text = LUA.read_text(encoding="utf-8")
        before, after = text.index(MARKS[0]) + len(MARKS[0]), text.index(MARKS[1])
        LUA.write_text(text[:before] + as_lua(model) + text[after:], encoding="utf-8")
        DATA.write_text(as_json(model), encoding="utf-8")
        print(f"wrote {LUA.relative_to(ROOT)} and {DATA.relative_to(ROOT)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

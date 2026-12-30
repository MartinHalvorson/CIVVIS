#!/usr/bin/env python3
"""Fit Game Elo, and the win odds it stands on, to self-play games of rated agents.

    cargo build --profile games --features developer-tools --bin odds_export
    target/games/odds_export --controller roster --brief true --every 5 --players 6 \\
        --map continents --games 1600 --jobs 8 --start-seed 71000000 > c6.jsonl
    python3 tools/game_elo/fit.py c6.jsonl t4.jsonl ... --write

What each number is for is in `docs/ELO.md`, "Game Elo". In short:

* `win` prices a living seat's board. Its shares over the table are the chance each
  seat wins from here. No input ever counts against a seat, so building more never
  lowers anybody's chance.
* `order` prices the same board for who finishes ahead of whom. The winner is ahead
  of everybody. The others stand by how close to winning the last board had them,
  which says more about how strong a player is than the final score does.
* `strength` is what a point of published rating, and of a difficulty's bonus, is worth
  at the table, and how much of either shows in who finishes ahead of whom.
* These three are made for each kind of table: by its size, by whether it is a person's
  (one seat against the site's own rivals) or one where anybody plays with a bonus the
  others lack, and by whether faith can win. A kind starts from what all the games say
  and moves as far as its own games push it.
* `play` reads an Elo off the board alone, for a player nothing has rated, and
  `unsure` is its standard error. Such a player is taken for one of its rivals' own
  level until the board says otherwise.

Games are split in five by seed. Every figure in the record is of games the fit that
made it never saw. The fit that ships is made on all of them.
"""
from __future__ import annotations

import argparse
import gzip
import json
import math
from pathlib import Path
import re
import sys
from typing import NamedTuple

import numpy as np

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "data" / "game_elo.json"
FORM = ROOT / "data" / "strategy_elo_form.json"
PER_LOGIT = 400 / math.log(10)
#: What the model reads of a living seat, and what is added before the logarithm so
#: that small opening numbers are not worlds apart. The order is `game_elo.rs`'s.
FLOORS = {"score": 25.0, "military": 40.0, "cities": 0.75, "techs": 5.0, "civics": 5.0,
          "production": 8.0, "gold": 10.0, "science": 5.0, "culture": 5.0, "faith": 5.0,
          "diplomacy": 1.0}
#: What it reads beside them: the player's rating, its difficulty's bonus, how soon it
#: can win (as a logarithm and as it is), and its Score where the turn limit decides.
INPUTS = ["elo", "bonus", *FLOORS, "clock", "far", "limit"]
#: A yield that only one victory is made of counts where that victory is on.
FOR = {"faith": "religious", "diplomacy": "diplomatic"}
#: A road nobody has a clock for is this many Online turns away.
FAR = 400.0
#: Turns of each speed in one at Online, by what things cost there.
STRETCH = {"online": 1.0, "quick": 1.34, "standard": 2.0, "epic": 3.0, "marathon": 6.0}
#: Turns the `play` coefficients are fitted at, straight lines between them.
KNOTS = [5.0, 15.0, 30.0, 50.0, 75.0, 100.0, 130.0, 170.0, 220.0]
#: How far a game moves a reading. See `docs/ELO.md`, "How far one game moves it".
WIN_GAIN, PLACE_GAIN = 220.0, 160.0
#: How far an unrated player may well be from the ratings of the rivals they chose to
#: sit down with. No recorded games say: it is a judgement (`docs/ELO.md`).
NEWCOMER = 350.0
#: How late each victory comes against its published clock: so many times the turns it
#: names, and so many more for each Online turn after `LATE_FROM`, up to as many as it
#: names. The roads not here are read as published. Before turn 125 three religious wins
#: in five said to be 10 to 20 turns off came about then, after turn 150 one in nine.
LATE, LATE_FROM = {"religious": (0.8, 0.25), "domination": (1.6, 0.0)}, 75.0
#: Turns over which the fitted forecast takes over from the odds before the game.
RAMP = 10.0
#: The sizes of table fitted. The engine takes the nearest.
SIZES = [2, 4, 6, 8]
#: How many games' worth of pull what all the games say has on one kind of table.
PULL = 30.0
#: The say that tables shaped like a person's have in what an unrated player's empire is
#: worth: one rated agent among house rivals. The other tables are nine seats in ten.
PERSON = 0.95
FOLDS = 5
PHASES = [(5, 25), (25, 50), (50, 75), (75, 100), (100, 125), (125, 150), (150, 251)]


def read(paths: list[str]) -> list[dict]:
    games, seen = [], set()
    for path in paths:
        opened = gzip.open if path.endswith(".gz") else open
        with opened(path, "rt", encoding="utf-8") as lines:
            for line in lines:
                game = json.loads(line)
                over_at_once = not any(1 < sample["turn"] < game["end_turn"] for sample in game["samples"])
                if game["seed"] in seen or over_at_once:
                    continue
                seen.add(game["seed"])
                game["set"] = Path(path).name.split(".")[0].split("-")[0]
                games.append(game)
    return games


def odds_before(game: dict, turn: float, now: list[float]) -> np.ndarray:
    """The odds the page gave before it had this forecast (`odds.rs`), which the recorded
    ones are where everybody is rated. With the site's own rivals at the table it took
    everybody for equals, so the ratings the recorder used come back out."""
    now = np.array(now)
    if "house" not in game["seats"]:
        return now
    limit = game["max_turns"] or 250 * STRETCH[game["speed"]]
    fade = 1 - 0.5 * min(turn / limit, 1.0)
    now = now * np.exp(-fade * (np.array(game["ratings"]) - 1500) / PER_LOGIT)
    return now / max(now.sum(), 1e-300)


def form_at(game: dict, forms: dict) -> dict[str, float]:
    """How strong each agent is now at the measured setup nearest to this table, by its
    players and then by the victories that can end it (`form.py`). `form` in `game_elo.rs`."""
    on = {name for name, told in game["victories"].items() if told}
    apart = lambda name: (abs(forms[name]["players"] - game["players"]),
                          len((set(forms[name]["victories"]) ^ on) - {"score"}), name)
    return forms[min(forms, key=apart)]["elo"]


class Kind(NamedTuple):
    """A kind of table. `docs/ELO.md`, "The forecast", says why these."""

    size: int
    bonus: bool = False
    faithless: bool = False
    #: One seat against the site's own rivals, bonuses or not: what a person sits down to.
    house: bool = False

    def __str__(self) -> str:
        return str(self.size) + " bonus" * self.bonus + " house" * self.house + " faithless" * self.faithless

    @classmethod
    def of(cls, game: dict, bonus: np.ndarray) -> Kind:
        house = game["seats"].count("house") >= game["players"] - 1
        return cls(min(SIZES, key=lambda size: abs(size - game["players"])), bool(np.ptp(bonus)) and not house,
                   not game["victories"].get("religious", False), house)


class Corpus:
    """One row a sampled turn, the seats of its table side by side."""

    def __init__(self, games: list[dict], ratings: dict[str, float], forms: dict,
                 unrated: dict[str, dict[str, float]] | None = None):
        self.games = games
        self.most = max(game["players"] for game in games)
        count = len(games)
        self.winner = np.zeros(count, int)
        self.elo = np.zeros((count, self.most))
        self.bonus = np.zeros((count, self.most))
        self.dealt = np.zeros((count, self.most), bool)
        rows = []
        for index, game in enumerate(games):
            seats = game["seats"]
            self.dealt[index, : len(seats)] = True
            self.elo[index, : len(seats)] = [ratings[seat] for seat in seats]
            self.bonus[index, : len(seats)] = [seat["handicap"] for seat in game["last"]["seats"]]
            last = game["last"]["seats"]
            self.winner[index] = game["winners"][0] if game["winners"] else max(
                range(len(last)), key=lambda seat: last[seat].get("score", -1))
            for sample in game["samples"]:
                if 1 < sample["turn"] < game["end_turn"]:
                    rows.append((index, sample["turn"], sample["seats"]))
        self.game = np.array([row[0] for row in rows])
        self.now = np.zeros((len(rows), self.most))
        self.board = self.boards(rows)
        for at, (index, turn, seats) in enumerate(rows):
            self.now[at, : len(seats)] = odds_before(games[index], turn, [seat["now"] for seat in seats])
        self.last = self.boards([(index, game["end_turn"], game["last"]["seats"])
                                 for index, game in enumerate(games)])
        self.kinds = [Kind.of(game, self.bonus[index][self.dealt[index]]) for index, game in enumerate(games)]
        #: How strong each agent is now at such a table, where nobody has a bonus and
        #: somebody chose who plays. Elsewhere nothing measured says it (`form.py`).
        self.form = np.full((count, self.most), np.nan)
        for index, game in enumerate(games):
            kind = self.kinds[index]
            if not (kind.bonus or kind.house):
                told = {name: by_size.get(str(kind.size), np.nan) for name, by_size in (unrated or {}).items()}
                told |= form_at(game, forms)
                self.form[index, : game["players"]] = [told.get(seat, np.nan) for seat in game["seats"]]
        #: Every game counts once, however long it went on.
        self.weight = 10.0 / np.bincount(self.game, minlength=count)[self.game]
        #: The seat whose rating is hidden where that is measured: the person's, where one
        #: rated agent sits with house rivals, and otherwise another each game.
        rated = [[at for at, seat in enumerate(game["seats"]) if seat != "house"] for game in games]
        self.alone = np.array([len(seats) == 1 for seats in rated])
        self.seated = np.array([seats[0] if alone else game["seed"] // FOLDS % game["players"]
                                for game, seats, alone in zip(games, rated, self.alone)])[self.game]
        self.fold = np.array([game["seed"] % FOLDS for game in games])

    def strengths(self, elo: np.ndarray, games: np.ndarray, hidden: int | None = None) -> np.ndarray:
        """What the forecast takes each seat's strength to be, in Elo points: its form where
        that is known. A seat without stands as far from the others as its rating in `elo`
        does from theirs."""
        form = self.form[games].copy()
        if hidden is not None:
            form[:, hidden] = np.nan
        known = ~np.isnan(form)
        lift = np.where(known, form - self.elo[games], 0).sum(1) / np.maximum(known.sum(1), 1)
        return np.where(known, form, elo + lift[:, None])

    def boards(self, rows: list[tuple]) -> dict[str, np.ndarray]:
        logs = np.zeros((len(rows), self.most, len(FLOORS)))
        soon = np.zeros((len(rows), self.most))
        alive = np.zeros((len(rows), self.most), bool)
        turn, left, scored = np.zeros(len(rows)), np.full(len(rows), FAR), np.zeros(len(rows))
        counts = np.ones((len(rows), len(FLOORS)))
        for at, (index, now, seats) in enumerate(rows):
            game = self.games[index]
            stretch, on = STRETCH[game["speed"]], game["victories"]
            turn[at] = now / stretch
            counts[at] = [on.get(FOR[name], False) if name in FOR else True for name in FLOORS]
            if game["max_turns"]:
                left[at] = min(max(game["max_turns"] - now, 0) / stretch, FAR)
            scored[at] = on.get("score", False)
            for place, seat in enumerate(seats):
                if not seat["alive"]:
                    continue
                alive[at, place] = True
                food, production, gold, science, culture, faith = seat["yields"]
                values = [seat["score"], seat["military"], seat["cities"], seat["techs"],
                          seat["civics"], production, gold, science, culture, faith, seat["dvp"]]
                logs[at, place] = [math.log(max(value, 0.0) + floor)
                                   for value, floor in zip(values, FLOORS.values())]
                # Nobody wins after the limit, so a seat with no road to a win is as far
                # from one as the limit is.
                over = max(turn[at] - LATE_FROM, 0.0)
                clocks = [times * away + min(more * over, away) for (times, more), away in
                          ((LATE.get(road, (1.0, 0.0)), max(clock - now, 0.0) / stretch)
                           for road, clock in seat["clocks"].items())]
                soon[at, place] = min([*clocks, left[at]])
        first = np.where(alive, soon, FAR).min(1)
        phase = turn / (turn + np.maximum(first, 1.0))
        # How much the Score decides: more as the limit nears, if nobody wins before it.
        limit = scored * np.sqrt(10.0 / (10.0 + left)) * np.exp((first - left) / 15.0) * (left < FAR)
        clocks = np.stack([-np.log(soon + 3.0), -soon / 25.0], -1)
        inputs = np.concatenate([logs * counts[:, None], clocks, (logs[..., 0] * limit[:, None])[..., None]], -1)
        return {"inputs": inputs, "plain": np.concatenate([logs, clocks], -1), "alive": alive, "turn": turn,
                "phase": phase}


def sigmoid(x: np.ndarray) -> np.ndarray:
    return 1.0 / (1.0 + np.exp(-np.clip(x, -60.0, 60.0)))


def shares(worth: np.ndarray, alive: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
    """Each seat's log share of the table, and the share."""
    worth = np.where(alive, worth, -1e9)
    top = worth.max(1, keepdims=True)
    total = np.exp(worth - top).sum(1, keepdims=True)
    logs = worth - top - np.log(total)
    return logs, np.exp(logs)


def spread(prior: np.ndarray, board: dict[str, np.ndarray]) -> np.ndarray:
    """The inputs against the living field, once for the opening and once for the end:
    a coefficient goes in a straight line from the one to the other."""
    alive = board["alive"][..., None]
    inputs = np.concatenate([prior, board["inputs"]], -1)
    middle = (inputs * alive).sum(1, keepdims=True) / alive.sum(1, keepdims=True)
    against = np.where(alive, inputs - middle, 0.0)
    phase = board["phase"][:, None, None]
    return np.concatenate([against * (1 - phase), against * phase], -1)


def rising(slope, curve, value, count: int, start=None) -> np.ndarray:
    """The least of a convex function with no coefficient below nought: Newton's steps on
    the ones that are free to move."""
    at = np.zeros(count) if start is None else start.copy()
    for _ in range(80):
        gradient, before = slope(at), value(at)
        free = ~((at <= 1e-9) & (gradient > 0))
        step = np.zeros(count)
        step[free] = -np.linalg.solve(curve(at)[np.ix_(free, free)], gradient[free])
        size = 1.0
        while size > 1e-8:
            moved = np.maximum(at + size * step, 0.0)
            if value(moved) <= before - 1e-12:
                break
            size /= 2
        else:
            return at
        gain, at = before - value(moved), moved
        if gain < 1e-6 * abs(before):
            return at
    return at


def fit_shares(inputs, alive, winner, weight, ridge=1.0, near=None) -> np.ndarray:
    """`win`: the shares under which the games' winners were likeliest. The ridge pulls
    the coefficients towards `near`, or nought."""
    rows, seats, count = inputs.shape
    near = np.zeros(count) if near is None else near
    flat, each = inputs.reshape(-1, count), np.arange(rows)
    won = np.zeros((rows, seats))
    won[each, winner] = 1.0

    def read(at):
        return shares((flat @ at).reshape(rows, seats), alive)

    def value(at):
        return -(weight * read(at)[0][each, winner]).sum() + ridge / 2 * (at - near) @ (at - near)

    def slope(at):
        return flat.T @ ((read(at)[1] - won) * weight[:, None]).ravel() + ridge * (at - near)

    def curve(at):
        share = read(at)[1]
        middle = np.einsum("ij,ijk->ik", share, inputs)
        return ((flat * (share * weight[:, None]).ravel()[:, None]).T @ flat
                - (middle * weight[:, None]).T @ middle + ridge * np.eye(count))

    return rising(slope, curve, value, count, near)


def fit_pairs(first, second, ahead, weight, ridge=1.0, near=None) -> np.ndarray:
    """`order`: the chance `first` finishes ahead of `second`."""
    inputs = first - second
    near = np.zeros(inputs.shape[1]) if near is None else near

    def value(at):
        worth = inputs @ at
        return (weight * (np.logaddexp(0, worth) - ahead * worth)).sum() + ridge / 2 * (at - near) @ (at - near)

    def slope(at):
        return inputs.T @ (weight * (sigmoid(inputs @ at) - ahead)) + ridge * (at - near)

    def curve(at):
        chance = sigmoid(inputs @ at)
        return (inputs * (weight * chance * (1 - chance))[:, None]).T @ inputs + ridge * np.eye(inputs.shape[1])

    return rising(slope, curve, value, inputs.shape[1], near)


def worth_of(corpus: Corpus, chosen: np.ndarray, near: tuple[float, float], give: float = 0.4,
             form: bool = True) -> list[float]:
    """What a point of rating, and a point of bonus, is worth over these tables. `near` is
    what to think before looking, give or take half as much again (`give`, as a logarithm).
    Without `form` it is the published rating's."""
    dealt, winner = corpus.dealt[chosen], corpus.winner[chosen]
    elo = corpus.strengths(corpus.elo, np.arange(len(chosen))) if form else corpus.elo
    middle = lambda x: np.where(dealt, x - (x * dealt).sum(1, keepdims=True) / dealt.sum(1, keepdims=True), 0)
    inputs = [middle(np.where(dealt, values[chosen], 0) / PER_LOGIT) for values in (elo, corpus.bonus)]
    each, best = np.arange(len(winner)), list(near)

    def loss(at: list[float]) -> float:
        told = shares(at[0] * inputs[0] + at[1] * inputs[1], dealt)[0][each, winner].sum()
        return -told + sum(math.log(value / start) ** 2 for value, start in zip(at, near)) / (2 * give**2)

    steps = np.exp(np.linspace(-1.5, 1.5, 61))
    for reach in (1.0, 1.0, 0.1, 0.1, 0.02):
        for which in range(2 if inputs[1].any() else 1):
            tried = [[value * step**reach if at == which else value for at, value in enumerate(best)] for step in steps]
            best = min(tried, key=loss)
    return best


def hat(turn: np.ndarray) -> np.ndarray:
    knots = np.array(KNOTS)
    turn = np.clip(turn, knots[0], knots[-1])
    at = np.clip(np.searchsorted(knots, turn, side="right") - 1, 0, len(knots) - 2)
    part = (turn - knots[at]) / (knots[at + 1] - knots[at])
    weights = np.zeros((len(turn), len(knots)))
    weights[np.arange(len(turn)), at] = 1 - part
    weights[np.arange(len(turn)), at + 1] = part
    return weights


def play_inputs(corpus: Corpus, board: dict, games: np.ndarray) -> np.ndarray:
    """What `play` reads of every seat: a level for each size of table, its board, its board
    against its living rivals', and the bonus the rivals have over it and it has itself."""
    alive, dealt, bonus = board["alive"].astype(float), corpus.dealt[games], corpus.bonus[games] / 100
    plain, count = board["plain"], np.maximum(alive.sum(1, keepdims=True) - alive, 1.0)
    rivals = ((plain * alive[..., None]).sum(1, keepdims=True) - plain * alive[..., None]) / count[..., None]
    theirs = ((bonus * dealt).sum(1, keepdims=True) - bonus) / np.maximum(dealt.sum(1, keepdims=True) - 1, 1)
    size = np.array([kind.size for kind in corpus.kinds])[games]
    level = np.repeat((size[:, None] == np.array(SIZES))[:, None, :].astype(float), alive.shape[1], 1)
    return np.concatenate([level, plain, plain - rivals, (theirs - bonus)[..., None], -bonus[..., None]], -1)


def play_rows(corpus: Corpus, elo: np.ndarray, rows: np.ndarray):
    """The living seats of the chosen rows as `play` reads them, with the rating of each."""
    board, seats = corpus.board, corpus.most
    chosen = board["alive"] & (board["turn"] >= KNOTS[0])[:, None] & np.isfinite(elo) & rows[:, None]
    inputs = play_inputs(corpus, board, corpus.game)[chosen]
    turn = np.repeat(board["turn"][:, None], seats, 1)[chosen]
    wide = (hat(turn)[:, :, None] * inputs[:, None, :]).reshape(len(turn), -1)
    weight, alone = corpus.weight.copy(), corpus.alone[corpus.game]
    say = [(weight[:, None] * chosen)[mine].sum() for mine in (alone, ~alone)]
    if min(say) > 0:
        weight *= np.where(alone, PERSON / say[0], (1 - PERSON) / say[1]) * sum(say)
    return wide, elo[chosen], np.repeat(weight[:, None], seats, 1)[chosen], turn


def fit_play(wide, elo, weight, levels: int, ridge=1.0) -> np.ndarray:
    """`play`: least squares on the published rating of whoever played the seat, no input
    counting against it. Only the levels, first at each knot, may go either way."""
    count = wide.shape[1]
    level = np.arange(count)[np.arange(count) % (count // len(KNOTS)) < levels]
    sign = np.concatenate([wide, -wide[:, level]], 1)
    curve_ = (sign * weight[:, None]).T @ sign + ridge * np.eye(sign.shape[1])
    pull = sign.T @ (weight * (elo - 1000.0))
    value = lambda at: at @ curve_ @ at / 2 - pull @ at + 1e9
    at = rising(lambda at: curve_ @ at - pull, lambda at: curve_, value, sign.shape[1])
    for _ in range(40):
        again = rising(lambda at: curve_ @ at - pull, lambda at: curve_, value, sign.shape[1], at)
        if np.abs(again - at).max() < 1e-6:
            break
        at = again
    out = at[:count].copy()
    out[level] -= at[count:]
    return out


def fit_unsure(wide, elo, weight, turn, play) -> np.ndarray:
    """The standard error of `play` at each knot."""
    knots = hat(turn)
    miss = (elo - 1000.0 - wide @ play) ** 2
    square = np.linalg.solve((knots * weight[:, None]).T @ knots, knots.T @ (weight * miss))
    return np.sqrt(np.maximum(square, 50.0**2))


# --- the reading, as `game_elo.rs` makes it -----------------------------------


def closing(corpus: Corpus, win: np.ndarray) -> np.ndarray:
    """How close to winning the last board had each seat, its rating left out. The winner
    is above everybody and whoever was out of the game below. `win` is each game's own."""
    blank = np.zeros((*corpus.last["alive"].shape, 2))
    worth = np.where(corpus.last["alive"], priced(spread(blank, corpus.last), win), -1e6)
    worth = np.where(corpus.dealt, worth, np.nan)
    worth[np.arange(len(worth)), corpus.winner] = 1e6
    return worth


def priced(wide: np.ndarray, weights: np.ndarray) -> np.ndarray:
    """What each row's own weights make of its seats."""
    return np.einsum("ijk,ik->ij", wide, weights)


def ahead(worth: np.ndarray) -> np.ndarray:
    gap = worth[:, :, None] - worth[:, None, :]
    return np.where(np.isnan(gap), np.nan, np.where(gap > 0, 1.0, np.where(gap < 0, 0.0, 0.5)))


def place(chance: np.ndarray) -> np.ndarray:
    """The mean chance of being ahead, over the others at the table."""
    others = ~np.eye(chance.shape[1], dtype=bool)[None] & ~np.isnan(chance)
    return np.where(others, chance, 0).sum(2) / np.maximum(others.sum(2), 1)


def change(chance, stands, chance0, stands0):
    """What a reading adds to the player's own Elo, what a win would, and what a loss from
    here would leave. Whoever wins has beaten everybody, so nobody beats fewer than it wins."""
    stands0, stands = np.maximum(stands0, chance0), np.maximum(stands, chance)
    win = WIN_GAIN * (1 - chance0) + PLACE_GAIN * (1 - stands0)
    left = np.clip((stands - chance) / np.maximum(1 - chance, 1e-9), 0, 1)
    loss = np.maximum(WIN_GAIN * chance0 + PLACE_GAIN * (stands0 - left), 0.0)
    return chance * win - (1 - chance) * loss, win, -loss


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("games", nargs="+")
    parser.add_argument("--write", action="store_true", help=f"write {OUT.relative_to(ROOT)}")
    parser.add_argument("--check", action="store_true",
                        help="only compare the readings the engine wrote beside the games with the ones made here")
    parser.add_argument("--record", help="write the measurements here as JSON")
    args = parser.parse_args()
    from report import check, measure  # beside this file
    forms = json.loads(FORM.read_text(encoding="utf-8"))
    if args.check:
        return check(read(args.games), json.loads(OUT.read_text(encoding="utf-8")), forms)
    published = json.loads((ROOT / "data" / "strategy_elo.json").read_text(encoding="utf-8"))
    model, record = measure(read(args.games), published, forms)
    if args.record:
        Path(args.record).write_text(json.dumps(record, indent=1) + "\n", encoding="utf-8")
    if args.write:
        # A row of numbers to a line: the page carries this file.
        text = re.sub(r"\[[^][{}]*\]", lambda row: "".join(row[0].split()), json.dumps(model, indent=1))
        OUT.write_text(text + "\n", encoding="utf-8")
        print(f"wrote {OUT.relative_to(ROOT)}")
    return 0


if __name__ == "__main__":
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    raise SystemExit(main())

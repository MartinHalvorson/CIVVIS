#!/usr/bin/env python3
"""Fit the published victory clocks to exported games and write them where the engine reads them.

    cargo run --release --features developer-tools --bin clock_export -- \\
        --field site --games 600 --jobs 6 > site.jsonl          # and other tables, and --field screen
    cargo run --release --features developer-tools --bin odds_export -- \\
        --replay RUN --every 5 --clock-growth 1.5 >> host.jsonl    # a recorded game of Civilization VI
    python3 tools/victory_clock_fit/fit.py site.jsonl mix/*.jsonl screen.jsonl --mirror host.jsonl --write

Two fits are made, the same way. One is of the games the engine played itself: every game of
the site's pool of agents, at whatever table it was played. The other (`--mirror`) is of
recorded games of Civilization VI replayed through the engine's mirror, where every seat but
one is the game's own rival and is seen only through what the game publishes.

The table's shape (seats, speed, difficulty) is one of the readings. The games are split in
five by seed, and each game is scored by clocks fitted on the other four parts, beside the
clocks the forecaster alone gives; the table that ships is fitted on every game. A shape is
published to (`TABLES` and `MIRROR_TABLES` in clock_model.rs) when the games of its size, of
its speed and of its difficulty were each closer to their real endings by the fitted clocks
than by the forecaster's, and each two of its three values were played together. That last
is waived for a kind of pair (a size with a speed, say) when the engine's own games show it
is not needed: every pair's games scored by clocks fitted on games that never had the two
together, and still the closer. A road keeps its fitted clock only if enough games were won
by it at a size the fit is carried to. The record of all of it is `clock_model.json`.

Games of another pool (`--field screen`) are scored and never fitted on.

Two more things are scored and never fitted on, and each widens where the engine publishes a
fit by a rule of its own. Mirrored games at a table the mirror's own fit is not published at
are read by the fit of the engine's own games, and the table borrows that fit where it read
closer beyond chance (`borrowed`, `MIRROR_BORROWED_TABLES`). Games of a setup of the player's
own (`--setups`: another size of map, a later era, a turn limit of its own) are read by the
shipped clocks, and the fit is published as far from the recorded setup as every value on
the way read closer (`setups`, the switches in clock_model.rs). Games with two or three of
those at once are read the same way, and the fit speaks for as many at once as every
combination played read closer (`together`).

`--played-record RECORD` keeps the fit of the engine's own games as RECORD holds it and makes
the rest again: the mirror's fit, the borrowed tables and the setups. It needs no game of the
engine's own, and is how the mirror's fit follows the games of Civilization VI a machine
records (`host_runs.py`).

`--values-unseen FILE...` are games with values of a setting that is carried at any value
and that no game of the fit has (teams of unequal size, a turn limit several times the
speed's own). They are kept out of every fit and read by the one the gate names for them
(`unseen_values`): the record of whether what is published there bears out.

`--conquest FILE...` (with `--played-games`) are games of the engine's own that only conquest
can win: `clock_export --players 2 --victories domination`, or `domination,score`. The
Domination regime is fitted on them apart from every other fit, once for a table of two and
once for a table of three (`conquest`; `CONQUEST_MODELS`, `CONQUEST_OF_THREE_MODELS`), and
published for such games at the tables whose games read closer by it (`CONQUEST_TABLES`,
`CONQUEST_OF_THREE_TABLES`). No other fit is made on them. Such games with a setup of the
player's own among them are fitted on too, the setup among the readings, and each is read by
a fit made without its part: how far a fit is carried to a setup (`CONQUEST_REACH`,
`CONQUEST_OF_THREE_REACH`).
"""
import argparse
import itertools
import json
import multiprocessing
import os
import pickle
import sys

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import corpus as C      # noqa: E402
import emit             # noqa: E402
import fitting          # noqa: E402
import score            # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(os.path.dirname(HERE))
JSON_PATH = os.path.join(HERE, "clock_model.json")
RUST_PATH = os.path.join(REPO, "src", "ai", "advanced", "victory_portfolio", "clock_model.rs")

# Hidden units for each regime; none is a straight line.
HIDDEN = {
    "science_flight": 0, "science_build": 8, "culture": 8, "religion": 8,
    "religion_open": 4, "diplomacy": 8, "diplomacy_open": 4, "domination": 4,
    "science_unseen": 0, "science_unmet": 0,
}
# A regime with fewer winners' rows than this, or with winners from fewer games, keeps the
# forecaster's own clock.
FEWEST_WINNERS = 60
FEWEST_WINNING_GAMES = 20
# The starts a shipped network is fitted from (the likeliest is kept), and the starts tried
# while a censored weight is being chosen.
SEEDS = (1, 2, 3, 4)
CHOOSING_SEEDS = (1, 2)
# What a seat that did not win by a road counts for in that road's fit: chosen road by road on
# games set aside in the first study (docs/eval/2026-12-22-victory-clock-self-play-fit.md),
# before any game at another table was played. `--choose` chooses again.
WEIGHTS = {"science_flight": 0.02, "science_build": 0.02, "culture": 0.05, "religion": 0.2,
           "religion_open": 0.2, "diplomacy": 0.03, "diplomacy_open": 0.03, "domination": 0.05}
# A regime read since those were chosen takes its road's: a Science road read from no city
# of the seat's (`science_unseen`) counts a seat that did not win by it as the Science
# regimes do.
LATER_WEIGHTS = {"science_unseen": WEIGHTS["science_build"],
                 "science_unmet": WEIGHTS["science_build"]}
# A mirrored game's rivals are seen through a handful of published figures and there are a
# hundred and some games of them: a straight line for every regime.
MIRROR_HIDDEN = {regime: 0 for regime in HIDDEN}
# The parts the games are split in: each is scored by clocks fitted on the others.
FOLDS = 5
# A size, a speed or a difficulty is carried when at least this many of its games were scored
# and the fitted clocks were the closer on them; a shape is published to when its three are
# carried and every two of them were played together in at least FEWEST_TOGETHER games,
# unless that kind of pair was shown not to need it (`pairs_apart`).
FEWEST_GAMES = 40
FEWEST_TOGETHER = 8
# A mirrored table the mirror's own fit is not published at borrows the fit of the engine's
# own games when that fit is published there, at least this many mirrored games were recorded
# there, and over those games the whole 95% interval of what the borrowed clocks take off the
# forecaster's is above zero, for the winner's own clock and for the soonest clock. The
# borrowed fit never saw a mirrored game: nothing is fitted to the games it is judged on, so
# fewer of them will do than a fit of their own asks for, and the interval does the judging.
FEWEST_BORROWED = 15
# A lent table is read through a line of its own on a road once this many of the table's
# mirrored games were won on that road.
FEWEST_WON_FOR_A_LINE = 5


def won_by(corpus, games, regime):
    """How many of `games` were won by a regime's road, and how many rows of the regime the
    winners left."""
    _, _, _, obs, game = corpus.regime(regime)
    rows = games[game] & obs
    return len(np.unique(game[rows])), int(rows.sum())


def eligible(corpus, games):
    """The regimes enough of `games` were won by for a fit; any other keeps the forecaster."""
    out = []
    for regime in emit.REGIMES:
        won, rows = won_by(corpus, games, regime)
        if rows >= FEWEST_WINNERS and won >= FEWEST_WINNING_GAMES:
            out.append(regime)
    return out


def fit_models(corpus, games, weight, seeds=SEEDS, hidden=HIDDEN, epochs=120, log=None,
               game_weight=None, only=None, whole=()):
    """The model of every regime in `only` (every eligible one by default), fitted on the rows
    of `games` (a mask over the corpus's games). `game_weight` is what each game's rows count
    for; one is the default. The readings named in `whole` are held to all of the range they
    were seen in (`fitting.frame`)."""
    models = {}
    game_weight = np.ones(len(corpus.games)) if game_weight is None else np.asarray(game_weight)
    games = games & (game_weight > 0)
    for regime in eligible(corpus, games) if only is None else only:
        _, x, y, obs, game = corpus.regime(regime)
        rows = games[game]
        if not obs[rows].any():
            continue
        w = weight[regime] if isinstance(weight, dict) else weight
        model = fitting.fit_regime(x[rows], y[rows], obs[rows], w, hidden=hidden[regime],
                                   seeds=seeds, epochs=epochs, row_weight=game_weight[game[rows]],
                                   whole=[corpus.names[regime].index(name) for name in whole])
        model["readings"] = [corpus.names[regime][i] for i in model["index"]]
        models[regime] = emit.tidy(model)
        if log:
            starts = ", ".join(f"{start} {value:.4f}" for start, value in model["likelihood"].items())
            log(f"  {regime}: {model['rows']} rows, {model['winners']} of them winners', "
                f"sigma {model['sigma']:.3f}" + (f"; start {model['seed']} of {starts}" if starts else ""))
    return models


def predicted(corpus, model, regime, samples):
    """One regime's clock for its rows among `samples` (a mask over samples): the sample ids
    and the turns left, in each game's own turns."""
    rows = corpus.rows[regime]
    keep = samples[rows["sample"]]
    sid = rows["sample"][keep]
    return sid, fitting.turns(model, rows["x"][keep]) * corpus.stretch(sid)


def assemble(corpus, turns, regimes):
    """Every sample's clocks with the fitted roads of `regimes` replaced by `turns` (regime ->
    a clock for every sample, nan where it has none) and every other road as exported."""
    out = corpus.published.copy()
    for road in {C.ROAD[C.REGIME_ROAD[regime]] for regime in regimes}:
        out[:, road] = np.nan
    for regime in regimes:
        has = np.isfinite(turns[regime])
        out[has, C.ROAD[C.REGIME_ROAD[regime]]] = turns[regime][has]
    return out


# The turns a road may wait behind a seat's soonest (`behind`), the ones tried.
WAITS = tuple(range(0, 45, 5))


def behind(corpus, clocks, own, wait):
    """`clocks` with the wait of a game that asks more than one victory of its winner. A seat
    there finishes one road and then the next, and the fit, which reads each road on its own,
    calls the later ones early. So of the roads the fit gives a seat a clock on (`own`), the
    ones it has finished apart, each behind the soonest waits `wait` turns, at the fitted
    speed, for every road ahead of it that the seat has to finish first. A seat one road short
    of winning has none ahead: a game of one victory reads as it did."""
    done = (corpus.done >= 0) & (corpus.done < corpus.sample["turn"][:, None])
    short = corpus.need[corpus.sample["game"]] - done.sum(axis=1)
    rows = np.flatnonzero(short > 1)
    if not wait or not len(rows):
        return clocks
    mine = np.where(own[rows] & ~done[rows] & np.isfinite(clocks[rows]), clocks[rows], np.inf)
    rank = np.argsort(np.argsort(mine, axis=1, kind="stable"), axis=1, kind="stable")
    ahead = np.minimum(rank, short[rows, None] - 1)
    out = clocks.copy()
    out[rows] = np.where(np.isfinite(mine), mine + wait * ahead * corpus.stretch(rows)[:, None],
                         clocks[rows])
    return out


def wait_behind(corpus, clocks, own, part, log):
    """The wait of `behind`, chosen by the end of the game: of `WAITS`, the one with the
    smallest mean miss of the soonest clock on the games that ask two victories. A game is
    read with the wait chosen without its part of the games. Returns the record's entry and
    the clocks with every part's wait."""
    game_of = corpus.sample["game"]
    two = corpus.need == 2
    waited = {wait: behind(corpus, clocks, own, wait) for wait in WAITS}

    def end(wait, games):
        return score.measure(corpus, waited[wait], games[game_of])["phases"]["all"]["mean"]

    def chosen(games):
        return min(WAITS, key=lambda wait: (round(end(wait, games), 6), wait))

    out = {"waits": list(WAITS), "games": int(two.sum()), "turns": 0, "parts": [], "end": {}}
    shown = clocks.copy()
    if two.any():
        out["end"] = {str(wait): end(wait, two) for wait in WAITS}
        out["turns"] = chosen(two)
        for k in range(FOLDS):
            others = two & (part != k)
            out["parts"].append(chosen(others) if others.any() else 0)
            rows = (part == k)[game_of]
            shown[rows] = waited[out["parts"][-1]][rows]
    log(f"  a road behind a seat's soonest waits {out['turns']} turns for each ahead of it "
        f"(by part {out['parts']}; the end's mean miss by wait {({k: round(v, 1) for k, v in out['end'].items()})})")
    return out, shown


def clocks(corpus, models):
    """Every sample's clocks as the engine would publish them with `models`: the fitted roads
    replaced, the others as exported."""
    out = corpus.published.copy()
    for road in {C.ROAD[C.REGIME_ROAD[regime]] for regime in models}:
        out[:, road] = np.nan
    for regime, model in models.items():
        rows = corpus.rows[regime]
        sid = rows["sample"]
        if len(sid):
            out[sid, C.ROAD[C.REGIME_ROAD[regime]]] = fitting.turns(model, rows["x"]) * corpus.stretch(sid)
    return out


def checks(corpus, models, each=6):
    """A few rows of readings from the corpus and the turns the shipped model gives them."""
    out = []
    for regime, model in models.items():
        x = corpus.rows[regime]["x"]
        if not len(x):
            continue
        picks = np.unique(np.linspace(0, len(x) - 1, each).astype(int))
        for row, answer in zip(x[picks], fitting.turns(model, x[picks])):
            out.append({"regime": regime, "readings": [float(v) for v in row], "turns": float(answer)})
    return out


AXES = {
    "seats": lambda game: str(game["players"]),
    "speed": lambda game: game["speed"],
    "difficulty": lambda game: game["difficulty"],
    "map": lambda game: game["map"],
    "victories_off": lambda game: game["off"],
}


def summary(corpus, mine):
    """The games fitted on: how many, how they ended, and how many along every axis."""
    counts = {"pools": {}, "endings": {}}
    counts.update({axis: {} for axis in AXES})
    for game, fitted in zip(corpus.games, mine):
        if not fitted:
            continue
        counts["pools"][game["pool"]] = counts["pools"].get(game["pool"], 0) + 1
        ending = str(game["victory"])
        counts["endings"][ending] = counts["endings"].get(ending, 0) + 1
        for axis, of in AXES.items():
            counts[axis][of(game)] = counts[axis].get(of(game), 0) + 1
    return counts


def brief(measured):
    """The figures a table of many rows has room for."""
    table = measured["phases"]["all"]
    return {"winner": measured["winner_mean"], "winner_median": measured["winner_median"],
            "unpriced": measured["winner_unpriced"], "soonest": table["mean"],
            "bias": table["bias"], "right": table["right"],
            "roads": {road: scores["mean"] for road, scores in measured["roads"].items() if scores["n"]}}


def by_axis(corpus, clocks, fitted):
    """Along every axis, each value's games scored before and after."""
    out = {}
    game_of = corpus.sample["game"]
    for axis, of in AXES.items():
        values = np.array([of(game) for game in corpus.games])
        out[axis] = {}
        for value in sorted(set(values[fitted])):
            games = fitted & (values == value)
            rows = games[game_of]
            out[axis][value] = {"games": int(games.sum()),
                                "before": brief(score.measure(corpus, corpus.published, rows)),
                                "after": brief(score.measure(corpus, clocks, rows))}
    return out


def carried(scores):
    """Whether the fitted clocks were the closer on a group of games, and the group is big
    enough to say so."""
    before, after = scores["before"], scores["after"]
    return (scores["games"] >= FEWEST_GAMES and after["winner"] < before["winner"]
            and after["soonest"] < before["soonest"])


# The three pairs of axes a shape's values come in, and where a game keeps each axis.
KINDS = ("seats with speed", "seats with difficulty", "speed with difficulty")
OF_GAME = {"seats": "players", "speed": "speed", "difficulty": "difficulty"}


def pairs(seats, speed, level):
    """The three pairs of one shape's values, as the record keys them, in the order of KINDS."""
    return (f"seats {seats}, {speed}", f"seats {seats}, {level}", f"{speed}, {level}")


def closer_apart(scores):
    """Whether a kind of pair was shown not to need playing together: its games, scored by
    clocks fitted on games none of which had the two values together, were the closer by the
    fitted clocks, by more than the games' own spread allows for chance."""
    gain = scores["interval"]
    return (scores["games"] >= FEWEST_GAMES and gain["winner_mean"]["gain"][0] > 0
            and gain["soonest_mean"]["gain"][0] > 0)


def published_shapes(rule, limits, levels):
    """The shapes a record's rule publishes to, as [seats, turn limit, level]: every size,
    speed and difficulty carried, and each two of the three played together unless that kind
    of pair was shown not to need it."""
    needed = [KINDS.index(kind) for kind in rule["together_needed"]]
    out = []
    for seats in rule["seats"]:
        for speed in rule["speeds"]:
            for level in rule["difficulties"]:
                met = pairs(seats, speed, level)
                if all(rule["together"].get(met[kind], 0) >= rule["fewest_together"] for kind in needed):
                    out.append([seats, limits[speed], levels.index(level)])
    return out


def tables(corpus, fitted, axes, apart=None):
    """The rule the fit is published by, and the shapes it comes to. `apart` is the study of
    pairs never played together (`pairs_apart`), where one was made."""
    limits = {game["speed"]: int(game["pace"]) for game in corpus.games}
    keep = {axis: [value for value, scores in axes[axis].items() if carried(scores)]
            for axis in ("seats", "speed", "difficulty")}
    together = {}
    for game, mine in zip(corpus.games, fitted):
        if mine:
            for pair in pairs(game["players"], game["speed"], game["difficulty"]):
                together[pair] = together.get(pair, 0) + 1
    rule = {"seats": sorted(int(v) for v in keep["seats"]),
            "speeds": sorted(keep["speed"], key=lambda name: limits[name]),
            "difficulties": sorted(keep["difficulty"], key=C.LEVELS.index),
            "fewest_games": FEWEST_GAMES, "fewest_together": FEWEST_TOGETHER,
            "together_needed": [kind for kind in KINDS
                                if apart is None or kind not in apart or not closer_apart(apart[kind])],
            "together": together, "turn_limits": limits}
    rule["published"] = published_shapes(rule, limits, C.LEVELS)
    return rule


def pair_parts(corpus, mine, kind):
    """For one kind of pair, the part each game's pair of values falls in: a pair's games are
    all in one part, the pairs with the most games dealt first to whichever part has the
    fewest, so the parts come out even. The stock table's own pair is in none (-1): most of
    the games are of it, and it is fitted on every time. So is a game that is not `mine`."""
    first, second = (OF_GAME[axis] for axis in kind.split(" with "))
    stock = dict(zip(("players", "pace", "difficulty"), C.STOCK))
    stock["speed"] = next(name for name, limit in C.SPEED_LIMITS.items() if limit == stock["pace"])
    keys = [(game[first], game[second]) for game in corpus.games]
    counts = {}
    for key, fitted in zip(keys, mine):
        if fitted and key != (stock[first], stock[second]):
            counts[key] = counts.get(key, 0) + 1
    part_of, sizes = {}, [0] * FOLDS
    for key in sorted(counts, key=lambda key: (-counts[key], str(key))):
        part_of[key] = sizes.index(min(sizes))
        sizes[part_of[key]] += counts[key]
    return np.array([part_of.get(key, -1) if fitted else -1 for key, fitted in zip(keys, mine)])


def pairs_apart(corpus, mine, weight, hidden, regimes, jobs, log):
    """Whether the fit carries to a shape whose values it never saw together. For each kind
    of pair in turn, the games of a pair are scored by clocks fitted on games none of which
    had the two values together (each value alone they did have)."""
    out = {}
    game_of = corpus.sample["game"]
    for kind in KINDS:
        part = pair_parts(corpus, mine, kind)
        if (part >= 0).sum() < FEWEST_GAMES:
            continue
        # Fifteen fits, each from the two starts and the sixty epochs a weight is chosen
        # with: a little further from the games than the shipped fit, never closer.
        fitted, _ = fit_parts(corpus, mine, part, weight, hidden, regimes, jobs, lambda line: None,
                              whole=False, how={"seeds": CHOOSING_SEEDS, "epochs": 60})
        turns = {regime: np.full(len(game_of), np.nan) for regime in regimes}
        for k, trained in enumerate(fitted):
            for regime, model in trained.items():
                sid, left = predicted(corpus, model, regime, (part == k)[game_of])
                turns[regime][sid] = left
        out[kind] = scored(corpus, assemble(corpus, turns, regimes), part >= 0,
                           f"{kind}, never fitted on together", log)
        keys = {(game[OF_GAME[kind.split(' with ')[0]]], game[OF_GAME[kind.split(' with ')[1]]])
                for game, k in zip(corpus.games, part) if k >= 0}
        out[kind]["pairs"] = len(keys)
        log(f"  {len(keys)} pairs; {'the fit carries: these need not be played together' if closer_apart(out[kind]) else 'the fit does not carry: these must be played together'}")
    return out


def loss(measured):
    """What a censored weight is chosen to make small: close for the seat that wins, and close
    and level for the turn the game ends."""
    table = measured["phases"]["all"]
    return measured["winner_mean"] + table["mean"] + abs(table["bias"])


ROAD_REGIMES = {
    "science": ["science_flight", "science_build", "science_unseen", "science_unmet"],
    "culture": ["culture"],
    "religious": ["religion", "religion_open"], "diplomatic": ["diplomacy", "diplomacy_open"],
    "domination": ["domination"],
}


def choose_weight(corpus, train_games, grid, log):
    """The censored weight of every regime, chosen on a fifth of the training games set aside:
    first one weight for all of them, then each road's own with the others held."""
    tune = train_games & C.set_aside(corpus.seed)
    fit = train_games & ~tune
    tune_samples = tune[corpus.sample["game"]]
    fitted = {}                       # (regime, weight) -> model, so nothing is fitted twice

    def measured(weights):
        models = {}
        for regime, weight in weights.items():
            if (regime, weight) not in fitted:
                one = fit_models(corpus, fit, weight, seeds=CHOOSING_SEEDS, epochs=60, only=[regime])
                fitted[(regime, weight)] = one.get(regime)
            if fitted[(regime, weight)] is not None:
                models[regime] = fitted[(regime, weight)]
        return score.measure(corpus, clocks(corpus, models), tune_samples)

    best = None
    for weight in grid:
        m = measured({regime: weight for regime in emit.REGIMES})
        log(f"  every road {weight}: winner's clock {m['winner_mean']:.2f}, soonest clock "
            f"{m['phases']['all']['mean']:.2f} (bias {m['phases']['all']['bias']:+.1f}), loss {loss(m):.2f}")
        if best is None or loss(m) < best[0]:
            best = (loss(m), weight)
    weights = {regime: best[1] for regime in emit.REGIMES}
    lowest = best[0]
    for road, regimes in ROAD_REGIMES.items():
        for weight in grid:
            trial = dict(weights, **{regime: weight for regime in regimes})
            if trial == weights:
                continue
            m = measured(trial)
            if loss(m) < lowest - 0.02:
                lowest, weights = loss(m), trial
                log(f"  {road} {weight}: winner's clock {m['winner_mean']:.2f}, soonest clock "
                    f"{m['phases']['all']['mean']:.2f} (bias {m['phases']['all']['bias']:+.1f}), loss {lowest:.2f}")
    return weights


# What the workers of one study fit from: set before they are forked, so no game is copied.
_STUDY = {}


def _fit_part(k):
    """One part's models (every game's, for `None`), and what the fit had to say."""
    corpus, mine, part, weight, hidden, regimes, how = _STUDY["args"]
    said = []
    games = mine if k is None else mine & (part != k)
    return fit_models(corpus, games, weight, hidden=hidden, only=regimes, log=said.append, **how), said


def fit_parts(corpus, mine, part, weight, hidden, regimes, jobs, log, whole=True, how=None):
    """The models of every part and (with `whole`) of all the games together, `jobs` of them
    at a time. A fit is seeded, so the answer is the same however many are made at once.
    `how` is passed to `fit_models`: the starts and the epochs of a study that fits many."""
    _STUDY["args"] = (corpus, mine, part, weight, hidden, regimes, how or {})
    tasks = list(range(FOLDS)) + ([None] if whole else [])
    if jobs > 1:
        with multiprocessing.get_context("fork").Pool(min(jobs, len(tasks))) as pool:
            made = pool.map(_fit_part, tasks)
    else:
        made = [_fit_part(k) for k in tasks]
    for k, (_, said) in zip(tasks, made):
        log("fitting on every game for the table that ships:" if k is None
            else f"part {k + 1} of {FOLDS}: fitting on the other parts")
        for line in said:
            log(line)
    return [models for models, _ in made[:FOLDS]], made[-1][0] if whole else None


def scored(corpus, apart, games, name, log):
    """A group of games by the forecaster's clocks and by the fitted ones."""
    rows = games[corpus.sample["game"]]
    out = {"games": int(games.sum()), "before": score.measure(corpus, corpus.published, rows),
           "after": score.measure(corpus, apart, rows),
           "interval": score.intervals(corpus, corpus.published, apart, rows)}
    score.show(f"{name}: {out['games']} games, the forecaster's clocks", out["before"])
    score.show(f"{name}: fitted without them", out["after"])
    for key, label in (("winner_mean", "winner's own clock"), ("soonest_mean", "soonest clock")):
        b, a, g = (out["interval"][key][arm] for arm in ("before", "after", "gain"))
        log(f"  {label}, 95% over games: {b[0]:.1f}-{b[1]:.1f} before, {a[0]:.1f}-{a[1]:.1f} after, "
            f"{g[0]:.1f}-{g[1]:.1f} taken off")
    return out


def roads_left(corpus, turns, regimes, mine, log):
    """The roads whose fitted clocks read `mine` further out than the forecaster's do, each
    with what it was read as. Enough games won by a road make its regimes eligible, and say
    nothing of whether the clocks fitted on them are any good: a road with twenty winners in
    all, most of them at one table, can be fitted and read every other table worse, and one
    such road would take every size out of what the fit is carried to. So each road is held
    against the forecaster on its own, every other road's fitted clocks in place: it is left
    when the seats that won by it are read further out by its clocks than by the forecaster's
    where the forecaster has one, or when the table's soonest clock is further out with its
    clocks than with the forecaster's on that road."""
    rows = mine[corpus.sample["game"]]
    whole = score.measure(corpus, assemble(corpus, turns, regimes), rows)
    left = {}
    for road in C.ROADS:
        own = [regime for regime in regimes if C.REGIME_ROAD[regime] == road]
        if not own:
            continue
        rest = score.measure(corpus, assemble(corpus, turns, [r for r in regimes if r not in own]), rows)
        winner = [rest["roads"][road]["mean"], whole["roads"][road]["mean"]]
        soonest = [rest["phases"]["all"]["mean"], whole["phases"]["all"]["mean"]]
        # A mean nothing was measured for (no clock of the forecaster's on the road) is
        # further than nothing.
        if winner[1] > winner[0] or soonest[1] > soonest[0]:
            left[road] = {"regimes": own, "winner": winner, "soonest": soonest}
            log(f"  {road}: its winners' clock {winner[0]:.1f} by the forecaster, {winner[1]:.1f} fitted; "
                f"the soonest clock {soonest[0]:.2f} without its fitted clocks, {soonest[1]:.2f} with: "
                f"left to the forecaster")
    return left


def study(corpus, mine, weight, hidden, log, jobs=1, pairs=False, without=()):
    """One fit: every game of `mine` scored by clocks fitted without its part, the table
    fitted on all of them, the shapes it is published at and the roads it keeps. With
    `pairs`, the study of values never played together is made too, and read by the rule.
    The regimes named in `without` are left to the forecaster whatever games they have."""
    part = C.fold(corpus.seed, FOLDS)
    game_of = corpus.sample["game"]
    regimes = [regime for regime in eligible(corpus, mine) if regime not in without]
    for regime in emit.REGIMES:
        if regime in without:
            log(f"  {regime}: left to the forecaster")
        elif regime not in regimes:
            won, rows = won_by(corpus, mine, regime)
            log(f"  {regime}: {rows} winners' rows from {won} games, left to the forecaster")
    turns = {regime: np.full(len(game_of), np.nan) for regime in regimes}
    parts, shipped = fit_parts(corpus, mine, part, weight, hidden, regimes, jobs, log)
    for k, trained in enumerate(parts):
        for regime, model in trained.items():
            sid, left = predicted(corpus, model, regime, (mine & (part == k))[game_of])
            turns[regime][sid] = left
    # Another pool is never fitted on: the shipped clocks are the ones it has not seen.
    for regime, model in shipped.items():
        sid, left = predicted(corpus, model, regime, ~mine[game_of])
        turns[regime][sid] = left
    # A road whose fitted clocks read the games further out is left to the forecaster.
    left = roads_left(corpus, turns, regimes, mine, log)
    regimes = [regime for regime in regimes if C.REGIME_ROAD[regime] not in left]
    # A road keeps its fitted clock only where games were won by it: at a size the fit is
    # carried to. (A duel's conquests say nothing of a table of six.)
    axes = by_axis(corpus, assemble(corpus, turns, regimes), mine)
    sizes = {int(value) for value, scores in axes["seats"].items() if carried(scores)}
    at_size = mine & np.array([game["players"] in sizes for game in corpus.games])
    kept = [regime for regime in regimes if won_by(corpus, at_size, regime)[0] >= FEWEST_WINNING_GAMES]
    for regime in regimes:
        if regime not in kept:
            log(f"  {regime}: {won_by(corpus, at_size, regime)[0]} games won by it at a size carried "
                f"to ({sorted(sizes)}), left to the forecaster")
    apart = assemble(corpus, turns, kept)
    shipped = {regime: shipped[regime] for regime in kept}
    held = {"by_axis": by_axis(corpus, apart, mine)}
    for axis, values in held["by_axis"].items():
        for value, scores in values.items():
            b, a = scores["before"], scores["after"]
            log(f"  {axis} {value}: {scores['games']} games, winner's clock {b['winner']:.1f} -> {a['winner']:.1f}, "
                f"soonest {b['soonest']:.1f} -> {a['soonest']:.1f} (bias {b['bias']:+.1f} -> {a['bias']:+.1f}), "
                f"named {b['right']:.2f} -> {a['right']:.2f}{'' if carried(scores) else '  NOT CARRIED'}")
    if pairs:
        held["pairs_apart"] = pairs_apart(corpus, mine, weight, hidden, kept, jobs, log)
    rule = tables(corpus, mine, held["by_axis"], held.get("pairs_apart"))
    log(f"published to {len(rule['published'])} shapes: seats {rule['seats']}, "
        f"speeds {rule['speeds']}, difficulties {rule['difficulties']}")
    shapes = {tuple(shape) for shape in rule["published"]}
    at_table = mine & np.array([(game["players"], int(game["pace"]), C.LEVELS.index(game["difficulty"]))
                                in shapes for game in corpus.games])
    if at_table.any():
        held["published"] = scored(corpus, apart, at_table, "the tables published to", log)
    if (mine & ~at_table).any():
        held["unpublished"] = scored(corpus, apart, mine & ~at_table, "the tables not published to", log)
    return {"corpus": summary(corpus, mine), "censored_weight": weight,
            "hidden": {regime: hidden[regime] for regime in kept},
            "fewest_winning_games": FEWEST_WINNING_GAMES,
            "won_at_size": {regime: won_by(corpus, at_size, regime)[0] for regime in emit.REGIMES},
            "roads_left": left,
            "held_out": held, "tables": rule, "models": shipped,
            "checks": checks(corpus, shipped)}, apart


# A regime that reads a road where the board showed none (`science_unseen`: a mirrored rival's
# Science road read from the figures the game reports of it, where none of its cities that
# could launch has been found). The seats it reads had no clock on the road, so the forecaster
# has nothing to hold it against there. It is kept when, at the tables its fit is published
# at and on clocks made without each game's part, the table's soonest clock is the closer for
# it by the whole 95% interval, and the clocks it gives the seats that went on to win by the
# road are no further out than the forecaster's are on that road where it has one.
#
# `science_unmet` reads the same road of a rival the mirror has not met, of whom the game
# reports nothing: its only readings are the turn and the table, so its clock is when a rival
# at this table has gone on to win by Science from here. They are judged in this order, each
# with the ones before it in place and the ones after it left out: a regime that reads
# something of the rival is not held against one that reads nothing.
FILLING = ("science_unseen", "science_unmet")


def filling(corpus, part, apart, regime, log, left_out=()):
    """What a regime of `FILLING` is worth to a fit (`part`, as `study` returns it, with the
    held-out clocks `apart`): the games at the tables published to with its clocks and with
    the road left empty where it alone reads it. The regimes of `left_out` give no clock on
    either side."""
    road = C.ROAD[C.REGIME_ROAD[regime]]
    game_of = corpus.sample["game"]
    shapes = {tuple(shape) for shape in part["tables"]["published"]}
    at_table = np.array([(game["players"], int(game["pace"]), C.LEVELS.index(game["difficulty"]))
                         in shapes for game in corpus.games]) & ~corpus.own_limit
    rows = at_table[game_of]
    sid = corpus.rows[regime]["sample"]
    apart = apart.copy()
    for other in left_out:
        apart[corpus.rows[other]["sample"], C.ROAD[C.REGIME_ROAD[other]]] = np.nan
    without = apart.copy()
    without[sid, road] = np.nan
    out = {"games": int(at_table.sum()), "rows": int(rows[sid].sum()),
           "without": score.measure(corpus, without, rows), "with": score.measure(corpus, apart, rows),
           "interval": score.intervals(corpus, without, apart, rows)}
    s = corpus.sample
    given = np.zeros(len(game_of), bool)
    given[sid] = True
    given &= rows & s["alive"] & (s["turn"] < s["end"]) & s["won"] & (corpus.victory[game_of] == road)
    miss = apart[given, road] - (s["end"] - s["turn"])[given]
    forecaster = score.measure(corpus, corpus.published, rows)["roads"][C.ROADS[road]]["mean"]
    out["winners"] = {"rows": int(given.sum()), "games": int(len(np.unique(game_of[given]))),
                      "mean": float(np.abs(miss).mean()) if miss.size else float("nan"),
                      "bias": float(np.median(miss)) if miss.size else float("nan"),
                      "forecaster": forecaster}
    # When in a game it is the seat that wins the regime reads: of the road's winners'
    # readings in each part of the game, how many are its own.
    won = rows & s["alive"] & (s["turn"] < s["end"]) & s["won"] & (corpus.victory[game_of] == road)
    out["winners"]["phases"] = {
        f"t{lo}-{hi if hi < 10_000 else 'end'}": [int((given & (s["turn"] >= lo) & (s["turn"] < hi)).sum()),
                                                 int((won & (s["turn"] >= lo) & (s["turn"] < hi)).sum())]
        for lo, hi in score.PHASES}
    low = out["interval"]["soonest_mean"]["gain"][0]
    out["kept"] = bool(out["games"] >= FEWEST_GAMES and low > 0
                       and out["winners"]["rows"] > 0 and out["winners"]["mean"] <= forecaster)
    b, a = out["without"], out["with"]
    log(f"  {regime}: {out['games']} games at the tables published to, {out['rows']} readings given a "
        f"clock, {out['winners']['rows']} of them of a seat that won by the road "
        f"(mean miss {out['winners']['mean']:.1f}, the forecaster's {forecaster:.1f} where it has one); "
        f"soonest clock {b['phases']['all']['mean']:.2f} -> {a['phases']['all']['mean']:.2f} "
        f"(95% taken off {low:.2f} to {out['interval']['soonest_mean']['gain'][1]:.2f}), "
        f"no clock for the winner {b['winner_unpriced']:.2f} -> {a['winner_unpriced']:.2f}: "
        f"{'kept' if out['kept'] else 'LEFT TO THE FORECASTER'}")
    return out


# A setup of the player's own that no game of the fit had: a map some sizes smaller or larger
# than the table's majors are dealt, a later era to begin in, a turn limit past the speed's own
# or short of it. Games of each were played and scored by the shipped clocks, which never saw
# one. A value is closer when it has at least FEWEST_GAMES games and the fitted clocks read
# them closer than the forecaster's on both measures, and the engine publishes the fit as far
# from the recorded setup as every value on the way was closer: so many sizes smaller, so many
# larger, so late an era; a longer limit, and a shorter one, when every limit played was.
# A setup of the player's own: what the board is (the first five, which one game can have
# several of) and what the rules are.
BOARD_SETUPS = ("map_size_smaller", "map_size_larger", "start_era", "longer_turn_limit",
                "shorter_turn_limit")
RULE_SETUPS = ("required_victories", "teams")
SETUPS = BOARD_SETUPS + RULE_SETUPS
# The kinds the fit of the engine's own games was tried on several at once (`together`): a
# turn limit cut short with other things set is the fit that reads the setup's to read.
PLAYED_TOGETHER = ("map_size_smaller", "map_size_larger", "start_era", "longer_turn_limit")
# The kinds that are carried or not, whatever value they were played at.
WHOLE_SETUPS = ("longer_turn_limit", "teams")


def setups_of(game):
    """Every thing of its own a game is set up with: its kind and how far it is from the
    recorded one (a longer turn limit's is the limit, in the turns of the fitted speed; a
    shorter one's the tenths of its speed's own limit it is short by, rounded up: a game cut
    a little short still mostly ends before its limit, one cut far short ends on it). Empty
    for a game set up as the fitted ones were."""
    kinds = []
    if game["size"] != 0:
        kinds.append(("map_size_smaller" if game["size"] < 0 else "map_size_larger", abs(game["size"])))
    if game["era"] != 0:
        kinds.append(("start_era", game["era"]))
    if game["limit"] > game["pace"]:
        kinds.append(("longer_turn_limit", round(game["limit"] * C.FITTED_TURN_LIMIT / game["pace"])))
    elif game["limit"] < game["pace"]:
        kinds.append(("shorter_turn_limit", tenths_short(game["limit"], game["pace"])))
    if game["need"] > 1:
        kinds.append(("required_victories", game["need"]))
    if game["teams"]:
        kinds.append(("teams", game["teams"]))
    if game["mercy"]:
        kinds.append(("mercy_rule", 1))
    return kinds


def tenths_short(limit, own):
    """How many tenths of its speed's own turn limit a game's limit is short by, rounded up
    (`learned_clock::own_settings`)."""
    return -(-(int(own) - int(limit)) * 10 // int(own))


def setup_of(game):
    """The one thing of its own a game is set up with (`setups_of`); None for a game set up
    as the fitted ones were, or with more than one."""
    kinds = setups_of(game)
    return kinds[0] if len(kinds) == 1 else None


def reach(kind, closer):
    """How far a kind of setup is carried, from which of its values (value -> closer or not)
    read closer: for a longer turn limit and for teams whether every one played did, for the
    others the furthest value with every value up to it closer (victories needed count from
    the one every recorded game needs; a shorter turn limit in tenths short)."""
    if kind in WHOLE_SETUPS:
        return bool(closer) and all(closer.values())
    far = 1 if kind == "required_victories" else 0
    while closer.get(far + 1):
        far += 1
    return far


def setups(corpus, models, log):
    """Games of setups of the player's own by the shipped clocks: every value played, and
    how far each kind is carried."""
    lent = clocks(corpus, models)
    kinds = [setup_of(game) for game in corpus.games]
    out = {"fewest_games": FEWEST_GAMES, "held_out": {}, "carried": {}}
    for kind in SETUPS:
        closer = {}
        for value in sorted({found[1] for found in kinds if found and found[0] == kind}):
            games = np.array([found == (kind, value) for found in kinds])
            held = scored(corpus, lent, games, f"{kind} {value}, by the shipped clocks", log)
            held["same_readings"] = score.same_readings(corpus, corpus.published, lent,
                                                        games[corpus.sample["game"]])
            held["endings"] = {road: int((corpus.victory[games] == index).sum())
                               for road, index in C.ROAD.items()
                               if (corpus.victory[games] == index).any()}
            held["tables"] = sorted({f"{game['players']} seats, {game['difficulty']}"
                                     for game, at in zip(corpus.games, games) if at})
            before, after = held["before"], held["after"]
            closer[value] = held["closer"] = bool(
                held["games"] >= FEWEST_GAMES and after["winner_mean"] < before["winner_mean"]
                and after["phases"]["all"]["mean"] < before["phases"]["all"]["mean"])
            out["held_out"][f"{kind} {value}"] = held
        out["carried"][kind] = reach(kind, closer)
        log(f"  {kind}: carried {out['carried'][kind]} (played {sorted(closer)})")
    out["together"] = together(corpus, lent, out["carried"], log)
    out["mercy_rule"] = mercy(corpus, lent, log)
    return out


def mercy(corpus, lent, log):
    """Games under the Mercy Rule beside their stock twins on the same seeds. The rule ends
    a game early and nothing reads it before then, so a game under it is its twin cut
    short: the twin's readings up to the turn the rule ended it are the game's own, and
    the twin says when each road really finished. The fit speaks for a game under the rule
    when every pair's readings are the same and those readings read closer by it."""
    s = corpus.sample
    def table(game):
        return tuple(game[key] for key in ("seed", "players", "speed", "difficulty", "map", "off"))
    twins = {table(game): index for index, game in enumerate(corpus.games) if not setups_of(game)}
    pairs = [(index, twins[table(game)]) for index, game in enumerate(corpus.games)
             if setups_of(game) == [("mercy_rule", 1)] and table(game) in twins]
    out = {"games": len(pairs), "same": 0, "ended_by_the_rule": 0, "turns_cut": 0.0,
           "carried": False}
    if not pairs:
        return out
    at = {(int(g), int(seat), int(turn)): sid
          for sid, (g, seat, turn) in enumerate(zip(s["game"], s["seat"], s["turn"]))}
    rows = np.zeros(len(s["game"]), bool)
    cut = []
    for own, twin in pairs:
        ended = corpus.games[own]["end"]
        mine = np.flatnonzero(s["game"] == own)
        theirs = np.array([at.get((twin, int(s["seat"][sid]), int(s["turn"][sid])), -1) for sid in mine])
        # A reading taken on the turn the rule ended the game has no twin: the twin played on.
        seen = theirs >= 0
        mine, theirs = mine[seen], theirs[seen]
        same = len(mine) > 0 and all(
            np.allclose(clocks[mine], clocks[theirs], equal_nan=True)
            for clocks in (lent, corpus.published))
        out["same"] += same
        by_rule = corpus.games[own]["victory"] == "mercy"
        out["ended_by_the_rule"] += by_rule
        if by_rule:
            cut.append(corpus.games[twin]["end"] - ended)
        if same:
            rows[theirs] = True
    out["turns_cut"] = float(np.mean(cut)) if cut else 0.0
    out["before"] = score.measure(corpus, corpus.published, rows)
    out["after"] = score.measure(corpus, lent, rows)
    out["interval"] = score.intervals(corpus, corpus.published, lent, rows)
    before, after = out["before"], out["after"]
    out["closer"] = bool(out["games"] >= FEWEST_GAMES and after["winner_mean"] < before["winner_mean"]
                         and after["phases"]["all"]["mean"] < before["phases"]["all"]["mean"])
    out["carried"] = bool(out["closer"] and out["same"] == out["games"])
    log(f"  the Mercy Rule: {out['games']} games with a stock twin, {out['same']} with the twin's "
        f"readings, {out['ended_by_the_rule']} ended by the rule {out['turns_cut']:.0f} turns early; "
        f"winner's clock {before['winner_mean']:.1f} to {after['winner_mean']:.1f}, soonest "
        f"{before['phases']['all']['mean']:.1f} to {after['phases']['all']['mean']:.1f}: "
        f"{'carried' if out['carried'] else 'not carried'}")
    return out


def alone(carried, kind, value):
    """Whether one thing of the player's own is carried by itself, set as far as `value`."""
    far = carried.get(kind, 0)
    return bool(far) if kind in WHOLE_SETUPS else value <= far


def together_asked(carried, count):
    """The combinations of `count` kinds that can be set in one game, each carried alone: a
    map is not smaller and larger at once, nor a turn limit longer and shorter."""
    apart = ({"map_size_smaller", "map_size_larger"}, {"longer_turn_limit", "shorter_turn_limit"})
    kinds = [kind for kind in PLAYED_TOGETHER if carried.get(kind)]
    return [list(combo) for combo in itertools.combinations(kinds, count)
            if not any(pair <= set(combo) for pair in apart)]


def beside_kinds(pairs):
    """The kinds of setting a fit of conquests speaks for beside one another, from the pairs
    of kinds its games were played with (" with "-joined kinds -> scores): kinds whose every
    pair read closer, and of such sets the one whose pairs hold the most games. A pair that
    was not played, or did not read closer, keeps its two kinds apart: one of them is then
    spoken for alone only. Nothing where no pair read closer."""
    kinds = sorted({kind for name in pairs for kind in name.split(" with ")})
    best, most = [], 0
    for size in range(2, len(kinds) + 1):
        for some in itertools.combinations(kinds, size):
            names = [" with ".join(pair) for pair in itertools.combinations(some, 2)]
            if all(pairs.get(name, {}).get("closer") for name in names):
                games = sum(pairs[name]["games"] for name in names)
                if games > most:
                    best, most = list(some), games
    return best


def together_reach(carried, closer):
    """How many things of the player's own at once the fit is carried to, from which
    combinations of kinds read closer (" with "-joined kinds -> closer or not): two when
    every pair that can be set together did, three when every three did as well."""
    at_once = 1
    for count in (2, 3):
        asked = together_asked(carried, count)
        if not asked or not all(closer.get(" with ".join(combo)) for combo in asked):
            break
        at_once = count
    return at_once


def together(corpus, lent, carried, log):
    """Games at the stock table with several things of the player's own at once, each of
    them carried alone, by the shipped clocks: every combination of kinds played, and how
    many at once the fit is carried to."""
    found = [setups_of(game) for game in corpus.games]
    kept = [bool(stock) and len(kinds) > 1
            and all(kind in PLAYED_TOGETHER and alone(carried, kind, value) for kind, value in kinds)
            for kinds, stock in zip(found, corpus.stock)]
    names = [" with ".join(kind for kind, _ in kinds) if at else None for kinds, at in zip(found, kept)]
    out = {"held_out": {}, "asked": {str(count): together_asked(carried, count) for count in (2, 3)}}
    closer = {}
    for name in sorted({name for name in names if name}):
        games = np.array([other == name for other in names])
        held = scored(corpus, lent, games, f"{name}, by the shipped clocks", log)
        held["same_readings"] = score.same_readings(corpus, corpus.published, lent,
                                                    games[corpus.sample["game"]])
        held["endings"] = {road: int((corpus.victory[games] == index).sum())
                           for road, index in C.ROAD.items()
                           if (corpus.victory[games] == index).any()}
        held["tables"] = sorted({f"{game['players']} seats, {game['difficulty']}"
                                 for game, at in zip(corpus.games, games) if at})
        held["values"] = sorted({" with ".join(f"{kind} {value}" for kind, value in kinds)
                                 for kinds, at in zip(found, games) if at})
        before, after = held["before"], held["after"]
        closer[name] = held["closer"] = bool(
            held["games"] >= FEWEST_GAMES and after["winner_mean"] < before["winner_mean"]
            and after["phases"]["all"]["mean"] < before["phases"]["all"]["mean"])
        out["held_out"][name] = held
    out["carried"] = together_reach(carried, closer)
    log(f"  things of the player's own at once: carried {out['carried']} "
        f"(played {sorted(closer)})")
    return out


# How the fit that reads the setup is made, beyond the fit of the engine's own games: the
# setup's readings are held to all of the range they were played over.
SET_UP_HOW = {"whole": C.SETUP}


def closer(held):
    """Whether a group of games read closer by a fit's clocks than by the forecaster's: enough
    games, no further on any measure and closer on one. The measures are the two headline
    means and, where seats finished roads short of winning, those roads' own clocks."""
    before, after = held["before"], held["after"]
    pairs = [(before["winner_mean"], after["winner_mean"]),
             (before["phases"]["all"]["mean"], after["phases"]["all"]["mean"])]
    if "banked" in before:
        pairs.append((before["banked"]["mean"], after["banked"]["mean"]))
    return bool(held["games"] >= FEWEST_GAMES and all(a <= b for b, a in pairs)
                and any(a < b for b, a in pairs))


# Shares of the turns left to the limit a road was tried held from (`score.held`'s `near`).
NEAR_THE_LIMIT = (0.05, 0.1, 0.2)


def last_turn(corpus, sets, groups, log):
    """What the two rules of the game's last turn (`last_turn::hold`, `score.held`) take off
    the clocks the standings show: no clock past the turn limit, and the Score clock for the
    top score of the table. `sets` is the clocks by who reads them (the forecaster, a fit)
    and `groups` the games by name. Each group and reader: the two headline means and how
    much of the winner's road has a clock, as read and as held; the winner's own clock on
    the readings that had one either way, which is the holding alone; the winner's
    readings in the games the limit ended, with the share of them that had no Score clock;
    and the two means with a road that reads just inside the limit held to it as well
    (`near_the_limit`, by the share of the turns left: the rule the standings do not have).
    Every game is dated as the standings date it (`score.dated`)."""
    on_time = score.dated(corpus)
    game_of = corpus.sample["game"]
    ran_out = np.array([game["end"] >= game["limit"] for game in corpus.games])

    def told(measured):
        crowned = measured["roads"]["score"]
        return {"winner": measured["winner_mean"], "unpriced": measured["winner_unpriced"],
                "soonest": measured["phases"]["all"]["mean"],
                "score_winner": {"readings": crowned["n"], "unpriced": crowned["unpriced"]}}

    out = {}
    for name, games in groups:
        if not games.any():
            continue
        rows = games[game_of]
        entry = out[name] = {"games": int(games.sum()),
                             "on_the_limit": int((games & ran_out).sum()), "by": {}}
        for reader, clocks in sets.items():
            shown = score.held(corpus, clocks)
            before = score.measure(on_time, clocks, rows)
            after = score.measure(on_time, shown, rows)
            both = score.same_readings(on_time, clocks, shown, rows).get("all")
            entry["by"][reader] = {
                "past_the_last_turn": score.past_the_last_turn(on_time, clocks, rows),
                "before": told(before), "after": told(after),
                "same_readings": both and {key: both[key] for key in ("both", "before", "after")},
                "near_the_limit": {},
            }
            for share in NEAR_THE_LIMIT:
                nearer = score.measure(on_time, score.held(corpus, clocks, share), rows)
                entry["by"][reader]["near_the_limit"][str(share)] = {
                    "winner": nearer["winner_mean"], "soonest": nearer["phases"]["all"]["mean"]}
            log(f"  {name} ({entry['games']} games, {entry['on_the_limit']} on the limit), {reader}: "
                f"winner's clock {before['winner_mean']:.2f} to {after['winner_mean']:.2f} "
                f"(none for {before['winner_unpriced']:.0%} to {after['winner_unpriced']:.0%}), "
                f"soonest {before['phases']['all']['mean']:.2f} to {after['phases']['all']['mean']:.2f}"
                + (f", on the same readings {both['before']:.2f} to {both['after']:.2f}" if both else "")
                + "; a road near the limit held too: " + ", ".join(
                    f"{share} {near['winner']:.2f} and {near['soonest']:.2f}"
                    for share, near in entry["by"][reader]["near_the_limit"].items()))
    return out


# A record made without a game only conquest can win: no fit of conquests, and the Domination
# road is the forecaster's everywhere.
NO_CONQUEST = {"kept": False, "models": {}, "checks": [],
               "tables": {"published": [], "seats": [], "speeds": [], "difficulties": []}}

# The victories that have to be off for Domination to be the one road a game is won by. Score
# may be on or off: it is the turn limit's verdict, not a road a seat plays for.
ROADS_BESIDE_CONQUEST = {"science", "culture", "religious", "diplomatic"}


def only_conquest(game):
    """Whether Domination is the one road a game can be won by, Score on the turn limit aside."""
    off = set(game["off"].split("-"))
    return "domination" not in off and ROADS_BESIDE_CONQUEST <= off


def no_further(after, before):
    """Whether a mean is no further out than it was. Where there was nothing to average (no
    seat that won had a clock on the road in those games) nothing is further out."""
    return not after > before


# What a seat that did not conquer may count for in a fit of conquests: the weights one is
# chosen among (`conquest`).
CONQUEST_WEIGHTS = (0.01, 0.02, 0.05, 0.1, 0.2, 0.5)


def conquest_kinds(corpus):
    """The engine's own games set up as dealt, by their seats and by whether only conquest
    can win them: each kind's games, how many of them ended by conquest and whether a fit
    of the Domination road is tried on it (`fitted`). One is when only conquest can win the
    kind and enough of its games ended so (`FEWEST_WINNING_GAMES`); with another road open
    it never is, however a game of it ended. Whether the kind is then `carried` is the
    study's to say (`conquest`): no kind is until its own games read closer. Returns the
    kinds as the record keeps them, each kind's games, and the games of the kinds a fit is
    tried on together."""
    seats = np.array([game["players"] for game in corpus.games])
    alone = np.array([only_conquest(game) for game in corpus.games])
    dealt = (corpus.pool == "site") & ~corpus.own_limit & ~corpus.own_setup
    won = dealt & (corpus.victory == C.ROAD["domination"])
    kinds, games_of, mine = {}, {}, np.zeros(len(corpus.games), bool)
    for size in sorted(set(seats[dealt])):
        for only in (True, False):
            games = dealt & (seats == size) & (alone == only)
            if not games.any():
                continue
            name = f"seats {size}, {'only conquest' if only else 'another road open'}"
            games_of[name] = games
            kinds[name] = {"seats": int(size), "only_conquest": only,
                           "games": int(games.sum()), "won": int((games & won).sum()),
                           "fitted": bool(only and (games & won).sum() >= FEWEST_WINNING_GAMES),
                           "carried": False}
            if kinds[name]["fitted"]:
                mine |= games
    return kinds, games_of, mine


def conquest(corpus, record, log, jobs=1, seats=2):
    """The Domination road, fitted where it is won: at tables of `seats`.

    The roster's agents do not conquer a table while anything else can be won there: of
    the games the fit of the engine's own games was made on, one ended by conquest, and
    the Domination regime has never had the games for a fit. They do conquer where nothing
    else wins, at a table small enough. `corpus` is the engine's own games, the ones that
    fit was made on and games played with Domination the one road open (Score on the limit
    aside), as dealt and with a setup of the player's own. A size of table has a fit of
    its own when enough of its games as dealt that only conquest can win ended by conquest
    (`conquest_kinds`): the regime fitted on those games and on the games of that size with
    a setup of the player's own, the setup among its readings (`SET_UP_HOW`). Every such
    game is read by a fit made without its part. Each size is fitted apart, what a seat
    that did not conquer counts for chosen on its own games.

    What such a seat counts for is chosen on conquests, as every other road's weight was
    on games won by it (`WEIGHTS`): on the games set aside (`corpus.set_aside`), by fits
    made on the others, among the weights at which both groups, the games as dealt and
    the games with a setup of the player's own, read closer than the forecaster on both
    headline means by one standard error at least (a mean with nothing to average, where
    no seat that won had a clock, has nothing taken off it and none to lose). The weight
    of least `loss` among them is found, and the largest weight
    that reads the two headline means together no further out than it by more than one
    standard error of the difference is chosen (`weight`, the one-standard-error rule):
    of the weights a draw of games apart, the one that least often gives a seat a
    conquest it will not make.

    The fitted clock stands in for the forecaster's conquest clock where the forecaster has
    one, and nowhere else: a seat the forecaster reads no conquest for is given none (the
    clocks it would get are scored too, `everywhere`, and say why). The fit is kept when
    what it takes off the two headline means together is above zero by the whole 95%
    interval and it puts neither further out by the whole interval, on the games as dealt
    the weight was not chosen on (`held_out`). It is carried to the speeds and difficulties
    whose games then read closer (`carried`: enough games, the two means together closer
    and neither further out by the whole interval). The kinds not in the fit are read by
    it, which saw none of them, to say what carrying it there would do. The games with
    another road open are also read with no conquest clock at all (`another_road_open`):
    what the forecaster's is worth there.

    Games of the size with one thing of the player's own set are read each by a fit made
    without its part (`own_setup`), and the fit speaks for a setting as far as every value
    on the way read closer; with several set at once, for as many as every combination
    played read closer (`ConquestReach`, as the engine holds it).

    Every other road is as the standings show it, by the fit of the engine's own games;
    clocks are scored as the standings show them (`score.held`) and games dated as the
    standings date them (`score.dated`)."""
    weight = dict(LATER_WEIGHTS, **record["censored_weight"])
    road = C.ROAD["domination"]
    game_of = corpus.sample["game"]
    dealt = (corpus.pool == "site") & ~corpus.own_limit & ~corpus.own_setup
    won = dealt & (corpus.victory == road)
    kinds, games_of, _ = conquest_kinds(corpus)
    this = f"seats {seats}, only conquest"
    mine = games_of[this] if kinds.get(this, {}).get("fitted") else np.zeros(len(corpus.games), bool)
    out = {"games": int(dealt.sum()), "won": int(won.sum()), "kinds": kinds, "kind": this,
           "fewest_winning_games": FEWEST_WINNING_GAMES, "fewest_games": FEWEST_GAMES,
           "kept": False, "models": {}, "checks": [],
           "tables": {"published": [], "seats": [], "speeds": [], "difficulties": []}}
    for name, entry in kinds.items():
        if entry["only_conquest"] or entry["won"]:
            log(f"  {name}: {entry['games']} games, {entry['won']} ended by conquest"
                + (": fitted" if entry["fitted"] else ""))
    if not mine.any():
        return out
    part = C.fold(corpus.seed, FOLDS)
    # Every other road as the standings show it: by the fit of the engine's own games.
    shown = clocks(corpus, record["models"])
    on_time = score.dated(corpus)
    before = score.held(corpus, shown)
    # The games of the size only conquest can win with a setup of the player's own.
    set_up = ((corpus.pool == "site") & np.array([only_conquest(game) for game in corpus.games])
              & np.array([game["players"] == seats for game in corpus.games])
              & (corpus.own_limit | corpus.own_setup))
    aside = C.set_aside(corpus.seed)

    def given(turns):
        """The standings with the fitted conquest clock `turns` where the forecaster has
        one, and wherever it reads."""
        read = np.isfinite(turns)
        priced = read & np.isfinite(shown[:, road])
        apart = shown.copy()
        apart[priced, road] = turns[priced]
        wide = shown.copy()
        wide[read, road] = turns[read]
        return score.held(corpus, apart), score.held(corpus, wide)

    def choose(train):
        """The censored weight of the fit made on `train` (the size's games as dealt and
        with a setup of the player's own), chosen on its games set aside."""
        tune = train & aside
        # Scored at the fitted speed alone, where a turn is the turn the model counts in:
        # a Marathon game runs six times the turns of an Online one, and in a mean of
        # turns over every speed the few slow games would choose the weight for the many.
        judged = tune & np.array([game["speed"] == "online" for game in corpus.games])
        groups = [("as dealt", mine & judged), ("a setup of the player's own", set_up & judged)]
        told_of, standings = {}, {}
        for tried_weight in CONQUEST_WEIGHTS:
            models = fit_models(corpus, train & ~tune, dict(weight, domination=tried_weight),
                                seeds=CHOOSING_SEEDS, epochs=60, only=["domination"], whole=C.SETUP)
            turns = np.full(len(game_of), np.nan)
            sid, left = predicted(corpus, models["domination"], "domination", tune[game_of])
            turns[sid] = left
            apart, _ = given(turns)
            standings[tried_weight] = apart
            entry = told_of[str(tried_weight)] = {
                "loss": loss(score.measure(on_time, apart, judged[game_of])), "groups": {}}
            for name, games in groups:
                if not games.any():
                    continue
                was = brief(score.measure(on_time, before, games[game_of]))
                now = brief(score.measure(on_time, apart, games[game_of]))
                taken_off = score.intervals(on_time, before, apart, games[game_of])["taken_off"]
                entry["groups"][name] = {
                    "games": int(games.sum()),
                    "before": {clock: was[clock] for clock in ("winner", "soonest")},
                    "after": {clock: now[clock] for clock in ("winner", "soonest")},
                    "taken_off": taken_off,
                    # Closer than the forecaster on each mean by a standard error at least.
                    "closer": all(taken_off[clock]["mean"] >= taken_off[clock]["error"]
                                  for clock in ("winner", "soonest"))}
            entry["closer"] = all(group["closer"] for group in entry["groups"].values())
            log(f"  a seat that did not conquer counted {tried_weight}: loss {entry['loss']:.2f} on "
                f"{int(judged.sum())} games set aside at Online speed; " + "; ".join(
                    f"{name} {group['before']['winner']:.1f} -> {group['after']['winner']:.1f} and "
                    f"{group['before']['soonest']:.1f} -> {group['after']['soonest']:.1f} "
                    f"(the soonest {group['taken_off']['soonest']['mean']:+.2f}, standard error "
                    f"{group['taken_off']['soonest']['error']:.2f})"
                    for name, group in entry["groups"].items())
                + ("" if entry["closer"] else ": not closer than the forecaster by a standard error everywhere"))
        allowed = [one for one in CONQUEST_WEIGHTS if told_of[str(one)]["closer"]]
        by = "every group"
        if not allowed:
            # No weight reads every group closer. The games as dealt are the ones the fit
            # is published for whatever else it is carried to, and a value of a setup is
            # carried or not by its own games: the weight is then the one for the games
            # as dealt.
            allowed = [one for one in CONQUEST_WEIGHTS if told_of[str(one)]["groups"]["as dealt"]["closer"]]
            by = "as dealt"
            log(f"  no weight reads every group closer: in the running by the games as dealt, {allowed}")
        if not allowed:
            by = "none"
        least = min(allowed or CONQUEST_WEIGHTS, key=lambda one: told_of[str(one)]["loss"])
        # Weights a draw of games apart are not told apart by their loss, and the one a seat
        # that did not conquer counts most at is the one that gives a seat a conquest it
        # will not make least often. So the one-standard-error rule: the largest weight
        # that reads the two headline means together no further out than the weight of
        # least loss does by more than one standard error of the difference, over draws of
        # the games set aside.
        chosen = least
        for one in allowed:
            if one <= least:
                continue
            gain = score.intervals(on_time, standings[least], standings[one], judged[game_of])["together"]
            told_of[str(one)]["against_the_least_loss"] = {"closer": gain["mean"], "error": gain["error"]}
            log(f"  {one} against {least}, of least loss: the two means together {gain['mean']:+.2f} closer, "
                f"standard error {gain['error']:.2f}")
            if gain["mean"] >= -gain["error"]:
                chosen = one
        log(f"  chosen: {chosen}")
        return {"grid": list(CONQUEST_WEIGHTS), "games": int(tune.sum()), "as_dealt": int((mine & tune).sum()),
                "judged": {"speed": "online", "games": int(judged.sum()), "as_dealt": int((mine & judged).sum())},
                "in_the_running": {"by": by, "weights": allowed},
                "tried": told_of, "least_loss": least, "chosen": chosen}

    def fitted_on(mine):
        """The regime fitted on the games `mine`, the setup among its readings: its model,
        and the clocks the standings would show by it, given where the forecaster has a
        conquest clock and given wherever it reads. Each of its games is read by a fit made
        without the game's part, every other game by the fit of them all."""
        parts, whole = fit_parts(corpus, mine, part, weight, HIDDEN, ["domination"], jobs, log,
                                 how=dict(SET_UP_HOW))
        turns = np.full(len(game_of), np.nan)
        for k, trained in enumerate(parts):
            sid, left = predicted(corpus, trained["domination"], "domination", (mine & (part == k))[game_of])
            turns[sid] = left
        sid, left = predicted(corpus, whole["domination"], "domination", (~mine)[game_of])
        turns[sid] = left
        return (whole["domination"],) + given(turns)

    def told(games, after, everywhere):
        rows = games[game_of]
        arms = {"before": score.measure(on_time, before, rows), "after": score.measure(on_time, after, rows),
                "everywhere": score.measure(on_time, everywhere, rows)}
        scores = {"games": int(games.sum()), "won": int((games & (corpus.victory == road)).sum())}
        for arm, measured in arms.items():
            conquerors, others = measured["roads"]["domination"], measured["losers"].get("domination")
            scores[arm] = dict(brief(measured), conqueror={
                "readings": conquerors["n"], "unpriced": conquerors["unpriced"], "mean": conquerors["mean"]},
                run_out=others and {"clocks": others["n"], "early": others["early"]})
        scores["interval"] = score.intervals(on_time, before, after, rows)
        return scores

    def show(name, scores):
        gain = scores["interval"]
        log(f"  {name} ({scores['games']} games, {scores['won']} by conquest): winner's clock "
            f"{scores['before']['winner']:.2f} to {scores['after']['winner']:.2f} "
            f"(95% taken off {gain['winner_mean']['gain'][0]:+.2f} to {gain['winner_mean']['gain'][1]:+.2f}), "
            f"soonest {scores['before']['soonest']:.2f} to {scores['after']['soonest']:.2f} "
            f"({gain['soonest_mean']['gain'][0]:+.2f} to {gain['soonest_mean']['gain'][1]:+.2f}); "
            f"given wherever it reads, {scores['everywhere']['winner']:.2f} and {scores['everywhere']['soonest']:.2f}")

    def further(scores, clock):
        """Whether the fit puts a headline mean further out by the whole 95% interval."""
        return bool(scores["interval"][clock + "_mean"]["gain"][1] < 0)

    def kept_by(scores):
        """Whether the fit is kept by these games: what it takes off the two headline means
        together is above zero by the whole 95% interval, and it puts neither further out
        by the whole interval."""
        return bool(scores["interval"]["together"]["gain"][0] > 0
                    and not further(scores, "winner") and not further(scores, "soonest"))

    def reads_closer(scores):
        """Whether one value of something (a speed, a difficulty, a setup) reads closer by
        the fit: enough games, the two headline means together closer, and neither further
        out by the whole 95% interval. A mean with nothing to average (no seat that won had
        a clock on the road in those games) has nothing taken off it."""
        taken_off = 0.0
        for clock in ("winner", "soonest"):
            was, now = scores["before"][clock], scores["after"][clock]
            if was is not None and now is not None and was == was and now == now:
                taken_off += was - now
        return bool(scores["games"] >= FEWEST_GAMES and taken_off > 0
                    and not further(scores, "winner") and not further(scores, "soonest"))

    # The weight chosen on the games set aside, then the fit, and whether it is kept: by the
    # games as dealt the weight was not chosen on.
    out["weight"] = choose(mine | set_up)
    weight["domination"] = out["weight"]["chosen"]
    model, after, everywhere = fitted_on(mine | set_up)

    def tell(games):
        return told(games, after, everywhere)

    out["held_out"] = tell(mine & ~aside)
    show(f"{this}, each game read without its part, the games the weight was chosen on aside",
         out["held_out"])
    out["kept"] = kept_by(out["held_out"])
    kinds[this]["carried"] = out["kept"]
    out["every_game"] = tell(mine)
    show(f"{this}, every game", out["every_game"])
    out["by_kind"] = {}
    for name, games in games_of.items():
        if kinds[name]["only_conquest"] or kinds[name]["won"] or kinds[name]["seats"] <= 3:
            out["by_kind"][name] = tell(games)
            show(name + ("" if kinds[name]["carried"] else ", not in the fit"), out["by_kind"][name])
    out["by_axis"] = {}
    for axis in ("speed", "difficulty", "map"):
        values = np.array([AXES[axis](game) for game in corpus.games])
        out["by_axis"][axis] = {}
        for value in sorted(set(values[mine])):
            scores = out["by_axis"][axis][value] = tell(mine & (values == value))
            scores["carried"] = reads_closer(scores)
            show(f"{axis} {value}" + (": carried" if scores["carried"] else ""), scores)
    # With another road open nobody conquers: what the forecaster's conquest clock is worth
    # there, the clocks as shown against the same with no conquest clock at all.
    elsewhere = np.zeros(len(corpus.games), bool)
    for name, games in games_of.items():
        if not kinds[name]["only_conquest"]:
            elsewhere |= games
    rows = elsewhere[game_of]
    bare = shown.copy()
    bare[:, road] = np.inf
    without = score.held(corpus, bare)
    out["another_road_open"] = {
        "games": int(elsewhere.sum()), "won": int((elsewhere & won).sum()),
        "priced": float(np.isfinite(shown[rows, road]).mean()),
        "before": brief(score.measure(on_time, before, rows)),
        "without": brief(score.measure(on_time, without, rows)),
        "interval": score.intervals(on_time, before, without, rows)}
    told_open = out["another_road_open"]
    log(f"  another road open ({told_open['games']} games, {told_open['won']} by conquest): the forecaster's "
        f"conquest clock on {told_open['priced']:.1%} of seat readings; with none at all the winner's clock "
        f"{told_open['before']['winner']:.2f} to {told_open['without']['winner']:.2f}, soonest "
        f"{told_open['before']['soonest']:.2f} to {told_open['without']['soonest']:.2f} (95% taken off "
        f"{told_open['interval']['soonest_mean']['gain'][0]:+.3f} to "
        f"{told_open['interval']['soonest_mean']['gain'][1]:+.3f})")
    limits = {game["speed"]: int(game["pace"]) for game in corpus.games}
    rule = out["tables"]
    rule["seats"] = [seats] if out["kept"] else []
    rule["speeds"] = [speed for speed in sorted(limits, key=limits.get)
                      if out["by_axis"]["speed"].get(speed, {}).get("carried")]
    rule["difficulties"] = [level for level in C.LEVELS
                            if out["by_axis"]["difficulty"].get(level, {}).get("carried")]
    # Games of the size with one thing of the player's own set (a later start, a larger
    # map, a turn limit cut short, the Mercy Rule), each read by a fit made without its
    # part, where the forecaster has a conquest clock: a value is closer by the same rule
    # (`reads_closer`). The fit speaks for a kind of setting as far as every value on the
    # way read closer (`reach`, as the fit of the engine's own games is carried to a setup).
    found = [setup_of(game) if on else None for game, on in zip(corpus.games, set_up)]
    own = out["own_setup"] = {"held_out": {}, "carried": {}, "reads": [], "mercy_rule": False, "at_once": 0,
                              "games": int(set_up.sum())}
    for kind in sorted({one[0] for one in found if one}):
        closer = {}
        for value in sorted({one[1] for one in found if one and one[0] == kind}):
            scores = own["held_out"][f"{kind} {value}"] = tell(np.array([one == (kind, value) for one in found]))
            closer[value] = scores["closer"] = reads_closer(scores)
            show(f"a setup of the player's own, {kind} {value}" + (": closer" if closer[value] else ""), scores)
        own["carried"][kind] = reach(kind, closer)
        log(f"  {kind}: carried {own['carried'][kind]} (played {sorted(closer)})")
    # Several things set at once, each no further than the fit is carried to it alone. First
    # how far each is carried beside others: every value's games with something else set, by
    # the same rule, and as far as every value on the way read closer. Then the games of
    # every combination of kinds played, each thing no further than that, by how many are
    # set. The pairs say which kinds the fit speaks for beside one another (`beside_kinds`:
    # a pair that did not read closer keeps its two kinds apart, and does not take the
    # pairs that did with it), and the fit speaks for as many of those at once as every
    # combination of that many among them, and of every number below it, read closer.
    several = [setups_of(game) if on else [] for game, on in zip(corpus.games, set_up)]
    in_reach = [len(things) > 1 and all(value <= own["carried"].get(kind, 0) for kind, value in things)
                for things in several]
    beside = own["beside"] = {"held_out": {}, "carried": {}, "kinds": []}
    for kind in sorted({kind for things, on in zip(several, in_reach) if on for kind, _ in things}):
        closer = {}
        for value in sorted({far for things, on in zip(several, in_reach) if on
                             for one, far in things if one == kind}):
            scores = beside["held_out"][f"{kind} {value}"] = tell(
                np.array([on and (kind, value) in things for things, on in zip(several, in_reach)]))
            closer[value] = scores["closer"] = reads_closer(scores)
            show(f"beside others, {kind} {value}" + (": closer" if closer[value] else ""), scores)
        beside["carried"][kind] = reach(kind, closer)
        log(f"  {kind} beside others: carried {beside['carried'][kind]} (played {sorted(closer)})")
    within = [on and all(value <= beside["carried"].get(kind, 0) for kind, value in things)
              for things, on in zip(several, in_reach)]
    own["together"] = {}
    for count in sorted({len(things) for things, on in zip(several, within) if on}):
        told_at = own["together"][str(count)] = {"combinations": {}}
        names = sorted({" with ".join(sorted(kind for kind, _ in things))
                        for things, on in zip(several, within) if on and len(things) == count})
        for name in names:
            games = np.array([on and len(things) == count
                              and " with ".join(sorted(kind for kind, _ in things)) == name
                              for things, on in zip(several, within)])
            scores = told_at["combinations"][name] = tell(games)
            scores["closer"] = reads_closer(scores)
            show(f"{count} things of the player's own at once, {name}" + (": closer" if scores["closer"] else ""),
                 scores)
        if count == 2:
            beside["kinds"] = beside_kinds(told_at["combinations"])
            log(f"  spoken for beside one another: {', '.join(beside['kinds']) or 'nothing'}")
        among = [scores["closer"] for name, scores in told_at["combinations"].items()
                 if set(name.split(" with ")) <= set(beside["kinds"])]
        told_at["closer"] = bool(among) and all(among)
    at_once = 1
    while own["together"].get(str(at_once + 1), {}).get("closer"):
        at_once += 1
    own["at_once"] = 0
    beside["reads"], beside["mercy_rule"] = [], False
    if out["kept"]:
        def reads(carried):
            return [[kind, value] for kind in BOARD_SETUPS if kind not in WHOLE_SETUPS
                    for value in range(1, int(carried.get(kind, 0)) + 1)]

        own["reads"] = reads(own["carried"])
        own["mercy_rule"] = bool(own["carried"].get("mercy_rule"))
        own["at_once"] = at_once if own["reads"] or own["mercy_rule"] else 0
        if own["at_once"] > 1:
            spoken = {kind: far for kind, far in beside["carried"].items() if kind in beside["kinds"]}
            beside["reads"] = reads(spoken)
            beside["mercy_rule"] = bool(spoken.get("mercy_rule"))
    log(f"  things of the player's own at once: {own['at_once']}")
    if out["kept"]:
        rule["published"] = sorted([size, limits[speed], C.LEVELS.index(level)] for size in rule["seats"]
                                   for speed in rule["speeds"] for level in rule["difficulties"])
        if rule["published"]:
            out["models"] = {"domination": model}
            out["checks"] = checks(corpus, out["models"])
    out["censored_weight"] = weight["domination"]
    out["hidden"] = HIDDEN["domination"]
    log(f"  the Domination clock: {'kept' if out['kept'] else 'left to the forecaster'}; seats {rule['seats']}, "
        f"speeds {rule['speeds']}, difficulties {rule['difficulties']}: {len(rule['published'])} tables")
    return out


def conquest_lent(host, made, log):
    """The recorded duels of Civilization VI by the fit of conquests, which was made on none
    of them: its clock where the forecaster has a conquest clock, as in the engine's own
    games. Whether they read closer so, by the rule the fit itself is kept by (the two
    headline means together closer by the whole 95% interval, neither further out by the
    whole interval), is `closer`; the engine lends a mirror nothing either way, and this
    says what lending would do."""
    model = made["models"]["domination"]
    road = C.ROAD["domination"]
    game_of = host.sample["game"]
    duels = np.array([game["players"] in made["tables"]["seats"] for game in host.games])
    rows = duels[game_of]
    sid, left = predicted(host, model, "domination", rows)
    shown = host.published.copy()
    priced = np.isfinite(shown[sid, road])
    shown[sid[priced], road] = left[priced]
    on_time = score.dated(host)
    before, after = score.held(host, host.published), score.held(host, shown)
    out = {"games": int(duels.sum()),
           "won": int((duels & (host.victory == road)).sum()),
           "before": brief(score.measure(on_time, before, rows)),
           "after": brief(score.measure(on_time, after, rows)),
           "interval": score.intervals(on_time, before, after, rows)}
    gain = out["interval"]
    # The rule the fit itself is kept by (`conquest`).
    out["closer"] = bool(gain["together"]["gain"][0] > 0 and not gain["winner_mean"]["gain"][1] < 0
                         and not gain["soonest_mean"]["gain"][1] < 0)
    log(f"  the recorded duels by the fit of conquests ({out['games']} games, {out['won']} by conquest): "
        f"winner's clock {out['before']['winner']:.2f} to {out['after']['winner']:.2f} "
        f"(95% taken off {gain['winner_mean']['gain'][0]:+.2f} to {gain['winner_mean']['gain'][1]:+.2f}), "
        f"soonest {out['before']['soonest']:.2f} to {out['after']['soonest']:.2f} "
        f"({gain['soonest_mean']['gain'][0]:+.2f} to {gain['soonest_mean']['gain'][1]:+.2f}), "
        f"the two together {gain['together']['gain'][0]:+.2f} to {gain['together']['gain'][1]:+.2f}: "
        f"{'closer' if out['closer'] else 'no closer, and a mirror keeps the forecaster on the road'}")
    return out


def both_means(measured):
    """The two headline means together: what two readers of the same games are told apart by."""
    return measured["winner_mean"] + measured["phases"]["all"]["mean"]


def set_up(corpus, record, log, jobs, kept=None):
    """The fit that reads the setup. `corpus` is the games the fit of the engine's own games
    was made on and every game of a setup of the player's own together; every regime ends
    with the setup's readings (`corpus.SETUP`), nought in a game set up as dealt. Every game
    is read by a fit made without its part of the games, and a setting is carried as far as
    its games then read closer than by the forecaster (`closer`, `reach`). Returns the
    record's part and who reads which setting (`readers`)."""
    weight = record["censored_weight"]
    regimes = [regime for regime in emit.REGIMES if regime in record["models"]]
    every = np.ones(len(corpus.games), bool)
    part = C.fold(corpus.seed, FOLDS)
    game_of = corpus.sample["game"]
    # The six fits take half an hour: `kept` is a file they are left in and taken from, as
    # long as it was made on these same games.
    made_on = [len(corpus.games), int(corpus.seed.sum()), len(game_of)]
    if kept and os.path.exists(kept):
        with open(kept, "rb") as handle:
            was_on, parts, shipped = pickle.load(handle)
        if was_on != made_on:
            raise SystemExit(f"{kept} holds fits of other games")
        log(f"the fits kept in {kept}")
    else:
        parts, shipped = fit_parts(corpus, every, part, weight, HIDDEN, regimes, jobs, log,
                                   how=dict(SET_UP_HOW))
        if kept:
            with open(kept, "wb") as handle:
                pickle.dump((made_on, parts, shipped), handle, protocol=4)
    turns = {regime: np.full(len(game_of), np.nan) for regime in regimes}
    for k, trained in enumerate(parts):
        for regime, model in trained.items():
            sid, left = predicted(corpus, model, regime, (part == k)[game_of])
            turns[regime][sid] = left
    apart = assemble(corpus, turns, regimes)
    own = np.zeros(apart.shape, bool)
    for regime in regimes:
        own[:, C.ROAD[C.REGIME_ROAD[regime]]] |= np.isfinite(turns[regime])
    waiting, apart = wait_behind(corpus, apart, own, part, log)
    lent = clocks(corpus, record["models"])

    def held_out(games, name):
        rows = games[game_of]
        held = scored(corpus, apart, games, f"{name}, by the fit that reads the setup", log)
        held["played"] = score.measure(corpus, lent, rows)
        held["over_played"] = score.intervals(corpus, lent, apart, rows)
        # The forecaster has no clock for many a reading this fit has one for: the winner's
        # own clock again, on the readings both have one for.
        held["same_readings"] = score.same_readings(corpus, corpus.published, apart, rows)
        held["endings"] = {road: int((corpus.victory[games] == index).sum())
                           for road, index in C.ROAD.items() if (corpus.victory[games] == index).any()}
        held["closer"] = closer(held)
        return held

    found = [setups_of(game) for game in corpus.games]
    found = [[] if any(kind == "mercy_rule" for kind, _ in kinds) else kinds for kinds in found]
    out = {"readings": C.SETUP, "corpus": summary(corpus, every), "fewest_games": FEWEST_GAMES,
           "games_of_own_setups": int(sum(bool(kinds) for kinds in found)),
           "hidden": {regime: HIDDEN[regime] for regime in regimes},
           "models": shipped, "checks": checks(corpus, shipped),
           "wait_behind": waiting, "held_out": {}, "carried": {}}
    # One thing of the player's own, at the stock table.
    for kind in SETUPS:
        reads = {}
        for value in sorted({kinds[0][1] for kinds, stock in zip(found, corpus.stock)
                             if stock and len(kinds) == 1 and kinds[0][0] == kind}):
            games = np.array([stock and kinds == [(kind, value)] for kinds, stock in zip(found, corpus.stock)])
            held = out["held_out"][f"{kind} {value}"] = held_out(games, f"{kind} {value}")
            reads[value] = held["closer"]
        out["carried"][kind] = reach(kind, reads)
        log(f"  {kind}: carried {out['carried'][kind]} (played {sorted(reads)})")
    carried = out["carried"]
    whole = [all(alone(carried, kind, value) for kind, value in kinds) for kinds in found]
    # Two kinds that do not read closer together are kept apart, whatever each does alone (a
    # turn limit cut short and a second victory to win make a game that ends on its limit):
    # the pair furthest from closer first, and the rest judged again without its games. A
    # pair is held to the two headline means; the roads finished short of winning are too
    # few in one pair's games, and are held at each count.
    out["together"] = {"held_out": {}, "kinds": {}, "carried": 1, "apart": {}}
    kinds_of = [{kind for kind, _ in kinds} for kinds in found]
    kept_apart = []

    def with_both(pair):
        return np.array([stock and each and len(kinds) > 1 and set(pair) <= kinds
                         and not any(set(other) <= kinds for other in kept_apart)
                         for kinds, stock, each in zip(kinds_of, corpus.stock, whole)])

    def both_read(games):
        """What the games with both kinds of a pair read, and whether closer: enough games,
        neither headline mean further and one closer."""
        rows = games[game_of]
        read = {"games": int(games.sum()),
                "before": brief(score.measure(corpus, corpus.published, rows)),
                "after": brief(score.measure(corpus, apart, rows)),
                "ended_on_the_limit": int(sum(game["end"] >= game["limit"]
                                              for game, at in zip(corpus.games, games) if at))}
        pairs = [(read["before"][key], read["after"][key]) for key in ("winner", "soonest")]
        read["closer"] = bool(read["games"] >= FEWEST_GAMES and all(a <= b for b, a in pairs)
                              and any(a < b for b, a in pairs))
        return read

    while True:
        furthest = None
        for pair in itertools.combinations(SETUPS, 2):
            games = with_both(pair)
            if games.sum() < FEWEST_GAMES:
                continue
            read = both_read(games)
            if not read["closer"]:
                lost = sum(read["after"][key] - read["before"][key] for key in ("winner", "soonest"))
                if furthest is None or lost > furthest[0]:
                    furthest = (lost, pair, read)
        if furthest is None:
            break
        _, pair, read = furthest
        kept_apart.append(pair)
        out["together"]["apart"][" with ".join(pair)] = read
        log(f"  kept apart: {' with '.join(pair)} ({read['games']} games, {read['ended_on_the_limit']} "
            f"ended on the limit; winner's clock {read['before']['winner']:.1f} to "
            f"{read['after']['winner']:.1f}, soonest {read['before']['soonest']:.1f} to "
            f"{read['after']['soonest']:.1f})")
    whole = [each and not any(set(pair) <= kinds for pair in kept_apart)
             for each, kinds in zip(whole, kinds_of)]
    # Several at once, each carried alone: as many as every count up to it read closer.
    counts = sorted({len(kinds) for kinds, stock, each in zip(found, corpus.stock, whole)
                     if stock and each and len(kinds) > 1})
    unbroken = True
    for count in counts:
        games = np.array([stock and each and len(kinds) == count
                          for kinds, stock, each in zip(found, corpus.stock, whole)])
        held = out["together"]["held_out"][str(count)] = held_out(games, f"{count} things at once")
        unbroken = unbroken and held["closer"] and count == out["together"]["carried"] + 1
        if unbroken:
            out["together"]["carried"] = count
    # ... and which kinds were played together, two by two, the pairs kept apart left out.
    for pair in itertools.combinations(SETUPS, 2):
        games = with_both(pair)
        if games.any():
            out["together"]["kinds"][" with ".join(pair)] = both_read(games)
    log(f"  things of the player's own at once: carried {out['together']['carried']} (played {counts})")
    # More at once than that, the fit may still be the closer on the roads the forecaster has
    # a clock of its own for: a far-off clock where the forecaster shows none is what the
    # rule holds against it. As many as every count past the carried one reads closer so.
    priced = np.where(np.isfinite(corpus.published), apart, corpus.published)
    more = out["together"]["where_priced"] = {"held_out": {}, "carried": out["together"]["carried"]}
    for count in counts:
        if count <= out["together"]["carried"]:
            continue
        games = np.array([stock and each and len(kinds) == count
                          for kinds, stock, each in zip(found, corpus.stock, whole)])
        held = scored(corpus, priced, games,
                      f"{count} things at once, by the fit where the forecaster has a clock", log)
        held["closer"] = closer(held)
        more["held_out"][str(count)] = held
        if not (held["closer"] and count == more["carried"] + 1):
            break
        more["carried"] = count
    log(f"  ... and where the forecaster has a clock: carried {more['carried']}")
    # Who reads one thing set alone: the fit of the engine's own games where it is carried
    # (`setups`) and reads no further than this fit does, this fit wherever else it is carried.
    lone = record["setups"]["carried"]
    readers = {"played": [], "set_up": [], "together": out["together"]["carried"],
               "together_where_priced": more["carried"],
               "apart": [list(pair) for pair in kept_apart]}
    for kind in SETUPS:
        values = sorted(int(name.split()[1]) for name in out["held_out"] if name.split()[0] == kind)
        groups = [(1, values)] if kind in WHOLE_SETUPS else [(value, [value]) for value in values]
        for listed, played in groups:
            if not played:
                continue
            by_this = all(alone(carried, kind, value) for value in played)
            by_played = all(alone(lone, kind, value) for value in played) and all(
                not by_this or both_means(out["held_out"][f"{kind} {value}"]["played"])
                <= both_means(out["held_out"][f"{kind} {value}"]["after"]) for value in played)
            if by_played:
                readers["played"].append([kind, listed])
            if by_this:
                readers["set_up"].append([kind, listed])
    # At another table: the games played there with a setup of their own, each by the fit
    # that reads it at the stock table.
    by_played = {(kind, value) for kind, value in map(tuple, readers["played"])}
    def listed(kind, value):
        return (kind, 1 if kind in WHOLE_SETUPS else value)
    elsewhere = np.array([not stock and len(kinds) == 1 and each
                          for kinds, stock, each in zip(found, corpus.stock, whole)])
    shown = apart.copy()
    for index, kinds in enumerate(found):
        if elsewhere[index] and len(kinds) == 1 and listed(*kinds[0]) in by_played:
            shown[game_of == index] = lent[game_of == index]
    out["other_tables"] = {"games": int(elsewhere.sum()), "closer": False}
    if elsewhere.any():
        held = scored(corpus, shown, elsewhere, "a setup of the player's own at another table", log)
        held["tables"] = sorted({f"{game['players']} seats, {game['speed']}, {game['difficulty']}"
                                 for game, at in zip(corpus.games, elsewhere) if at})
        held["closer"] = closer(held)
        out["other_tables"] = held
    readers["every_table"] = bool(out["other_tables"]["closer"])
    # Several at once at another table, each carried alone: as many as every count up to it
    # reads closer there, on every road and then, past that, on the roads the forecaster has
    # a clock for; never more than at the stock table, where a count is judged at one table.
    def several(count):
        return np.array([not stock and each and len(kinds) == count
                         for kinds, stock, each in zip(found, corpus.stock, whole)])
    counts = sorted({len(kinds) for kinds, stock, each in zip(found, corpus.stock, whole)
                     if not stock and each and len(kinds) > 1})
    there = {"held_out": {}, "carried": 1, "where_priced": {"held_out": {}, "carried": 1},
             "tables": sorted({f"{game['players']} seats, {game['speed']}, {game['difficulty']}"
                               for game, kinds, stock, each in zip(corpus.games, found, corpus.stock, whole)
                               if not stock and each and len(kinds) > 1})}
    unbroken = readers["every_table"]
    for count in counts:
        held = there["held_out"][str(count)] = held_out(several(count),
                                                        f"{count} things at once at another table")
        unbroken = (unbroken and held["closer"] and count == there["carried"] + 1
                    and count <= readers["together"])
        if unbroken:
            there["carried"] = count
    there["where_priced"]["carried"] = there["carried"]
    for count in counts:
        if count <= there["carried"]:
            continue
        held = scored(corpus, priced, several(count),
                      f"{count} things at once at another table, by the fit where the forecaster "
                      f"has a clock", log)
        held["closer"] = closer(held)
        there["where_priced"]["held_out"][str(count)] = held
        if not (readers["every_table"] and held["closer"]
                and count == there["where_priced"]["carried"] + 1
                and count <= readers["together_where_priced"]):
            break
        there["where_priced"]["carried"] = count
    out["other_tables"]["at_once"] = there
    readers["together_elsewhere"] = there["carried"]
    readers["together_elsewhere_where_priced"] = there["where_priced"]["carried"]
    # The game's last turn: what holding the clocks to it takes off, by the forecaster's
    # clocks and by this fit's, the games as dealt and the ones a limit or a count of
    # victories of the player's own makes end on it.
    log("  the last turn:")
    alone_at_stock = {}
    for kind in ("shorter_turn_limit", "required_victories"):
        for value in sorted({kinds[0][1] for kinds, stock in zip(found, corpus.stock)
                             if stock and len(kinds) == 1 and kinds[0][0] == kind}):
            alone_at_stock[f"{kind} {value}"] = np.array(
                [stock and kinds == [(kind, value)] for kinds, stock in zip(found, corpus.stock)])
    ran_out = np.array([game["end"] >= game["limit"] for game in corpus.games])
    shorter = np.array([any(kind == "shorter_turn_limit" for kind, _ in kinds) for kinds in found])
    out["last_turn"] = last_turn(
        corpus, {"forecaster": corpus.published, "fit": apart},
        [("every game", every), ("ended on the limit", ran_out), ("ended before it", ~ran_out),
         ("as dealt", np.array([not setups_of(game) for game in corpus.games])),
         ("a shorter turn limit, whatever else is set", shorter),
         ("... ended on it", shorter & ran_out), ("... ended before it", shorter & ~ran_out)]
        + list(alone_at_stock.items()), log)
    log(f"  read by the fit of the engine's own games: {readers['played']}")
    log(f"  read by the fit that reads the setup: {readers['set_up']}, {readers['together']} at once, "
        f"{'at every table' if readers['every_table'] else 'at the stock table'}; at another "
        f"table {there['carried']} at once, {there['where_priced']['carried']} where the "
        f"forecaster has a clock (played {counts})")
    return out, readers


def unseen_values(unseen, record, log):
    """Values of a setting that the gate carries and the fit was made on no game of (teams
    of unequal size, a turn limit far past the speed's own): games played with them, each
    group read by the fit the gate names for it, as it ships. Nothing is fitted to them and
    nothing is decided by them: they say whether what is published there bears out."""
    made, readers = record["set_up"], record["setups"]["readers"]
    by_played = [tuple(one) for one in readers["played"]]
    names = []
    for game, stock in zip(unseen.games, unseen.stock):
        kinds = setups_of(game)
        name = " with ".join(f"{kind} {value}" for kind, value in kinds)
        names.append(name if stock else f"{name} at {game['players']} seats, {game['speed']}, {game['difficulty']}")
    out = {}
    for name in sorted(set(names)):
        games = np.array([other == name for other in names])
        kinds = setups_of(unseen.games[int(np.flatnonzero(games)[0])])
        lone = len(kinds) == 1 and (kinds[0][0], 1 if kinds[0][0] in WHOLE_SETUPS else kinds[0][1]) in by_played
        models = record["models"] if lone else made["models"]
        shown = clocks(unseen, models)
        if not lone:
            own = np.zeros(shown.shape, bool)
            for regime in models:
                own[unseen.rows[regime]["sample"], C.ROAD[C.REGIME_ROAD[regime]]] = True
            shown = behind(unseen, shown, own, made["wait_behind"]["turns"])
        held = scored(unseen, shown, games, f"{name}, never fitted on", log)
        held["read_by"] = "played" if lone else "set_up"
        held["closer"] = closer(held)
        out[name] = held
    return out


# The record's part for the fit that reads the setup where none was made.
NO_SET_UP = {"readings": C.SETUP, "models": {}, "checks": [], "held_out": {},
             "wait_behind": {"turns": 0}}


def readers_without(record):
    """Who reads a setup of the player's own where no fit reads the setup: the fit of the
    engine's own games, one thing at a time, as far as it is carried."""
    lone = record["setups"]["carried"]
    played = []
    for kind in SETUPS:
        far = lone.get(kind, 0)
        if kind in WHOLE_SETUPS:
            played += [[kind, 1]] if far else []
        else:
            played += [[kind, value] for value in range(2 if kind == "required_victories" else 1, int(far) + 1)]
    return {"played": played, "set_up": [], "together": 1, "together_where_priced": 1,
            "together_elsewhere": 1, "together_elsewhere_where_priced": 1, "every_table": False,
            "apart": []}


def through(turns, line):
    """A clock at the fitted speed read through a lent table's line for its road
    (`through_line` in learned_clock.rs)."""
    bias, slope = line
    return np.maximum(np.exp(np.clip(bias + slope * np.log(turns + C.LOG_OFFSET), -8.0, 12.0)) - C.LOG_OFFSET, 0.0)


def lines_of(host, lent, games, weight):
    """The line each road's lent clock is read through at one mirrored table, made on `games`
    of it: log(turns left + 3) = bias + slope * log(lent clock + 3) at the fitted speed, fitted
    as every clock is (`fitting.fit_linear`: the seat that won by the road observed, every
    other seat's reading censored at the road's weight). The engine's own agents and the
    game's rivals do not finish a road at the same pace from the same board, and the line is
    the table's own games saying by how much. `weight` is the censored weight of each regime
    the lent fit has a clock for: a road it has none for, or one fewer than
    `FEWEST_WON_FOR_A_LINE` of the games were won on, has no line."""
    s = host.sample
    live = s["alive"] & (s["turn"] < s["end"]) & games[s["game"]]
    stretch = host.stretch(np.arange(len(live)))
    left = (s["end"] - s["turn"]) / stretch
    out = {}
    for road in sorted({C.REGIME_ROAD[regime] for regime in weight}, key=C.ROADS.index):
        r = C.ROAD[road]
        if (host.victory[games] == r).sum() < FEWEST_WON_FOR_A_LINE:
            continue
        rows = live & np.isfinite(lent[:, r])
        won = s["won"][rows] & (host.victory[s["game"][rows]] == r)
        censored = min(weight[regime] for regime in weight if C.REGIME_ROAD[regime] == road)
        slope, bias, _ = fitting.fit_linear(np.log(lent[rows, r] / stretch[rows] + C.LOG_OFFSET)[:, None],
                                            np.log(left[rows] + C.LOG_OFFSET), won,
                                            np.where(won, 1.0, censored), ridge=1e-6)
        out[road] = [emit.rounded(float(bias)), emit.rounded(float(slope[0]))]
    return out


def lined(host, lent, lines, rows=None):
    """`lent` with each road that has a line read through it, on `rows` (every row if none)."""
    out = lent.copy()
    stretch = host.stretch(np.arange(len(lent)))
    for road, line in lines.items():
        r = C.ROAD[road]
        at = np.isfinite(lent[:, r]) if rows is None else rows & np.isfinite(lent[:, r])
        out[at, r] = through(lent[at, r] / stretch[at], line) * stretch[at]
    return out


def borrowed(host, mine, record, log):
    """The mirrored tables read by the fit of the engine's own games (`FEWEST_BORROWED`): the
    rule, every table it was asked of and what the borrowed clocks did there, as lent and
    through the table's own lines (`lines_of`). The lines are judged on games they were not
    made on: each game is read through lines made on the table's other games. A table is lent
    through its lines where they read closer than the forecaster beyond chance on both
    clocks and no further than the table as lent on either; as lent where that reads closer
    beyond chance; and is left to the forecaster otherwise."""
    lent = clocks(host, record["models"])
    weight = {regime: record["censored_weight"][regime] for regime in record["models"]}
    own = {tuple(shape) for shape in record["mirror"]["tables"]["published"]}
    offered = {tuple(shape) for shape in record["tables"]["published"]}
    at = [(game["players"], int(game["pace"]), C.LEVELS.index(game["difficulty"])) for game in host.games]
    out = {"fewest_games": FEWEST_BORROWED, "fewest_won_for_a_line": FEWEST_WON_FOR_A_LINE, "tables": [],
           "held_out": {}, "won": {}, "lines": {}, "through_lines": {}}
    for shape in sorted(set(at)):
        games = mine & np.array([table == shape for table in at])
        if shape in own or shape not in offered or games.sum() < FEWEST_BORROWED:
            continue
        name = f"{shape[0]} seats, {shape[1]} turns, {C.LEVELS[shape[2]]}"
        held = scored(host, lent, games, f"mirrored games at {name}, by the fit of the engine's own games", log)
        held["same_readings"] = score.same_readings(host, host.published, lent, games[host.sample["game"]])
        closer = min(held["interval"][key]["gain"][0] for key in ("winner_mean", "soonest_mean")) > 0
        key = ",".join(str(part) for part in shape)
        out["held_out"][key] = held
        out["won"][key] = {road: int((host.victory[games] == C.ROAD[road]).sum()) for road in C.ROADS
                           if (host.victory[games] == C.ROAD[road]).any()}
        moved, any_line = lent.copy(), False
        for index in np.flatnonzero(games):
            others = games.copy()
            others[index] = False
            apart = lines_of(host, lent, others, weight)
            any_line = any_line or bool(apart)
            rows = host.sample["game"] == index
            moved[rows] = lined(host, lent, apart, rows)[rows]
        through_lines = False
        if any_line:
            read = scored(host, moved, games, f"mirrored games at {name}, each through lines made without it", log)
            read["same_readings"] = score.same_readings(host, host.published, moved, games[host.sample["game"]])
            out["through_lines"][key] = read
            through_lines = (min(read["interval"][clock]["gain"][0] for clock in ("winner_mean", "soonest_mean")) > 0
                             and read["after"]["winner_mean"] <= held["after"]["winner_mean"]
                             and read["after"]["phases"]["all"]["mean"] <= held["after"]["phases"]["all"]["mean"])
        if through_lines:
            out["lines"][key] = lines_of(host, lent, games, weight)
        if through_lines or closer:
            out["tables"].append(list(shape))
        log(f"  {name}: {'borrowed through its lines ' + str(out['lines'][key]) if through_lines else 'borrowed' if closer else 'left to the forecaster'}")
    return out


def games_closer(corpus, before, after, games):
    """How many of `games` read closer and how many further by `after` than by `before`, each
    game by its own two means (a game with no clock for the seat that won on either side
    counts for neither on that clock)."""
    game_of = corpus.sample["game"]
    out = {"winner": [0, 0], "soonest": [0, 0]}
    for index in np.flatnonzero(games):
        rows = game_of == index
        b, a = score.measure(corpus, before, rows), score.measure(corpus, after, rows)
        for clock, (was, now) in (("winner", (b["winner_mean"], a["winner_mean"])),
                                  ("soonest", (b["phases"]["all"]["mean"], a["phases"]["all"]["mean"]))):
            if now < was - 1e-9:
                out[clock][0] += 1
            elif now > was + 1e-9:
                out[clock][1] += 1
    return {clock: {"closer": closer, "further": further} for clock, (closer, further) in out.items()}


def mirror_tables(host, record, apart, log):
    """Every mirrored table by the mirror's own fit, the ones it is not published at beside
    the ones it is: each game read by a fit made without its part and held to its last turn
    (a game with a turn limit of its own, which no fit is made on, by the fit of them all).
    Both headline means with their 95% intervals, the winner's own clock on the readings
    both the forecaster and the fit have a clock for, and the games that read closer and
    further on each clock: what keeps a small table on the forecaster is measured, not
    presumed. A table is named by its seats and difficulty; its games with a turn limit
    within a tenth of the speed's own are counted with the games as dealt, the rest apart."""
    on_time = score.dated(host)
    game_of = host.sample["game"]
    before, after = score.held(host, host.published), score.held(host, apart)
    published = mirror_shapes(record)
    lent = {tuple(shape) for shape in record["mirror"].get("borrowed", {}).get("tables", [])}
    near = np.array([game["limit"] == game["pace"]
                     or (game["limit"] < game["pace"] and tenths_short(game["limit"], game["pace"]) == 1)
                     for game in host.games])
    out = {}
    for seats, level in sorted({(game["players"], game["difficulty"]) for game in host.games},
                               key=lambda table: (table[0], C.LEVELS.index(table[1]))):
        at = np.array([(game["players"], game["difficulty"]) == (seats, level) for game in host.games])
        for name, games in ((f"{seats} seats, {level}", at & near),
                            (f"{seats} seats, {level}, another turn limit", at & ~near)):
            if not games.any():
                continue
            rows = games[game_of]
            shape = (seats, int(host.games[int(np.flatnonzero(games)[0])]["pace"]), C.LEVELS.index(level))
            both = score.same_readings(on_time, before, after, rows).get("all")
            entry = out[name] = {
                "games": int(games.sum()),
                "as_dealt_read_by": "the mirror's fit" if shape in published else
                          "the fit of the engine's own games" if shape in lent else "the forecaster",
                "before": brief(score.measure(on_time, before, rows)),
                "after": brief(score.measure(on_time, after, rows)),
                "interval": score.intervals(on_time, before, after, rows),
                "same_readings": both and {key: both[key] for key in ("both", "before", "after")},
                "games_closer": games_closer(on_time, before, after, games)}
            gain, told = entry["interval"], entry["games_closer"]
            log(f"  {name} ({entry['games']} games; as dealt the table is read by {entry['as_dealt_read_by']}): by the mirror's fit the winner's "
                f"clock {entry['before']['winner']:.2f} -> {entry['after']['winner']:.2f} "
                f"({gain['winner_mean']['gain'][0]:+.2f} to {gain['winner_mean']['gain'][1]:+.2f}; closer in "
                f"{told['winner']['closer']} games, further in {told['winner']['further']}), soonest "
                f"{entry['before']['soonest']:.2f} -> {entry['after']['soonest']:.2f} "
                f"({gain['soonest_mean']['gain'][0]:+.2f} to {gain['soonest_mean']['gain'][1]:+.2f}; closer in "
                f"{told['soonest']['closer']}, further in {told['soonest']['further']})"
                + (f"; on the same {both['both']} readings {both['before']:.2f} -> {both['after']:.2f}" if both else ""))
    return out


def mirror_shapes(record):
    """Every table the mirror's fit is published at: the ones carried by the rule of forty
    games (`tables`) and the small ones their own games carry (`mirror_small`)."""
    mirror = record["mirror"]
    return ({tuple(shape) for shape in mirror["tables"]["published"]}
            | {tuple(shape) for shape in mirror.get("small_tables", {}).get("published", [])})


def limit_lent(things, lent):
    """Whether a game's setup is a turn limit of its own and nothing else, and one of the
    limits `lent`: a kind carried whole at any value, or the value itself."""
    if len(things) != 1 or things[0][0] not in ("longer_turn_limit", "shorter_turn_limit"):
        return False
    return any(kind == things[0][0] and (kind in WHOLE_SETUPS or value == things[0][1]) for kind, value in lent)


# A mirrored table with fewer games than a table is carried on (`FEWEST_GAMES`) is held to
# more than reading closer: what the fit takes off its games has to clear chance, on this
# many games at least.
FEWEST_SMALL = 10


def mirror_small(host, record, apart, log, with_limits=True):
    """The mirrored tables with too few games for the rule a table is carried by
    (`FEWEST_GAMES` games, both headline means closer). The mirror's fit is made on every
    mirrored game as dealt whatever its table, the difficulty among its readings, and it is
    the closer beyond chance at the tables on either side with games enough to say so. A
    small table's own games can say it too: every recorded game the fit would read there
    (the games as dealt and, `with_limits`, the ones whose own turn limit the fit of the
    engine's own games reads alone: `mirror_limits`), each read by a fit made without its
    part and held to its last turn, by the rule a fit of conquests is kept by. What the fit
    takes off the two headline means together is above zero by the whole 95% interval, and
    neither mean is further out by the whole interval, on `FEWEST_SMALL` games at least. A
    table that passes is published to; one lent the fit of the engine's own games
    (`borrowed`) keeps that, and any other keeps the forecaster on its measurement."""
    kinds = ("longer_turn_limit", "shorter_turn_limit")
    limits = [list(one) for one in record["setups"]["readers"].get("played", []) if one[0] in kinds]
    on_time = score.dated(host)
    game_of = host.sample["game"]
    before, after = score.held(host, host.published), score.held(host, apart)
    published = {tuple(shape) for shape in record["mirror"]["tables"]["published"]}
    lent = {tuple(shape) for shape in record["mirror"].get("borrowed", {}).get("tables", [])}
    found = [setups_of(game) if own else [] for game, own in zip(host.games, host.own_limit)]
    dealt = ~host.own_limit
    limited = np.array([with_limits and limit_lent(things, limits) for things in found])
    shape_of = [(game["players"], int(game["pace"]), C.LEVELS.index(game["difficulty"])) for game in host.games]

    def told(games):
        rows = games[game_of]
        return {"games": int(games.sum()),
                "before": brief(score.measure(on_time, before, rows)),
                "after": brief(score.measure(on_time, after, rows)),
                "interval": score.intervals(on_time, before, after, rows),
                "games_closer": games_closer(on_time, before, after, games)}

    out = {"fewest_games": FEWEST_SMALL, "limits": limits if with_limits else [], "tables": {}, "published": []}
    for shape in sorted(set(shape_of)):
        if shape in published or shape in lent:
            continue
        at = np.array([one == shape for one in shape_of])
        read = at & (dealt | limited)
        if not read.any():
            continue
        name = f"{shape[0]} seats, {C.LEVELS[shape[2]]}"
        assert name not in out["tables"], name
        entry = out["tables"][name] = {"shape": list(shape), "read": told(read)}
        for key, games in (("as_dealt", at & dealt), ("with_a_limit", at & limited)):
            if games.any():
                entry[key] = told(games)
        gain = entry["read"]["interval"]
        entry["kept"] = bool(entry["read"]["games"] >= FEWEST_SMALL and gain["together"]["gain"][0] > 0
                             and not gain["winner_mean"]["gain"][1] < 0
                             and not gain["soonest_mean"]["gain"][1] < 0)
        if entry["kept"]:
            out["published"].append(list(shape))
        told_of = entry["read"]
        log(f"  {name}: {told_of['games']} games the fit would read"
            f" ({entry.get('as_dealt', {}).get('games', 0)} as dealt, {entry.get('with_a_limit', {}).get('games', 0)} with a "
            f"limit it reads), winner's clock {told_of['before']['winner']:.2f} -> {told_of['after']['winner']:.2f}, soonest "
            f"{told_of['before']['soonest']:.2f} -> {told_of['after']['soonest']:.2f}, the two together "
            f"{gain['together']['gain'][0]:+.2f} to {gain['together']['gain'][1]:+.2f}: "
            + ("published to" if entry["kept"] else "left to the forecaster"))
    return out


def mirror_limits(host, record, apart, log):
    """The mirrored games with a turn limit of their own. No fit is made on them (nearly
    every mirrored game has its speed's own limit, so a limit is nothing the mirror's
    readings can learn), and the mirror's fit reads each one unseen, every clock held to the
    game's last turn as the standings hold it (`score.held`). A limit of the player's own is
    read by that fit when two things hold. The fit of the engine's own games is carried to
    such a limit set alone (`readers`' `played`): how far a limit can move before a fit
    that never saw one stops reading closer was measured there, on hundreds of games no
    mirror has. And the mirrored games recorded with the limits so carried, at the tables
    the mirror's own fit is published at (`mirror_shapes`), bear it out: the table's soonest
    clock closer by the whole 95% interval, the winner's own no further out. The limits then
    read are those, at those tables."""
    kinds = ("longer_turn_limit", "shorter_turn_limit")
    lent = [list(one) for one in record["setups"]["readers"].get("played", []) if one[0] in kinds]

    def named(things):
        if len(things) != 1 or things[0][0] not in kinds:
            return None
        kind, value = things[0]
        return kind if kind in WHOLE_SETUPS else f"{kind} {value}"

    def lent_to(things):
        return limit_lent(things, lent)

    shapes = mirror_shapes(record)
    at_table = np.array([(game["players"], int(game["pace"]), C.LEVELS.index(game["difficulty"])) in shapes
                         for game in host.games])

    found = [setups_of(game) if own else [] for game, own in zip(host.games, host.own_limit)]
    on_time = score.dated(host)
    game_of = host.sample["game"]
    before, after = score.held(host, host.published), score.held(host, apart)
    ran_out = np.array([game["end"] >= game["limit"] for game in host.games])

    def told(games):
        rows = games[game_of]
        both = score.same_readings(on_time, before, after, rows).get("all")
        return {"games": int(games.sum()), "on_the_limit": int((games & ran_out).sum()),
                "before": brief(score.measure(on_time, before, rows)),
                "after": brief(score.measure(on_time, after, rows)),
                "interval": score.intervals(on_time, before, after, rows),
                "same_readings": both and {key: both[key] for key in ("both", "before", "after")}}

    out = {"games": int(host.own_limit.sum()), "lent": lent, "limits": {}, "read": None,
           "carried": False, "reads": []}
    names = [named(things) for things in found]
    for name in sorted({name for name in names if name}):
        games = np.array([one == name for one in names])
        entry = out["limits"][name] = told(games)
        entry["lent"] = bool(lent_to(found[int(np.flatnonzero(games)[0])]))
        log(f"  {name}: {entry['games']} games ({entry['on_the_limit']} ended on the limit), winner's clock "
            f"{entry['before']['winner']:.2f} -> {entry['after']['winner']:.2f}, soonest "
            f"{entry['before']['soonest']:.2f} -> {entry['after']['soonest']:.2f}"
            f"{', a limit the played fit reads alone' if entry['lent'] else ''}")
    every = np.array([lent_to(things) for things in found])
    read = every & at_table
    out["elsewhere"] = int((every & ~at_table).sum())
    if read.any():
        entry = out["read"] = told(read)
        gain = entry["interval"]["soonest_mean"]["gain"]
        out["carried"] = bool(gain[0] > 0 and no_further(entry["after"]["winner"], entry["before"]["winner"]))
        log(f"  the limits the played fit reads alone, at the tables the mirror's fit is published at: {entry['games']} games, winner's clock "
            f"{entry['before']['winner']:.2f} -> {entry['after']['winner']:.2f}, soonest "
            f"{entry['before']['soonest']:.2f} -> {entry['after']['soonest']:.2f} "
            f"({gain[0]:+.2f} to {gain[1]:+.2f} taken off): "
            + ("read by the mirror's fit" if out["carried"] else "left to the forecaster"))
    if out["carried"]:
        out["reads"] = lent
    return out


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("games", nargs="*", help="clock_export JSON lines, or one corpus pickle")
    parser.add_argument("--played-record",
                        help="a record (clock_model.json) whose fit of the engine's own games is "
                             "kept as it is: only the mirrored games are fitted again")
    parser.add_argument("--setups", nargs="+", default=[],
                        help="clock_export JSON lines of games of setups of the player's own "
                             "(--map-size, --start-era, --turn-limit, --teams, ...): scored by "
                             "the fit of the engine's own games, which is never made on them")
    parser.add_argument("--played-games", nargs="+", default=[],
                        help="with --played-record and --setups, the games that record's fit was "
                             "made on: the fit that reads the setup is made on them and the games "
                             "of --setups together")
    parser.add_argument("--mirror", nargs="+", default=[],
                        help="odds_export --replay JSON lines: recorded games of Civilization VI")
    parser.add_argument("--values-unseen", nargs="+", default=[],
                        help="clock_export JSON lines of games with values of a setting the fit "
                             "was made on no game of, kept out of it: what it reads them as")
    parser.add_argument("--conquest", nargs="+", default=[],
                        help="with --played-games, clock_export JSON lines of games only conquest "
                             "can win (--victories domination, or domination,score): the Domination "
                             "road is fitted on them and that record's games together")
    parser.add_argument("--keep-set-up",
                        help="a file the fits that read the setup are left in, and taken from "
                             "when it is there: the same games scored again without the fits")
    parser.add_argument("--choose", action="store_true",
                        help="choose the censored weights again, road by road, on a fifth of the "
                             "games of the first part's fit")
    parser.add_argument("--write", action="store_true", help="write clock_model.json and clock_model.rs")
    parser.add_argument("--save-corpus", help="pickle the loaded corpus here")
    parser.add_argument("--jobs", type=int, default=1, help="fits to make at a time (six are made)")
    args = parser.parse_args()
    log = print
    if args.played_record:
        if args.games or args.choose or not args.mirror:
            raise SystemExit("--played-record takes --mirror and no games of the engine's own")
        with open(args.played_record) as handle:
            record = json.load(handle)
        # A record from before the setup was a reading: its models read none of it.
        names = {regime: listed if listed[-len(C.SETUP):] == C.SETUP else listed + C.SETUP
                 for regime, listed in record["reading_names"].items()}
        # And one from before a regime was read: its fits have no model of it, and none of
        # their games was won by it.
        names.setdefault("science_unseen", C.UNSEEN + C.SHAPE + C.SETUP)
        names.setdefault("science_unmet", C.UNMET + C.SHAPE + C.SETUP)
        record["regimes"] = emit.REGIMES
        for part in (record, record.get("set_up", {})):
            if "won_at_size" in part:
                for regime in emit.REGIMES:
                    part["won_at_size"].setdefault(regime, 0)
        record["reading_names"] = names
        weight = dict(LATER_WEIGHTS, **record["censored_weight"])
    else:
        if not args.games:
            raise SystemExit("no games to fit on")
        if len(args.games) == 1 and args.games[0].endswith(".pkl"):
            corpus = pickle.load(open(args.games[0], "rb"))
        else:
            corpus = C.load(args.games)
        if args.save_corpus:
            pickle.dump(corpus, open(args.save_corpus, "wb"), protocol=4)
        # A game given a turn limit of its own is not read as one by the engine, which publishes
        # no fit for it: it is neither fitted on nor scored.
        fitted = (corpus.pool == "site") & ~corpus.own_limit & ~corpus.own_setup
        log(f"{len(corpus.games)} games, {int(fitted.sum())} of the site's pool: {summary(corpus, fitted)}")
        weight = dict(LATER_WEIGHTS, **WEIGHTS)
        if args.choose:
            log("choosing the censored weights on a fifth of the first part's training games:")
            weight = choose_weight(corpus, fitted & (C.fold(corpus.seed, FOLDS) != 0),
                                   [0.02, 0.03, 0.05, 0.08, 0.12, 0.2], log)
        log(f"censored weight {weight}")
        record, apart = study(corpus, fitted, weight, HIDDEN, log, args.jobs, pairs=True)
        held = record["held_out"]
        held["stock"] = scored(corpus, apart, fitted & corpus.stock, "the stock table", log)
        held["other_tables"] = scored(corpus, apart, fitted & ~corpus.stock, "every other table", log)
        held["pools"] = {}
        for pool in sorted(set(corpus.pool[~fitted])):
            games = (corpus.pool == pool) & ~corpus.own_limit
            held["pools"][pool] = scored(corpus, apart, games, f"the {pool} pool, never fitted on", log)
            del held["pools"][pool]["interval"]
            record["corpus"]["pools"][pool] = int(games.sum())
        stock = [C.STOCK[0], C.STOCK[1], C.LEVELS.index(C.STOCK[2])]
        if stock not in record["tables"]["published"]:
            raise SystemExit("the stock table is not among the shapes published to")
        record.update({
            "schema": "civvis-clock-model-v3",
            "log_offset": C.LOG_OFFSET, "fitted_turn_limit": C.FITTED_TURN_LIMIT,
            "regimes": emit.REGIMES, "reading_names": corpus.names, "shape": C.SHAPE,
            "levels": C.LEVELS, "folds": FOLDS,
        })
        names = corpus.names
    record["setup_readings"] = C.SETUP
    if args.setups:
        log("== setups of the player's own")
        own = C.load(args.setups)
        if own.names != names:
            raise SystemExit("the games of other setups were exported by another build: the readings differ")
        record["setups"] = setups(own, record["models"], log)
        record["set_up"] = dict(NO_SET_UP)
        if args.played_games:
            log("== the fit that reads the setup")
            both = C.load(args.played_games + args.setups)
            fitted_on = len(both.games) - len(own.games)
            if fitted_on != record["corpus"]["pools"]["site"]:
                raise SystemExit(f"{fitted_on} games given as the record's own, which was made on "
                                 f"{record['corpus']['pools']['site']}")
            record["set_up"], record["setups"]["readers"] = set_up(both, record, log, args.jobs,
                                                                   args.keep_set_up)
            if args.values_unseen:
                log("== values no game of the fit was played with")
                unseen = C.load(args.values_unseen)
                if unseen.names != names:
                    raise SystemExit("the unseen games were exported by another build: the readings differ")
                if set(unseen.seed.tolist()) & set(both.seed.tolist()):
                    raise SystemExit("an unseen game is among the games the fit was made on")
                record["set_up"]["unseen_values"] = unseen_values(unseen, record, log)
        else:
            record["setups"]["readers"] = readers_without(record)
    elif "setups" not in record:
        record["setups"] = {"fewest_games": FEWEST_GAMES, "held_out": {},
                            "carried": {kind: reach(kind, {}) for kind in SETUPS},
                            "together": {"held_out": {}, "asked": {"2": [], "3": []}, "carried": 1},
                            "mercy_rule": {"games": 0, "same": 0, "carried": False}}
        record["setups"]["readers"] = readers_without(record)
    record.setdefault("set_up", dict(NO_SET_UP))
    record["conquest"], record["conquest_of_three"] = dict(NO_CONQUEST), dict(NO_CONQUEST)
    if args.conquest:
        if not args.played_games:
            raise SystemExit("--conquest takes --played-games: the games the record's fit was made on")
        log("== the Domination road, where only conquest can win")
        dealt = C.load(args.played_games + args.conquest)
        if dealt.names != names:
            raise SystemExit("the games only conquest can win were exported by another build: the readings differ")
        record["conquest"] = conquest(dealt, record, log, args.jobs)
        log("== the Domination road at a table of three, where only conquest can win")
        record["conquest_of_three"] = conquest(dealt, record, log, args.jobs, seats=3)
    record["mirror"] = {"models": {}, "checks": [], "tables": {"published": []}}
    if args.mirror:
        log("== the mirrored games of Civilization VI")
        host = C.load(args.mirror)
        if host.names != names:
            raise SystemExit("the mirrored games were replayed by another build: the readings differ")
        every = ~host.own_limit
        log(f"{len(host.games)} games ({host.unread} more recorded without a board to replay), "
            f"{int(host.own_limit.sum())} of them left out for a turn limit of their own: "
            f"{summary(host, every)}")
        record["mirror"], apart = study(host, every, weight, MIRROR_HIDDEN, log, args.jobs)
        # A regime that fills a road in is judged by what it adds (`filling`), and the fit is
        # made again without one that adds nothing.
        made = [regime for regime in FILLING if regime in record["mirror"]["models"]]
        filled, dropped = {}, ()
        for at, regime in enumerate(made):
            filled[regime] = filling(host, record["mirror"], apart, regime, log,
                                     left_out=tuple(made[at + 1:]) + dropped)
            if not filled[regime]["kept"]:
                dropped += (regime,)
        if dropped:
            record["mirror"], apart = study(host, every, weight, MIRROR_HIDDEN, log, args.jobs,
                                            without=dropped)
        record["mirror"]["filling"] = filled
        record["mirror"]["corpus"]["own_turn_limit"] = int(host.own_limit.sum())
        record["mirror"]["corpus"]["without_readings"] = host.unread
        # Why a mirrored game has a fit of its own: the same boards by the fit of the engine's
        # own games, whose seats it has all of where a mirror has one and the rest by report.
        record["mirror"]["held_out"]["played_fit"] = scored(
            host, clocks(host, record["models"]), every,
            "mirrored games, by the fit of the engine's own games", log)
        record["mirror"]["borrowed"] = borrowed(host, every, record, log)
        log("  the tables with too few games for the rule:")
        record["mirror"]["small_tables"] = mirror_small(host, record, apart, log)
        log("  a turn limit of the player's own:")
        record["mirror"]["own_limit"] = mirror_limits(host, record, apart, log)
        if not record["mirror"]["own_limit"]["carried"] and record["mirror"]["small_tables"]["published"]:
            log("  the limits are not carried: the small tables by their games as dealt alone")
            record["mirror"]["small_tables"] = mirror_small(host, record, apart, log, with_limits=False)
            record["mirror"]["own_limit"] = mirror_limits(host, record, apart, log)
        log("  every mirrored table by the mirror's own fit:")
        record["mirror"]["by_table"] = mirror_tables(host, record, apart, log)
        if record["conquest"]["models"]:
            record["conquest"]["mirrored"] = conquest_lent(host, record["conquest"], log)
        # The game's last turn, on every mirrored game: the ones with a turn limit of their
        # own too, which no fit is published for and the forecaster reads.
        log("  the last turn:")
        ran_out = np.array([game["end"] >= game["limit"] for game in host.games])
        tables = sorted({(game["players"], game["difficulty"], bool(own))
                         for game, own in zip(host.games, host.own_limit)})
        record["mirror"]["last_turn"] = last_turn(
            host, {"forecaster": host.published, "fit": apart},
            [("every game", np.ones(len(host.games), bool)), ("ended on the limit", ran_out),
             ("ended before it", ~ran_out)]
            + [(f"{seats} seats, {level}" + (", a turn limit of its own" if own else ""),
                np.array([(game["players"], game["difficulty"], bool(limit)) == (seats, level, own)
                          for game, limit in zip(host.games, host.own_limit)]))
               for seats, level, own in tables], log)
    if args.write:
        emit.write(record, JSON_PATH, RUST_PATH)
        log(f"wrote {JSON_PATH} and {RUST_PATH}")
    return record


if __name__ == "__main__":
    main()

#!/usr/bin/env python3
"""Fit the published victory clocks to exported games and write them where the engine reads them.

    cargo run --release --features developer-tools --bin clock_export -- \\
        --field site --games 600 --jobs 6 > site.jsonl          # and other tables, and --field screen
    python3 tools/victory_clock_fit/fit.py site.jsonl mix/*.jsonl screen.jsonl --write

Every game of the site's pool of agents is fitted on, at whatever table it was played: the
table's shape (seats, speed, difficulty) is one of the readings. The games are split in five by
seed, and each game is scored by clocks fitted on the other four parts, beside the clocks the
forecaster alone gives; the table that ships is fitted on every game. A shape is published to
(`TABLES` in clock_model.rs) when the games of its size, of its speed and of its difficulty
were each closer to their real endings by the fitted clocks than by the forecaster's. The
record of all of it is `clock_model.json`.

Games of another pool (`--field screen`) are scored and never fitted on.
"""
import argparse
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
# The parts the games are split in: each is scored by clocks fitted on the others.
FOLDS = 5
# A size, a speed or a difficulty is carried when at least this many of its games were scored
# and the fitted clocks were the closer on them; a shape is published to when its three are
# carried and every two of them were played together in at least FEWEST_TOGETHER games.
FEWEST_GAMES = 40
FEWEST_TOGETHER = 8


def fit_models(corpus, games, weight, seeds=SEEDS, hidden=HIDDEN, epochs=120, log=None,
               game_weight=None, only=None):
    """Every regime's model, fitted on the rows of `games` (a mask over the corpus's games).
    `game_weight` is what each game's rows count for; one is the default."""
    models = {}
    game_weight = np.ones(len(corpus.games)) if game_weight is None else np.asarray(game_weight)
    games = games & (game_weight > 0)
    for regime in only or emit.REGIMES:
        _, x, y, obs, game = corpus.regime(regime)
        rows = games[game]
        won = len(np.unique(game[rows & obs]))
        if obs[rows].sum() < FEWEST_WINNERS or won < FEWEST_WINNING_GAMES:
            if log:
                log(f"  {regime}: {int(obs[rows].sum())} winners' rows from {won} games, "
                    f"left to the forecaster")
            continue
        w = weight[regime] if isinstance(weight, dict) else weight
        model = fitting.fit_regime(x[rows], y[rows], obs[rows], w, hidden=hidden[regime],
                                   seeds=seeds, epochs=epochs, row_weight=game_weight[game[rows]])
        model["readings"] = [corpus.names[regime][i] for i in model["index"]]
        models[regime] = emit.tidy(model)
        if log:
            starts = ", ".join(f"{start} {value:.4f}" for start, value in model["likelihood"].items())
            log(f"  {regime}: {model['rows']} rows, {model['winners']} of them winners', "
                f"sigma {model['sigma']:.3f}" + (f"; start {model['seed']} of {starts}" if starts else ""))
    return models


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


def summary(corpus):
    """The games read: how many of each pool, and of the site's pool along every axis."""
    counts = {"pools": {}, "endings": {}}
    counts.update({axis: {} for axis in AXES})
    for game in corpus.games:
        counts["pools"][game["pool"]] = counts["pools"].get(game["pool"], 0) + 1
        if game["pool"] != "site":
            continue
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


def pairs(seats, speed, level):
    """The three pairs of one shape's values, as the record keys them."""
    return (f"seats {seats}, {speed}", f"seats {seats}, {level}", f"{speed}, {level}")


def published_shapes(rule, limits, levels):
    """The shapes a record's rule publishes to, as [seats, turn limit, level]: every size,
    speed and difficulty carried, and every two of the three played together."""
    out = []
    for seats in rule["seats"]:
        for speed in rule["speeds"]:
            for level in rule["difficulties"]:
                if all(rule["together"].get(pair, 0) >= rule["fewest_together"]
                       for pair in pairs(seats, speed, level)):
                    out.append([seats, limits[speed], levels.index(level)])
    return out


def tables(corpus, fitted, axes):
    """The rule the fit is published by, and the shapes it comes to."""
    limits = {game["speed"]: int(game["limit"]) for game in corpus.games}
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
            "together": together, "turn_limits": limits}
    rule["published"] = published_shapes(rule, limits, C.LEVELS)
    return rule


def loss(measured):
    """What a censored weight is chosen to make small: close for the seat that wins, and close
    and level for the turn the game ends."""
    table = measured["phases"]["all"]
    return measured["winner_mean"] + table["mean"] + abs(table["bias"])


ROAD_REGIMES = {
    "science": ["science_flight", "science_build"], "culture": ["culture"],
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


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("games", nargs="+", help="clock_export JSON lines, or one corpus pickle")
    parser.add_argument("--choose", action="store_true",
                        help="choose the censored weights again, road by road, on a fifth of the "
                             "games of the first part's fit")
    parser.add_argument("--write", action="store_true", help="write clock_model.json and clock_model.rs")
    parser.add_argument("--save-corpus", help="pickle the loaded corpus here")
    args = parser.parse_args()
    log = print
    if len(args.games) == 1 and args.games[0].endswith(".pkl"):
        corpus = pickle.load(open(args.games[0], "rb"))
    else:
        corpus = C.load(args.games)
    if args.save_corpus:
        pickle.dump(corpus, open(args.save_corpus, "wb"), protocol=4)
    fitted = corpus.pool == "site"
    part = C.fold(corpus.seed, FOLDS)
    game_of = corpus.sample["game"]
    log(f"{len(corpus.games)} games, {int(fitted.sum())} of the site's pool: {summary(corpus)}")
    weight = WEIGHTS
    if args.choose:
        log("choosing the censored weights on a fifth of the first part's training games:")
        weight = choose_weight(corpus, fitted & (part != 0), [0.02, 0.03, 0.05, 0.08, 0.12, 0.2], log)
    log(f"censored weight {weight}")
    # Every game of the site's pool, scored by clocks fitted without it.
    apart = corpus.published.copy()
    for k in range(FOLDS):
        log(f"part {k + 1} of {FOLDS}: fitting on the other parts")
        trained = fit_models(corpus, fitted & (part != k), weight, log=log)
        rows = (fitted & (part == k))[game_of]
        apart[rows] = clocks(corpus, trained)[rows]
    log("fitting on every game for the table that ships:")
    shipped = fit_models(corpus, fitted, weight, log=log)
    # Another pool is never fitted on: the shipped clocks are the ones it has not seen.
    other = ~fitted[game_of]
    apart[other] = clocks(corpus, shipped)[other]

    def scored(games, name):
        rows = games[game_of]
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

    held = {"stock": scored(fitted & corpus.stock, "the stock table")}
    held["other_tables"] = scored(fitted & ~corpus.stock, "every other table")
    held["by_axis"] = by_axis(corpus, apart, fitted)
    for axis, values in held["by_axis"].items():
        for value, scores in values.items():
            b, a = scores["before"], scores["after"]
            log(f"  {axis} {value}: {scores['games']} games, winner's clock {b['winner']:.1f} -> {a['winner']:.1f}, "
                f"soonest {b['soonest']:.1f} -> {a['soonest']:.1f} (bias {b['bias']:+.1f} -> {a['bias']:+.1f}), "
                f"named {b['right']:.2f} -> {a['right']:.2f}{'' if carried(scores) else '  NOT CARRIED'}")
    held["pools"] = {}
    for pool in sorted(set(corpus.pool[~fitted])):
        held["pools"][pool] = scored(corpus.pool == pool, f"the {pool} pool, never fitted on")
        del held["pools"][pool]["interval"]
    published = tables(corpus, fitted, held["by_axis"])
    log(f"published to {len(published['published'])} shapes: seats {published['seats']}, "
        f"speeds {published['speeds']}, difficulties {published['difficulties']}")
    stock = [C.STOCK[0], C.STOCK[1], C.LEVELS.index(C.STOCK[2])]
    if stock not in published["published"]:
        raise SystemExit("the stock table is not among the shapes published to")
    record = {
        "schema": "civvis-clock-model-v2",
        "log_offset": C.LOG_OFFSET, "fitted_turn_limit": C.FITTED_TURN_LIMIT,
        "censored_weight": weight, "regimes": emit.REGIMES,
        "reading_names": corpus.names, "shape": C.SHAPE, "levels": C.LEVELS,
        "corpus": summary(corpus), "folds": FOLDS,
        "held_out": held, "tables": published,
        "models": shipped, "checks": checks(corpus, shipped),
    }
    if args.write:
        emit.write(record, JSON_PATH, RUST_PATH)
        log(f"wrote {JSON_PATH} and {RUST_PATH}")
    return record


if __name__ == "__main__":
    main()

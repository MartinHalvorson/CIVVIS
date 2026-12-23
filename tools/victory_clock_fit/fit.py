#!/usr/bin/env python3
"""Fit the published victory clocks to exported games and write them where the engine reads them.

    cargo run --release --features developer-tools --bin clock_export -- \\
        --field site --games 600 --jobs 6 > site.jsonl          # and --field screen
    python3 tools/victory_clock_fit/fit.py site.jsonl screen.jsonl --write

Three in ten games (chosen by seed) are held out. The clocks are fitted on the rest, scored on
the held-out games beside the clocks the forecaster alone gives, and then fitted again on
every game for the table that ships. The record of all of it is `clock_model.json`.

`--check FIELD ...` names fields that are scored and never fitted on: another pool of agents,
another table size, another game speed. A field is the exporter's `--field`, with `-4p` or
`-standard` after it when the table is not six seats at Online speed.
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
    "religion_open": 4, "diplomacy": 8, "diplomacy_open": 4,
}
# A regime with fewer winners' rows than this keeps the forecaster's own clock.
FEWEST_WINNERS = 60
# The starts a shipped network is fitted from (the likeliest is kept), and the starts tried
# while a censored weight is being chosen.
SEEDS = (1, 2, 3, 4)
CHOOSING_SEEDS = (1, 2)


def fit_models(corpus, games, weight, seeds=SEEDS, hidden=HIDDEN, epochs=120, log=None,
               field_weight=None, only=None):
    """Every regime's model, fitted on the rows of `games` (a mask over the corpus's games).
    `field_weight` maps a field to what each of its rows counts for; one is the default."""
    models = {}
    game_weight = np.array([(field_weight or {}).get(field, 1.0) for field in corpus.field])
    games = games & (game_weight > 0)
    for regime in only or emit.REGIMES:
        _, x, y, obs, game = corpus.regime(regime)
        rows = games[game]
        if obs[rows].sum() < FEWEST_WINNERS:
            if log:
                log(f"  {regime}: {int(obs[rows].sum())} winners' rows, left to the forecaster")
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


def summary(corpus):
    counts = {}
    for game in corpus.games:
        field = counts.setdefault(game["field"], {"games": 0, "endings": {}, "seeds": [game["seed"]] * 2})
        field["games"] += 1
        field["seeds"] = [min(field["seeds"][0], game["seed"]), max(field["seeds"][1], game["seed"])]
        field["endings"][str(game["victory"])] = field["endings"].get(str(game["victory"]), 0) + 1
    return counts


def table(corpus, games):
    """The one table the fitted games were played at. The engine publishes the fit at no
    other (`fitted_for` in learned_clock.rs), so a fit over two shapes is a change there too."""
    shapes = {(game["players"], game["speed"], game["limit"], game["difficulty"])
              for game, fitted in zip(corpus.games, games) if fitted}
    if len(shapes) != 1:
        raise SystemExit(f"the fitted games were played at more than one table: {sorted(shapes)}")
    seats, speed, limit, difficulty = shapes.pop()
    return {"seats": int(seats), "speed": speed, "turn_limit": int(limit), "difficulty": difficulty}


def loss(measured):
    """What a censored weight is chosen to make small: close for the seat that wins, and close
    and level for the turn the game ends."""
    table = measured["phases"]["all"]
    return measured["winner_mean"] + table["mean"] + abs(table["bias"])


ROAD_REGIMES = {
    "science": ["science_flight", "science_build"], "culture": ["culture"],
    "religious": ["religion", "religion_open"], "diplomatic": ["diplomacy", "diplomacy_open"],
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
    parser.add_argument("--weight", type=float,
                        help="one censored weight for every road; chosen road by road on set-aside "
                             "games when omitted")
    parser.add_argument("--check", nargs="*", default=[], metavar="FIELD",
                        help="fields that are scored and never fitted on")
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
    checked = np.isin(corpus.field, args.check)
    held = C.held_out(corpus.seed) | checked
    held_samples = held[corpus.sample["game"]]
    log(f"{len(corpus.games)} games, {int(held.sum())} held out: {summary(corpus)}")
    weight = args.weight
    if weight is None:
        log("choosing the censored weights on a fifth of the training games:")
        weight = choose_weight(corpus, ~held, [0.02, 0.03, 0.05, 0.08, 0.12, 0.2], log)
    log(f"censored weight {weight}; fitting on the training games:")
    trained = fit_models(corpus, ~held, weight, log=log)
    # The headline is the games of the fields fitted on; a checked field is scored by itself.
    own_samples = (held & ~checked)[corpus.sample["game"]]
    before = score.measure(corpus, corpus.published, own_samples)
    after = score.measure(corpus, clocks(corpus, trained), own_samples)
    interval = score.intervals(corpus, corpus.published, clocks(corpus, trained), own_samples)
    score.show("held-out games, the forecaster's clocks", before)
    score.show("held-out games, fitted on the others", after)
    for key, name in (("winner_mean", "winner's own clock"), ("soonest_mean", "soonest clock")):
        b, a, g = (interval[key][arm] for arm in ("before", "after", "gain"))
        log(f"  {name}, 95% over games: {b[0]:.1f}-{b[1]:.1f} before, {a[0]:.1f}-{a[1]:.1f} after, "
            f"{g[0]:.1f}-{g[1]:.1f} taken off")
    by_field = {}
    for field in sorted(set(corpus.field)):
        rows = held_samples & (corpus.field[corpus.sample["game"]] == field)
        by_field[field] = {"before": score.measure(corpus, corpus.published, rows),
                           "after": score.measure(corpus, clocks(corpus, trained), rows)}
        score.show(f"held-out {field} games, published", by_field[field]["before"])
        score.show(f"held-out {field} games, fitted", by_field[field]["after"])
    log("fitting on every game for the table that ships:")
    shipped = fit_models(corpus, ~checked, weight, log=log)
    record = {
        "schema": "civvis-clock-model-v1",
        "log_offset": C.LOG_OFFSET, "fitted_turn_limit": C.FITTED_TURN_LIMIT,
        "censored_weight": weight, "regimes": emit.REGIMES,
        "reading_names": corpus.names, "corpus": summary(corpus),
        "fitted_on": sorted(set(corpus.field[~checked])), "checked_only": sorted(args.check),
        "table": table(corpus, ~checked),
        "held_out": {"games": int((held & ~checked).sum()), "before": before, "after": after,
                     "interval": interval, "by_field": by_field},
        "models": shipped, "checks": checks(corpus, shipped),
    }
    if args.write:
        emit.write(record, JSON_PATH, RUST_PATH)
        log(f"wrote {JSON_PATH} and {RUST_PATH}")
    return record


if __name__ == "__main__":
    main()

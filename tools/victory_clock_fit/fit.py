#!/usr/bin/env python3
"""Fit the published victory clocks to exported games and write them where the engine reads them.

    cargo run --release --features developer-tools --bin clock_export -- \\
        --field site --games 600 --jobs 6 > site.jsonl          # and --field screen
    python3 tools/victory_clock_fit/fit.py site.jsonl screen.jsonl --write

Three in ten games (chosen by seed) are held out. The clocks are fitted on the rest, scored on
the held-out games beside the clocks the exporting build published, and then fitted again on
every game for the table that ships. The record of all of it is `clock_model.json`.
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


def fit_models(corpus, games, weight, seed=1, hidden=HIDDEN, epochs=120, log=None):
    """Every regime's model, fitted on the rows of `games` (a mask over the corpus's games)."""
    models = {}
    for regime in emit.REGIMES:
        _, x, y, obs, game = corpus.regime(regime)
        rows = games[game]
        if obs[rows].sum() < FEWEST_WINNERS:
            if log:
                log(f"  {regime}: {int(obs[rows].sum())} winners' rows, left to the forecaster")
            continue
        w = weight[regime] if isinstance(weight, dict) else weight
        model = fitting.fit_regime(x[rows], y[rows], obs[rows], w, hidden=hidden[regime],
                                   seed=seed, epochs=epochs)
        model["readings"] = [corpus.names[regime][i] for i in model["index"]]
        models[regime] = emit.tidy(model)
        if log:
            log(f"  {regime}: {model['rows']} rows, {model['winners']} of them winners', "
                f"sigma {model['sigma']:.3f}")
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
        field = counts.setdefault(game["field"], {"games": 0, "endings": {}})
        field["games"] += 1
        field["endings"][str(game["victory"])] = field["endings"].get(str(game["victory"]), 0) + 1
    return counts


def choose_weight(corpus, train_games, grid, log):
    """The censored weight that scores best on a fifth of the training games set aside."""
    rng = np.random.default_rng(11)
    tune = train_games & (rng.random(len(train_games)) < 0.2)
    fit = train_games & ~tune
    tune_samples = tune[corpus.sample["game"]]
    best = None
    for weight in grid:
        models = fit_models(corpus, fit, weight, epochs=60)
        m = score.measure(corpus, clocks(corpus, models), tune_samples)
        # Close for the seat that wins, and close and level for the turn the game ends.
        table = m["phases"]["all"]
        loss = m["winner_mean"] + table["mean"] + abs(table["bias"])
        log(f"  censored weight {weight}: winner's clock {m['winner_mean']:.2f}, soonest clock "
            f"{table['mean']:.2f} (bias {table['bias']:+.1f}), loss {loss:.2f}")
        if best is None or loss < best[0]:
            best = (loss, weight)
    return best[1]


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("games", nargs="+", help="clock_export JSON lines, or one corpus pickle")
    parser.add_argument("--weight", type=float, help="censored weight; chosen on set-aside games when omitted")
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
    held = C.held_out(corpus.seed)
    held_samples = held[corpus.sample["game"]]
    log(f"{len(corpus.games)} games, {int(held.sum())} held out: {summary(corpus)}")
    weight = args.weight
    if weight is None:
        log("choosing the censored weight on a fifth of the training games:")
        weight = choose_weight(corpus, ~held, [0.02, 0.03, 0.05, 0.08, 0.12, 0.2], log)
    log(f"censored weight {weight}; fitting on the training games:")
    trained = fit_models(corpus, ~held, weight, log=log)
    before = score.measure(corpus, corpus.published, held_samples)
    after = score.measure(corpus, clocks(corpus, trained), held_samples)
    score.show("held-out games, the clocks the exporting build published", before)
    score.show("held-out games, fitted on the others", after)
    by_field = {}
    for field in sorted(set(corpus.field)):
        rows = held_samples & (corpus.field[corpus.sample["game"]] == field)
        by_field[field] = {"before": score.measure(corpus, corpus.published, rows),
                           "after": score.measure(corpus, clocks(corpus, trained), rows)}
        score.show(f"held-out {field} games, published", by_field[field]["before"])
        score.show(f"held-out {field} games, fitted", by_field[field]["after"])
    log("fitting on every game for the table that ships:")
    shipped = fit_models(corpus, np.ones(len(corpus.games), dtype=bool), weight, log=log)
    record = {
        "schema": "civvis-clock-model-v1",
        "log_offset": C.LOG_OFFSET, "fitted_turn_limit": C.FITTED_TURN_LIMIT,
        "censored_weight": weight, "regimes": emit.REGIMES,
        "reading_names": corpus.names, "corpus": summary(corpus),
        "held_out": {"games": int(held.sum()), "before": before, "after": after, "by_field": by_field},
        "models": shipped, "checks": checks(corpus, shipped),
    }
    if args.write:
        emit.write(record, JSON_PATH, RUST_PATH)
        log(f"wrote {JSON_PATH} and {RUST_PATH}")
    return record


if __name__ == "__main__":
    main()

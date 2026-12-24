#!/usr/bin/env python3
"""What a seat's own acceleration is worth to its victory clocks.

    python3 tools/victory_clock_fit/acceleration.py site.jsonl --write

`--write` keeps the answers beside the fit's record, as `acceleration.json`.

Two questions, both answered from the exported games' per-turn readings (`pulse`):

1. Does a seat that has been growing faster than the table keep growing faster? For every seat
   and every tenth turn, the growth of a yield over the last 20 turns is set beside its growth
   over the next 30, each as the exponent `k` of `yield ~ turn^k`.
2. Do the clocks get closer when they are also told how fast the seat has been moving lately?
   Every regime is fitted twice on the same games, once on the board's readings alone and once
   with the seat's recent rates added, and both are scored on the games held out.

The readings the engine takes already hold a seat's acceleration over its whole game
(`science_growth`, `tourism_growth`): the yield today against everything it has banked. Those
need no history, so they are part of the shipped clocks. The second fit also drops them, to
show what they carry.
"""
import json
import os
import pickle
import sys

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import corpus as C      # noqa: E402
import fit              # noqa: E402
import fitting          # noqa: E402
import score            # noqa: E402

# `AdvancedAi::victory_clock_pulse`, in its order.
PULSE = ["science", "culture", "production", "faith", "gold", "food", "tourism", "visitors",
         "domestic", "points", "techs", "civics", "cities", "citizens", "score", "military",
         "launches", "capitals", "bar", "missing", "holdouts", "following"]
P = {name: index for index, name in enumerate(PULSE)}


def persistence(corpus, name, back=20, ahead=30):
    """Past growth against future growth of one yield, over every seat and every tenth turn."""
    rows = []
    for game in corpus.games:
        pulse = game["pulse"]                     # seat, turn - 1, reading
        turns = pulse.shape[1]
        for seat in range(pulse.shape[0]):
            x = pulse[seat, :, P[name]].astype(float)
            for t in range(back + 20, turns - ahead, 10):
                now, then, later = x[t - 1], x[t - 1 - back], x[t - 1 + ahead]
                if now > 0 and then > 0 and later > 0:
                    banked = x[:t].sum()
                    rows.append((t, np.log(now / then) / np.log(t / (t - back)),
                                 np.log(later / now) / np.log((t + ahead) / t),
                                 now * t / banked - 1.0, np.log(now)))
    a = np.array(rows)
    bands = (a[:, 0] // 20).astype(int)

    def explained(columns):
        design = np.column_stack([np.eye(bands.max() + 1)[bands]] + columns)
        beta, *_ = np.linalg.lstsq(design, a[:, 2], rcond=None)
        return 1.0 - (a[:, 2] - design @ beta).var() / a[:, 2].var()

    return {
        "rows": len(a), "past": float(np.median(a[:, 1])), "future": float(np.median(a[:, 2])),
        "correlation": float(np.corrcoef(a[:, 1], a[:, 2])[0, 1]),
        "lifetime_correlation": float(np.corrcoef(a[:, 3], a[:, 2])[0, 1]),
        "turn_only": float(explained([])), "with_past": float(explained([a[:, 1]])),
        "with_lifetime": float(explained([a[:, 3]])), "with_level": float(explained([a[:, 4]])),
    }


def recent(corpus, sid, names, windows=(10, 20, 30)):
    """Each sample's recent rates: for a yield the exponent of its growth over the window, for a
    count its change a turn. A sample too early for the window, or with nothing to compare,
    reads zero and is flagged."""
    s = corpus.sample
    columns = []
    for name in names:
        index = P[name]
        exponent = name in ("science", "culture", "production", "tourism")
        for window in windows:
            value = np.zeros(len(sid))
            missing = np.ones(len(sid))
            for row, sample in enumerate(sid):
                turn = int(s["turn"][sample])
                if turn - window < 5:
                    continue
                x = corpus.games[s["game"][sample]]["pulse"][s["seat"][sample], :, index]
                now, then = float(x[turn - 1]), float(x[turn - 1 - window])
                if exponent:
                    if now > 0 and then > 0:
                        value[row] = np.log(now / then) / np.log(turn / (turn - window))
                        missing[row] = 0.0
                elif now >= 0 and then >= 0:
                    value[row] = (now - then) / window
                    missing[row] = 0.0
            columns += [value, missing]
    return np.column_stack(columns)


RECENT = {
    "science_build": ["science", "production", "citizens"],
    "culture": ["tourism", "visitors", "bar", "culture"],
    "religion": ["missing", "holdouts", "following"],
    "diplomacy": ["points"],
}
LIFETIME = {"science_build": ["science_growth"], "culture": ["tourism_growth"]}


def clocks_with(corpus, train, weight, extra=None, drop=None):
    """Clocks for every sample from models fitted on `train` games, with each regime's readings
    widened by `extra[regime]` columns or stripped of the readings named in `drop[regime]`."""
    out = corpus.published.copy()
    for regime in fit.emit.REGIMES:
        out[:, C.ROAD[C.REGIME_ROAD[regime]]] = np.nan
    for regime in fit.emit.REGIMES:
        sid, x, y, obs, game = corpus.regime(regime)
        all_sid, all_x = corpus.rows[regime]["sample"], corpus.rows[regime]["x"]
        if drop and regime in drop:
            keep = [i for i, name in enumerate(corpus.names[regime]) if name not in drop[regime]]
            x, all_x = x[:, keep], all_x[:, keep]
        if extra and regime in extra:
            x = np.column_stack([x, recent(corpus, sid, extra[regime])])
            all_x = np.column_stack([all_x, recent(corpus, all_sid, extra[regime])])
        rows = train[game]
        model = fitting.fit_regime(x[rows], y[rows], obs[rows], weight[regime], hidden=fit.HIDDEN[regime],
                                   seeds=fit.SEEDS)
        out[all_sid, C.ROAD[C.REGIME_ROAD[regime]]] = fitting.turns(model, all_x) * corpus.stretch(all_sid)
    return out


RECORD = os.path.join(os.path.dirname(os.path.abspath(__file__)), "acceleration.json")


def main():
    paths = [arg for arg in sys.argv[1:] if arg != "--write"]
    if len(paths) == 1 and paths[0].endswith(".pkl"):
        corpus = pickle.load(open(paths[0], "rb"))
    else:
        corpus = C.load(paths, pulse=True)
    print(f"{len(corpus.games)} games")
    record = {"games": len(corpus.games), "fields": sorted(set(corpus.field)), "persistence": {},
              "clocks": {}}
    print("1. past growth (last 20 turns) against future growth (next 30), as exponents of the turn")
    for name in ("science", "production", "culture", "tourism"):
        r = record["persistence"][name] = persistence(corpus, name)
        print(f"  {name:10s} n={r['rows']:6d} median past {r['past']:.2f}, future {r['future']:.2f}; "
              f"correlation {r['correlation']:+.3f} (lifetime growth {r['lifetime_correlation']:+.3f}); "
              f"variance of future growth explained: turn {r['turn_only']:.3f}, + past "
              f"{r['with_past']:.3f}, + lifetime {r['with_lifetime']:.3f}, + level {r['with_level']:.3f}")
    held = C.held_out(corpus.seed)
    samples = held[corpus.sample["game"]]
    with open(fit.JSON_PATH) as handle:       # each road's censored weight, as the shipped fit chose it
        weight = json.load(handle)["censored_weight"]
    record["fitted_games"], record["held_out_games"] = int((~held).sum()), int(held.sum())
    print(f"2. clocks fitted three ways on the same {int((~held).sum())} games, scored on the {int(held.sum())} held out")
    for key, label, extra, drop in (
        ("shipped", "the board's readings (shipped)", None, None),
        ("no_lifetime", "without lifetime growth", None, LIFETIME),
        ("recent", "with the last 10, 20 and 30 turns' rates", RECENT, None),
    ):
        m = score.measure(corpus, clocks_with(corpus, ~held, weight, extra, drop), samples)
        record["clocks"][key] = {
            "winner_mean": m["winner_mean"], "soonest_mean": m["phases"]["all"]["mean"],
            "right": m["phases"]["all"]["right"],
            "roads": {road: v["mean"] for road, v in m["roads"].items()},
        }
        roads = ", ".join(f"{road} {v['mean']:.2f}" for road, v in m["roads"].items())
        print(f"  {label}: winner's clock {m['winner_mean']:.2f} ({roads}); soonest clock "
              f"{m['phases']['all']['mean']:.2f}, road named {m['phases']['all']['right']:.2f}")
    if "--write" in sys.argv:
        with open(RECORD, "w") as handle:
            json.dump(fit.emit.plain(record), handle, indent=1, sort_keys=True, allow_nan=False)
            handle.write("\n")
        print(f"wrote {RECORD}")


if __name__ == "__main__":
    main()

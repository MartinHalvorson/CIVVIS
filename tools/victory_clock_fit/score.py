#!/usr/bin/env python3
"""How good a set of clocks is, against how the games really ended.

`clocks` is an array [sample, road] of turns left (nan = no clock), in the game's own turns.

Run on freshly exported games, it scores the clocks the exporting build itself publishes
beside the forecaster's alone, which is how to tell that the checked-in table has gone stale:

    cargo run --release --features developer-tools --bin clock_export -- \
        --field site --games 100 --jobs 4 --start-seed 7000 > fresh.jsonl
    python3 tools/victory_clock_fit/score.py fresh.jsonl

With `--write`, the scores are also kept in `fresh.json` beside the table, as the record of
the last time the table was checked against games played after it was fitted. Games of several
tables are scored a field at a time, and every table but the stock one together as
`other_tables` and speed by speed as `other_tables_SPEED`; every game of one difficulty is
scored together as `difficulty_LEVEL`. A field or a difficulty of fewer than twenty games is
printed and not kept.

With `--before RECORD.json` (the `clock_model.json` this build's table replaces), the same
games are read by that table too (`by_record`), each group's entry has what it scored and
what the build took off it as `replaced`, and two more groups are scored: `other_tables_already`,
the other tables both were published at, and `tables_added`, the ones only this one is.
"""
import copy
import json
import os
import sys

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from corpus import ROADS, ROAD  # noqa: E402

PHASES = [(0, 50), (50, 100), (100, 150), (150, 200), (200, 10_000)]
# The games a field needs for its own entry in `fresh.json`.
FEWEST_KEPT = 20


def measure(corpus, clocks, samples=None, detail=None):
    """Returns a dict of the headline numbers over `samples` (a boolean mask over samples).
    A dict passed as `detail` is filled with the rows behind the two headline means: for the
    winner's clock and for the soonest clock, each row's game and its miss in turns."""
    s = corpus.sample
    live = s["alive"] & (s["turn"] < s["end"])
    if samples is not None:
        live = live & samples
    left = (s["end"] - s["turn"]).astype(float)
    victory = corpus.victory[s["game"]]
    out = {"roads": {}, "phases": {}, "losers": {}}
    # 1. the winner's own clock on the road it won by, whichever road that was
    all_miss, all_games = [], []
    for road in ROADS:
        r = ROAD[road]
        rows = live & s["won"] & (victory == r)
        clock = clocks[rows, r]
        priced = np.isfinite(clock)
        miss = clock[priced] - left[rows][priced]
        all_miss.append(np.abs(miss))
        all_games.append(s["game"][rows][priced])
        out["roads"][road] = {
            "n": int(rows.sum()), "unpriced": float(1 - priced.mean()) if rows.any() else 0.0,
            "mean": float(np.abs(miss).mean()) if miss.size else float("nan"),
            "median": float(np.median(np.abs(miss))) if miss.size else float("nan"),
            "bias": float(np.median(miss)) if miss.size else float("nan"),
        }
    all_miss = np.concatenate(all_miss) if all_miss else np.array([])
    if detail is not None:
        detail["winner"] = (np.concatenate(all_games), all_miss)
    # 1b. where a winner needs more than one victory type, a road its seat finished short of
    # winning: the road's clock against the turn it was finished
    ahead = live[:, None] & (corpus.done >= 0) & (s["turn"][:, None] < corpus.done)
    if ahead.any():
        clock = clocks[ahead]
        priced = np.isfinite(clock)
        miss = np.abs(clock[priced] - (corpus.done - s["turn"][:, None])[ahead][priced])
        out["banked"] = {"n": int(ahead.sum()), "unpriced": float(1 - priced.mean()),
                         "mean": float(miss.mean()) if miss.size else float("nan")}
    out["winner_mean"] = float(all_miss.mean()) if all_miss.size else float("nan")
    out["winner_median"] = float(np.median(all_miss)) if all_miss.size else float("nan")
    out["winner_unpriced"] = float(1 - sum(v["n"] * (1 - v["unpriced"]) for v in out["roads"].values())
                                   / max(1, sum(v["n"] for v in out["roads"].values())))
    # 2. the table's soonest clock against the real end, one reading a game and turn. A seat
    # wins on the last road it needs: where a winner needs more than one victory type, that
    # is as many of its roads from the soonest as it still has to finish, the roads it has
    # finished already apart. With one needed it is the soonest road, as everywhere else.
    capped = np.where(np.isfinite(clocks), clocks, np.inf)
    capped = np.where(corpus.enabled, capped, np.inf)
    capped[~live] = np.inf
    finished = (corpus.done >= 0) & (corpus.done < s["turn"][:, None])
    capped[finished] = np.inf
    still = np.clip(corpus.need[s["game"]] - finished.sum(axis=1), 1, capped.shape[1])
    ranked = np.argsort(capped, axis=1, kind="stable")
    at = np.arange(len(capped))
    soonest_road = ranked[at, still - 1]
    soonest = capped[at, soonest_road]
    key = s["game"].astype(np.int64) * 100_000 + s["turn"]
    order = np.lexsort((soonest, key))
    first = np.ones(len(order), dtype=bool)
    first[1:] = key[order][1:] != key[order][:-1]
    lead = order[first]                    # the seat holding the soonest clock, per game-turn
    lead = lead[live[lead]]
    estimate = np.minimum(soonest[lead], (s["limit"] - s["turn"])[lead])
    miss = estimate - left[lead]
    right = (soonest_road[lead] == victory[lead]) & s["won"][lead] & np.isfinite(soonest[lead])
    if detail is not None:
        detail["soonest"] = (s["game"][lead], np.abs(miss))
    for lo, hi in PHASES + [(0, 10_000)]:
        rows = (s["turn"][lead] >= lo) & (s["turn"][lead] < hi)
        if not rows.any():
            continue
        name = "all" if (lo, hi) == (0, 10_000) else f"t{lo}-{hi if hi < 10_000 else 'end'}"
        out["phases"][name] = {
            "n": int(rows.sum()), "mean": float(np.abs(miss[rows]).mean()),
            "median": float(np.median(np.abs(miss[rows]))), "bias": float(np.median(miss[rows])),
            "right": float(right[rows].mean()),
        }
    # 3. everybody else: a clock that had already run out when the game really ended
    for road in ROADS:
        r = ROAD[road]
        rows = live & ~(s["won"] & (victory == r)) & np.isfinite(clocks[:, r]) & (corpus.done[:, r] < 0)
        if not rows.any():
            continue
        short = left[rows] - clocks[rows, r]
        early = short > 0
        out["losers"][road] = {
            "n": int(rows.sum()), "early": float(early.mean()),
            "by": float(short[early].mean()) if early.any() else 0.0,
        }
    return out


# `finite_clock` in victory_portfolio.rs: a turn limit from here up is no limit at all.
NO_LIMIT = 100_000


def held(corpus, clocks, near=0.0):
    """`clocks` as the standings show them (`last_turn::hold`): no road's past the game's last
    turn, and the Score road's on the last turn for the top score of the table, met or not,
    and for nobody else. A game with no turn limit keeps every clock as it was read.

    `near` is the rule the standings do not have, for the study that says why: a road read
    as finishing inside the limit, within that share of the turns left to it, is read as
    the limit as well."""
    s = corpus.sample
    limited = (s["limit"] > 0) & (s["limit"] < NO_LIMIT)
    last = (s["limit"] - s["turn"]).astype(float)
    reach = np.where(clocks >= (1.0 - near) * last[:, None], last[:, None], clocks)
    out = np.where(limited[:, None], np.where(np.isfinite(clocks), reach, clocks), clocks)
    score = ROAD["score"]
    crowned = corpus.crowned & corpus.enabled[:, score]
    out[:, score] = np.where(limited, np.where(crowned, last, np.nan), clocks[:, score])
    return out


def dated(corpus):
    """The same games, each ended on the turn the standings date it. A game its turn limit
    ended is exported on the wrap past the limit (`Game::turn`, a turn nobody plays) and
    reported on the limit itself (`Game::reported_turn`): read by the export, a clock that
    names the limit is a turn short of an end it called exactly."""
    out = copy.copy(corpus)
    out.sample = dict(corpus.sample, end=np.minimum(corpus.sample["end"], corpus.sample["limit"]))
    return out


def past_the_last_turn(corpus, clocks, samples=None):
    """The share of the road clocks of living seats that read past the game's last turn."""
    s = corpus.sample
    rows = s["alive"] & (s["turn"] < s["end"])
    if samples is not None:
        rows = rows & samples
    roads = [ROAD[road] for road in ROADS if road != "score"]
    read = clocks[rows][:, roads]
    last = (s["limit"] - s["turn"]).astype(float)[rows]
    priced = np.isfinite(read)
    return float((read > last[:, None])[priced].mean()) if priced.any() else 0.0


# An interval's ends are estimates too. Drawn 2,000 times, the low end of what a fit took off
# the 22 mirrored Prince games moved between -0.35 and +0.51 of a turn with the seed of the
# draw alone, and a table lent on the sign of that end was lent or not by the order its games
# were replayed in. So a group of few games is drawn more often: DRAWN picks of a game in
# all, which reads that end to about 0.03 of a turn, and never fewer than FEWEST_DRAWS draws.
FEWEST_DRAWS = 2000
DRAWN = 4_000_000


def draws_for(games):
    """The draws an interval over so many games is made with."""
    return max(FEWEST_DRAWS, DRAWN // max(games, 1))


def intervals(corpus, before, after, samples, draws=None, seed=7):
    """95% intervals for the two headline means, before and after, for what the fit took
    off each, and for what it took off the two together: the held-out games drawn again
    with replacement, whole games at a time, since the readings of one game are not
    independent of each other."""
    games = np.unique(corpus.sample["game"][samples])
    slot = np.full(len(corpus.games), -1)
    slot[games] = np.arange(len(games))
    totals = {}
    for arm, clocks in (("before", before), ("after", after)):
        detail = {}
        measure(corpus, clocks, samples, detail)
        for name, (game, miss) in detail.items():
            totals[name, arm] = (np.bincount(slot[game], weights=miss, minlength=len(games)),
                                 np.bincount(slot[game], minlength=len(games)).astype(float))
    if draws is None:
        draws = draws_for(len(games))
    rng = np.random.default_rng(seed)
    names = (("winner", "winner_mean"), ("soonest", "soonest_mean"))
    drawn = {(name, arm): [] for name, _ in names for arm in ("before", "after")}
    # A few thousand draws at a time: the picks of every draw at once would not fit.
    step = max(1, FEWEST_DRAWS * 1000 // max(len(games), 1))
    for start in range(0, draws, step):
        picks = rng.integers(0, len(games), size=(min(step, draws - start), len(games)))
        for key, (total, count) in totals.items():
            if key in drawn:
                drawn[key].append(total[picks].sum(1) / count[picks].sum(1))
    out, both, taken_off = {}, 0.0, {}
    for name, key in names:
        mean = {arm: np.concatenate(drawn[name, arm]) for arm in ("before", "after")}
        mean["gain"] = mean["before"] - mean["after"]
        out[key] = {arm: [float(v) for v in np.percentile(values, [2.5, 97.5])]
                    for arm, values in mean.items()}
        # A draw with no clock to average on a mean took nothing off it.
        gain = np.nan_to_num(mean["gain"])
        both = both + gain
        taken_off[name] = {"mean": float(np.mean(gain)), "error": float(np.std(gain))}
    # What the fit took off each mean and off the two together, draw by draw: the mean of
    # the draws and their standard error.
    out["taken_off"] = taken_off
    out["together"] = {"gain": [float(v) for v in np.percentile(both, [2.5, 97.5])],
                       "mean": float(np.mean(both)), "error": float(np.std(both))}
    return out


def same_readings(corpus, before, after, samples=None):
    """The winner's own clock on the readings where both sets of clocks have one. `measure`
    scores each on the readings it speaks on, and a set that speaks only late in a game is
    flattered by that; this is the two on the same readings, road by road and together."""
    s = corpus.sample
    live = s["alive"] & (s["turn"] < s["end"]) & s["won"]
    if samples is not None:
        live = live & samples
    left = (s["end"] - s["turn"]).astype(float)
    victory = corpus.victory[s["game"]]
    out, every = {}, live & False
    for road in ROADS:
        r = ROAD[road]
        rows = live & (victory == r)
        both = rows & np.isfinite(before[:, r]) & np.isfinite(after[:, r])
        if not both.any():
            continue
        every = every | both
        out[road] = {"n": int(rows.sum()), "both": int(both.sum()),
                     "before": float(np.abs(before[both, r] - left[both]).mean()),
                     "after": float(np.abs(after[both, r] - left[both]).mean())}
    own = np.maximum(victory, 0)
    index = np.arange(len(left))
    if every.any():
        out["all"] = {"n": int((live & (victory >= 0)).sum()), "both": int(every.sum()),
                      "before": float(np.abs(before[index, own][every] - left[every]).mean()),
                      "after": float(np.abs(after[index, own][every] - left[every]).mean())}
    return out


def show(label, m):
    print(f"== {label}")
    print(f"  winner's own clock: mean miss {m['winner_mean']:.1f}, median {m['winner_median']:.1f}, no clock {m['winner_unpriced']:.0%}")
    for road, v in m["roads"].items():
        print(f"    {road:11s} n={v['n']:6d} no clock={v['unpriced']:.2f} mean={v['mean']:6.1f} median={v['median']:6.1f} bias={v['bias']:+6.1f}")
    print("  soonest clock on the table against the real end (mean miss, median miss, median clock - actual, winner and road named)")
    for name, v in m["phases"].items():
        print(f"    {name:9s} n={v['n']:6d} mean={v['mean']:5.1f} median={v['median']:5.1f} bias={v['bias']:+5.1f} right={v['right']:.2f}")
    print("  everybody else: share of clocks already run out at the real end, by how many turns")
    for road, v in m["losers"].items():
        print(f"    {road:11s} n={v['n']:7d} early={v['early']:.3f} by={v['by']:5.1f}")


def engine(corpus):
    """The clocks the exporting build would show. A build from before it wrote them is read
    as publishing its fitted clock wherever it had one, and the forecaster's own elsewhere."""
    if corpus.shown is not None:
        return corpus.shown
    return np.where(np.isfinite(corpus.fitted), corpus.fitted, corpus.published)


def by_record(corpus, record):
    """Every sample's clocks as a build that carried `record`'s table would have published
    them, and the games at a shape that table was published to: its models' arithmetic on
    the readings the games exported at those shapes, the forecaster's clocks at every other.
    A table is compared with the one it replaces on the same boards this way."""
    import corpus as C
    import fit
    levels = record["levels"]
    published = {tuple(shape) for shape in record["tables"]["published"]}
    at = np.array([(game["players"], C.SPEED_LIMITS[game["speed"]], levels.index(game["difficulty"]))
                   in published for game in corpus.games]) & ~corpus.own_limit
    clocks = fit.clocks(corpus, record["models"])
    elsewhere = ~at[corpus.sample["game"]]
    clocks[elsewhere] = corpus.published[elsewhere]
    return clocks, at


FRESH = os.path.join(os.path.dirname(os.path.abspath(__file__)), "fresh.json")


def main():
    import corpus as C
    import emit
    paths = [arg for arg in sys.argv[1:] if arg != "--write"]
    replaced = None
    if "--before" in paths:
        with open(paths[paths.index("--before") + 1]) as handle:
            replaced = json.load(handle)
        del paths[paths.index("--before"):paths.index("--before") + 2]
    games = C.load(paths)
    fields = sorted(set(games.field))
    record = {}
    groups = [(field, games.field == field) for field in fields]
    # Every table but the stock one together, when more than one was played: a field of a
    # few games says little by itself.
    if len(fields) > 1 and (~games.stock).any():
        groups.append(("other_tables", ~games.stock))
        # ... and speed by speed: a miss is in the game's own turns, six of Marathon's to one
        # of Online's, so a mean over every speed is mostly the slow ones.
        speeds = np.array([game["speed"] for game in games.games])
        for speed in sorted(set(speeds[~games.stock]), key=lambda name: C.SPEED_LIMITS[name]):
            groups.append((f"other_tables_{speed}", ~games.stock & (speeds == speed)))
        # ... and a difficulty at a time, the stock table's games with their difficulty's.
        levels = np.array([game["difficulty"] for game in games.games])
        for level in sorted(set(levels)):
            groups.append((f"difficulty_{level}", levels == level))
    if replaced is not None:
        # The other tables apart: the ones the table before was published at too, where the
        # two tables are compared, and the ones this table adds, where the forecaster was.
        was, at = by_record(games, replaced)
        groups.append(("other_tables_already", ~games.stock & at))
        groups.append(("tables_added", ~at))
    for field, of_field in groups:
        if not of_field.any():
            continue
        rows = of_field[games.sample["game"]]
        before, after = measure(games, games.published, rows), measure(games, engine(games), rows)
        show(f"{field}: {int(of_field.sum())} games, the forecaster alone", before)
        show(f"{field}: the clocks the exporting build published", after)
        seeds = [int(game["seed"]) for game, mine in zip(games.games, of_field) if mine]
        record[field] = {"games": int(of_field.sum()), "seeds": [min(seeds), max(seeds)],
                         "before": before, "after": after,
                         "same_readings": same_readings(games, games.published, engine(games), rows),
                         "interval": intervals(games, games.published, engine(games), rows)}
        both = record[field]["same_readings"].get("all")
        if both:
            print(f"  winner's own clock on the {both['both']} readings both have one for: "
                  f"{both['before']:.1f} by the forecaster, {both['after']:.1f} by the build")
        if replaced is not None:
            record[field]["replaced"] = {"scores": measure(games, was, rows),
                                         "interval": intervals(games, was, engine(games), rows)}
            show(f"{field}: the table before", record[field]["replaced"]["scores"])
            for key, label in (("winner_mean", "winner's own clock"), ("soonest_mean", "soonest clock")):
                low, high = record[field]["replaced"]["interval"][key]["gain"]
                print(f"  {label}: the build takes {low:+.2f} to {high:+.2f} off the table before")
    if "--write" in sys.argv[1:]:
        # A field of a handful of games is printed above and kept only within its groups.
        kept = {field: scores for field, scores in record.items()
                if scores["games"] >= FEWEST_KEPT or field.startswith("other_tables")}
        with open(FRESH, "w") as handle:
            json.dump(emit.plain(kept), handle, indent=1, sort_keys=True, allow_nan=False)
            handle.write("\n")
        print(f"wrote {FRESH}")


if __name__ == "__main__":
    main()

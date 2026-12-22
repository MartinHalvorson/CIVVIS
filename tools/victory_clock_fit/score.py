"""How good a set of clocks is, against how the games really ended.

`clocks` is an array [sample, road] of turns left (nan = no clock), in the game's own turns.
"""
import numpy as np

from corpus import ROADS, ROAD

PHASES = [(0, 50), (50, 100), (100, 150), (150, 200), (200, 10_000)]


def measure(corpus, clocks, samples=None):
    """Returns a dict of the headline numbers over `samples` (a boolean mask over samples)."""
    s = corpus.sample
    live = s["alive"] & (s["turn"] < s["end"])
    if samples is not None:
        live = live & samples
    left = (s["end"] - s["turn"]).astype(float)
    victory = corpus.victory[s["game"]]
    out = {"roads": {}, "phases": {}, "losers": {}}
    # 1. the winner's own clock on the road it won by
    all_miss = []
    for road in ("science", "culture", "religious", "diplomatic"):
        r = ROAD[road]
        rows = live & s["won"] & (victory == r)
        clock = clocks[rows, r]
        priced = np.isfinite(clock)
        miss = clock[priced] - left[rows][priced]
        all_miss.append(np.abs(miss))
        out["roads"][road] = {
            "n": int(rows.sum()), "unpriced": float(1 - priced.mean()) if rows.any() else 0.0,
            "mean": float(np.abs(miss).mean()) if miss.size else float("nan"),
            "median": float(np.median(np.abs(miss))) if miss.size else float("nan"),
            "bias": float(np.median(miss)) if miss.size else float("nan"),
        }
    all_miss = np.concatenate(all_miss) if all_miss else np.array([])
    out["winner_mean"] = float(all_miss.mean()) if all_miss.size else float("nan")
    out["winner_median"] = float(np.median(all_miss)) if all_miss.size else float("nan")
    out["winner_unpriced"] = float(1 - sum(v["n"] * (1 - v["unpriced"]) for v in out["roads"].values())
                                   / max(1, sum(v["n"] for v in out["roads"].values())))
    # 2. the table's soonest clock against the real end, one reading a game and turn
    capped = np.where(np.isfinite(clocks), clocks, np.inf)
    capped = np.where(corpus.enabled, capped, np.inf)
    capped[~live] = np.inf
    soonest_road = capped.argmin(axis=1)
    soonest = capped.min(axis=1)
    key = s["game"].astype(np.int64) * 100_000 + s["turn"]
    order = np.lexsort((soonest, key))
    first = np.ones(len(order), dtype=bool)
    first[1:] = key[order][1:] != key[order][:-1]
    lead = order[first]                    # the seat holding the soonest clock, per game-turn
    lead = lead[live[lead]]
    estimate = np.minimum(soonest[lead], (s["limit"] - s["turn"])[lead])
    miss = estimate - left[lead]
    right = (soonest_road[lead] == victory[lead]) & s["won"][lead] & np.isfinite(soonest[lead])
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
        rows = live & ~(s["won"] & (victory == r)) & np.isfinite(clocks[:, r])
        if not rows.any():
            continue
        short = left[rows] - clocks[rows, r]
        early = short > 0
        out["losers"][road] = {
            "n": int(rows.sum()), "early": float(early.mean()),
            "by": float(short[early].mean()) if early.any() else 0.0,
        }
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

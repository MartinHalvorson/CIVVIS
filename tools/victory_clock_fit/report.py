#!/usr/bin/env python3
"""Print the checked-in fit's record as the tables a write-up cites.

    python3 tools/victory_clock_fit/report.py [--fields]

Reads `clock_model.json` and nothing else, so it needs no numpy and no games. `--fields` adds
every field's own three tables.
"""
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROADS = ["science", "culture", "religious", "diplomatic"]
PHASES = ["t0-50", "t50-100", "t100-150", "t150-200", "t200-end", "all"]
LOSERS = ["science", "culture", "religious", "diplomatic"]


def tables(before, after):
    lines = ["| Winner's own clock | Rows | No clock, before | after | Mean miss, before | after | Median miss, before | after |",
             "|---|---|---|---|---|---|---|---|"]
    for road in ROADS:
        b, a = before["roads"][road], after["roads"][road]
        if not b["n"] or a["mean"] is None:
            continue
        was = (f"{b['mean']:.1f}", f"{b['median']:.1f}") if b["mean"] is not None else ("-", "-")
        lines.append(f"| {road.capitalize()} | {b['n']} | {b['unpriced']:.0%} | {a['unpriced']:.0%} | "
                     f"{was[0]} | {a['mean']:.1f} | {was[1]} | {a['median']:.1f} |")
    lines.append(f"| Every road | | {before['winner_unpriced']:.0%} | {after['winner_unpriced']:.0%} | "
                 f"{before['winner_mean']:.1f} | {after['winner_mean']:.1f} | "
                 f"{before['winner_median']:.1f} | {after['winner_median']:.1f} |")
    lines += ["", "| Soonest clock on the table | Readings | Mean miss, before | after | Median clock minus real, before | after | Winner and road named, before | after |",
              "|---|---|---|---|---|---|---|---|"]
    for phase in PHASES:
        if phase not in before["phases"] or before["phases"][phase]["n"] < 50:
            continue        # a handful of readings is not a figure
        b, a = before["phases"][phase], after["phases"][phase]
        name = "Whole game" if phase == "all" else "Turns " + phase[1:].replace("-end", " on")
        lines.append(f"| {name} | {b['n']} | {b['mean']:.1f} | {a['mean']:.1f} | {b['bias']:+.1f} | "
                     f"{a['bias']:+.1f} | {b['right']:.0%} | {a['right']:.0%} |")
    lines += ["", "| Everybody else's clock | Clocks, before | after | Already run out at the real end, before | after | By (turns), before | after |",
              "|---|---|---|---|---|---|---|"]
    for road in LOSERS:
        b = before["losers"].get(road, {"n": 0, "early": 0.0, "by": 0.0})
        a = after["losers"].get(road, {"n": 0, "early": 0.0, "by": 0.0})
        lines.append(f"| {road.capitalize()} | {b['n']} | {a['n']} | {b['early']:.1%} | {a['early']:.1%} | "
                     f"{b['by']:.1f} | {a['by']:.1f} |")
    return "\n".join(lines)


def fields(record):
    """One line a field: the two headline means, and which way the table's soonest clock leans."""
    lines = ["| Field | Games | Fitted on | Winner's clock, before | after | Soonest clock, before | after | Median clock minus real, before | after | Winner and road named, before | after |",
             "|---|---|---|---|---|---|---|---|---|---|---|"]
    for field, scores in sorted(record["held_out"]["by_field"].items()):
        b, a = scores["before"], scores["after"]
        tb, ta = b["phases"]["all"], a["phases"]["all"]
        fitted = "yes, 3 in 10 held out" if field in record["fitted_on"] else "no"
        lines.append(f"| `{field}` | {record['corpus'][field]['games']} | {fitted} | "
                     f"{b['winner_mean']:.1f} | {a['winner_mean']:.1f} | {tb['mean']:.1f} | {ta['mean']:.1f} | "
                     f"{tb['bias']:+.1f} | {ta['bias']:+.1f} | {tb['right']:.0%} | {ta['right']:.0%} |")
    return "\n".join(lines)


def main():
    with open(os.path.join(HERE, "clock_model.json")) as handle:
        record = json.load(handle)
    held = record["held_out"]
    print(f"Corpus: {json.dumps(record['corpus'], sort_keys=True)}")
    print(f"Table: {json.dumps(record['table'], sort_keys=True)}")
    print(f"Censored weight {record['censored_weight']}; {held['games']} games held out.\n")
    print("### The held-out games of the fields fitted on\n")
    print(tables(held["before"], held["after"]))
    for key, name in (("winner_mean", "winner's own clock"), ("soonest_mean", "soonest clock")):
        b, a, g = (held["interval"][key][arm] for arm in ("before", "after", "gain"))
        print(f"\nMean miss of the {name}, 95% over games: {b[0]:.1f} to {b[1]:.1f} before, "
              f"{a[0]:.1f} to {a[1]:.1f} after, {g[0]:.1f} to {g[1]:.1f} taken off.")
    print("\n### Every field\n")
    print(fields(record))
    if "--fields" in sys.argv:
        for field, scores in sorted(held["by_field"].items()):
            print(f"\n### `{field}` games\n")
            print(tables(scores["before"], scores["after"]))
    print("\n### The shipped models\n")
    print("| Regime | Rows | Winners' rows | Censored weight | Readings | Hidden units | Start kept | Sigma |")
    print("|---|---|---|---|---|---|---|---|")
    for regime in record["regimes"]:
        model = record["models"].get(regime)
        if model:
            print(f"| `{regime}` | {model['rows']} | {model['winners']} | {model['censored_weight']} | "
                  f"{len(model['index'])} | {len(model['hidden'])} | "
                  f"{model['seed'] if model['hidden'] else '-'} | {model['sigma']:.3f} |")


if __name__ == "__main__":
    main()

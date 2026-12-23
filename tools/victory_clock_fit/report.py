#!/usr/bin/env python3
"""Print the checked-in fit's record as the tables a write-up cites.

    python3 tools/victory_clock_fit/report.py

Reads `clock_model.json` and nothing else, so it needs no numpy and no games.
"""
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROADS = ["science", "culture", "religious", "diplomatic", "domination", "score"]
PHASES = ["t0-50", "t50-100", "t100-150", "t150-200", "t200-end", "all"]
LOSERS = ["science", "culture", "religious", "diplomatic", "domination"]
AXES = [("seats", "Majors"), ("speed", "Speed"), ("difficulty", "Difficulty"), ("map", "Map"),
        ("victories_off", "Victories switched off")]
SPEEDS = ["online", "quick", "standard", "epic", "marathon"]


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


def axis(record, key, name):
    """One line for each value along an axis: its games, each scored by clocks fitted without
    it, and whether the fit is carried there."""
    levels = record["levels"]
    order = {"seats": int, "speed": SPEEDS.index, "difficulty": levels.index}.get(key, str)
    rule = record["tables"]
    carried = {"seats": [str(v) for v in rule["seats"]], "speed": rule["speeds"],
               "difficulty": rule["difficulties"]}.get(key)
    head = f"| {name} | Games | Winner's clock, before | after | Soonest clock, before | after | Median clock minus real, before | after | Winner and road named, before | after |"
    lines = [head + (" Carried |" if carried is not None else ""),
             "|---" * (11 if carried is not None else 10) + "|"]
    for value in sorted(record["held_out"]["by_axis"][key], key=order):
        scores = record["held_out"]["by_axis"][key][value]
        b, a = scores["before"], scores["after"]
        line = (f"| {value} | {scores['games']} | {b['winner']:.1f} | {a['winner']:.1f} | "
                f"{b['soonest']:.1f} | {a['soonest']:.1f} | {b['bias']:+.1f} | {a['bias']:+.1f} | "
                f"{b['right']:.0%} | {a['right']:.0%} |")
        if carried is not None:
            line += (" yes |" if value in carried else " no |")
        lines.append(line)
    return "\n".join(lines)


def headline(scores, name):
    print(f"### {name}: {scores['games']} games, each scored by clocks fitted without it\n")
    print(tables(scores["before"], scores["after"]))
    for key, label in (("winner_mean", "winner's own clock"), ("soonest_mean", "soonest clock")):
        if "interval" not in scores:
            break
        b, a, g = (scores["interval"][key][arm] for arm in ("before", "after", "gain"))
        print(f"\nMean miss of the {label}, 95% over games: {b[0]:.1f} to {b[1]:.1f} before, "
              f"{a[0]:.1f} to {a[1]:.1f} after, {g[0]:.1f} to {g[1]:.1f} taken off.")
    print()


def main():
    with open(os.path.join(HERE, "clock_model.json")) as handle:
        record = json.load(handle)
    held = record["held_out"]
    print(f"Corpus: {json.dumps(record['corpus'], sort_keys=True)}")
    print(f"Censored weight {record['censored_weight']}; {record['folds']} parts.\n")
    headline(held["stock"], "The stock table")
    headline(held["other_tables"], "Every other table")
    for key, name in AXES:
        print(f"### By {name.lower()}\n")
        print(axis(record, key, name))
        print()
    for pool, scores in sorted(held["pools"].items()):
        headline(scores, f"The {pool} pool, never fitted on")
    rule = record["tables"]
    print(f"### Published to {len(rule['published'])} shapes\n")
    print(f"Majors {rule['seats']}; speeds {rule['speeds']}; difficulties {rule['difficulties']}; "
          f"a value is carried on {rule['fewest_games']} games or more, and every two of a shape's "
          f"three were played together in {rule['fewest_together']} games or more.")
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

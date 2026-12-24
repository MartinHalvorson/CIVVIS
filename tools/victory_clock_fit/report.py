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


def axis(part, levels, key, name):
    """One line for each value along an axis of one fit: its games, each scored by clocks
    fitted without it, and whether the fit is carried there."""
    record = part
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


def models(part):
    print("| Regime | Rows | Winners' rows | Censored weight | Readings | Hidden units | Start kept | Sigma |")
    print("|---|---|---|---|---|---|---|---|")
    for regime, model in part["models"].items():
        print(f"| `{regime}` | {model['rows']} | {model['winners']} | {model['censored_weight']} | "
              f"{len(model['index'])} | {len(model['hidden'])} | "
              f"{model['seed'] if model['hidden'] else '-'} | {model['sigma']:.3f} |")


def gathered(scores):
    """One group's headline figures on one line of a table."""
    b, a, gain = scores["before"], scores["after"], scores["interval"]
    return (f"{scores['games']} | {b['winner_mean']:.1f} | {a['winner_mean']:.1f} | "
            f"{gain['winner_mean']['gain'][0]:.1f} to {gain['winner_mean']['gain'][1]:.1f} | "
            f"{b['phases']['all']['mean']:.1f} | {a['phases']['all']['mean']:.1f} | "
            f"{gain['soonest_mean']['gain'][0]:.1f} to {gain['soonest_mean']['gain'][1]:.1f} | "
            f"{b['phases']['all']['right']:.0%} | {a['phases']['all']['right']:.0%}")


GATHERED = ("Games | Winner's clock, before | after | 95% taken off | Soonest clock, before | after | "
            "95% taken off | Winner and road named, before | after")


def pairs_apart(part):
    """The study the rule reads: pairs of values scored by clocks that never saw them together."""
    apart = part["held_out"].get("pairs_apart")
    if not apart:
        return
    print("### Values never fitted on together\n")
    print(f"| Pair | Pairs | {GATHERED} |")
    print("|---|---|---|---|---|---|---|---|---|---|---|")
    for kind, scores in apart.items():
        named = kind.replace("seats", "size").replace(" with ", " with a ")
        print(f"| A {named} | {scores['pairs']} | {gathered(scores)} |")
    print()


def fresh():
    """`fresh.json`: games played after the fit by the build that carries its table."""
    path = os.path.join(HERE, "fresh.json")
    if not os.path.exists(path):
        return
    with open(path) as handle:
        played = json.load(handle)
    print("\n## Games played after the fit\n")
    print(f"| Played after the fit | {GATHERED} | Median clock minus real, before | after |")
    print("|---|---|---|---|---|---|---|---|---|---|---|---|")
    order = (["site", "other_tables"] + [f"other_tables_{speed}" for speed in SPEEDS]
             + ["other_tables_already", "tables_added"])
    for name in order + sorted(set(played) - set(order)):
        if name not in played:
            continue
        scores = played[name]
        label = {"site": "The stock table", "other_tables": "Every other table",
                 "other_tables_already": "Other tables the table before was published at too",
                 "tables_added": "Tables this one adds"}.get(
            name, name.replace("other_tables_", "Other tables, ").replace("site-", "At ")
            .replace("difficulty_", "Every table at "))
        print(f"| {label} | {gathered(scores)} | {scores['before']['phases']['all']['bias']:+.1f} | "
              f"{scores['after']['phases']['all']['bias']:+.1f} |")
    if not any("replaced" in scores for scores in played.values()):
        return
    print("\n### The same games by the table this one replaced\n")
    print("| Played after the fit | Games | Winner's clock, table before | this table | 95% taken off | "
          "Soonest clock, table before | this table | 95% taken off | Winner and road named, table before | this table |")
    print("|---|---|---|---|---|---|---|---|---|---|")
    for name in ("site", "other_tables_already", "tables_added"):
        scores = played.get(name)
        if scores is None or "replaced" not in scores:
            continue
        label = {"site": "The stock table", "other_tables_already": "Other tables both were published at",
                 "tables_added": "Tables this one adds (the forecaster before)"}[name]
        was, now, gain = scores["replaced"]["scores"], scores["after"], scores["replaced"]["interval"]
        print(f"| {label} | {scores['games']} | {was['winner_mean']:.2f} | {now['winner_mean']:.2f} | "
              f"{gain['winner_mean']['gain'][0]:+.2f} to {gain['winner_mean']['gain'][1]:+.2f} | "
              f"{was['phases']['all']['mean']:.2f} | {now['phases']['all']['mean']:.2f} | "
              f"{gain['soonest_mean']['gain'][0]:+.2f} to {gain['soonest_mean']['gain'][1]:+.2f} | "
              f"{was['phases']['all']['right']:.0%} | {now['phases']['all']['right']:.0%} |")


def same(scores):
    """The winner's own clock where the forecaster and the fit both have one."""
    both = scores.get("same_readings", {}).get("all")
    return f"{both['both']} | {both['before']:.1f} | {both['after']:.1f}" if both else "- | - | -"


def setups(record):
    """Games of setups of the player's own, by the shipped clocks, and how far each is carried."""
    own = record.get("setups")
    if not own or not own["held_out"]:
        return
    print("\n### Setups of the player's own, never fitted on\n")
    print(f"| Setup | Tables | {GATHERED} | Readings both speak on | before | after | Closer |")
    print("|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|")
    for name, scores in own["held_out"].items():
        print(f"| {name.replace('_', ' ')} | {'; '.join(scores['tables'])} | {gathered(scores)} | "
              f"{same(scores)} | {'yes' if scores['closer'] else 'no'} |")
    print(f"\nCarried: {json.dumps(own['carried'], sort_keys=True)}; a value is closer on "
          f"{own['fewest_games']} games or more that read closer on both measures.")
    mercy = own.get("mercy_rule")
    if mercy and mercy["games"]:
        b, a, gain = mercy["before"], mercy["after"], mercy["interval"]
        print(f"\n### Under the Mercy Rule\n\n{mercy['games']} games beside their stock twins on the same "
              f"seeds: {mercy['same']} with the twin's readings turn for turn, {mercy['ended_by_the_rule']} "
              f"ended by the rule, {mercy['turns_cut']:.0f} turns before the twin on average. The readings "
              f"up to there, against the twin's real end: winner's own clock {b['winner_mean']:.1f} by the "
              f"forecaster and {a['winner_mean']:.1f} by the fit "
              f"({gain['winner_mean']['gain'][0]:.1f} to {gain['winner_mean']['gain'][1]:.1f} taken off), "
              f"soonest clock {b['phases']['all']['mean']:.1f} and {a['phases']['all']['mean']:.1f} "
              f"({gain['soonest_mean']['gain'][0]:.1f} to {gain['soonest_mean']['gain'][1]:.1f}). "
              f"{'Carried' if mercy['carried'] else 'Not carried'}.")
    several = own.get("together")
    if not several or not several["held_out"]:
        return
    print("\n### Several of them in one game, each carried alone\n")
    print(f"| Together | Values played | {GATHERED} | Readings both speak on | before | after | Closer |")
    print("|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|")
    for name, scores in several["held_out"].items():
        print(f"| {name.replace('_', ' ')} | {'; '.join(scores['values']).replace('_', ' ')} | "
              f"{gathered(scores)} | {same(scores)} | {'yes' if scores['closer'] else 'no'} |")
    print(f"\nCarried: {several['carried']} at once. Two when every pair of carried kinds one game "
          f"can have read closer ({len(several['asked']['2'])} pairs), three when every three did "
          f"too ({len(several['asked']['3'])}).")


def set_up(record):
    """The fit that reads the setup: every game of a setup of the player's own by the
    forecaster, by the fit of the engine's own games and by this one, and who reads what."""
    made = record.get("set_up")
    if not made or not made.get("held_out"):
        return
    readers = record["setups"]["readers"]
    whole = ("longer_turn_limit", "teams")

    def reader(name):
        kind, value = name.rsplit(" ", 1)
        listed = [kind, 1 if kind in whole else int(value)]
        return ("the engine's own" if listed in readers["played"]
                else "the setup's" if listed in readers["set_up"] else "the forecaster")

    def row(name, held, read):
        b, p, a = held["before"], held["played"], held["after"]
        gain = held["interval"]
        done = (f"{b['banked']['mean']:.1f} / {p['banked']['mean']:.1f} / {a['banked']['mean']:.1f}"
                if "banked" in b else "-")
        print(f"| {name.replace('_', ' ')} | {held['games']} | {b['winner_mean']:.1f} | {p['winner_mean']:.1f} | "
              f"{a['winner_mean']:.1f} | {gain['winner_mean']['gain'][0]:+.1f} to {gain['winner_mean']['gain'][1]:+.1f} | "
              f"{b['phases']['all']['mean']:.1f} | {p['phases']['all']['mean']:.1f} | {a['phases']['all']['mean']:.1f} | "
              f"{gain['soonest_mean']['gain'][0]:+.1f} to {gain['soonest_mean']['gain'][1]:+.1f} | {done} | "
              f"{'yes' if held['closer'] else 'no'} | {read} |")

    head = ("| Games | Winner's own clock: forecaster | fit of the engine's own games | fit that reads the "
            "setup | 95% it takes off the forecaster | Soonest clock: forecaster | engine's own | the setup's | "
            "95% taken off | A road finished short of winning: the three | Closer | Read by |")
    print("\n### The fit that reads the setup\n")
    print(f"Made on {sum(made['corpus']['pools'].values())} games, {made['games_of_own_setups']} of them with a "
          f"setup of the player's own, the setup among the readings ({', '.join(made['readings'])}). Every "
          f"game is read by a fit made without its fifth of the games.\n")
    wait = made.get("wait_behind") or {}
    if wait.get("end"):
        tried = ", ".join(f"{turns}: {wait['end'][str(turns)]:.1f}" for turns in wait["waits"])
        print(f"Where a winner needs more than one victory, a road behind a seat's soonest waits "
              f"{wait['turns']} turns for each road ahead of it. Mean miss of the soonest clock on the "
              f"{wait['games']} games that ask two, by the wait: {tried}. Chosen without each fifth of "
              f"those games: {', '.join(map(str, wait['parts']))}.\n")
    print("| One thing set, at the stock table " + head)
    print("|" + "---|" * 13)
    for name, held in made["held_out"].items():
        row(name, held, reader(name))
    print(f"\nCarried: {json.dumps(made['carried'], sort_keys=True)}; a value is closer on "
          f"{made['fewest_games']} games or more that read no further on any measure and closer on one.")
    several = made["together"]
    if several["held_out"]:
        print("\n| Several at once, each carried alone " + head)
        print("|" + "---|" * 13)
        for count, held in several["held_out"].items():
            row(f"{count} things", held, "the setup's" if int(count) <= several["carried"] else "the forecaster")
        print(f"\nCarried: {several['carried']} at once.\n")
        more = several.get("where_priced") or {}
        if more.get("held_out"):
            print("| More at once, the fit only where the forecaster has a clock | Games | Winner's own clock: "
                  "forecaster | fit | 95% taken off | Soonest clock: forecaster | fit | 95% taken off | "
                  "A road finished short of winning: forecaster | fit | Closer |")
            print("|" + "---|" * 11)
            for count, held in more["held_out"].items():
                b, a, gain = held["before"], held["after"], held["interval"]
                print(f"| {count} things | {held['games']} | {b['winner_mean']:.1f} | {a['winner_mean']:.1f} | "
                      f"{gain['winner_mean']['gain'][0]:+.1f} to {gain['winner_mean']['gain'][1]:+.1f} | "
                      f"{b['phases']['all']['mean']:.1f} | {a['phases']['all']['mean']:.1f} | "
                      f"{gain['soonest_mean']['gain'][0]:+.1f} to {gain['soonest_mean']['gain'][1]:+.1f} | "
                      f"{b['banked']['mean']:.1f} | {a['banked']['mean']:.1f} | {'yes' if held['closer'] else 'no'} |")
            print(f"\nCarried so: {more['carried']} at once.\n")
        print("| Set together | Games | Winner's own clock: forecaster | the setup's fit | Soonest clock: forecaster | the setup's fit |")
        print("|---|---|---|---|---|---|")
        for name, scores in several["kinds"].items():
            b, a = scores["before"], scores["after"]
            print(f"| {name.replace('_', ' ')} | {scores['games']} | {b['winner']:.1f} | {a['winner']:.1f} | "
                  f"{b['soonest']:.1f} | {a['soonest']:.1f} |")
        for name, scores in several.get("apart", {}).items():
            b, a = scores["before"], scores["after"]
            print(f"\nKept apart: {name.replace('_', ' ')} ({scores['games']} games, "
                  f"{scores['ended_on_the_limit']} ended on the limit; winner's own clock {b['winner']:.1f} by "
                  f"the forecaster and {a['winner']:.1f} by the setup's fit, soonest {b['soonest']:.1f} and "
                  f"{a['soonest']:.1f}).")
    other = made["other_tables"]
    if other["games"]:
        b, a, gain = other["before"], other["after"], other["interval"]
        print(f"\nAt another table ({'; '.join(other['tables'])}): {other['games']} games with a setup of "
              f"their own, each by the fit that reads it at the stock table. Winner's own clock "
              f"{b['winner_mean']:.1f} by the forecaster and {a['winner_mean']:.1f} by the fits "
              f"({gain['winner_mean']['gain'][0]:+.1f} to {gain['winner_mean']['gain'][1]:+.1f} taken off), soonest "
              f"clock {b['phases']['all']['mean']:.1f} and {a['phases']['all']['mean']:.1f} "
              f"({gain['soonest_mean']['gain'][0]:+.1f} to {gain['soonest_mean']['gain'][1]:+.1f}). "
              f"{'Read at every table.' if other['closer'] else 'Read at the stock table only.'}")
    there = other.get("at_once") or {}
    if there.get("held_out"):
        def row(count, held, how):
            b, a, gain = held["before"], held["after"], held["interval"]
            banked = (f"{b['banked']['mean']:.1f} | {a['banked']['mean']:.1f}" if "banked" in b else " | ")
            return (f"| {count} things, {how} | {held['games']} | {b['winner_mean']:.1f} | {a['winner_mean']:.1f} | "
                    f"{gain['winner_mean']['gain'][0]:+.1f} to {gain['winner_mean']['gain'][1]:+.1f} | "
                    f"{b['phases']['all']['mean']:.1f} | {a['phases']['all']['mean']:.1f} | "
                    f"{gain['soonest_mean']['gain'][0]:+.1f} to {gain['soonest_mean']['gain'][1]:+.1f} | "
                    f"{banked} | {'yes' if held['closer'] else 'no'} |")
        print(f"\n| Several at once at another table ({len(there['tables'])} tables) | Games | Winner's own "
              "clock: forecaster | fit | 95% taken off | Soonest clock: forecaster | fit | 95% taken off | "
              "A road finished short of winning: forecaster | fit | Closer |")
        print("|" + "---|" * 11)
        for count, held in there["held_out"].items():
            print(row(count, held, "every road"))
        for count, held in there["where_priced"]["held_out"].items():
            print(row(count, held, "where the forecaster has a clock"))
        print(f"\nCarried at another table: {there['carried']} at once, "
              f"{there['where_priced']['carried']} where the forecaster has a clock.")
    unseen = made.get("unseen_values") or {}
    if unseen:
        print("\n| A value the fit was made on no game of | Read by | Games | Winner's own clock: forecaster | "
              "fit | 95% taken off | Soonest clock: forecaster | fit | 95% taken off | "
              "A road finished short of winning: forecaster | fit | Closer |")
        print("|" + "---|" * 12)
        for name, held in unseen.items():
            b, a, gain = held["before"], held["after"], held["interval"]
            banked = (f"{b['banked']['mean']:.1f} | {a['banked']['mean']:.1f}" if "banked" in b else " | ")
            by = "the fit of the engine's own games" if held["read_by"] == "played" else "the fit that reads the setup"
            print(f"| {name} | {by} | {held['games']} | {b['winner_mean']:.1f} | "
                  f"{a['winner_mean']:.1f} | {gain['winner_mean']['gain'][0]:+.1f} to "
                  f"{gain['winner_mean']['gain'][1]:+.1f} | {b['phases']['all']['mean']:.1f} | "
                  f"{a['phases']['all']['mean']:.1f} | {gain['soonest_mean']['gain'][0]:+.1f} to "
                  f"{gain['soonest_mean']['gain'][1]:+.1f} | {banked} | {'yes' if held['closer'] else 'no'} |")


def borrowed(mirror, levels):
    """The mirrored tables asked whether the fit of the engine's own games reads them closer."""
    lent = mirror.get("borrowed")
    if not lent or not lent["held_out"]:
        return
    print("\n### Mirrored tables by the fit of the engine's own games\n")
    print(f"| Table | {GATHERED} | Readings both speak on | before | after | Borrowed |")
    print("|---|---|---|---|---|---|---|---|---|---|---|---|---|---|")
    for key, scores in lent["held_out"].items():
        seats, limit, level = (int(part) for part in key.split(","))
        lines = lent.get("lines", {}).get(key)
        print(f"| {seats} majors, {limit} turns, {levels[level]} | {gathered(scores)} | {same(scores)} | "
              f"{'through its lines' if lines else 'yes' if [seats, limit, level] in lent['tables'] else 'no'} |")
        read = lent.get("through_lines", {}).get(key)
        if read:
            print(f"| the same, each game through lines made without it | {gathered(read)} | {same(read)} | "
                  f"{'yes' if lines else 'no'} |")
    print(f"\nBorrowed where at least {lent['fewest_games']} mirrored games were recorded and the "
          f"whole 95% interval taken off both clocks is above zero: {lent['tables']}.")
    for key, lines in lent.get("lines", {}).items():
        won = lent["won"][key]
        print(f"\nThe lines at {key} (a road at least {lent['fewest_won_for_a_line']} of the table's games "
              "were won on): " + "; ".join(f"{road} bias {bias:.3f} slope {slope:.3f} ({won[road]} games won)"
                                           for road, (bias, slope) in lines.items()) + ".")


def rule(part):
    made = part["tables"]
    needed = made["together_needed"]
    print(f"Majors {made['seats']}; speeds {made['speeds']}; difficulties {made['difficulties']}; "
          f"a value is carried on {made['fewest_games']} games or more. "
          + (f"Played together in {made['fewest_together']} games or more: {', '.join(needed)}. "
             if needed else "No two values have to have been played together. ")
          + f"Shapes: {made['published']}.")
    print(f"Games won by each regime's road at a size carried to: "
          f"{json.dumps(part['won_at_size'], sort_keys=True)}; "
          f"{part['fewest_winning_games']} or more keep the fitted clock.")


def main():
    with open(os.path.join(HERE, "clock_model.json")) as handle:
        record = json.load(handle)
    held, levels = record["held_out"], record["levels"]
    print(f"Corpus: {json.dumps(record['corpus'], sort_keys=True)}")
    print(f"Censored weight {record['censored_weight']}; {record['folds']} parts.\n")
    headline(held["stock"], "The stock table")
    headline(held["other_tables"], "Every other table")
    headline(held["published"], "Every table published to")
    if "unpublished" in held:
        headline(held["unpublished"], "The tables not published to")
    for key, name in AXES:
        print(f"### By {name.lower()}\n")
        print(axis(record, levels, key, name))
        print()
    pairs_apart(record)
    for pool, scores in sorted(held["pools"].items()):
        headline(scores, f"The {pool} pool, never fitted on")
    print(f"### Published to {len(record['tables']['published'])} shapes\n")
    rule(record)
    print("\n### The shipped models\n")
    models(record)
    setups(record)
    set_up(record)
    mirror = record["mirror"]
    if not mirror["models"]:
        fresh()
        return
    print("\n## Mirrored games of Civilization VI\n")
    print(f"Corpus: {json.dumps(mirror['corpus'], sort_keys=True)}\n")
    headline(mirror["held_out"]["published"], "The tables published to")
    if "unpublished" in mirror["held_out"]:
        headline(mirror["held_out"]["unpublished"], "The tables not published to")
    for key, name in AXES:
        if len(mirror["held_out"]["by_axis"][key]) > 1:
            print(f"### By {name.lower()}\n")
            print(axis(mirror, levels, key, name))
            print()
    print("### The same boards by the fit of the engine's own games\n")
    print(f"| {GATHERED} |")
    print("|---|---|---|---|---|---|---|---|---|")
    print(f"| {gathered(mirror['held_out']['played_fit'])} |\n")
    print(f"### Published to {len(mirror['tables']['published'])} shapes\n")
    rule(mirror)
    print("\n### The shipped models\n")
    models(mirror)
    borrowed(mirror, levels)
    fresh()


if __name__ == "__main__":
    main()

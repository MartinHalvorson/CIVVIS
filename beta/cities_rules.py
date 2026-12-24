"""Whether the rules that add cities also win more, by the victories allowed.

Every self-play batch deals each rule of the AI on or off at random, seat by
seat. Since 2026-12-24 its report (`docs/gene_screens`) says what each rule
does to the cities a seat holds at turn 100 (`unit_ledger.cities_150`, Online
turn 99); it always said what the rule does to the win rate.

⭐ WHY (2026-12-24). Nine cities by turn 100 is the lead that goes with the
most Lv 8 Deity wins (Civ Analytics), and a lead a won game held is no proof
that adding it wins. Here the rules were dealt at random, so it is.

The cities are read off the newest batches that count them and the wins off
all the others, so a lucky seat cannot count as both.
"""

from __future__ import annotations

import datetime
import json
import pathlib

import science_rules

#: The column of a report's `unit_ledger` read, and the batches it is read
#: off, the newest that carry it: a rule's cities are known to about 0.017
#: over one batch and 0.010 over three, where rules differ by 0.04.
COLUMN, BATCHES = "cities_150", 3
#: How many standard errors from nought a rule's cities stand to be told: of
#: 830 rules that did nothing about one would be on each side.
CLEAR = 3.0
#: The fewest rules on a side, and the fewest batches of wins, told with.
FEWEST, LEAST_BATCHES = 5, 4
#: How many of the rules that add the most are told one by one.
NAMED = 8
WORDS = pathlib.Path("beta/rule_words.json")
LEDGER = pathlib.Path("docs/gene_ledger.json")
LIVE = pathlib.Path("deploy/live-force-on.txt")


def _held(rule: dict) -> dict:
    return (rule.get("unit_ledger") or {}).get(COLUMN) or {}


def _pooled(readings) -> dict[str, tuple[float, float]]:
    """`{tag: (mean, standard error)}` of `(tag, worth, error)` readings, each
    weighed by its error."""
    held: dict[str, list[float]] = {}
    for tag, worth, error in readings:
        science_rules._weigh(held, tag, worth, error)
    return {tag: (sum_ / weight, weight ** -0.5) for tag, (sum_, weight) in held.items()}


def _span(reports: list[dict]) -> list[str]:
    """The first and last day `reports` were played on."""
    times = [report.get("continuous_batch_timing") or {} for report in reports]
    days = sorted(str(timing[key])[:10] for timing in times for key in ("started_at", "completed_at") if timing.get(key))
    for one in days:
        datetime.date.fromisoformat(one)
    return [days[0], days[-1]] if days else []


def _json(path: pathlib.Path) -> dict:
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return {}


def _live(source: pathlib.Path) -> set[str]:
    """The rules the live seat has on beside the defaults."""
    try:
        lines = (source / LIVE).read_text(encoding="utf-8").splitlines()
    except OSError:
        return set()
    return {tag.strip() for line in lines if not line.startswith("#") for tag in line.split(",") if tag.strip()}


def cities_rules(source: pathlib.Path) -> dict | None:
    """`{"games", "days", "read", "counts": {set: {"adds" | "costs": [rules, win
    more, win fewer]}}, "rules": [[tag, words, cities, where, {set: [points,
    margin]}], ...]}`, or `None` while too few batches count cities.

    `games` and `days` are those the wins are read off and `read` the games
    the cities are; a win rate is told apart from no change by its 95% margin.
    `where` is "on" for a rule on by default, "live" for one only the live
    seat has on, and "off"."""
    reports = science_rules._reports(source)
    counting = [report for report in reports if any(_held(rule) for rule in report["genes"])][:BATCHES]
    others = [report for report in reports if not any(report is one for one in counting)]
    if not counting or len(others) < LEAST_BATCHES:
        return None
    cities = _pooled((rule["tag"], _held(rule).get("diff"), _held(rule).get("se")) for report in counting for rule in report["genes"])
    wins = {name: _pooled((rule["tag"], rule.get("win_delta_pp"), rule.get("win_se_pp")) for report in others for mask in masks
                          for rule in (report["genes_by_mask"].get(mask) or {}).get("genes") or [])
            for name, masks in science_rules.SETS.items()}
    told = [tag for tag, (added, error) in cities.items() if abs(added) >= CLEAR * error and all(tag in held for held in wins.values())]
    sides = {"adds": [tag for tag in told if cities[tag][0] > 0], "costs": [tag for tag in told if cities[tag][0] < 0]}
    if len(sides["adds"]) < FEWEST:
        return None
    clear = lambda name, tag: (abs(wins[name][tag][0]) > 1.96 * wins[name][tag][1]) * (1 if wins[name][tag][0] > 0 else -1)
    words = _json(source / WORDS).get("words") or {}
    on, live = set((_json(source / LEDGER).get("rules") or {}).get("deployment_genome") or []), _live(source)
    return {
        "games": sum(int(report["games"]) for report in others),
        "days": _span(others),
        "read": sum(int(report["games"]) for report in counting),
        "counts": {name: {side: [len(tags), sum(clear(name, tag) > 0 for tag in tags), sum(clear(name, tag) < 0 for tag in tags)]
                          for side, tags in sides.items()} for name in wins},
        "rules": [[tag, words.get(tag, ""), round(cities[tag][0], 2), "on" if tag in on else "live" if tag in live else "off",
                   {name: [round(wins[name][tag][0], 2), round(1.96 * wins[name][tag][1], 2)] for name in wins}]
                  for tag in sorted(sides["adds"], key=lambda tag: -cities[tag][0])[:NAMED]],
    }

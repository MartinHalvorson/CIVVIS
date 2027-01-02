"""What is worth adding: whether the rules that add Production, districts,
science or cities also win more, by the victories allowed.

Every self-play batch deals each rule of the AI on or off at random, seat by
seat, and its report (`docs/gene_screens`) says what each rule does to a
seat's cities, districts and Production at Online turn 99 (`unit_ledger`,
since 2026-12-24), to its science at the end of the game, and to its win rate,
the last once per set of victories.

⭐ WHY (2026-12-24). Twelve districts, 100 Production and nine cities by turn
100 are the leads that go with the most Lv 8 Deity wins (Civ Analytics), and
a lead a won game held is no proof that adding it wins. Here the rules were
dealt at random, so it is.

What a rule adds is read off the newest batches that count all four and its
wins off all the others, so a lucky seat cannot count as both. All four are
read off the same batches: over more games more rules stand clear, the small
ones, and those win less often.

⭐ ONLY GAMES LIKE TODAY'S (2026-12-24). Until #9112 every seat of a game with
every victory on moved its World Congress votes to the winning side: 90% of
them ended in a Diplomatic victory, mostly on one of three set turns, and a
third do now. What a rule was worth then says less of what it is worth now:
its points correlate at 0.41 (0.25 to 0.80), the noise taken out, where two
batches from before do at 0.94 to 1.00 with the rest. With the Diplomatic
victory off they do at 0.94 even across December 23, when Culture went from
14% of the endings to 40%. So a set's wins are read off the batches with about today's share of
Diplomatic victories, and a set with few such games is not told yet.
"""

from __future__ import annotations

import datetime
import json
import pathlib
import sys

REPORTS = pathlib.Path("docs/gene_screens")
#: The newest batches read, by their games.
GAMES = 600_000
#: Each set of victories told, the most games first, and the masks of the
#: reports that make it up.
SETS = {"off": ["diplomatic", "diplomatic+religious"], "all": ["none"]}
#: How far a batch's share of Diplomatic victories may be from the newest's
#: for its wins to be read, and the fewest games a set is told on.
ALIKE, LEAST_GAMES = 0.15, 60_000
#: What a rule can add: its name, the places it hides in one rule's row of a
#: report, and the decimals its amount is told to.
MEASURES = [("production", ("unit_ledger", "production_150"), 1), ("districts", ("unit_ledger", "districts_150"), 2),
            ("science", ("science_end",), 1), ("cities", ("unit_ledger", "cities_150"), 2)]
#: One added without the other: what cities are worth by themselves.
APART = [("cities", "production"), ("production", "cities")]
#: The batches the amounts are read off, at the most.
BATCHES = 3
#: How many standard errors from nought an amount stands to be told (of 830
#: rules that did nothing about one would be on each side), and under how many
#: a rule is told as adding none.
CLEAR, NONE = 3.0, 2.0
#: The fewest rules a measure is told with.
FEWEST = 5
#: How many of the rules that add the most are told one by one.
NAMED = 6
WORDS = pathlib.Path("beta/rule_words.json")
LEDGER = pathlib.Path("docs/gene_ledger.json")
LIVE = pathlib.Path("deploy/live-force-on.txt")


def reports(source: pathlib.Path) -> list[dict]:
    """The newest batches under one contract that together hold `GAMES`, the
    newest first."""
    tools = str(pathlib.Path(__file__).resolve().parent.parent / "tools")
    added = tools not in sys.path
    if added:
        sys.path.insert(0, tools)
    try:
        import evidence_floor
    finally:
        if added and tools in sys.path:
            sys.path.remove(tools)
    named = [(at[1], path) for path in (source / REPORTS).glob("*.json") if (at := evidence_floor.BATCH_START.search(path.name))]
    if not named:
        return []
    newest = json.loads(max(named)[1].read_text(encoding="utf-8"))
    kept, games = [], 0
    # `genes_by_mask` plays only the six-seat standard table across unmixed and CPL-mixed batches.
    for report in evidence_floor.published_reports(source / REPORTS, newest, same_table_mix=False):
        if games >= GAMES:
            break
        if report.get("genes_by_mask"):
            kept.append(report)
            games += int(report["games"])
    return kept


def _held(rule: dict, places: tuple[str, ...]) -> dict:
    for place in places:
        rule = rule.get(place) or {}
    return rule


def _pooled(readings) -> dict[str, tuple[float, float]]:
    """`{tag: (mean, standard error)}` of `(tag, worth, error)` readings, each
    weighed by its error."""
    held: dict[str, list[float]] = {}
    for tag, worth, error in readings:
        if worth is not None and error:
            sums = held.setdefault(tag, [0.0, 0.0])
            sums[0] += worth / error ** 2
            sums[1] += 1 / error ** 2
    return {tag: (sum_ / weight, weight ** -0.5) for tag, (sum_, weight) in held.items()}


def _diplomatic(report: dict, masks: list[str]) -> float:
    """The share of the victories of a report's games of `masks` that were
    Diplomatic."""
    ends = (report.get("endings") or {}).get("by_mask_target") or {}
    won = [lane.get("won_by") or {} for mask in masks for lane in (ends.get(mask) or {}).values()]
    return sum(one.get("diplomatic", 0) for one in won) / max(1, sum(sum(one.values()) for one in won))


def _span(read: list[dict]) -> list[str]:
    """The first and last day the batches `read` were played on."""
    times = [report.get("continuous_batch_timing") or {} for report in read]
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


def worth_adding(source: pathlib.Path) -> dict | None:
    """What the rules that add each measure do to the win rate, or `None`
    while too few batches count it.

    `sets` is each set of victories told, `[name, games, days]`, the wins read
    off that many games; `waits` the games so far of one with too few, and the
    fewest it is told on. A tally is `{set: [rules, win more, win fewer]}`, a
    win rate told apart from no change by its 95% margin. `measures` holds each measure's `adds`
    and `costs` and the rules that add the most, `[tag, amount]`, the measure
    whose rules win more most often first; `apart` the rules that add `has`
    and no `lacks`; `any` every rule. `rules` says each named rule's words,
    where it is played ("on" by default, "live" in live games alone, or "off")
    and its `[points, margin]` a set. The amounts are read off `read` games,
    none of them among those the wins are."""
    every = reports(source)
    counting = [report for report in every if all(any(_held(rule, places).get("se") for rule in report["genes"]) for _, places, _ in MEASURES)][:BATCHES]
    others = [report for report in every if not any(report is one for one in counting)]
    if not counting:
        return None
    sets, waits, wins = [], {}, {}
    for name, masks in SETS.items():
        today = _diplomatic(every[0], masks)
        like = [report for report in others if abs(_diplomatic(report, masks) - today) <= ALIKE]
        games = sum(int((report["genes_by_mask"].get(mask) or {}).get("games") or 0) for report in like for mask in masks)
        if games < LEAST_GAMES:
            waits[name] = [games, LEAST_GAMES]
            continue
        sets.append([name, games, _span(like)])
        wins[name] = _pooled((rule["tag"], rule.get("win_delta_pp"), rule.get("win_se_pp")) for report in like for mask in masks
                             for rule in (report["genes_by_mask"].get(mask) or {}).get("genes") or [])
    if not sets:
        return None
    known = set.intersection(*(set(held) for held in wins.values()))
    amounts = {name: {tag: held for tag, held in _pooled((rule["tag"], _held(rule, places).get("diff"), _held(rule, places).get("se"))
                                                         for report in counting for rule in report["genes"]).items() if tag in known}
               for name, places, _ in MEASURES}
    errors = lambda name, tag: amounts[name][tag][0] / amounts[name][tag][1] if tag in amounts[name] else 0.0
    looks = lambda name, tag: (abs(wins[name][tag][0]) > 1.96 * wins[name][tag][1]) * (1 if wins[name][tag][0] > 0 else -1)
    tally = lambda tags: {name: [len(tags), sum(looks(name, tag) > 0 for tag in tags), sum(looks(name, tag) < 0 for tag in tags)] for name in wins}
    measures = []
    for name, _, places in MEASURES:
        adds = sorted((tag for tag in amounts[name] if errors(name, tag) >= CLEAR), key=lambda tag: -amounts[name][tag][0])
        if len(adds) >= FEWEST:
            measures.append({"name": name, "adds": tally(adds), "costs": tally([tag for tag in amounts[name] if errors(name, tag) <= -CLEAR]),
                             "rules": [[tag, round(amounts[name][tag][0], places)] for tag in adds[:NAMED]]})
    if not measures:
        return None
    measures.sort(key=lambda one: -sum(more / rules for rules, more, _ in one["adds"].values()))
    apart = [{"has": has, "lacks": lacks, **tally(tags)} for has, lacks in APART
             if len(tags := [tag for tag in amounts[has] if errors(has, tag) >= CLEAR and errors(lacks, tag) < NONE]) >= FEWEST]
    words = _json(source / WORDS).get("words") or {}
    on, live = set((_json(source / LEDGER).get("rules") or {}).get("deployment_genome") or []), _live(source)
    return {
        "sets": sets,
        "waits": waits,
        "read": sum(int(report["games"]) for report in counting),
        "any": tally(sorted(known)),
        "measures": measures,
        "apart": apart,
        "rules": {tag: [words.get(tag, ""), "on" if tag in on else "live" if tag in live else "off",
                        {name: [round(wins[name][tag][0], 2), round(1.96 * wins[name][tag][1], 2)] for name in wins}]
                  for tag in sorted({tag for one in measures for tag, _ in one["rules"]})},
    }

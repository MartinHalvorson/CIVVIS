"""Whether the rules that add science also win more, by the victories allowed.

Every self-play batch deals each rule of the AI on or off at random, seat by
seat, and its report (`docs/gene_screens`) holds what the rule did to the
seat's science a turn at the end of the game and to its win rate, the second
once per set of victories. This sorts the rules by the science they add and
reads the wins of each lot.

⭐ WHY (2026-12-23). Half the leader's science at turn 100 is one of the
biggest leads a Lv 8 Deity game can hold, and no page said whether making the
AI better at science wins it more games. Over 600,000 games it did with the
Diplomatic victory off, and hardly did with every victory on, where nine
games in ten end in a Diplomatic one.

A rule sorted by a figure off the same games as its wins would look better
than it is: a lucky seat has both. So the batches are dealt into two halves in
turn, the science is read off one and the wins off the other, both ways round.
"""

from __future__ import annotations

import functools
import json
import pathlib
import statistics
import sys

REPORTS = pathlib.Path("docs/gene_screens")
#: The newest batches read, by their games. A rule's science is known to about
#: 0.4 a turn over these and to 0.7 over the 200,000 that decide a genome,
#: which would put too many in the wrong lot.
GAMES = 600_000
#: Where the lots part, in science a turn.
CUTS = [-1, 1, 3, 10]
#: The fewest rules a lot is told with.
FEWEST = 5
#: Each set of victories told, and the masks of the reports that make it up.
SETS = {"all": ["none"], "off": ["diplomatic", "diplomatic+religious"]}


@functools.lru_cache(maxsize=1)  # `cities_rules` reads the same sixty
def _reports(source: pathlib.Path) -> list[dict]:
    """The newest batches under one contract that together hold `GAMES`."""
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
    for report in evidence_floor.published_reports(source / REPORTS, newest):
        if games >= GAMES:
            break
        if report.get("genes_by_mask"):
            kept.append(report)
            games += int(report["games"])
    return kept


def _weigh(into: dict, tag: str, worth, error) -> None:
    """One batch's reading of a rule, weighed by its error."""
    if worth is None or not error:
        return
    held = into.setdefault(tag, [0.0, 0.0])
    held[0] += worth / error ** 2
    held[1] += 1 / error ** 2


def _mean(held: dict, tag: str) -> float | None:
    found = held.get(tag)
    return found[0] / found[1] if found else None


def margin(read: list[float]) -> float:
    """The 95% margin of the mean of `read`, by Student's t: six rules want
    2.6 standard errors where sixty want 2."""
    z, free = 1.96, len(read) - 1
    t = z + (z ** 3 + z) / (4 * free) + (5 * z ** 5 + 16 * z ** 3 + 3 * z) / (96 * free ** 2)
    return t * statistics.stdev(read) / len(read) ** 0.5


def lot(science: float) -> int:
    """The lot a rule's science puts it in, by its place in `CUTS`."""
    return sum(science >= cut for cut in CUTS)


def science_rules(source: pathlib.Path) -> dict | None:
    """`{"games", "from", "to", "cuts", "diplomatic", "sets": {set: [[rules, points, margin] | None, ...]}}`,
    or `None` with too few batches: per set of victories and lot, the rules in
    it, what they add to the win rate in points, and its 95% margin.
    `diplomatic` is the share of the games with every victory on that ended in
    a Diplomatic one."""
    reports = _reports(source)
    if len(reports) < 4:
        return None
    halves = [{"science": {}, **{name: {} for name in SETS}} for _ in range(2)]
    days: list[str] = []
    ended: dict[str, int] = {}
    for place, report in enumerate(reports):
        half = halves[place % 2]
        timing = report.get("continuous_batch_timing") or {}
        days += [str(timing[key])[:10] for key in ("started_at", "completed_at") if timing.get(key)]
        for rule in report["genes"]:
            added = rule.get("science_end") or {}
            _weigh(half["science"], rule["tag"], added.get("diff"), added.get("se"))
        for lane in (((report.get("endings") or {}).get("by_mask_target") or {}).get("none") or {}).values():
            for victory, games in (lane.get("won_by") or {}).items():
                ended[victory] = ended.get(victory, 0) + games
        for name, masks in SETS.items():
            for mask in masks:
                for rule in (report["genes_by_mask"].get(mask) or {}).get("genes") or []:
                    _weigh(half[name], rule["tag"], rule.get("win_delta_pp"), rule.get("win_se_pp"))
    out: dict = {"games": sum(int(report["games"]) for report in reports), "from": min(days, default=None), "to": max(days, default=None),
                 "cuts": CUTS, "diplomatic": round(ended.get("diplomatic", 0) / sum(ended.values()), 3) if ended else None, "sets": {}}
    for name in SETS:
        lots: list[dict[str, list[float]]] = [{} for _ in range(len(CUTS) + 1)]
        for sorted_by, read_off in (halves, halves[::-1]):
            for tag in sorted_by["science"]:
                science, wins = _mean(sorted_by["science"], tag), _mean(read_off[name], tag)
                if wins is not None:
                    lots[lot(science)].setdefault(tag, []).append(wins)
        told = []
        for rules in lots:
            # A rule on the edge of a lot is in it on one half only.
            worth = [statistics.mean(read) for read in rules.values()]
            told.append([len(worth), round(statistics.mean(worth), 2), round(margin(worth), 2)]
                        if len(worth) >= FEWEST else None)
        out["sets"][name] = told
    return out if any(out["sets"]["off"]) else None

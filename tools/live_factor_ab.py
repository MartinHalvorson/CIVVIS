#!/usr/bin/env python3
"""Read every live gene A/B the ladder is running, off the games themselves.

The live seats play a factorial of arms (`play_random.arms` in the weekend
goal: walls x tribute x capital x campaign x ranked x relief on 2026-12-08),
a gene-screen slot (`docs/LIVE_SCREEN.md`) and lane lists. Each game's
summary keeps the genes it was dealt (`forced`), so a gene that some recent
games carried and others did not is under an A/B whatever dealt it, and the
ladder already holds its readout. Nothing read the factorial ones: on
2026-12-08 the walls factor had run 50/50 for 18 days (692 six-player Deity
games, a win in 15.6% on against 14.8% off) with no verdict written.

A gene is a factor of the window when it rode in between `--min-share` and
`--max-share` of the games in BOTH halves of the window (an arm, not an
arming date: a gene switched on mid-window reads 0% then 100% and is left
out). Genes dealt to exactly the same games are one factor (a bundle such as
the `ranked` arm's 44 genes), named by its first tag.

Each factor's effect is compared inside strata of the same day (an arm deals
both sides every day; a gene armed on 12-04 has its off games before and its
on games after, and the day keeps that change of era out of the read), the
same series (the tag before its stamp: T11, T12 against a rival mod, the T7
bench), game type (2P
duel or six players, the victories switched off) and lane
(`victory_target`), then pooled with Cochran-Mantel-Haenszel weights
(n_on * n_off / n), so a gene that only one lane carries in a stratum is not
read as that lane's win rate. A stratum counts only with `--min-cell` games
on AND off (3): a lane hedge that withholds a gene on Diplomatic-off launches
(`run_t11.py` T11_HEDGE) leaves one or two stragglers on the other side, and
0 of 2 against 9 of 13 is not an A/B. Beside the share won: cities lost, our cities
at turn 60 and our science at turn 100 (`economy_marks`), on less off.

    python3 tools/live_factor_ab.py                       # Deity, last 7 days
    python3 tools/live_factor_ab.py --days 21 --map 6p
    python3 tools/live_factor_ab.py --gene capital-walls-at-any-ratio
"""

from __future__ import annotations

import argparse
import collections
import datetime as dt
import json
import math
import pathlib
import re
import sys

DEFAULT_LADDER = pathlib.Path.home() / "civvis-civ6-runs" / "civvis_ladder.jsonl"
CONT = re.compile(r"-cont\d+$")
STAMP = re.compile(r"(\d{8}T\d{6}Z)")
FINISHED = ("victory", "defeat")


class Game:
    """One game: its first run's deal and its best outcome over every run."""

    __slots__ = ("key", "stamp", "series", "forced", "won", "kind", "lane", "lost", "cities60", "science100")

    def __init__(self, key: str, stamp: str):
        self.key, self.stamp = key, stamp
        self.series = key[: key.find(stamp)].rstrip("-") or "civvis"
        self.forced: frozenset[str] | None = None
        self.won = False
        self.kind = ""
        self.lane = ""
        self.lost: float | None = None
        self.cities60: float | None = None
        self.science100: float | None = None


def _number(value) -> float | None:
    return float(value) if isinstance(value, (int, float)) and not isinstance(value, bool) else None


def games(rows, difficulty: str = "DIFFICULTY_DEITY", map_kind: str = "all") -> list[Game]:
    """Finished games of the difficulty, one per game key (a continuation's
    `-contN` folded in): the deal of the earliest run that names one, a win
    when any run won, the other figures off the first run that holds them."""
    runs: dict[str, dict] = {}
    for row in rows:
        tag = str(row.get("tag") or "")
        if tag:
            runs[tag] = row  # a republished row replaces the older copy
    out: dict[str, Game] = {}
    for tag in sorted(runs):
        row = runs[tag]
        if row.get("difficulty") != difficulty:
            continue
        outcome = row.get("outcome")
        if not isinstance(outcome, dict) or outcome.get("kind") not in FINISHED:
            continue
        duel = row.get("map_size") == "MAPSIZE_DUEL"
        if (map_kind == "duel" and not duel) or (map_kind == "6p" and duel):
            continue
        key = CONT.sub("", tag)
        stamp = STAMP.search(key)
        if not stamp:
            continue
        game = out.setdefault(key, Game(key, stamp.group(1)))
        forced = row.get("forced")
        if game.forced is None and isinstance(forced, list) and forced:
            game.forced = frozenset(str(t) for t in forced)
        game.won = game.won or outcome.get("won") is True
        if not game.kind:
            off = ",".join(sorted(str(v).replace("VICTORY_", "")[:3] for v in row.get("victories_off") or []))
            game.kind = ("duel" if duel else "6p") + (f" off {off}" if off else " all")
            game.lane = str(row.get("victory_target") or "")
        combat = row.get("combat") if isinstance(row.get("combat"), dict) else {}
        if game.lost is None:
            game.lost = _number(combat.get("cities_lost"))
        if game.cities60 is None:
            game.cities60 = _number(row.get("cities_at_60"))
        marks = row.get("economy_marks") if isinstance(row.get("economy_marks"), dict) else {}
        at100 = marks.get("100") if isinstance(marks.get("100"), dict) else {}
        if game.science100 is None:
            game.science100 = _number(at100.get("science"))
    return sorted((g for g in out.values() if g.forced is not None), key=lambda g: g.stamp)


def window(found: list[Game], days: float | None, since: str | None) -> list[Game]:
    """The games from `since` (YYYYMMDD[THHMM]) or the last `days` before the newest one."""
    if not found:
        return []
    if since:
        return [g for g in found if g.stamp >= since]
    newest = dt.datetime.strptime(found[-1].stamp, "%Y%m%dT%H%M%SZ")
    start = (newest - dt.timedelta(days=days or 7)).strftime("%Y%m%dT%H%M%SZ")
    return [g for g in found if g.stamp >= start]


def factors(found: list[Game], low: float, high: float, wanted: tuple[str, ...] = ()) -> list[tuple[str, list[str], frozenset[str]]]:
    """(name, genes, keys of the games that carried it) for each factor of the
    window: dealt to between `low` and `high` of the games in both halves,
    genes dealt to the same games grouped. A gene in `wanted` is kept whatever
    its share (it still needs games on and off)."""
    if len(found) < 4:
        return []
    half = len(found) // 2
    halves = (found[:half], found[half:])
    carried: dict[str, set[str]] = collections.defaultdict(set)
    for game in found:
        for gene in game.forced:
            carried[gene].add(game.key)
    groups: dict[frozenset[str], list[str]] = collections.defaultdict(list)
    for gene, keys in carried.items():
        shares = [sum(g.key in keys for g in part) / len(part) for part in halves]
        if gene in wanted:
            if 0 < len(keys) < len(found):
                groups[frozenset(keys)].append(gene)
        elif all(low <= share <= high for share in shares):
            groups[frozenset(keys)].append(gene)
    return sorted(((sorted(genes)[0], sorted(genes), keys) for keys, genes in groups.items()), key=lambda f: f[0])


def compare(found: list[Game], keys: frozenset[str], min_cell: int = 3) -> dict:
    """The factor's on-less-off difference, stratum by stratum (game type and
    lane), pooled with Cochran-Mantel-Haenszel weights; the share won gets a
    95% interval (each stratum's variance off a half-win-padded share, so a
    stratum nobody won keeps a width)."""
    strata: dict[tuple[str, str], list[list[Game]]] = collections.defaultdict(lambda: [[], []])
    for game in found:
        strata[(game.stamp[:8], game.series, game.kind, game.lane)][int(game.key in keys)].append(game)
    weight = diff = var = 0.0
    measures = {"lost": [0.0, 0.0], "cities60": [0.0, 0.0], "science100": [0.0, 0.0]}
    on_games = off_games = on_wins = off_wins = used = 0
    for off, on in strata.values():
        if len(on) < min_cell or len(off) < min_cell:
            continue
        used += 1
        n_on, n_off = len(on), len(off)
        w = n_on * n_off / (n_on + n_off)
        w_on, w_off = sum(g.won for g in on), sum(g.won for g in off)
        p_on, p_off = w_on / n_on, w_off / n_off
        q_on, q_off = (w_on + 0.5) / (n_on + 1), (w_off + 0.5) / (n_off + 1)
        weight += w
        diff += w * (p_on - p_off)
        var += w * w * (q_on * (1 - q_on) / n_on + q_off * (1 - q_off) / n_off)
        on_games, off_games, on_wins, off_wins = on_games + n_on, off_games + n_off, on_wins + w_on, off_wins + w_off
        for field, held in measures.items():
            a = [getattr(g, field) for g in on if getattr(g, field) is not None]
            b = [getattr(g, field) for g in off if getattr(g, field) is not None]
            if a and b:
                held[0] += w * (sum(a) / len(a) - sum(b) / len(b))
                held[1] += w
    if not weight:
        return {"games_on": 0, "games_off": 0}
    d = diff / weight
    se = math.sqrt(var) / weight
    return {
        "games_on": on_games, "games_off": off_games, "wins_on": on_wins, "wins_off": off_wins, "strata": used,
        "diff": d, "ci": 1.96 * se, "z": d / se if se else 0.0,
        **{field: (held[0] / held[1] if held[1] else None) for field, held in measures.items()},
    }


def report(found: list[Game], low: float, high: float, wanted: tuple[str, ...] = (), top: int = 40,
           min_cell: int = 3) -> list[str]:
    lines = []
    if not found:
        return ["no finished games in the window"]
    lines.append(f"{len(found)} finished games {found[0].stamp[:13]}..{found[-1].stamp[:13]}; "
                 f"won {sum(g.won for g in found)}")
    rows = []
    for name, genes, keys in factors(found, low, high, wanted):
        read = compare(found, keys, min_cell)
        if read.get("games_on") and read.get("games_off"):
            rows.append((name, genes, read))
    rows.sort(key=lambda r: -abs(r[2]["z"]))
    lines.append(f"{'factor':52s} {'on':>9s} {'off':>9s} {'win on-off':>16s} {'z':>5s} {'lost':>6s} {'c60':>6s} {'sci100':>7s} strata")
    for name, genes, r in rows[:top]:
        label = name + (f" (+{len(genes) - 1})" if len(genes) > 1 else "")
        fmt = lambda v, p: "" if v is None else f"{v:+.{p}f}"
        lines.append(f"{label[:52]:52s} {r['wins_on']:>3d}/{r['games_on']:<5d} {r['wins_off']:>3d}/{r['games_off']:<5d} "
                     f"{100 * r['diff']:+6.1f} ±{100 * r['ci']:4.1f} pp {r['z']:+5.1f} {fmt(r['lost'], 2):>6s} "
                     f"{fmt(r['cities60'], 2):>6s} {fmt(r['science100'], 1):>7s} {r['strata']:>6d}")
    lines.append(f"on-off compared inside day x series x game type x lane, strata with >= {min_cell} games on and off; "
                 "lost, c60 and sci100 are on less off (cities lost, cities at t60, science at t100). "
                 "|z| >= 2 is a read; the rest wants games.")
    return lines


def load(paths) -> list[dict]:
    rows = []
    for path in paths:
        with open(path, encoding="utf-8") as lines:
            for line in lines:
                line = line.strip()
                if line:
                    try:
                        rows.append(json.loads(line))
                    except ValueError:
                        continue
    return rows


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("ladder", nargs="*", default=[str(DEFAULT_LADDER)], help="ladder jsonl file(s)")
    parser.add_argument("--difficulty", default="DIFFICULTY_DEITY")
    parser.add_argument("--map", choices=("all", "6p", "duel"), default="all")
    parser.add_argument("--days", type=float, default=7.0, help="window before the newest game (default 7)")
    parser.add_argument("--since", help="window start YYYYMMDD[THHMMSSZ] instead of --days")
    parser.add_argument("--min-share", type=float, default=0.2)
    parser.add_argument("--max-share", type=float, default=0.8)
    parser.add_argument("--gene", action="append", default=[], help="report this gene whatever its share")
    parser.add_argument("--top", type=int, default=40)
    parser.add_argument("--min-cell", type=int, default=3, help="games on and off a stratum needs to count")
    args = parser.parse_args(argv)
    found = window(games(load(args.ladder), args.difficulty, args.map), args.days, args.since)
    print("\n".join(report(found, args.min_share, args.max_share, tuple(args.gene), args.top, args.min_cell)))
    return 0


if __name__ == "__main__":
    sys.exit(main())

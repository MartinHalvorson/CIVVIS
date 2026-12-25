#!/usr/bin/env python3
"""Compare versions of CIVVIS AI fix that `civ6_lab.py` played from the same starts.

    python3 tools/civ6_lab_read.py main walls,rush             # both against main, games beside the original AI
    python3 tools/civ6_lab_read.py main,main_b walls           # two runs of the base, for less noise
    python3 tools/civ6_lab_read.py main walls --games ours     # games in which all five seats play the mod
    python3 tools/civ6_lab_read.py main walls --games both     # both builds in one game, seats exchanged in a second
    python3 tools/civ6_lab_read.py main walls --starts d1,d2 --turn 75

A line an arm. Every number is the arm divided by the base for the same seats of the
same start: the geometric mean of the seats that play the mod, then of the starts.
`SxP` is Science times Production, with its 95% interval over the starts, and `ahead`
is on how many starts the arm had more. `cities` is the difference a seat. `lost` is
the cities lost to an attack and through loyalty, a seat, arm and base.

With `--games both` it is the arm's seats divided by the base's seats of the same game,
the mean of two games of the start in which the builds had each other's seats.

One start says nothing. The same save played by two versions that differ in one line
gives results 30 to 50% apart, because every game goes its own way after the first
order that differs. In docs/CIV6_LAB.md is a change that was 1.33 on six of six
starts and 0.97 on the next nineteen.

`T140` is a forecast of SxP forty turns on: 0.774 ln Science + 1.124 ln Production
+ 0.066 a city at turn 100 (38 recorded games, 190 seats, R2 0.84; SxP at turn 100
alone 0.83). It is there because SxP underrates a change that founds cities.
"""

from __future__ import annotations

import argparse
import csv
import json
import math
import os
import statistics
import sys
import xml.etree.ElementTree as ET
from collections import Counter
from functools import lru_cache
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import civ6_env as env  # noqa: E402

LAB = Path(os.environ.get("CIVVIS_CIV6_LAB") or Path.home() / "civvis-civ6-lab")
#: Two-sided 95% points of the t distribution by degrees of freedom.
T95 = {1: 12.71, 2: 4.30, 3: 3.18, 4: 2.78, 5: 2.57, 6: 2.45, 7: 2.36, 8: 2.31, 9: 2.26, 10: 2.23, 12: 2.18, 15: 2.13,
       20: 2.09, 25: 2.06, 30: 2.04, 60: 2.00}
YIELDS = {"science": 14, "culture": 15, "gold": 16, "production": 18, "people": 3}
FREE_CITIES = 62


def interval(values: list[float]) -> tuple[float, float, float]:
    """The mean of logarithms and its 95% interval, as ratios. One value has no interval."""
    mean = statistics.fmean(values)
    if len(values) < 2:
        return math.exp(mean), math.nan, math.nan
    free = len(values) - 1
    point = next(T95[key] for key in sorted(T95, reverse=True) if key <= free)
    half = point * statistics.stdev(values) / math.sqrt(len(values))
    return math.exp(mean), math.exp(mean - half), math.exp(mean + half)


@lru_cache(maxsize=1)
def city_names() -> dict[str, set[str]]:
    """The civilizations whose list a city name is on, from the game's own files. Some names are on two lists."""
    names: dict[str, set[str]] = {}
    assets = env.install_dir() / "Civ6.app/Contents/Assets"
    for path in [*(assets / "Base/Assets/Gameplay/Data").glob("*.xml"), *(assets / "DLC").glob("*/Data/*.xml")]:
        if b"<CityNames>" not in path.read_bytes():
            continue
        for row in ET.parse(path).getroot().findall("CityNames/Row"):
            values = dict(row.attrib) | {child.tag: (child.text or "").strip() for child in row}
            names.setdefault(values.get("CityName", ""), set()).add(values.get("CivilizationType", ""))
    return names


def rows(path: Path) -> list[list[str]]:
    """The rows of one of the game's logs that start with a turn."""
    if not path.exists():
        return []
    with open(path, errors="replace", newline="") as file:
        return [row for row in csv.reader(file, skipinitialspace=True) if row and row[0].strip().isdigit()]


class Played:
    """One game of the lab, read from its folder."""

    def __init__(self, folder: Path):
        self.note = json.loads((folder / "lab.json").read_text())
        self.ours = {int(seat) for seat in self.note["seats"].split(",") if seat}
        self.others = {1, 2, 3, 4, 5} - self.ours
        self.table: dict[int, dict[int, dict[str, float]]] = {}
        self.faults = 0
        civs: dict[str, int] = {}
        order: list[str] = []
        for row in rows(folder / "Player_Stats.csv"):
            if row[1] not in order:
                order.append(row[1])  # the game writes its players in order, the human's seat first
            self.table.setdefault(int(row[0]), {})[order.index(row[1])] = {
                "cities": float(row[2]), **{name: float(row[column] or 0) for name, column in YIELDS.items()}}
        with open(folder / "events.jsonl", errors="replace") as file:
            for line in file:
                if '"majors"' not in line:
                    continue
                try:
                    event = json.loads(line)
                except ValueError:
                    continue  # the last line of a game that was stopped
                for major in event.get("majors", []):
                    civs.setdefault(major["civ"], major["player"])
                    self.faults += bool(major.get("fix_fault"))
                    seat = self.table.get(event.get("turn"), {}).get(major["player"])
                    if seat is not None:
                        seat["strength"] = float(major.get("military") or 0)
        self.lost = self._lost(rows(folder / "Cultural_Identity.csv"), civs)

    def _lost(self, changes: list[list[str]], civs: dict[str, int]) -> list[tuple[int, str, int]]:
        """(turn, attack or loyalty, seat) for every city a computer's seat lost."""
        owner: dict[str, int | None] = {}
        lost = []
        for row in changes:
            city, new = row[2], int(row[3])
            founder = next((civs[civ] for civ in sorted(city_names().get(city, ())) if civ in civs), None)
            old = owner.get(city, founder)
            owner[city] = new
            if old in self.ours | self.others and new != old:
                lost.append((int(row[0]), "loyalty" if new == FREE_CITIES else "attack", old))
        return lost

    def losses(self, turn: int, how: str, seats: set[int]) -> float:
        """Cities lost this way up to a turn, a seat."""
        return sum(when <= turn and why == how and seat in seats for when, why, seat in self.lost) / len(seats)

    def value(self, turn: int, seat: int, key: str) -> float:
        """At least one: a seat that is gone makes nothing, and that must stay a number."""
        return max(1.0, self.table[turn].get(seat, {}).get(key, 0.0))


def played(lab: Path = LAB) -> dict[tuple[str, str], Path]:
    """(start folder, arm) of every finished game."""
    return {(note.parent.parent.name, note.parent.name): note.parent for note in sorted((lab / "out").glob("*/*/lab.json"))
            if (note.parent / "Player_Stats.csv").exists()}


def compare(bases: list[Played], arm: Played, turn: int) -> dict[str, float] | None:
    """Logarithms of arm / base over the seats that play the mod, the base's runs averaged."""
    bases = [base for base in bases if base.ours == arm.ours and turn in base.table]
    if not bases or turn not in arm.table:
        return None
    seats = [seat for seat in sorted(arm.ours) if seat in arm.table[turn] or any(seat in base.table[turn] for base in bases)]
    if not seats:
        return None
    result = {}
    for key in ("science", "production", "culture", "gold", "people", "strength"):
        result[key] = statistics.fmean(math.log(arm.value(turn, seat, key))
                                       - statistics.fmean(math.log(base.value(turn, seat, key)) for base in bases) for seat in seats)
    result["cities"] = statistics.fmean(arm.table[turn].get(seat, {}).get("cities", 0)
                                        - statistics.fmean(base.table[turn].get(seat, {}).get("cities", 0) for base in bases)
                                        for seat in seats)
    for how in ("attack", "loyalty"):
        result[f"arm {how}"] = arm.losses(turn, how, arm.ours)
        result[f"base {how}"] = statistics.fmean(base.losses(turn, how, arm.ours) for base in bases)
    result["faults"] = arm.faults
    return outlook(result)


def outlook(result: dict[str, float]) -> dict[str, float]:
    result["sxp"] = result["science"] + result["production"]
    result["forecast"] = 0.774 * result["science"] + 1.124 * result["production"] + 0.066 * result["cities"]
    return result


def exchanged(games: list[Played], turn: int) -> dict[str, float] | None:
    """Two builds in one game: logarithms of arm / other inside each game, the mean of the games in which they
    had each other's seats. What a seat's land is worth falls out."""
    pair = next(((one, two) for one in games for two in games if one.ours == two.others and turn in one.table and turn in two.table), None)
    if not pair:
        return None
    result: dict[str, float] = Counter()
    for game in pair:
        for sign, side, seats in ((0.5, "arm", game.ours), (-0.5, "base", game.others)):
            for key in ("science", "production", "culture", "gold", "people", "strength"):
                result[key] += sign * statistics.fmean(math.log(game.value(turn, seat, key)) for seat in seats)
            result["cities"] += sign * statistics.fmean(game.table[turn].get(seat, {}).get("cities", 0) for seat in seats)
            for how in ("attack", "loyalty"):
                result[f"{side} {how}"] += game.losses(turn, how, seats) / 2
        result["faults"] += game.faults
    return outlook(result)


def report(base: list[str], arms: list[str], *, turn: int = 100, games: str = "mixed", starts: list[str] | None = None,
           lab: Path = LAB) -> list[str]:
    found, cache = played(lab), {}

    def game(key):
        if key not in cache:
            cache[key] = Played(found[key])
        return cache[key]

    lines = [f"turn {turn}, against {' and '.join(base)}, " + {
                 "mixed": "the other seats on the game's own AI", "ours": "all five computer seats on the mod",
                 "both": "both builds in one game"}[games],
             f"{'arm':12s}{'starts':>7s}{'T140':>20s}{'SxP':>20s}{'ahead':>8s}{'science':>9s}{'product.':>9s}{'culture':>9s}"
             f"{'gold':>6s}{'people':>8s}{'strength':>9s}{'cities':>8s}{'lost: attack':>16s}{'loyalty':>14s}{'faults':>8s}"]
    for arm in arms:
        pairs = []
        for start in sorted({start for start, name in found if name == arm}) if games != "both" else ():
            if starts and start not in starts:
                continue
            here = game((start, arm))
            if here.note.get("rest"):
                continue
            if (len(here.ours) < 5) != (games == "mixed"):
                continue
            pair = compare([game((start, name)) for name in base if (start, name) in found], here, turn)
            if pair:
                pairs.append(pair)
        if games == "both":
            by_start: dict[str, list[Played]] = {}
            for key in found:
                if key[1] == arm and game(key).note.get("rest") in base:
                    by_start.setdefault(game(key).note["start"], []).append(game(key))
            pairs = [pair for start, both in sorted(by_start.items()) if not starts or start in starts
                     for pair in [exchanged(both, turn)] if pair]
        if not pairs:
            lines.append(f"{arm:12s}      0")
            continue
        mean = Counter()
        for pair in pairs:
            mean.update({key: value / len(pairs) for key, value in pair.items()})
        spread = {key: "{:.2f} ({:.2f}-{:.2f})".format(*interval([pair[key] for pair in pairs])) for key in ("forecast", "sxp")}
        ahead = f"{sum(pair['sxp'] > 0 for pair in pairs)}/{len(pairs)}"
        lines.append(f"{arm:12s}{len(pairs):7d}{spread['forecast'] if turn == 100 else '-':>20s}{spread['sxp']:>20s}{ahead:>8s}"
                     + "".join(f"{math.exp(mean[key]):{width}.2f}" for key, width in
                               (("science", 9), ("production", 9), ("culture", 9), ("gold", 6), ("people", 8), ("strength", 9)))
                     + f"{mean['cities']:+8.2f}" + "".join(f"{mean['arm ' + how]:{width}.2f} v {mean['base ' + how]:.2f}"
                                                          for how, width in (("attack", 9), ("loyalty", 7)))
                     + f"{sum(pair['faults'] for pair in pairs):8d}")
    return lines


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("base", nargs="?", help="the arm to compare with; several runs of it with commas")
    ap.add_argument("arms", nargs="?", help="arms, with commas")
    ap.add_argument("--turn", type=int, default=100)
    ap.add_argument("--games", choices=("mixed", "ours", "both"), default="mixed")
    ap.add_argument("--starts", help="only these start folders, with commas; with --games both, the maps' names")
    args = ap.parse_args(argv)
    if not args.arms:
        by_start: dict[str, list[str]] = {}
        for start, arm in played():
            by_start.setdefault(start, []).append(arm)
        print("\n".join(f"{start}: {' '.join(arms)}" for start, arms in by_start.items()) or "nothing played yet")
        return 0
    print("\n".join(report(args.base.split(","), args.arms.split(","), turn=args.turn, games=args.games,
                           starts=args.starts.split(",") if args.starts else None)))
    return 0


if __name__ == "__main__":
    sys.exit(main())

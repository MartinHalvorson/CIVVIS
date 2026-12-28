#!/usr/bin/env python3
"""How big a live RHAI rival is by turn, and how big the simulated ones are.

The simulated rival chairs make what a live rival's citizen makes
(`--rival-live-yields`). How many cities and citizens they have is their own
doing, and it decides the rest: their Science and Culture, when the world's eras
turn (and so when the World Congress sits), and how much land is left for us.
This reads the live ledger for the size of the rivals our seat had met, and
prints a simulated batch beside it:

    python3 tools/live_ledger.py pull                   # once, to have the games
    python3 tools/rhai_rival_size.py                    # live rivals by turn, and the world's eras
    python3 tools/rhai_rival_size.py --rows batch.jsonl # and the simulated chairs beside them
    python3 tools/rhai_rival_size.py --duels            # two-player games instead, Prince to Deity

**Live.** Deity, six players, rival mod `rhai-5`, games logged from their first
turn. Every state row lists the rivals our seat has met with their public
statistics (cities, citizens, Production, wonders) and their Science, Culture,
Faith and tourism a turn, technologies and civics. A rival counts on a turn once it is met and has a
city. `world_era` on the same rows dates the eras.

**Simulated.** `gene_screen --trace` rows: every `rival` row carries its chair's
economy at turns 10 to 100 by tens and 125, 150 and 175, and every row carries
`world_era_turns`.

It also prints the city curve the chairs keep to (`LIVE_CITIES` in
`src/rival_war_pace/rival_cities.rs`) beside the live mean it was read from, so
a ledger with new games shows when it has moved, and how close to its nearest
neighbour a live rival city stands.

With `--duels`: the cities of the one rival of a two-player game by level and
turn, beside the curve its chair keeps to (`DUEL_CITIES`). `--rows` adds a
batch of simulated duels, all of one level: the row does not name it, so give
`--level`.

⚠ Early turns read few rivals: a seat has met one or two by turn 40, its
neighbours. By turn 100 it has met four of five.

⚠ It reads and prints. It starts no game and changes nothing.
"""

from __future__ import annotations

import argparse
import json
import re
import statistics
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import live_ledger  # noqa: E402
import rhai_refill  # noqa: E402
import rhai_war_fit  # noqa: E402

REPO = Path(__file__).resolve().parent.parent
#: The turns a simulated row has a sample at (`TRACE_TURNS` in gene_screen).
MARKS = (30, 40, 50, 60, 70, 80, 90, 100, 125, 150, 175)
#: What is compared, as the simulated trace names it.
MEASURES = ("cities", "population", "production", "science", "culture", "techs", "civics",
            "faith", "tourism", "wonders")
#: The live row's name for a measure, where it is not the simulated one.
LIVE_NAMES = {"faith": "faith_per_turn"}
ERAS = ("Classical", "Medieval", "Renaissance", "Industrial", "Modern", "Atomic", "Information")
#: Online speed: an era lasts 20 turns at the least, and the first ends on turn 31.
SHORTEST_ERA = 20
FIRST_ERA = 31


def live_rival(rival: dict) -> dict | None:
    """One met rival's size on one turn, or `None` while it has no city to show."""
    public = rival.get("public_stats") or {}
    if not public.get("city_count"):
        return None
    size = {"cities": public["city_count"], "population": public.get("population"),
            "production": public.get("production"), "wonders": public.get("wonder_count")}
    for measure in ("science", "culture", "techs", "civics", "faith", "tourism"):
        value = rival.get(LIVE_NAMES.get(measure, measure))
        size[measure] = len(value) if isinstance(value, list) else value
    return size


def live_sizes(games: list[dict], marks=MARKS) -> dict[int, list[list[dict]]]:
    """By turn: for every game that has a rival to show, its rivals' sizes."""
    by_turn: dict[int, list[list[dict]]] = {mark: [] for mark in marks}
    for game in games:
        for frame in game["frames"]:
            if frame["turn"] not in by_turn:
                continue
            rivals = [size for size in map(live_rival, frame.get("rivals") or []) if size]
            if rivals:
                by_turn[frame["turn"]].append(rivals)
    return by_turn


def live_eras(games: list[dict]) -> list[list[int]]:
    """For every game, the turn each era after the first began on."""
    clocks = []
    for game in games:
        clock: list[int] = []
        for frame in game["frames"]:
            era = frame.get("world_era")
            if not isinstance(era, int):
                continue
            while len(clock) < min(era, len(ERAS)):
                clock.append(frame["turn"])
        clocks.append(clock)
    return clocks


def era_starts(clocks: list[list[int]]) -> list[list[int]]:
    """For every era after the first, the turns it began on, a game each."""
    return [[clock[index] for clock in clocks if len(clock) > index] for index in range(len(ERAS))]


def on_time(clocks: list[list[int]]) -> list[tuple[int, int]]:
    """For every era: the games it came on time in, and the games it came in.

    On time is the shortest the rules allow: turn `FIRST_ERA` for the first,
    `SHORTEST_ERA` turns after the era before for the rest.
    """
    counts = []
    for index in range(len(ERAS)):
        reached = [clock for clock in clocks if len(clock) > index]
        prompt = sum(1 for clock in reached
                     if clock[index] == (FIRST_ERA if index == 0 else clock[index - 1] + SHORTEST_ERA))
        counts.append((prompt, len(reached)))
    return counts


def simulated(paths: list[Path], marks=MARKS) -> tuple[dict[int, list[list[dict]]], list[list[int]]]:
    """The chairs' sizes by turn, a game each, and every game's era clock."""
    games: dict[tuple, dict[int, list[dict]]] = {}
    clocks: dict[tuple, list[int]] = {}
    for path in paths:
        with path.open() as lines:
            for line in lines:
                if not line.strip():
                    continue
                row = json.loads(line)
                key = (str(path), row.get("game"), row.get("seed"))
                if row.get("kind") == "game" and row.get("world_era_turns"):
                    # One clock a game, however many measured seats it has.
                    clocks.setdefault(key, list(row["world_era_turns"][:len(ERAS)]))
                if row.get("kind") != "rival":
                    continue
                for sample in row.get("trace") or []:
                    if sample.get("turn") in marks and sample.get("alive") and sample.get("cities"):
                        games.setdefault(key, {}).setdefault(sample["turn"], []).append(
                            {measure: sample.get(measure) for measure in MEASURES})
    by_turn: dict[int, list[list[dict]]] = {mark: [] for mark in marks}
    for samples in games.values():
        for turn, rivals in samples.items():
            by_turn[turn].append(rivals)
    return by_turn, list(clocks.values())


def mean(games: list[list[dict]], measure: str) -> float | None:
    """The mean of `measure` over every rival of every game."""
    values = [rival[measure] for rivals in games for rival in rivals
              if isinstance(rival.get(measure), (int, float))]
    return statistics.fmean(values) if values else None


def best(games: list[list[dict]]) -> float | None:
    """The mean, over games, of the most cities one rival holds."""
    return statistics.fmean(max(rival["cities"] for rival in rivals) for rivals in games) if games else None


def quartiles(values: list[int]) -> tuple[float, int, int] | None:
    """Median and the two quartiles."""
    if not values:
        return None
    ordered = sorted(values)
    return statistics.median(ordered), ordered[len(ordered) // 4], ordered[3 * len(ordered) // 4]


def planned(source: Path | None = None) -> dict[int, float]:
    """The city curve the RHAI chairs keep to, as the Rust source has it."""
    text = (source or REPO / "src" / "rival_war_pace" / "rival_cities.rs").read_text()
    block = re.search(r"const LIVE_CITIES[^=]*=\s*\[(.*?)\];", text, re.S)
    if not block:
        return {}
    return {int(turn): float(cities) for turn, cities in re.findall(r"\((\d+),\s*([\d.]+)\)", block[1])}


def duel_curves(source: Path | None = None, army: Path | None = None) -> dict[str, dict[int, float]]:
    """The city curve a duel's chair keeps to at each level, as the Rust source has it."""
    folder = REPO / "src" / "rival_war_pace"
    block = re.search(r"const DUEL_CITIES[^=]*=\s*\[(.*?)\n\];",
                      (source or folder / "rival_cities.rs").read_text(), re.S)
    marks = re.search(r"const DUEL_TURNS[^=]*=\s*\[(.*?)\];",
                      (army or folder / "rival_army.rs").read_text(), re.S)
    if not block or not marks:
        return {}
    turns = [int(turn) for turn in re.findall(r"\d+", marks[1])]
    rows = [[float(cities) for cities in re.findall(r"\d+\.\d*", row)]
            for row in re.findall(r"\[(.*?)\]", block[1], re.S)]
    return {level: dict(zip(turns, row)) for level, row in zip(rhai_refill.LEVELS, rows)}


def duel_cities(root: Path, marks: tuple[int, ...]) -> dict[str, dict[int, list[int]]]:
    """By level and turn: the cities the one rival held, a game each, once our seat had met it."""
    out: dict[str, dict[int, list[int]]] = {level: {} for level in rhai_refill.LEVELS}
    seen: set[tuple[str, int]] = set()
    # A game played on in a second log counts a turn from the first that has it.
    for run in sorted(live_ledger.run_dirs(root), key=lambda run: (
            live_ledger.game_stem(run.name), live_ledger.segment_index(run.name))):
        try:
            summary = json.loads((run / "summary.json").read_text())
        except (OSError, ValueError):
            continue
        events = live_ledger.events_path(run)
        if events is None or not rhai_refill.wanted_duel(summary):
            continue
        game = live_ledger.game_stem(run.name)
        level = rhai_refill.level_of(summary.get("difficulty"))
        with live_ledger.open_events(events) as lines:
            for line in lines:
                if '"state"' not in line:
                    continue
                try:
                    row = json.loads(line)
                except ValueError:
                    continue
                turn = row.get("turn")
                if row.get("kind") != "state" or turn not in marks or (game, turn) in seen:
                    continue
                seen.add((game, turn))
                sizes = [size for size in map(live_rival, row.get("rivals") or []) if size]
                if len(sizes) == 1:
                    out[level].setdefault(turn, []).append(sizes[0]["cities"])
    return out


def report_duels(root: Path, rows: list[Path] | None = None, level: str | None = None) -> dict:
    curves = duel_curves()
    marks = tuple(sorted({turn for curve in curves.values() for turn in curve}))
    live = duel_cities(root, marks)
    if not any(live.values()):
        raise SystemExit(f"no duel against RHAI v5 under {root}: run `python3 tools/live_ledger.py pull` first")
    sim = simulated(rows, marks)[0] if rows else {}
    result: dict = {}
    for name in rhai_refill.LEVELS:
        if not live[name] or (level and name != level):
            continue
        print(f"\n{name}: cities of a duel's rival")
        print("  turn  live  (games)  keeps to" + ("  simulated" if rows else ""))
        for mark in marks:
            there = live[name].get(mark)
            if not there:
                continue
            mine = mean(sim.get(mark) or [], "cities")
            result.setdefault(name, {})[mark] = {"live": statistics.fmean(there), "games": len(there),
                                                 "keeps_to": curves[name].get(mark), "simulated": mine}
            print(f"  {mark:4d} {number(statistics.fmean(there), 5)}  ({len(there):3d})   "
                  f"{number(curves[name].get(mark), 5, 2)}" + (f"      {number(mine, 5)}" if rows else ""))
    return result


def tiles_apart(a: tuple[int, int], b: tuple[int, int], width: int) -> int:
    """Hex distance between two plots of a map that wraps east to west."""
    def axial(x: int, y: int) -> tuple[int, int]:
        return x - (y - (y & 1)) // 2, y

    best = None
    for shift in (-width, 0, width):
        (q1, r1), (q2, r2) = axial(a[0] + shift, a[1]), axial(*b)
        step = max(abs(q1 - q2), abs(r1 - r2), abs(q1 + r1 - q2 - r2))
        best = step if best is None else min(best, step)
    return best


def live_spacing(games: list[dict], turn: int = 100) -> dict[int, int]:
    """Rival cities our seat could see on `turn`, by tiles to the nearest city it could see.

    ⚠ The seat sees a fifth of the rivals' cities at turn 100, so a nearest
    city it cannot see makes this read wider than the truth, never tighter.
    """
    apart: dict[int, int] = {}
    for game in games:
        frame = next((f for f in game["frames"] if f["turn"] == turn), None)
        if not frame:
            continue
        theirs = [(city["x"], city["y"]) for rival in frame.get("rivals") or []
                  for city in rival.get("cities") or [] if "x" in city and "y" in city]
        seen = theirs + [(city["x"], city["y"]) for city in frame.get("cities") or []
                         if "x" in city and "y" in city]
        for city in theirs:
            others = [tiles_apart(city, other, game.get("width") or 74) for other in seen if other != city]
            if others:
                apart[min(others)] = apart.get(min(others), 0) + 1
    return apart


def number(value: float | None, width: int = 6, places: int = 1) -> str:
    return f"{value:{width}.{places}f}" if value is not None else " " * (width - 1) + "-"


def report(root: Path, rows: list[Path] | None = None) -> dict:
    games = [game for game in rhai_war_fit.games(root) if game.get("whole")]
    if not games:
        raise SystemExit(f"no six-player Deity game against RHAI v5 under {root}: "
                         "run `python3 tools/live_ledger.py pull` first")
    live = live_sizes(games)
    sim, sim_clocks = simulated(rows) if rows else ({mark: [] for mark in MARKS}, [])
    if rows and not any(sim.values()):
        raise SystemExit("these rows carry no rival chair's trace: play them with `--trace` "
                         "and a rival field")
    result: dict = {"games": len(games), "live": {}, "simulated": {}, "eras": {}}
    print(f"{len(games)} live six-player Deity games against RHAI v5, logged from turn 1"
          + (f"; {max(len(v) for v in sim.values())} simulated games" if rows else ""))
    for measure in MEASURES:
        print(f"\n{measure}, a rival" + (" (and the most cities one rival holds)" if measure == "cities" else ""))
        print("  turn  live  (rivals)" + ("    best" if measure == "cities" else "")
              + ("   simulated" + ("    best" if measure == "cities" else "") + "   of live" if rows else ""))
        for mark in MARKS:
            there, here = mean(live[mark], measure), mean(sim[mark], measure)
            if there is None:
                continue
            result["live"].setdefault(measure, {})[mark] = there
            line = f"  {mark:4d} {number(there)}  ({sum(map(len, live[mark])):3d})"
            if measure == "cities":
                line += f"  {number(best(live[mark]))}"
            if rows:
                line += f"      {number(here)}"
                if measure == "cities":
                    line += f"  {number(best(sim[mark]))}"
                if here is not None:
                    result["simulated"].setdefault(measure, {})[mark] = here
                    if there > 0:
                        line += f"    {100 * here / there:4.0f}%"
            print(line)
    live_clocks = live_eras(games)
    print("\nThe turn each world era begins (median, quartiles), and the games it came on time in")
    print("  era            live          on time" + ("       simulated      on time" if rows else ""))
    for index, era in enumerate(ERAS):
        there, here = quartiles(era_starts(live_clocks)[index]), quartiles(era_starts(sim_clocks)[index])
        if there is None:
            continue
        prompt, reached = on_time(live_clocks)[index]
        result["eras"][era] = {"live": there[0], "live_on_time": prompt / reached,
                               "simulated": here[0] if here else None}
        line = f"  {era:12s}  {there[0]:5.0f}  {there[1]:3d}-{there[2]:3d}  {prompt:2d} of {reached:2d}"
        if rows and here:
            prompt, reached = on_time(sim_clocks)[index]
            result["eras"][era]["simulated_on_time"] = prompt / reached
            line += f"      {here[0]:5.0f}  {here[1]:3d}-{here[2]:3d}  {prompt:3d} of {reached:3d}"
        elif rows:
            line += ("      (not reached in these games)" if sim_clocks
                     else "      (no `world_era_turns` on these rows)")
        print(line)
    apart = live_spacing(games)
    if apart:
        cities = sum(apart.values())
        result["spacing"] = {tiles: count / cities for tiles, count in sorted(apart.items())}
        print(f"\nTiles from a live rival city to the nearest city our seat could see, turn 100 ({cities} cities)")
        print("  " + ", ".join(f"{tiles} tiles {100 * count / cities:.0f}%" for tiles, count in sorted(apart.items())
                               if tiles <= 6)
              + f", further {100 * sum(c for t, c in apart.items() if t > 6) / cities:.0f}%")
    curve = planned()
    if curve:
        print("\nThe cities a simulated RHAI chair keeps to (src/rival_war_pace/rival_cities.rs), and the live mean")
        drift = []
        for turn, cities in sorted(curve.items()):
            there = mean(live_sizes(games, (turn,))[turn], "cities")
            print(f"  turn {turn:3d}: keeps to {cities:5.2f}, live {number(there, 5, 2)}")
            if there is not None and abs(cities - there) > 0.5:
                drift.append(turn)
        result["curve_drift"] = drift
        print("  " + ("The curve is within half a city of the live mean at every mark it has games for."
                      if not drift else
                      f"⚠ The curve is more than half a city off the live mean at turn(s) {drift}: refit it."))
    return result


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--root", type=Path, default=live_ledger.CACHE_DEFAULT,
                        help="a pulled ledger cache or a folder of runs (default: the cache)")
    parser.add_argument("--rows", type=Path, nargs="+", metavar="FILE",
                        help="gene_screen rows (played with --trace) to print beside the live rivals")
    parser.add_argument("--duels", action="store_true", help="two-player games, Prince to Deity")
    parser.add_argument("--level", choices=rhai_refill.LEVELS, help="with --duels: this level alone")
    parser.add_argument("--json", type=Path, help="also write the numbers here")
    args = parser.parse_args(argv)
    if args.duels and args.rows and not args.level:
        parser.error("--duels --rows needs --level: a row does not name the level it was played at")
    result = report_duels(args.root, args.rows, args.level) if args.duels else report(args.root, args.rows)
    if args.json:
        args.json.write_text(json.dumps(result, indent=1) + "\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())

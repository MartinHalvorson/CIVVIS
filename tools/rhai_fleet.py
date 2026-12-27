#!/usr/bin/env python3
"""How much of a live RHAI rival's military is ships, by turn, and how much of a simulated one's.

A fifth to a quarter of the blows live RHAI lands on our City Centers are a
ship's (`tools/rhai_war_cost.py` prints that share, live and simulated). A
simulated RHAI chair is held to the live army and the live number of fighters
(`src/rival_war_pace/rival_army.rs`); `LIVE_SHIPS` there is the share of those
fighters that is a ship. This is where that curve is read, and where simulated
rows are set beside it:

    python3 tools/live_ledger.py pull                # once, to have the games
    python3 tools/rhai_fleet.py                      # the live table and the curve
    python3 tools/rhai_fleet.py --rows OUT.jsonl     # and `gene_screen --trace` rows beside it

Games: Deity, six players, the rival mod `rhai-5`, 40 turns or more, logged from
their start (the selection of `rhai_war_fit.py`; a `<tag>-contN` continuation is
joined to its game).

**Live.** A state row lists the units of each rival our seat can see. A unit
counts when `data/units.json` calls it military, with a Combat Strength, on
land or at sea. Each unit counts once a game in each ten turns it was seen in
(by its id). The share is ships over all such units of the games that saw any.

⚠ It is what our seat saw, not what the rival owned. A seat with coastal cities
sees the ships that come for them; one inland sees few.

**Simulated.** A `rival` row has, at every mark of `--trace`, the chair's
military units with a Combat Strength on land or at sea (`fighters`) and the
ships among them (`ships`): what the chair owns, seen or not. A row written
before these counts has none and is left out; the tool says how many were.

⚠ It reads and prints. It starts no game and changes nothing.
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from collections import Counter, defaultdict
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import civ6_edge_ledger  # noqa: E402
import live_ledger  # noqa: E402
import rhai_refill  # noqa: E402
import rhai_war_fit  # noqa: E402

REPO = Path(__file__).resolve().parent.parent
#: The first turn of each ten turns printed. A `--trace` row has a mark on each and on the next.
STARTS = (10, 20, 30, 40, 50, 60, 70, 80, 90)


def live_ships_curve(source: Path | None = None) -> list[tuple[int, float]]:
    """The share of a chair's fighters that is a ship, as the Rust source has it."""
    text = (source or REPO / "src" / "rival_war_pace" / "rival_army.rs").read_text()
    block = re.search(r"const LIVE_SHIPS:[^=]*=\s*\[(.*?)\];", text, re.S)
    if not block:
        return []
    return [(int(turn), float(share))
            for turn, share in re.findall(r"\(\s*(\d+)\s*,\s*([\d.]+)\s*\)", block.group(1))]


def domain_of(book, kind) -> str | None:
    """`land` or `sea` for a military unit with a Combat Strength, else None."""
    spec = book.spec(book.key(kind))
    if spec.get("class") != "military" or not (spec.get("strength") or 0) > 0:
        return None
    domain = spec.get("domain") or "land"
    return domain if domain in ("land", "sea") else None


def note(event: dict, book, seen: dict) -> int | None:
    """Book the rival units of one state row into `seen`: (ten turns, rival, unit) -> (domain, kind).
    Returns the row's turn."""
    turn = event.get("turn")
    if event.get("kind") != "state" or not isinstance(turn, int):
        return None
    for rival in event.get("rivals") or []:
        if not isinstance(rival, dict):
            continue
        for unit in rival.get("units") or []:
            if not isinstance(unit, dict):
                continue
            domain = domain_of(book, unit.get("kind"))
            if domain is None:
                continue
            name = unit.get("id")
            if name is None:
                name = (unit.get("kind"), unit.get("x"), unit.get("y"))
            seen[(turn // 10 * 10, rival.get("player"), name)] = (domain, book.key(unit.get("kind")))
    return turn


def live_games(root: Path, book, since: str | None = None) -> list[dict]:
    """Each wanted game: its rival units seen, once for each ten turns."""
    segments: dict[str, list[tuple[int, Path]]] = defaultdict(list)
    for run in live_ledger.run_dirs(root):
        try:
            summary = json.loads((run / "summary.json").read_text())
        except (OSError, ValueError):
            continue
        if not rhai_war_fit.wanted(summary) or live_ledger.events_path(run) is None:
            continue
        match = live_ledger.CONT.match(run.name)
        stem, index = (match["stem"], int(match["index"])) if match else (run.name, 0)
        segments[stem].append((index, run))
    out = []
    for stem in sorted(segments):
        day = re.search(r"(\d{4})(\d{2})(\d{2})T\d{6}Z", stem)
        if since and ("-".join(day.groups()) if day else "") < since:
            continue
        seen: dict = {}
        turns: set[int] = set()
        for _, run in sorted(segments[stem], key=lambda part: part[0]):
            with live_ledger.open_events(live_ledger.events_path(run)) as handle:
                for line in handle:
                    if '"state"' not in line:
                        continue
                    try:
                        event = json.loads(line)
                    except ValueError:
                        continue
                    turn = note(event, book, seen) if isinstance(event, dict) else None
                    if turn is not None:
                        turns.add(turn)
        if not turns or max(turns) < 40 or min(turns) > 5:
            continue
        out.append({"tag": stem, "seen": seen, "last": max(turns)})
    return out


def live_table(games: list[dict]) -> dict:
    """By ten turns: the games that saw a rival unit, land units and ships a game, the ships' share,
    the games that saw a ship and the kinds of ship seen."""
    cells: dict[int, dict] = {}
    for start in STARTS:
        land = sea = 0
        saw, saw_ship = set(), set()
        kinds: Counter = Counter()
        for game in games:
            for (decade, _, _), (domain, kind) in game["seen"].items():
                if decade != start:
                    continue
                saw.add(game["tag"])
                if domain == "sea":
                    sea += 1
                    saw_ship.add(game["tag"])
                    kinds[kind] += 1
                else:
                    land += 1
        cells[start] = {"games": len(saw), "land": land, "ships": sea,
                        "share": sea / (land + sea) if land + sea else None,
                        "games_with_a_ship": len(saw_ship), "kinds": dict(kinds.most_common(3))}
    return cells


def simulated_table(rows: list[dict]) -> tuple[dict, int]:
    """By mark: the chairs' fighters and ships, and the share. Also the rival rows with no count."""
    fighters: Counter = Counter()
    ships: Counter = Counter()
    chairs: Counter = Counter()
    uncounted = 0
    for row in rows:
        if row.get("kind") != "rival":
            continue
        have = rhai_refill.at_marks(row, "fighters")
        fleet = rhai_refill.at_marks(row, "ships")
        if not have:
            uncounted += 1
            continue
        alive = {mark["turn"] for mark in row.get("trace") or []
                 if isinstance(mark, dict) and mark.get("alive")}
        for turn, count in have.items():
            if turn not in alive:
                continue
            chairs[turn] += 1
            fighters[turn] += count
            ships[turn] += fleet.get(turn, 0)
    cells = {turn: {"chairs": chairs[turn], "fighters": fighters[turn] / chairs[turn],
                    "ships": ships[turn] / chairs[turn],
                    "share": ships[turn] / fighters[turn] if fighters[turn] else None}
             for turn in sorted(chairs)}
    return cells, uncounted


def _pct(value: float | None) -> str:
    return "   " if value is None else f"{100 * value:3.0f}%"


def report(root: Path, rows: list[Path] | None = None, since: str | None = None,
           curve: list[tuple[int, float]] | None = None, book=None) -> dict:
    curve = live_ships_curve() if curve is None else curve
    book = civ6_edge_ledger.UnitBook.load() if book is None else book
    games = live_games(root, book, since)
    out: dict = {"live_games": len(games), "live": live_table(games)}
    simulated: dict = {}
    if rows:
        read = rhai_refill.read_rows(rows)
        simulated, uncounted = simulated_table(read)
        out["simulated_games"] = sum(row.get("kind") == "game" for row in read)
        out["simulated_uncounted"] = uncounted
        out["simulated"] = simulated
    print(f"{len(games)} live games (Deity, six players, RHAI v5)"
          + (f" played from {since} on" if since else "") + ".")
    print("A rival's military units with a Combat Strength: live, the ones our seat saw in the ten"
          " turns;")
    print("the curve, the share the chairs are held to mid-way; simulated, what a chair owns on the"
          " first")
    print("turn of the ten and on the turn after them.")
    head = "  turns    | live games  land  ships  share  saw a ship | curve"
    if rows:
        head += " | simulated: fighters  ships  share | then share"
    print(head)
    for start in STARTS:
        cell = out["live"][start]
        many = max(1, cell["games"])
        line = (f"  t{start:3}-{start + 9:<3} | {cell['games']:10} {cell['land'] / many:5.1f}"
                f" {cell['ships'] / many:6.1f}   {_pct(cell['share'])} {cell['games_with_a_ship']:6}"
                f" of {cell['games']:<2} | {_pct(rhai_refill.on_the_line(curve, start + 5))} ")
        if rows:
            first, then = simulated.get(start), simulated.get(start + 10)
            if first:
                line += (f"| {first['fighters']:19.1f} {first['ships']:6.1f}   {_pct(first['share'])} "
                         f"| {_pct(then['share']) if then else '    '}")
        kinds = ", ".join(f"{kind} {count}" for kind, count in cell["kinds"].items())
        print(line + (f"   {kinds}" if kinds else ""))
    if rows and out["simulated_uncounted"]:
        print(f"  ⚠ {out['simulated_uncounted']} rival rows carry no `fighters` count: left out.")
    return out


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--root", type=Path, default=live_ledger.CACHE_DEFAULT,
                        help="the pulled ledger (default: the cache of live_ledger.py)")
    parser.add_argument("--rows", type=Path, nargs="+",
                        help="gene_screen --trace row files to set beside the live table")
    parser.add_argument("--since", help="only live games played from this day on, as 2026-12-23")
    parser.add_argument("--json", type=Path, help="also write the numbers here")
    args = parser.parse_args(argv)
    numbers = report(args.root, args.rows, args.since)
    if args.json:
        args.json.write_text(json.dumps(numbers, indent=1, sort_keys=True) + "\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

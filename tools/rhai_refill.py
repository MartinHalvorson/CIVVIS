#!/usr/bin/env python3
"""How long a live RHAI rival misses the soldiers our seat kills, and how long a simulated one does.

A simulated RHAI chair is held to the army a live rival keeps (`LIVE_ARMY` in
`src/rival_war_pace/rival_army.rs`). What the curve does not say is how fast a
rival is back on it after our seat has killed its soldiers. A chair that is back
at once makes every defence look useless: the units a wall or a garrison kills
are replaced before they are missed. This reads the pulled live ledger for it
and puts simulated rows beside it:

    python3 tools/live_ledger.py pull                 # once, to have the games
    python3 tools/rhai_refill.py                      # the live table
    python3 tools/rhai_refill.py --rows OUT.jsonl     # and `gene_screen --trace` rows beside it
    python3 tools/rhai_refill.py --duels              # two-player games instead, Prince to Deity

Games: Deity, six players, the rival mod `rhai-5`, 40 turns or more, logged from
their start (the selection of `rhai_war_fit.py`; a `<tag>-contN` continuation is
joined to its game).

With `--duels`: two players, every level from Prince up, in two tables (Prince
and King; Emperor and up), each level over its own live curve (`DUEL_ARMY`).

**A decade.** The ten turns that end on turn 30, 40 ... 90 (... 180 in a duel). For every rival and
decade the tool takes the rival's army ten turns before the decade's end, at its
end and ten turns after it, and how many of that rival's soldiers our seat
killed inside the decade. Decades go into bands by that number. The army is
printed over the live curve, which takes out the growth every rival has, and
then over its own such reading ten turns before the decade's end. The last
columns set a band against the decades in which our seat killed none of that
rival's soldiers: `short` is how far under those the band's army stands, at the
decade's end and ten turns on.

**Live.** A rival's army is `military_no_treasury` on the first state row of a
turn that lists it (a rival our seat has met). A kill is a `combat` row in which
a unit of that rival died: struck by a unit, city or district of ours, or
killed attacking one. What other rivals killed of it is not in our log.

**Simulated.** A `rival` row has its chair's army at the marks of `--trace`,
and beside it the chair's soldiers lost to each major by that major's seat
(`units_lost_to_seat`, from the engine's ledger: `src/game/combat_ledger.rs`).
The `game` row of the same game names our seat. So the simulated count is the
live one: the chair's soldiers that our seat's units, cities and districts
killed. A row written before 2026-12-26 has no such count and is left out; the
tool says how many were.

⚠ Few live decades have many kills: read the number of decades beside a band.

⚠ It reads and prints. It starts no game and changes nothing.
"""

from __future__ import annotations

import argparse
import json
import re
import statistics
import sys
from collections import Counter, defaultdict
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import live_ledger  # noqa: E402
import rhai_war_fit  # noqa: E402

REPO = Path(__file__).resolve().parent.parent
#: The turns a decade ends on. Ten turns after the last is the last mark every `--trace` row has.
ENDS = (30, 40, 50, 60, 70, 80, 90)
#: A duel is still being fought long after the last of them; a `--trace` row marks every ten turns to
#: turn 100 and every 25 after it, so its later decades exist in the live table alone.
DUEL_ENDS = tuple(range(30, 190, 10))
#: The levels of a duel, as `DUEL_ARMY` lists them, and the two tables they go into.
LEVELS = ("prince", "king", "emperor", "immortal", "deity")
DUEL_TABLES = (("Prince and King", ("prince", "king")),
               ("Emperor and up", ("emperor", "immortal", "deity")))
#: A band of decades: its name and the fewest and most soldiers killed in one (`None`: no most).
BANDS = (("0", 0, 0), ("1-2", 1, 2), ("3-5", 3, 5), ("6+", 6, None))


def live_curve(source: Path | None = None) -> list[tuple[int, float]]:
    """The army the RHAI chairs keep to at Deity, as the Rust source has it."""
    text = (source or REPO / "src" / "rival_war_pace" / "rival_army.rs").read_text()
    block = re.search(r"const LIVE_ARMY:[^=]*=\s*\[(.*?)\];", text, re.S)
    if not block:
        return []
    return [(int(turn), float(army))
            for turn, army in re.findall(r"\((\d+),\s*([\d.]+)\)", block[1])]


def duel_curves(source: Path | None = None) -> dict[str, list[tuple[int, float]]]:
    """The mean army of a live duel rival at each level, as the Rust source has it."""
    text = (source or REPO / "src" / "rival_war_pace" / "rival_army.rs").read_text()
    turns = re.search(r"const DUEL_TURNS:[^=]*=\s*\[(.*?)\];", text, re.S)
    block = re.search(r"const DUEL_ARMY:[^=]*=\s*\[(.*?)\n\];", text, re.S)
    if not turns or not block:
        return {}
    marks = [int(turn) for turn in re.findall(r"\d+", turns[1])]
    rows = [[float(army) for army in re.findall(r"\d+\.\d*", row)]
            for row in re.findall(r"\[(.*?)\]", block[1], re.S)]
    return {level: list(zip(marks, row)) for level, row in zip(LEVELS, rows)}


def on_the_line(points: list[tuple[int, float]], turn: int) -> float | None:
    """`points` on `turn`: straight between them and level outside, as the chairs read them."""
    if not points:
        return None
    if turn <= points[0][0]:
        return points[0][1]
    for (start, low), (end, high) in zip(points, points[1:]):
        if turn <= end:
            return low + (high - low) * (turn - start) / (end - start)
    return points[-1][1]


def over_the_curve(points: list[tuple[int, float]], army: float, turn: int) -> float:
    """`army` over the live curve on `turn`; the army itself where no curve was read."""
    live = on_the_line(points, turn)
    return army / live if live else army


def band_of(killed: int) -> str:
    for name, least, most in BANDS:
        if killed >= least and (most is None or killed <= most):
            return name
    return BANDS[0][0]


def decades(army: dict[int, float], killed_in, ends: tuple[int, ...] = ENDS) -> list[dict]:
    """One record for each decade whose three army readings exist. `killed_in(start, end)`
    is the soldiers killed on the turns after `start` up to `end`."""
    out = []
    for end in ends:
        before, at, later = army.get(end - 10), army.get(end), army.get(end + 10)
        if not before or not at or not later:
            continue
        out.append({"end": end, "killed": killed_in(end - 10, end),
                    "before": before, "at": at, "later": later})
    return out


def level_of(name: object) -> str | None:
    """`DIFFICULTY_KING` or `king` as `LEVELS` has it; `None` below Prince and for no level."""
    level = str(name or "").lower().replace("difficulty_", "")
    return level if level in LEVELS else None


def wanted_duel(summary: dict) -> bool:
    """A two-player game against RHAI from Prince up."""
    return (isinstance(summary, dict) and level_of(summary.get("difficulty")) is not None
            and "diagnostic" not in summary
            and rhai_war_fit.MOD in (summary.get("rival_mods") or [])
            and (summary.get("seat") or {}).get("players") == 2)


def live_games(root: Path, since: str | None = None, wanted=rhai_war_fit.wanted) -> list[dict]:
    """Each wanted game: every met rival's army on the first frame of a turn, and the
    turns on which our seat killed one of its soldiers."""
    segments: dict[str, list[tuple[int, Path]]] = defaultdict(list)
    levels: dict[str, str | None] = {}
    for run in live_ledger.run_dirs(root):
        try:
            summary = json.loads((run / "summary.json").read_text())
        except (OSError, ValueError):
            continue
        if not wanted(summary) or live_ledger.events_path(run) is None:
            continue
        match = live_ledger.CONT.match(run.name)
        stem, index = (match["stem"], int(match["index"])) if match else (run.name, 0)
        segments[stem].append((index, run))
        levels[stem] = level_of(summary.get("difficulty"))
    out = []
    for stem in sorted(segments):
        day = re.search(r"(\d{4})(\d{2})(\d{2})T\d{6}Z", stem)
        if since and ("-".join(day.groups()) if day else "") < since:
            continue
        army: dict[int, dict[int, float]] = defaultdict(dict)
        killed: dict[int, Counter] = defaultdict(Counter)
        turns: set[int] = set()
        for _, run in sorted(segments[stem], key=lambda part: part[0]):
            with live_ledger.open_events(live_ledger.events_path(run)) as handle:
                for line in handle:
                    if not ('"state"' in line or '"combat"' in line):
                        continue
                    try:
                        event = json.loads(line)
                    except ValueError:
                        continue
                    note(event, army, killed, turns)
        if not turns or max(turns) < 40 or min(turns) > 5:
            continue
        out.append({"tag": stem, "army": {player: series for player, series in army.items()},
                    "killed": killed, "last": max(turns), "level": levels[stem]})
    return out


def note(event: dict, army: dict, killed: dict, turns: set) -> None:
    """Book one logged event: a rival's army on a turn's first frame, or a soldier of
    a rival's that our seat killed."""
    kind, turn = event.get("kind"), event.get("turn")
    if not isinstance(turn, int):
        return
    if kind == "state" and isinstance(event.get("rivals"), list):
        turns.add(turn)
        for rival in event["rivals"]:
            if not isinstance(rival, dict) or not isinstance(rival.get("player"), int):
                continue
            strength = rival.get("military_no_treasury")
            if isinstance(strength, (int, float)) and strength > 0:
                army[rival["player"]].setdefault(turn, float(strength))
    elif kind == "combat":
        attacker = event.get("attacker") or {}
        defender = event.get("defender") or {}
        if (event.get("ours") and not event.get("against_us") and event.get("defender_killed")
                and defender.get("type") == "unit"):
            killed[defender.get("player")][turn] += 1
        elif (event.get("against_us") and event.get("attacker_killed")
              and attacker.get("type") == "unit"):
            killed[attacker.get("player")][turn] += 1


def live_records(games: list[dict], ends: tuple[int, ...] = ENDS) -> list[dict]:
    out = []
    for game in games:
        for player, series in game["army"].items():
            kills = game["killed"].get(player, Counter())
            out.extend(decades(series, lambda start, end, kills=kills: sum(
                count for turn, count in kills.items() if start < turn <= end), ends))
    return out


def read_rows(paths: list[Path]) -> list[dict]:
    """The `game` and `rival` rows of `gene_screen` files."""
    rows = []
    for path in paths:
        with path.open() as handle:
            for line in handle:
                try:
                    row = json.loads(line)
                except ValueError:
                    continue
                if isinstance(row, dict) and row.get("kind") in ("game", "rival"):
                    rows.append(row)
    return rows


def at_marks(row: dict, field: str) -> dict[int, float]:
    return {mark["turn"]: mark[field] for mark in row.get("trace") or []
            if isinstance(mark, dict) and isinstance(mark.get("turn"), int)
            and isinstance(mark.get(field), (int, float))}


def killed_by(row: dict, seat: int) -> dict[int, int] | None:
    """A chair's soldiers that the major in `seat` had killed by each mark. `None`
    for a row with no such count."""
    out = {}
    for mark in row.get("trace") or []:
        by_seat = mark.get("units_lost_to_seat") if isinstance(mark, dict) else None
        if isinstance(by_seat, list) and isinstance(mark.get("turn"), int):
            out[mark["turn"]] = by_seat[seat] if 0 <= seat < len(by_seat) else 0
    return out or None


def simulated_records(rows: list[dict]) -> tuple[list[dict], int]:
    """The decades of every chair whose row has the count, and how many rows had none."""
    games = {(row.get("seed"), row.get("game")): row for row in rows if row.get("kind") == "game"}
    out, uncounted = [], 0
    for row in rows:
        game = games.get((row.get("seed"), row.get("game")))
        if row.get("kind") != "rival" or game is None or not isinstance(game.get("seat"), int):
            continue
        killed = killed_by(row, game["seat"])
        if killed is None:
            uncounted += 1
            continue
        alive = {mark["turn"] for mark in row.get("trace") or [] if mark.get("alive")}
        army = {turn: strength for turn, strength in at_marks(row, "military").items()
                if turn in alive}
        out.extend(decades(army, lambda start, end, killed=killed:
                           killed.get(end, 0) - killed.get(start, 0)))
    return out, uncounted


def _mean(values: list[float]) -> float | None:
    return statistics.fmean(values) if values else None


def table(records: list[dict], curve: list[tuple[int, float]]) -> dict:
    """By band: the decades, the soldiers killed, the army over the live curve, that
    reading over the same rival's ten turns before the decade's end, and how far
    under the decades with no kill it stands."""
    out: dict[str, dict] = {}
    for name, _, _ in BANDS:
        rows = [record for record in records if band_of(record["killed"]) == name]
        cell = {"decades": len(rows), "killed": _mean([row["killed"] for row in rows])}
        for key, turn in (("before", -10), ("at", 0), ("later", 10)):
            cell[key] = _mean([over_the_curve(curve, row[key], row["end"] + turn) for row in rows]
                              if curve else [])
        for key, turn in (("at", 0), ("later", 10)):
            cell[f"{key}_over_before"] = _mean([
                over_the_curve(curve, row[key], row["end"] + turn)
                / over_the_curve(curve, row["before"], row["end"] - 10) for row in rows])
        out[name] = cell
    calm = out[BANDS[0][0]]
    for cell in out.values():
        for key in ("at", "later"):
            mine, theirs = cell[f"{key}_over_before"], calm[f"{key}_over_before"]
            cell[f"short_{key}"] = 1.0 - mine / theirs if mine and theirs else None
    return out


def _num(value: float | None, digits: int = 2) -> str:
    return "-" if value is None else f"{value:.{digits}f}"


def _pct(value: float | None) -> str:
    return "-" if value is None else f"{100.0 * value:.0f}%"


def print_table(title: str, cells: dict) -> None:
    print(f"\n{title}")
    print("  killed | decades  mean | army over the live curve      | over itself before   | short of the"
          " decades with no kill")
    print("         |               | before   end   ten turns on  | end    ten turns on  | end    ten turns on")
    for name, _, _ in BANDS:
        cell = cells[name]
        print(f"  {name:>6} | {cell['decades']:7d} {_num(cell['killed'], 1):>5} | "
              f"{_num(cell['before']):>6} {_num(cell['at']):>5} {_num(cell['later']):>13}  | "
              f"{_num(cell['at_over_before']):>4} {_num(cell['later_over_before']):>13}   | "
              f"{_pct(cell['short_at']):>4} {_pct(cell['short_later']):>13}")


def report_duels(root: Path, rows: list[Path] | None = None, since: str | None = None,
                 curves: dict[str, list[tuple[int, float]]] | None = None) -> dict:
    """[`report`] of the two-player games: one table for each of `DUEL_TABLES`. Each decade is
    divided by its own level's curve first, so levels can share a table."""
    curves = duel_curves() if curves is None else curves
    games = live_games(root, since, wanted_duel)
    read = read_rows(rows) if rows else []
    out: dict = {"live_games": len(games)}
    print(f"{len(games)} live duels against RHAI v5" + (f" played from {since} on" if since else "") + ".")

    def over(records: list[dict], level: str) -> list[dict]:
        points = curves.get(level, [])
        return [{**record, "before": over_the_curve(points, record["before"], record["end"] - 10),
                 "at": over_the_curve(points, record["at"], record["end"]),
                 "later": over_the_curve(points, record["later"], record["end"] + 10)}
                for record in records]

    for title, levels in DUEL_TABLES:
        mine = [game for game in games if game["level"] in levels]
        live = [record for game in mine for record in over(live_records([game], DUEL_ENDS), game["level"])]
        cell = out[title] = {"live": table(live, [(1, 1.0)]), "live_games": len(mine)}
        print_table(f"Live, {title}, {len(mine)} duels: the soldiers our seat killed in ten turns, and the"
                    " rival's army", cell["live"])
        simulated: list[dict] = []
        played = uncounted = 0
        for level in levels:
            keys = {(row.get("seed"), row.get("game")) for row in read
                    if row.get("kind") == "game" and level_of(row.get("difficulty")) == level}
            records, missing = simulated_records(
                [row for row in read if (row.get("seed"), row.get("game")) in keys])
            simulated += over(records, level)
            played, uncounted = played + len(keys), uncounted + missing
        if played:
            cell["simulated"], cell["simulated_games"] = table(simulated, [(1, 1.0)]), played
            print_table(f"Simulated, {title}, {played} duels", cell["simulated"])
        if uncounted:
            print(f"  ⚠ {uncounted} rival rows carry no `units_lost_to_seat` (written before 2026-12-26):"
                  " left out.")
    return out


def report(root: Path, rows: list[Path] | None = None, since: str | None = None,
           curve: list[tuple[int, float]] | None = None) -> dict:
    curve = live_curve() if curve is None else curve
    games = live_games(root, since)
    out = {"live_games": len(games), "live": table(live_records(games), curve)}
    print(f"{len(games)} live games (Deity, six players, RHAI v5)"
          + (f" played from {since} on" if since else "") + ".")
    print_table("Live: a rival's soldiers our seat killed in ten turns, and its army", out["live"])
    if rows:
        read = read_rows(rows)
        records, uncounted = simulated_records(read)
        out["simulated_games"] = sum(row.get("kind") == "game" for row in read)
        out["simulated_uncounted"] = uncounted
        out["simulated"] = table(records, curve)
        print_table(f"Simulated, {out['simulated_games']} games: a chair's soldiers our seat killed in ten"
                    " turns, and its army", out["simulated"])
        if uncounted:
            print(f"  ⚠ {uncounted} rival rows carry no `units_lost_to_seat` (written before 2026-12-26):"
                  " left out.")
    return out


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--root", type=Path, default=live_ledger.CACHE_DEFAULT,
                        help="the pulled ledger (default: the cache of live_ledger.py)")
    parser.add_argument("--rows", type=Path, nargs="+",
                        help="gene_screen --trace row files to set beside the live table")
    parser.add_argument("--since", help="only live games played from this day on, as 2026-12-23")
    parser.add_argument("--json", type=Path, help="also write the numbers here")
    parser.add_argument("--duels", action="store_true", help="two-player games, Prince to Deity")
    args = parser.parse_args(argv)
    numbers = (report_duels if args.duels else report)(args.root, args.rows, args.since)
    if args.json:
        args.json.write_text(json.dumps(numbers, indent=1, sort_keys=True) + "\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

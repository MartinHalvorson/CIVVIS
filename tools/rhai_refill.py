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

Games: Deity, six players, the rival mod `rhai-5`, 40 turns or more, logged from
their start (the selection of `rhai_war_fit.py`; a `<tag>-contN` continuation is
joined to its game).

**A decade.** The ten turns that end on turn 30, 40 ... 90. For every rival and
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

**Simulated.** A `rival` row has its chair's army and `units_lost_to_majors` at
the marks of `--trace`; the `game` row of the same game has the seat's
`units_killed` at the same marks and each war that opened on the seat with the
chair that opened it (`rival_openings`, `war_peaces`). The engine does not
record who killed whom, so the tool counts as the chair counts
(`rival_army::Losses`): a chair's soldiers lost to majors in a decade in which
it was at war with the seat, as far as the seat killed that many soldiers of
anyone's in that decade. That is the most the seat can have killed of it.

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


def decades(army: dict[int, float], killed_in) -> list[dict]:
    """One record for each decade whose three army readings exist. `killed_in(start, end)`
    is the soldiers killed on the turns after `start` up to `end`."""
    out = []
    for end in ENDS:
        before, at, later = army.get(end - 10), army.get(end), army.get(end + 10)
        if not before or not at or not later:
            continue
        out.append({"end": end, "killed": killed_in(end - 10, end),
                    "before": before, "at": at, "later": later})
    return out


def live_games(root: Path, since: str | None = None) -> list[dict]:
    """Each wanted game: every met rival's army on the first frame of a turn, and the
    turns on which our seat killed one of its soldiers."""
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
                    "killed": killed, "last": max(turns)})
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


def live_records(games: list[dict]) -> list[dict]:
    out = []
    for game in games:
        for player, series in game["army"].items():
            kills = game["killed"].get(player, Counter())
            out.extend(decades(series, lambda start, end, kills=kills: sum(
                count for turn, count in kills.items() if start < turn <= end)))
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


def wars_on_the_seat(game: dict) -> dict[int, list[tuple[int, float]]]:
    """Each chair's wars with the seat, as (first turn, last turn). A war with no
    peace on the row runs to the end."""
    peaces: dict[int, list[int]] = defaultdict(list)
    for pair in game.get("war_peaces") or []:
        if isinstance(pair, list) and len(pair) == 2:
            peaces[pair[0]].append(pair[1])
    wars: dict[int, list[tuple[int, float]]] = defaultdict(list)
    for opening in sorted(game.get("rival_openings") or [], key=lambda o: o.get("turn", 0)):
        turn, chair = opening.get("turn"), opening.get("rival")
        if not isinstance(turn, int) or not isinstance(chair, int):
            continue
        ends = peaces.get(turn)
        wars[chair].append((turn, ends.pop(0) if ends else float("inf")))
    return wars


def at_marks(row: dict, field: str) -> dict[int, float]:
    return {mark["turn"]: mark[field] for mark in row.get("trace") or []
            if isinstance(mark, dict) and isinstance(mark.get("turn"), int)
            and isinstance(mark.get(field), (int, float))}


def simulated_records(rows: list[dict]) -> list[dict]:
    games = {(row.get("seed"), row.get("game")): row for row in rows if row.get("kind") == "game"}
    out = []
    for row in rows:
        game = games.get((row.get("seed"), row.get("game")))
        if row.get("kind") != "rival" or game is None:
            continue
        wars = wars_on_the_seat(game).get(row.get("seat"), [])
        lost, seat_killed = at_marks(row, "units_lost_to_majors"), at_marks(game, "units_killed")
        alive = {mark["turn"] for mark in row.get("trace") or [] if mark.get("alive")}
        army = {turn: strength for turn, strength in at_marks(row, "military").items()
                if turn in alive}

        def killed_in(start: int, end: int) -> int:
            if not any(first <= end and last > start for first, last in wars):
                return 0
            if not all(turn in lost and turn in seat_killed for turn in (start, end)):
                return 0
            return int(min(lost[end] - lost[start], seat_killed[end] - seat_killed[start]))

        out.extend(decades(army, killed_in))
    return out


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
        out["simulated_games"] = sum(row.get("kind") == "game" for row in read)
        out["simulated"] = table(simulated_records(read), curve)
        print_table(f"Simulated, {out['simulated_games']} games: a chair's soldiers lost to majors in ten turns"
                    " of a war with our seat (no more than our seat killed), and its army",
                    out["simulated"])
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

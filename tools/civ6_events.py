#!/usr/bin/env python3
"""What live games recorded, read from their event logs.

Every real finding about the live agent has come from the same two moves: count
an event across recent games, then check it against the next `state` frame to
see what actually happened. This is those two moves, so they are not rewritten
each time.

Usage::

    python3 tools/civ6_events.py kinds              # every event kind, and its fields
    python3 tools/civ6_events.py failures           # failed orders, by type and reason
    python3 tools/civ6_events.py noops              # "the unit did not move", checked
    python3 tools/civ6_events.py strikes            # could each melee attack have landed?
    python3 tools/civ6_events.py plots VERB ...     # what stood on the plot when a unit order failed
    python3 tools/civ6_events.py stalls             # moves that left their unit standing, and why
    python3 tools/civ6_events.py steps              # on what ground single steps fail

The newest normal games are read. A run whose folder holds
``native-diagnostic.json`` was an experiment, often with few of our rules on, so
it is left out and counted in the first line; ``--experiments`` reads it too.

One computer holds few normal games. ``--ledger`` reads the games every computer
recorded, once ``python3 tools/live_ledger.py pull --since 2026-12-20`` has copied
them here.

A computer or hotseat game keeps one log per seat: name its folder as the root,
``--root ~/civvis-civ6-runs/hotseat/single-<timestamp>``. A root you name is
read whole, experiments included, unless ``--runs N`` asks for its newest N.

Pass ``--runs N`` for more logs, or ``--root DIR`` for another directory. A log
may be packed (``events.jsonl.gz``), as the ledger keeps it. One
game continued from a save writes one log per sitting (``<run>-cont1`` and so
on), so a report says how many logs and how many games it read.
Line numbers in Lua errors refer to the installed agent; see civ6_agent_errors.py.
"""

from __future__ import annotations

import argparse
import collections
import gzip
import json
import re
import sqlite3
from datetime import datetime, timezone
from pathlib import Path
from typing import Iterable, Iterator, TextIO

RUN_ROOT = Path.home() / "civvis-civ6-runs" / "control"

# Where `live_ledger.py pull` puts the games of every computer.
LEDGER_ROOT = Path.home() / ".cache" / "civvis" / "ledger" / "runs"

# Fragments of a run's log so small they cannot hold a game.
MIN_GAME_BYTES = 1_000_000

# 61 full games packed to between a seventh and a ninth of their size.
PACKED = 10

# Written into a run's folder before an experiment starts. The ledger keeps such
# a run off the live record by the same file (`with_diagnostic` in civ6_ladder.py).
EXPERIMENT_MARK = "native-diagnostic.json"


def log_in(folder: Path, smallest: int) -> Path | None:
    """A run's event log, plain or packed, if it is big enough to hold a game."""
    for name, least in (("events.jsonl", smallest), ("events.jsonl.gz", smallest // PACKED)):
        path = folder / name
        if path.is_file():
            return path if path.stat().st_size >= least else None
    return None


def played_at(path: Path) -> float:
    """When a run started, from its name: a copied log is as new as its copy."""
    stamp = re.search(r"\d{8}T\d{6}Z", path.parent.name)
    if stamp is None:
        return path.stat().st_mtime
    return datetime.strptime(stamp[0], "%Y%m%dT%H%M%SZ").replace(tzinfo=timezone.utc).timestamp()


def is_experiment(folder: Path) -> bool:
    """Marked before it started, or, on the ledger, in its summary."""
    if (folder / EXPERIMENT_MARK).exists():
        return True
    try:
        summary = json.loads((folder / "summary.json").read_text())
    except (OSError, ValueError):
        return False
    return isinstance(summary, dict) and "diagnostic" in summary


def recent_games(root: Path, runs: int | None, experiments: bool = False,
                 smallest: int = MIN_GAME_BYTES) -> tuple[list[Path], int]:
    """The newest event logs that hold a game, newest first, and how many newer
    experiments were passed over. `runs=None` reads them all."""
    folders = root.iterdir() if root.is_dir() else ()
    logs = [log for log in (log_in(folder, smallest) for folder in folders) if log]
    chosen: list[Path] = []
    left_out = 0
    for path in sorted(logs, key=lambda path: (played_at(path), path.parent.name), reverse=True):
        if len(chosen) == runs:
            break
        if not experiments and is_experiment(path.parent):
            left_out += 1
        else:
            chosen.append(path)
    return chosen, left_out


def add_game_choice(parser: argparse.ArgumentParser, runs: int) -> None:
    """The arguments that say which games a report reads."""
    parser.add_argument("--runs", type=int, help=f"newest games to read ({runs}, or all of a --root)")
    where = parser.add_mutually_exclusive_group()
    where.add_argument("--root", type=Path, help="read every game in this folder, experiments too")
    where.add_argument("--ledger", action="store_true",
                       help="read the games of every computer, as live_ledger.py pull copied them")
    parser.add_argument("--experiments", action="store_true", help="read experiments as well as normal games")
    parser.set_defaults(usual_runs=runs)


def chosen_games(args: argparse.Namespace, smallest: int = MIN_GAME_BYTES) -> tuple[list[Path], int]:
    """The logs those arguments ask for, and how many newer experiments were passed over."""
    if args.root is not None:
        return recent_games(args.root, args.runs, True, smallest)
    runs = args.usual_runs if args.runs is None else args.runs
    return recent_games(LEDGER_ROOT if args.ledger else RUN_ROOT, runs, args.experiments, smallest)


def left_out_note(left_out: int) -> str:
    """What a report's first line adds when it passed experiments over."""
    return f"; {left_out} newer experiment logs left out (--experiments reads them)" if left_out else ""


def open_log(path: Path) -> TextIO:
    """A log's text, plain or packed."""
    return gzip.open(path, "rt", errors="replace") if path.suffix == ".gz" else path.open(errors="replace")


def game_of(path: Path) -> str:
    """The game a log belongs to: every sitting of a continued game shares one."""
    return re.sub(r"-cont\d+$", "", path.parent.name)


def events(path: Path, needles: Iterable[str] = ()) -> Iterator[dict]:
    """Parsed events from one log. `needles` skip the JSON parse on other lines."""
    wanted = tuple(needles)
    with open_log(path) as handle:
        for line in handle:
            if wanted and not any(needle in line for needle in wanted):
                continue
            try:
                event = json.loads(line)
            except ValueError:
                continue  # a torn final line
            if isinstance(event, dict):
                yield event


def kinds(logs: list[Path]) -> dict[str, dict]:
    """kind -> {count, games, fields}."""
    table: dict[str, dict] = {}
    for path in logs:
        for event in events(path):
            kind = str(event.get("kind"))
            row = table.setdefault(kind, {"count": 0, "games": set(), "fields": set()})
            row["count"] += 1
            row["games"].add(path.parent.name)
            row["fields"].update(event)
    return table


def _verb_head(verb: object) -> str:
    return re.split(r"[:=,]", str(verb or ""))[0][:24]


def failures(logs: list[Path]) -> list[dict]:
    """Failed orders per (kind, verb), worst rate first.

    Counts orders, not reports. A replan frame re-sends an order and each send
    is checked, so one refusal can file three rows. Raw rows ranked retries
    above real problems: Apostle `no_path`, Great Person `not_activated` and
    religion founding each looked common and were not. An order is one
    (log, turn, subject, verb). It failed if no check of it passed, and
    `recovered` counts the ones that failed and then worked in the same turn.
    """
    checks: dict[tuple, dict] = {}
    for path in logs:
        for event in events(path, ('"order_failed"', '"order_verified"')):
            if event.get("kind") not in ("order_failed", "order_verified"):
                continue
            order = (path, event.get("turn"), str(event.get("subject")), str(event.get("verb")))
            row = checks.setdefault(
                order, {"key": (event.get("order_kind"), _verb_head(event.get("verb"))),
                        "worked": False, "reason": None})
            if event["kind"] == "order_verified":
                row["worked"] = True
            else:
                row["reason"] = re.sub(r"\d+", "N", str(event.get("reason")))
    totals: collections.Counter = collections.Counter()
    recovered: collections.Counter = collections.Counter()
    failed: dict[tuple, collections.Counter] = collections.defaultdict(collections.Counter)
    for row in checks.values():
        totals[row["key"]] += 1
        if row["reason"] is not None:
            if row["worked"]:
                recovered[row["key"]] += 1
            else:
                failed[row["key"]][row["reason"]] += 1
    rows = []
    for key, total in totals.items():
        bad = sum(failed[key].values())
        rows.append(
            {"kind": key[0], "verb": key[1], "total": total, "failed": bad,
             "recovered": recovered[key], "rate": bad / total,
             "reasons": failed[key].most_common(3)}
        )
    return sorted(rows, key=lambda row: (-row["failed"], -row["total"]))


def noop_outcomes(logs: list[Path]) -> dict[str, collections.Counter]:
    """For each `move_noop` reason, where the unit stood at the next state frame."""
    table: dict[str, collections.Counter] = collections.defaultdict(collections.Counter)
    for path in logs:
        pending: list[dict] = []
        for event in events(path, ('"move_noop"', '"kind": "state"')):
            if event.get("kind") == "move_noop":
                pending.append(event)
            elif event.get("kind") == "state" and pending:
                where = {unit.get("id"): (unit.get("x"), unit.get("y")) for unit in event.get("units") or []}
                for noop in pending:
                    now = where.get(noop.get("unit"))
                    if now is None:
                        outcome = "gone"
                    elif now == tuple(noop["want"]):
                        outcome = "reached"
                    elif now == tuple(noop["from"]):
                        outcome = "stayed"
                    else:
                        outcome = "elsewhere"
                    table[str(noop.get("why"))][outcome] += 1
                pending = []
    return table


RELIGIOUS_UNITS = frozenset({"UNIT_APOSTLE", "UNIT_INQUISITOR", "UNIT_MISSIONARY", "UNIT_GURU"})


def _path_verdict(strike: dict) -> str:
    """Where the host's own move path ended this turn, for one melee strike."""
    if not strike.get("native_move_path_known"):
        return "unknown"
    if not strike.get("native_move_path_length"):
        return "no_path"
    end = strike.get("native_move_path_this_turn_end") or {}
    return "reaches_target" if (end.get("x"), end.get("y")) == (strike.get("x"), strike.get("y")) else "stops_short"


def strike_paths(logs: list[Path]) -> dict[tuple[str, str], collections.Counter]:
    """(unit family, host path this turn) -> how those melee strikes came out.

    One strike is one (turn, unit, target) in a log, since a replan re-sends it.
    The host's path is a move path, so a strike that stops short can still land.
    A verdict names the unit and not the plot, so a unit that struck a second
    target that turn counts as landed. `no_path` is the case to watch: 119 of
    126 missed before Apostles stopped aiming into rival cities (2026-11-10).
    """
    table: dict[tuple[str, str], collections.Counter] = collections.defaultdict(collections.Counter)
    for path in logs:
        strikes: dict[tuple, dict] = {}
        worked: dict[tuple, bool] = {}
        for event in events(path, ('"kind": "strike"', '"order_failed"', '"order_verified"')):
            kind, verb = event.get("kind"), event.get("verb")
            if verb != "ATTACK":
                continue
            if kind == "strike":
                strikes.setdefault((event.get("turn"), event.get("unit"), event.get("x"), event.get("y")), event)
            elif kind in ("order_failed", "order_verified"):
                order = (event.get("turn"), event.get("subject"))
                worked[order] = worked.get(order, False) or kind == "order_verified"
        for (turn, unit, _, _), strike in strikes.items():
            if (turn, unit) in worked:
                family = "religious" if strike.get("unit_kind") in RELIGIOUS_UNITS else "military"
                outcome = "landed" if worked[(turn, unit)] else "missed"
                table[(family, _path_verdict(strike))][outcome] += 1
    return table


def order_plots(logs: list[Path], verbs: Iterable[str] = ()) -> dict[tuple, collections.Counter]:
    """(verb, improvement, feature, resource) under the unit -> orders that worked or failed.

    A rule the simulator and the host disagree on shows up as one order failing
    on one kind of plot. That is how Builders chopping under Lumber Mills were
    found. An order is one (turn, unit, verb) in a log, read as in `failures`.
    The unit stands where the last frame of its turn left it, and the plot is as
    it was before that turn, so an order that worked does not show its own result.
    """
    wanted = set(verbs)
    table: dict[tuple, collections.Counter] = collections.defaultdict(collections.Counter)
    for path in logs:
        where: dict[int, dict] = collections.defaultdict(dict)
        chunks: collections.deque = collections.deque()
        plots: dict[tuple, dict] = {}
        orders: dict[tuple, dict] = {}
        for event in events(path, ('"kind": "state"', '"kind": "tiles"', '"order_failed"', '"order_verified"')):
            kind = event.get("kind")
            if kind == "state":
                where[event.get("turn")] = {unit.get("id"): (unit.get("x"), unit.get("y")) for unit in event.get("units") or []}
            elif kind == "tiles":
                chunks.append(event)
            elif kind in ("order_failed", "order_verified") and event.get("order_kind") == "unit":
                verb = _verb_head(event.get("verb"))
                if wanted and verb not in wanted:
                    continue
                turn = event.get("turn")
                while chunks and isinstance(turn, int) and chunks[0].get("turn", turn) < turn:
                    for plot in chunks.popleft().get("plots") or []:
                        plots[(plot.get("x"), plot.get("y"))] = plot
                stood = where[turn].get(event.get("subject"))
                if stood is None:
                    continue
                plot = plots.get(stood, {})
                order = orders.setdefault(
                    (turn, event.get("subject"), verb),
                    {"key": (verb, plot.get("im") or "-", plot.get("f") or "-", plot.get("r") or "-"), "worked": False})
                order["worked"] = order["worked"] or kind == "order_verified"
        for order in orders.values():
            table[order["key"]]["worked" if order["worked"] else "failed"] += 1
    return table


def _journal_moves(journal: Path) -> dict[tuple, tuple]:
    """`_first_moves` from a brain's `decisions.jsonl`, for a seat that has no order database."""
    moves: dict[tuple, tuple] = {}
    for row in events(journal, ('"MOVE_TO"',)):
        turn = (row.get("decision") or {}).get("turn")
        for order in row.get("orders") or []:
            if order.get("kind") == "unit" and order.get("verb") == "MOVE_TO":
                moves.setdefault((turn, order.get("subject")), (order.get("x"), order.get("y")))
    return moves


def _first_moves(path: Path) -> dict[tuple, tuple]:
    """(turn, unit) -> the destination of that unit's first `MOVE_TO`."""
    database = path.parent / "orders.sqlite"
    if not database.exists():
        journal = path.parent / "decisions.jsonl"
        return _journal_moves(journal) if journal.exists() else {}
    connection = sqlite3.connect(f"file:{database}?immutable=1", uri=True)
    try:
        rows = connection.execute(
            "select turn, subject, x, y from orders where kind = 'unit' and verb = 'MOVE_TO' order by seq desc"
        ).fetchall()
    except sqlite3.OperationalError:
        return {}  # a run that stopped before its first order
    finally:
        connection.close()
    return {(turn, unit): (x, y) for turn, unit, x, y in rows}


def stalled_moves(logs: list[Path]) -> collections.Counter:
    """Moves that left their unit standing all turn with movement to spare, by what was in the way.

    The host drops a `MOVE_TO` onto a plot another of our units still holds,
    with no refusal, so a line of units advances only at its head. Each such
    order is filed by what stood on its destination in the turn's first frame.
    `behind_a_unit_that_left` is the case to watch.
    """
    table: collections.Counter = collections.Counter()
    for path in logs:
        moves = _first_moves(path)
        first: dict[int, dict] = {}
        last: dict[int, dict] = {}
        failed: set[tuple] = set()
        worked: set[tuple] = set()
        for event in events(path, ('"kind": "state"', '"order_failed"', '"order_verified"')):
            kind, turn = event.get("kind"), event.get("turn")
            if kind == "state":
                units = {unit.get("id"): unit for unit in event.get("units") or []}
                first.setdefault(turn, units)
                last[turn] = units
            elif _verb_head(event.get("verb")) == "MOVE_TO":
                if kind == "order_verified":
                    worked.add((turn, event.get("subject")))
                elif event.get("reason") == "did_not_move":
                    failed.add((turn, event.get("subject")))
        for turn, subject in failed - worked:
            start, end = first.get(turn, {}).get(subject), last.get(turn, {}).get(subject)
            if not start or not end or (start["x"], start["y"]) != (end["x"], end["y"]) or (end.get("moves") or 0) <= 0:
                continue
            target = moves.get((turn, subject))
            if target is None:
                table["no_order_recorded"] += 1
                continue
            occupants = [unit for uid, unit in first[turn].items() if uid != subject and (unit.get("x"), unit.get("y")) == target]
            if not occupants:
                table["open_plot"] += 1
                continue
            occupant = last[turn].get(occupants[0].get("id"))
            stayed = occupant is not None and (occupant.get("x"), occupant.get("y")) == target
            table["behind_a_unit_that_stayed" if stayed else "behind_a_unit_that_left"] += 1
    return table


SEA = ("TERRAIN_COAST", "TERRAIN_OCEAN")


def _edge(start: tuple, end: tuple) -> int:
    """The bit `rv` and `cf` give the edge from `start` to its neighbour `end`; 0 when they do not touch.

    The host's flag is the plot's own side: `IsWOfRiver` (1) puts the river on
    its EAST edge. So 1, 2, 4 are E, SE, SW and 8, 16, 32 are W, NW, NE; `y`
    grows north. See `apply_rivers` in `src/mirror/board.rs`.
    """
    (x, y), odd = start, start[1] & 1
    return {(x + 1, y): 1, (x + odd, y - 1): 2, (x - 1 + odd, y - 1): 4,
            (x - 1, y): 8, (x - 1 + odd, y + 1): 16, (x + odd, y + 1): 32}.get(end, 0)


def _ground(start: dict, end: dict, edge: int) -> str:
    """What a step between two neighbouring plots crosses."""
    if (start.get("t") in SEA) == (end.get("t") in SEA):
        return "water" if end.get("t") in SEA else "land"
    if (start.get("cf") or 0) & edge:
        return "shore, marked cliff"
    land = start if end.get("t") in SEA else end
    return "shore, hills" if "HILLS" in (land.get("t") or "") else "shore, flat"


def steps_by_ground(logs: list[Path]) -> dict[tuple, collections.Counter]:
    """(ground, district) stepped onto -> first steps of a turn that were made, or not.

    A movement rule the simulator lacks shows up as one kind of ground our units
    are ordered over and never cross. That is how the missing cliffs were found:
    51% of steps over a hilly shore failed, against 2% on land. Read a unit's
    first `MOVE_TO` of the turn when it names a neighbouring plot. `went_round`
    got there the same turn over other plots, which a road often makes cheaper;
    `fell_short` left and did not arrive; `stood` did not leave. A step onto a
    plot one of our own units held is filed apart: it fails for another reason.
    A log with no `host_move` cannot be judged and is left out.
    """
    table: dict[tuple, collections.Counter] = collections.defaultdict(collections.Counter)
    for path in logs:
        moves = _first_moves(path)
        plots: dict[tuple, dict] = {}
        units: dict[int, dict] = {}
        steps: dict[tuple, tuple] = {}
        made: dict[tuple, set] = collections.defaultdict(set)

        def file_steps(turn: int) -> None:
            stood = units.get(turn, {})
            for unit, start in stood.items():
                end = moves.get((turn, unit))
                edge = _edge(start, end) if end else 0
                if not edge or start not in plots or end not in plots:
                    continue
                held = any(other != unit and plot == end for other, plot in stood.items())
                ground = "onto our own unit" if held else _ground(plots[start], plots[end], edge)
                steps[(turn, unit)] = (start, end, (ground, plots[end].get("d") or "-"))

        turn_open = None
        for event in events(path, ('"state"', '"tiles"', '"host_move"')):
            kind, turn = event.get("kind"), event.get("turn")
            if kind == "state" and turn not in units:
                if turn_open is not None:
                    file_steps(turn_open)
                turn_open = turn
                units[turn] = {unit.get("id"): (unit.get("x"), unit.get("y")) for unit in event.get("units") or []}
            elif kind == "tiles":
                for plot in event.get("plots") or []:
                    plots[(plot.get("x"), plot.get("y"))] = plot
            elif kind == "host_move" and "from_x" in event:
                made[(turn, event.get("unit"))].add(((event["from_x"], event["from_y"]), (event.get("x"), event.get("y"))))
        if turn_open is not None:
            file_steps(turn_open)
        if not made:
            continue
        for key, (start, end, ground) in steps.items():
            taken = made.get(key, set())
            left = {to for frm, to in taken if frm == start}
            arrived = any(to == end for _, to in taken)
            table[ground]["made" if end in left else "stood" if not left else "went_round" if arrived else "fell_short"] += 1
    return table


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("report", choices=("kinds", "failures", "noops", "strikes", "plots", "stalls", "steps"))
    parser.add_argument("verbs", nargs="*", help="plots only: the unit verbs to read, or every one")
    add_game_choice(parser, runs=8)
    args = parser.parse_intermixed_args()
    logs, left_out = chosen_games(args)
    print(f"{len(logs)} logs read, {len({game_of(path) for path in logs})} games{left_out_note(left_out)}")
    if args.report == "kinds":
        for kind, row in sorted(kinds(logs).items(), key=lambda item: -item[1]["count"]):
            fields = ",".join(sorted(row["fields"] - {"kind", "ctx", "run", "t", "utc"}))
            print(f"{row['count']:8} in {len(row['games']):3} games  {kind:28} {fields[:110]}")
    elif args.report == "failures":
        for row in failures(logs):
            if row["failed"] or row["recovered"]:
                reasons = ", ".join(f"{name} {count}" for name, count in row["reasons"])
                print(f"{row['failed']:5} of {row['total']:6} ({row['rate']:4.0%}) "
                      f"recovered {row['recovered']:4}  "
                      f"{str(row['kind']):14} {row['verb']:24} {reasons}")
    elif args.report == "stalls":
        for why, count in stalled_moves(logs).most_common():
            print(f"{count:6}  {why}")
    elif args.report == "steps":
        for (ground, district), outcomes in sorted(
                steps_by_ground(logs).items(), key=lambda item: (-item[1]["fell_short"] - item[1]["stood"], item[0])):
            total, failed = sum(outcomes.values()), outcomes["fell_short"] + outcomes["stood"]
            print(f"failed {failed:5} of {total:6} ({failed / total:4.0%})  stood {outcomes['stood']:4}  "
                  f"went round {outcomes['went_round']:4}  {ground:20} {district}")
    elif args.report == "plots":
        for (verb, improvement, feature, resource), outcomes in sorted(
                order_plots(logs, args.verbs).items(), key=lambda item: (-item[1]["failed"], item[0])):
            print(f"failed {outcomes['failed']:5}  worked {outcomes['worked']:5}  "
                  f"{verb:20} {improvement:30} {feature:26} {resource}")
    elif args.report == "strikes":
        for (family, verdict), outcomes in sorted(strike_paths(logs).items()):
            print(f"{family:10} {verdict:15} landed {outcomes['landed']:5}  missed {outcomes['missed']:5}")
    else:
        for why, outcomes in sorted(noop_outcomes(logs).items(), key=lambda item: -sum(item[1].values())):
            print(f"{why:18} {dict(outcomes)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

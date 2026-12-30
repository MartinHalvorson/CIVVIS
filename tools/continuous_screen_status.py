#!/usr/bin/env python3
"""Validate and count an all-seats continuous gene-screen ledger.

The JSONL is deliberately *not* a one-line-per-game log.  Every segment has
one ``kind: header`` record and every completed game has one ``kind: game``
record for each major seat.  Counting nonblank lines as games therefore turns a
six-player run into an approximately sixfold overstatement.  A segment that
deals two tables (``table_mix``) has six rows for one game and ten for another,
as its header's ``tables`` say.  This tool is the
only supported live-status reader: it groups rows by the durable game key
(``seed``, ``arm``), proves that every group has exactly one row for every
seat and exactly one winner, then reports games and seats separately.

It rejects an in-flight partial write, duplicate seat, inconsistent winner,
undeclared seed, or malformed pre-registration rather than printing a
plausible but false number.  ``--analysis`` additionally makes the frozen
``gene_screen --analyze --json`` artefact agree with the validated ledger.
"""
from __future__ import annotations

import argparse
import io
import json
import os
import sys
from collections import defaultdict
from dataclasses import dataclass, replace
from pathlib import Path
from typing import Any


class LedgerError(ValueError):
    """A continuous-screen ledger cannot support a trustworthy status."""


@dataclass(frozen=True)
class Segment:
    """One unique, pre-registered all-seats seed window."""

    players: int
    seed_first: int
    seed_last: int
    target_games: int
    target_seats: int
    # The mix a segment deals its games' tables by (`gene_screen --table-mix`),
    # and each table's seats; empty for standard games alone.
    table_mix: str = ""
    tables: tuple[tuple[str, int], ...] = ()

    def seats_at(self, table: str) -> int | None:
        """The seats of a game at ``table``, or None for one never declared."""
        return dict(self.tables or ((STANDARD_TABLE, self.players),)).get(table)


# A row dealt another table names it in ``table``; one at the standard table,
# like every row from before 2026-12-29, says nothing.
STANDARD_TABLE = "standard"


def table_of(row: dict[str, Any]) -> str:
    """The table a seat row was played at."""
    return str(row.get("table") or STANDARD_TABLE)


def _integer(value: Any, *, name: str, line: int) -> int:
    if isinstance(value, bool) or not isinstance(value, int):
        raise LedgerError(f"line {line}: {name} must be an integer")
    return value


def _segment(record: dict[str, Any], line: int) -> Segment:
    players = _integer(record.get("players"), name="header players", line=line)
    if players < 2:
        raise LedgerError(f"line {line}: header players must be at least two")
    if record.get("all_seats") is not True:
        raise LedgerError(
            f"line {line}: continuous status requires an all-seats header")
    if record.get("design") != "independent":
        raise LedgerError(
            f"line {line}: continuous status requires the independent design")
    batch = record.get("batch")
    if not isinstance(batch, dict):
        raise LedgerError(f"line {line}: header has no pre-registered batch")
    target_games = _integer(batch.get("target_games"), name="target_games", line=line)
    target_seats = _integer(batch.get("target_seats"), name="target_seats", line=line)
    seed_first = _integer(batch.get("seed_first"), name="seed_first", line=line)
    seed_last = _integer(batch.get("seed_last"), name="seed_last", line=line)
    if target_games < 1:
        raise LedgerError(f"line {line}: target_games must be positive")
    if seed_last - seed_first + 1 != target_games:
        raise LedgerError(
            f"line {line}: seed window {seed_first}..{seed_last} does not reserve "
            f"target_games={target_games}")
    mix = record.get("table_mix") or ""
    if mix:
        return _mixed_segment(record, line, Segment(
            players, seed_first, seed_last, target_games, target_seats, str(mix)))
    if target_seats != target_games * players:
        raise LedgerError(
            f"line {line}: target_seats={target_seats} is not "
            f"target_games × players ({target_games * players})")
    return Segment(players, seed_first, seed_last, target_games, target_seats)


def _mixed_segment(record: dict[str, Any], line: int, segment: Segment) -> Segment:
    """``segment`` with its tables, whose games and seats must add up to it."""
    tables = record.get("tables")
    if not isinstance(tables, dict) or not tables:
        raise LedgerError(f"line {line}: a header with a table_mix declares no tables")
    games = seats = 0
    found = []
    for table, terms in sorted(tables.items()):
        if not isinstance(terms, dict):
            raise LedgerError(f"line {line}: table {table!r} is not an object")
        at_table = _integer(terms.get("players"), name=f"{table} players", line=line)
        dealt = _integer(terms.get("games"), name=f"{table} games", line=line)
        if at_table < 2 or dealt < 1:
            raise LedgerError(f"line {line}: table {table!r} declares {dealt} games of {at_table}")
        games += dealt
        seats += dealt * at_table
        found.append((table, at_table))
    if (games, seats) != (segment.target_games, segment.target_seats):
        raise LedgerError(
            f"line {line}: the tables hold {games} games and {seats} seats, not "
            f"target_games={segment.target_games} and target_seats={segment.target_seats}")
    return replace(segment, tables=tuple(found))


# The keys `summarize` reads from a seat row. A reader keeps these and drops
# the rest: a standard-screen seat row is about 14.6 KB of census the count
# never reads (2026-12-10), so keeping whole rows held 4.1 GB to count a
# 10,000-game batch.
_COUNTED_KEYS = ("seed", "arm", "game", "seat", "winner", "win", "table")


class _Lines:
    """What reading a ledger's lines, in order, has found so far.

    Both readers below take every line through :meth:`take`, so the
    whole-file reader and the incremental one cannot disagree about a line.
    """

    def __init__(self) -> None:
        self.segments: dict[tuple[int, int], Segment] = {}
        self.rows: list[tuple[int, dict[str, Any]]] = []
        self.records = 0
        self.line_number = 0

    def copy(self) -> "_Lines":
        other = _Lines()
        other.segments = dict(self.segments)
        other.rows = list(self.rows)
        other.records = self.records
        other.line_number = self.line_number
        return other

    def take(self, text: str) -> None:
        """Read one physical line, as a text-mode file iterates it."""
        self.line_number += 1
        line_number = self.line_number
        if not text.strip():
            return
        self.records += 1
        try:
            record = json.loads(text)
        except json.JSONDecodeError as error:
            raise LedgerError(f"line {line_number}: invalid JSON: {error.msg}") from error
        if not isinstance(record, dict):
            raise LedgerError(f"line {line_number}: JSON record must be an object")
        kind = record.get("kind")
        if kind == "header":
            segment = _segment(record, line_number)
            key = (segment.seed_first, segment.seed_last)
            previous = self.segments.get(key)
            if previous is not None and previous != segment:
                raise LedgerError(
                    f"line {line_number}: duplicate seed window {key[0]}..{key[1]} "
                    "has a different declared shape")
            self.segments[key] = segment
        elif kind == "game":
            self.rows.append(
                (line_number, {key: record[key] for key in _COUNTED_KEYS if key in record}))
        else:
            raise LedgerError(
                f"line {line_number}: expected kind 'header' or 'game', got {kind!r}")

    def ordered(self) -> list[Segment]:
        if not self.segments:
            raise LedgerError("no continuous-screen header records found")
        ordered = sorted(self.segments.values(), key=lambda segment: segment.seed_first)
        for prior, current in zip(ordered, ordered[1:]):
            if current.seed_first <= prior.seed_last:
                raise LedgerError(
                    f"overlapping seed windows {prior.seed_first}..{prior.seed_last} and "
                    f"{current.seed_first}..{current.seed_last}")
        return ordered


def _read(path: Path) -> tuple[list[Segment], list[tuple[int, dict[str, Any]]], int]:
    """Read the current file, retaining physical record count separately."""
    lines = _Lines()
    try:
        source = path.open(encoding="utf-8")
    except OSError as error:
        raise LedgerError(f"cannot open {path}: {error}") from error
    with source:
        for text in source:
            lines.take(text)
    return lines.ordered(), lines.rows, lines.records


def _segment_for(seed: int, segments: list[Segment], line: int) -> Segment:
    for segment in segments:
        if segment.seed_first <= seed <= segment.seed_last:
            return segment
    raise LedgerError(f"line {line}: game seed {seed} is outside every declared window")


def summarize(path: Path) -> dict[str, Any]:
    """Return a validated status; do not return a number for malformed data."""
    return _summarize(*_read(path))


class IncrementalSummary:
    """``summarize`` of one append-only ledger, reading each byte once.

    The scheduler asks for a running batch's status every ten seconds, and
    ``summarize`` read the whole file each time: at 10,000 standard games
    (874 MB) one read took 15.7 s of CPU and 4.1 GB, so a batch's daemon spent
    most of a core re-reading rows by its end and adopted a cut request up to
    that late. This keeps what the lines already read found and reads only
    the bytes appended since. Its answer, or its refusal, is the one
    ``summarize`` gives for the same bytes: every line goes through the same
    :class:`_Lines`, and the checks on whole games run over all of them each
    time. A line still being written is read for this answer and read again
    next time; a refused line is never kept. A file that was replaced,
    shortened, or rewritten under the bytes already read is read again from
    its start.
    """

    # Bytes just before the read position that must be unchanged for what
    # was read from them to stand.
    TAIL_CHECK_BYTES = 4096

    def __init__(self, path: Path) -> None:
        self.path = Path(path)
        self._reset(None)

    def _reset(self, identity: tuple[int, int] | None) -> None:
        self._identity = identity
        self._offset = 0
        self._tail = b""
        self._lines = _Lines()

    def summarize(self) -> dict[str, Any]:
        try:
            source = self.path.open("rb")
        except OSError as error:
            raise LedgerError(f"cannot open {self.path}: {error}") from error
        with source:
            stat = os.fstat(source.fileno())
            identity = (stat.st_dev, stat.st_ino)
            if identity != self._identity or stat.st_size < self._offset:
                self._reset(identity)
            elif self._tail:
                source.seek(self._offset - len(self._tail))
                if source.read(len(self._tail)) != self._tail:
                    self._reset(identity)
            source.seek(self._offset)
            lines = self._lines.copy()
            offset = self._offset
            writing = b""
            # One line at a time: a cold read of a whole batch must not hold
            # the file, only what each line leaves in `lines`.
            for raw in source:
                if not raw.endswith(b"\n"):
                    writing = raw
                    break
                _take_bytes(lines, raw)
                offset += len(raw)
            # Every whole line read without objection: keep them.
            start = max(0, offset - self.TAIL_CHECK_BYTES)
            source.seek(start)
            self._tail = source.read(offset - start)
        self._lines = lines
        self._offset = offset
        if writing:
            # A line still being written is read for this answer only.
            lines = lines.copy()
            _take_bytes(lines, writing)
        return _summarize(lines.ordered(), lines.rows, lines.records)


def _take_bytes(lines: _Lines, raw: bytes) -> None:
    """Take a ``\\n``-ended byte line as a text-mode file would read it."""
    text = raw.decode("utf-8")
    if "\r" in text:
        # Text mode also ends a line at a lone carriage return.
        for piece in io.StringIO(text, newline=None):
            lines.take(piece)
    else:
        lines.take(text)


def _summarize(segments: list[Segment], rows: list[tuple[int, dict[str, Any]]],
               records: int) -> dict[str, Any]:
    games: dict[tuple[int, int], list[tuple[int, dict[str, Any]]]] = defaultdict(list)
    for line, row in rows:
        seed = _integer(row.get("seed"), name="game seed", line=line)
        arm = _integer(row.get("arm", 0), name="game arm", line=line)
        _segment_for(seed, segments, line)
        games[(seed, arm)].append((line, row))

    for (seed, arm), group in games.items():
        segment = _segment_for(seed, segments, group[0][0])
        tables = {table_of(row) for _, row in group}
        players = segment.seats_at(min(tables)) if len(tables) == 1 else None
        if players is None:
            raise LedgerError(
                f"game seed={seed} arm={arm} was played at {sorted(tables)!r}, which its "
                "header does not declare as one table")
        if len(group) != players:
            raise LedgerError(
                f"game seed={seed} arm={arm} has {len(group)} seat rows; "
                f"expected exactly {players}. The ledger may be mid-write.")
        seats = [_integer(row.get("seat"), name="seat", line=line) for line, row in group]
        if sorted(seats) != list(range(players)):
            raise LedgerError(
                f"game seed={seed} arm={arm} has seats {sorted(seats)!r}; "
                f"expected {list(range(players))!r}")
        game_ids = {_integer(row.get("game"), name="game", line=line) for line, row in group}
        if len(game_ids) != 1:
            raise LedgerError(
                f"game seed={seed} arm={arm} has inconsistent game ordinals {sorted(game_ids)!r}")
        winners = [row for _, row in group if row.get("win") is True]
        if len(winners) != 1:
            raise LedgerError(
                f"game seed={seed} arm={arm} has {len(winners)} winning seats; expected one")
        winner = winners[0]["seat"]
        if any(row.get("winner") != winner for _, row in group):
            raise LedgerError(
                f"game seed={seed} arm={arm} does not agree on winner seat {winner}")

    game_count = len(games)
    seat_count = len(rows)
    target_games = sum(segment.target_games for segment in segments)
    target_seats = sum(segment.target_seats for segment in segments)
    played_seeds = sorted(seed for seed, _arm in games)
    return {
        "schema": "continuous_gene_screen_status/v1",
        "complete_games": game_count,
        "complete_seats": seat_count,
        "wins": game_count,
        "records": records,
        "header_records": records - seat_count,
        "seat_records": seat_count,
        "target_games": target_games,
        "target_seats": target_seats,
        "partial": seat_count < target_seats,
        "reserved_seed_windows": [
            {
                "seed_first": segment.seed_first,
                "seed_last": segment.seed_last,
                "target_games": segment.target_games,
                "target_seats": segment.target_seats,
                "players": segment.players,
                **({"table_mix": segment.table_mix} if segment.table_mix else {}),
            }
            for segment in segments
        ],
        "played_seed_window": ([played_seeds[0], played_seeds[-1]] if played_seeds else None),
    }


def validate_analysis(summary: dict[str, Any], path: Path) -> None:
    """Require the frozen analyzer output to state the same completed batch."""
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except OSError as error:
        raise LedgerError(f"cannot open analysis {path}: {error}") from error
    except json.JSONDecodeError as error:
        raise LedgerError(f"analysis {path}: invalid JSON: {error.msg}") from error
    if not isinstance(data, dict) or data.get("kind") != "gene_screen_analysis":
        raise LedgerError(f"analysis {path}: not a gene_screen analysis")
    batch = data.get("batch")
    if not isinstance(batch, dict):
        raise LedgerError(f"analysis {path}: missing batch object")
    checks = {
        "games": summary["complete_games"],
        "seats": summary["complete_seats"],
        "batch.complete_games": summary["complete_games"],
        "batch.complete_seats": summary["complete_seats"],
        "batch.target_games": summary["target_games"],
        "batch.target_seats": summary["target_seats"],
    }
    actual = {
        "games": data.get("games"),
        "seats": data.get("seats"),
        "batch.complete_games": batch.get("complete_games"),
        "batch.complete_seats": batch.get("complete_seats"),
        "batch.target_games": batch.get("target_games"),
        "batch.target_seats": batch.get("target_seats"),
    }
    for field, expected in checks.items():
        if actual[field] != expected:
            raise LedgerError(
                f"analysis {path}: {field}={actual[field]!r}, expected {expected!r} "
                "from the validated JSONL")


def render(summary: dict[str, Any]) -> str:
    windows = ", ".join(
        f"{window['seed_first']}..{window['seed_last']}"
        for window in summary["reserved_seed_windows"])
    state = "partial" if summary["partial"] else "complete"
    return "\n".join((
        "continuous gene-screen status",
        f"  complete: {summary['complete_games']:,} games / {summary['complete_seats']:,} seats "
        f"({summary['wins']:,} wins)",
        f"  target:   {summary['target_games']:,} games / {summary['target_seats']:,} seats ({state})",
        f"  records:  {summary['records']:,} = {summary['header_records']:,} header records + "
        f"{summary['seat_records']:,} seat records (never a game count)",
        f"  reserved seeds: {windows}",
    ))


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("rows", type=Path, help="continuous rows-continuous.jsonl")
    parser.add_argument("--analysis", type=Path,
                        help="frozen gene_screen --analyze --json output to cross-check")
    parser.add_argument("--json", action="store_true", help="write the validated status JSON")
    args = parser.parse_args(argv)
    try:
        status = summarize(args.rows)
        if args.analysis is not None:
            validate_analysis(status, args.analysis)
    except LedgerError as error:
        print(f"continuous gene-screen status: {error}", file=sys.stderr)
        return 2
    print(json.dumps(status, indent=2, sort_keys=True) if args.json else render(status))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

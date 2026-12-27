"""Stable filesystem ownership for the Civ VI inbound-order database."""

from __future__ import annotations

from contextlib import closing
import os
from pathlib import Path


def orders_db_path(run_dir: Path, configured: str | None = None) -> Path:
    """Return the one SQLite path shared by a run's game and its brain.

    An attached SQLite database remains bound to its original inode.  A global
    path lets a later run unlink and recreate that file while a live game still
    reads the old one, so new order batches become invisible.  Keeping the
    default inside the run directory gives every live game an immutable path.
    """
    return Path(configured).expanduser() if configured else Path(run_dir) / "orders.sqlite"


def mod_path(path: Path | str, *, windows: bool | None = None) -> str:
    """A path as the mod will put it into SQL (`OrdersDb`, its ATTACH target).

    ⚠ The mod's `sqlSafe` (CivvisControlAgent.lua) strips every apostrophe and
    every backslash, so a Windows path would reach ATTACH as
    `C:Usersnamecivvis-civ6-runs...` and the mod would open some other file.
    Windows and SQLite both accept forward slashes (including paths with spaces
    such as `C:/Temp/civvis runs/orders.sqlite`, quoted inside `ATTACH DATABASE
    '...' AS civvis`), so on Windows every backslash becomes a forward slash;
    elsewhere it is `str(path)`, as it always was. A path holding an apostrophe
    cannot be attached on any system (`civ6_hotseat.orders_db_path_error`, `doctor`).
    """
    on_win = (os.name == "nt") if windows is None else windows
    raw = str(path)
    return raw.replace("\\", "/") if on_win else raw


def reset_orders_db(path: Path) -> None:
    """Remove a run-local database before its game has attached it.

    Callers must stop the game first.  SQLite's sidecars belong to the same
    database generation and cannot safely survive into a new game.
    """
    import time

    for suffix in ("", "-wal", "-shm"):
        target = Path(f"{path}{suffix}")
        for attempt in range(5):
            try:
                target.unlink()
                break
            except FileNotFoundError:
                break
            except PermissionError:
                if attempt == 4:
                    raise
                time.sleep(0.05 * (attempt + 1))

#: Sequence and frame for the out-of-band retire row.  The frame is far above
#: any replan frame the decider writes, so the row can never be mistaken for
#: part of a real batch by `fetchOrders`, which filters on an exact frame.
RETIRE_SEQ = 99_000
RETIRE_FRAME = 990


def request_retire(path: Path, run_tag: str, turn: int, reason: str = "operator",
                   *, restart: bool = False) -> bool:
    """Ask the running game to Retire, so the attempt is filed as a real loss.

    Killing the harness leaves the game unfinished — no `TeamVictory`, no
    defeat, nothing for `tools/civ6_ladder.py` to record — so a game we
    genuinely lost is indistinguishable from one that crashed.  The mod polls
    the orders channel for a `retire` row and answers it with the shipped
    `UI.RequestAction(ActionTypes.ACTION_RETIRE)`.

    Matched on the run alone, deliberately: the mod's ordinary fetch only sees
    the turn and frame it is currently reading, and a retire is asked for at a
    moment nobody scheduled.  `turn` and the frame are recorded for the ledger
    rather than for routing, and the sentinel frame keeps the row out of any
    real batch.

    ``restart`` (the page's New game) puts ``x = 1`` on the row: the mod then
    parks the game for a restart in place instead of retiring it, and the next
    run restarts it (`civ6_control.restart_handoff`).  A mod without that path
    reads any retire row as a retire, so the request degrades to the old one.

    Returns whether the row was written.  A missing or unwritable database is
    not fatal: the caller still stops the game, it is simply filed the old way.
    """
    try:
        import sqlite3

        uri = Path(path).absolute().as_uri() + "?mode=rw"
        with closing(sqlite3.connect(uri, uri=True, timeout=5.0)) as connection, connection as db:
            db.execute("PRAGMA synchronous=NORMAL")
            db.execute(
                "INSERT OR REPLACE INTO orders"
                " (run, turn, seq, kind, subject, verb, x, y, frame)"
                " VALUES (?, ?, ?, 'retire', NULL, ?, ?, NULL, ?)",
                (run_tag, int(turn), RETIRE_SEQ, str(reason),
                 1 if restart else None, RETIRE_FRAME),
            )
        return True
    except Exception:
        return False


#: Sequence and frame for the restart row a NEXT run writes into the parked
#: run's channel, beside the retire row's.
RESTART_SEQ = 99_003
RESTART_FRAME = 993


def request_restart(path: Path, run_tag: str, mode: int) -> bool:
    """Ask the game run `run_tag` parked to start a fresh one in place.

    Written by the next run into the PARKED run's orders database, which that
    game still has attached; `mode` goes in `x` (see
    `civ6_control.restart_handoff.MODES`).  Returns whether the row was written.
    """
    try:
        import sqlite3

        uri = Path(path).absolute().as_uri() + "?mode=rw"
        with closing(sqlite3.connect(uri, uri=True, timeout=5.0)) as connection, connection as db:
            db.execute("PRAGMA synchronous=NORMAL")
            db.execute(
                "INSERT OR REPLACE INTO orders"
                " (run, turn, seq, kind, subject, verb, x, y, frame)"
                " VALUES (?, 0, ?, 'restart', NULL, 'operator', ?, NULL, ?)",
                (run_tag, RESTART_SEQ, int(mode), RESTART_FRAME),
            )
        return True
    except Exception:
        return False


#: Sequence and frame for the out-of-band pause row, beside the retire row's.
#: `write_turn` replaces only the (run, turn, frame) it is answering, so a row
#: on this sentinel frame survives every batch the decider writes around it.
PAUSE_SEQ = 99_001
PAUSE_FRAME = 991


#: Sequence and frame for the out-of-band watch-pace row, beside the pause's.
PACE_SEQ = 99_002
PACE_FRAME = 992


def set_operator_pace(path: Path, run_tag: str, ms: int) -> bool:
    """Hold each turn of the live game to the page's Watch pace.

    One `pace` row per run, its budget in milliseconds in `x`; the control mod
    holds each turn's opening until the previous opening is that long ago.
    ``0`` (Lightning) deletes the row: no wait at all, the lane's own speed.
    See `civ6_control.live_pause.requested_pace_ms` for where it comes from.

    Returns whether the database now says what was asked, exactly as
    `set_operator_pause` does.
    """
    try:
        import sqlite3

        uri = Path(path).absolute().as_uri() + "?mode=rw"
        with closing(sqlite3.connect(uri, uri=True, timeout=2.0)) as connection, connection as db:
            db.execute("PRAGMA synchronous=NORMAL")
            db.execute("DELETE FROM orders WHERE run = ? AND kind = 'pace'", (run_tag,))
            if int(ms) > 0:
                db.execute(
                    "INSERT OR REPLACE INTO orders"
                    " (run, turn, seq, kind, subject, verb, x, y, frame)"
                    " VALUES (?, 0, ?, 'pace', NULL, 'operator', ?, NULL, ?)",
                    (run_tag, PACE_SEQ, int(ms), PACE_FRAME),
                )
        return True
    except Exception:
        return False


#: Sequence and frame for the out-of-band mirror row, beside the pace's.
MIRROR_SEQ = 99_004
MIRROR_FRAME = 994


def set_mirror_turn(path: Path, run_tag: str, turn: int | None) -> bool:
    """Tell the game which turn the CIVVIS page has painted.

    One `mirror` row per run, the painted turn in `x`; the control mod does
    not end a played turn until that turn is on the page, so Civilization VI
    never runs more than one turn ahead of it.  ``None`` deletes the row: no
    page to wait for, and no wait.

    Returns whether the database now says what was asked, exactly as
    `set_operator_pause` does.
    """
    try:
        import sqlite3

        uri = Path(path).absolute().as_uri() + "?mode=rw"
        # Short: the caller is the loop that relays boards to the brain, and
        # a busy channel is simply asked again on its next pass.
        with closing(sqlite3.connect(uri, uri=True, timeout=0.5)) as connection, connection as db:
            db.execute("PRAGMA synchronous=NORMAL")
            if turn is None:
                db.execute("DELETE FROM orders WHERE run = ? AND kind = 'mirror'",
                           (run_tag,))
            else:
                db.execute(
                    "INSERT OR REPLACE INTO orders"
                    " (run, turn, seq, kind, subject, verb, x, y, frame)"
                    " VALUES (?, 0, ?, 'mirror', NULL, 'follow', ?, NULL, ?)",
                    (run_tag, MIRROR_SEQ, int(turn), MIRROR_FRAME),
                )
        return True
    except Exception:
        return False


def set_operator_pause(path: Path, run_tag: str, turn: int | None, paused: bool) -> bool:
    """Hold (or release) the live game at the opening of our next turn.

    The control mod polls the orders channel for a `pause` row on this run and,
    while one exists, stops playing the seat once the turn's board has gone
    out — Civilization VI then simply waits on our turn.  Resuming deletes
    every pause row for the run, whatever turn it was written on.  See
    `civ6_control.live_pause` for where the request comes from.

    Returns whether the database now says what was asked.  A database the brain
    has not created yet is not an error: the caller retries on its next poll.
    """
    try:
        import sqlite3

        # `mode=rw`: never create the file. An empty database made here would
        # be the one the game attaches, ahead of the brain's schema.
        uri = Path(path).absolute().as_uri() + "?mode=rw"
        with closing(sqlite3.connect(uri, uri=True, timeout=2.0)) as connection, connection as db:
            db.execute("PRAGMA synchronous=NORMAL")
            if paused:
                db.execute(
                    "INSERT OR REPLACE INTO orders"
                    " (run, turn, seq, kind, subject, verb, x, y, frame)"
                    " VALUES (?, ?, ?, 'pause', NULL, 'operator', NULL, NULL, ?)",
                    (run_tag, int(turn) if isinstance(turn, int) else 0,
                     PAUSE_SEQ, PAUSE_FRAME),
                )
            else:
                db.execute("DELETE FROM orders WHERE run = ? AND kind = 'pause'",
                           (run_tag,))
        return True
    except Exception:
        return False

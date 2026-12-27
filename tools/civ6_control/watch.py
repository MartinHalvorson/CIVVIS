#!/usr/bin/env python3
"""Read what the controller is doing out of the game's own log, as it runs.

Both mod contexts write one JSON object per event to ``Logs/Automation.log``,
prefixed ``CIVVISJSON``. That file is the only channel out of the game on this
build -- there is no ``Lua.log`` here, so ``print`` from a mod goes nowhere --
and it is append-only while the game runs, so tailing it gives a live view
without touching the game.

The tail has to survive two things the game does to that file: it truncates it
on restart, and it writes without flushing on a schedule this side controls.
So the reader tracks its offset, notices when the file shrinks, and re-reads
from the start rather than silently reporting nothing for the rest of a run.
"""

from __future__ import annotations

import codecs
from collections import Counter
from datetime import datetime, timezone
import hashlib
import json
import os
import re
import stat
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import civ6_env as env  # noqa: E402

PREFIX = "CIVVISJSON "

#: ★ WHEN A RECORD REACHED THE RELAY. `EventLogBridge` writes this beside every
#: record it copies, in the `utc` layout `civ6_play.record` uses. `Automation.log`
#: has no clock finer than the mod's whole-second `t`, so a hotseat run said how
#: long a seat took but never which part of it was the hand-over, the export, the
#: relay or the worker (`tools/hotseat_wait.py` reads it). Its own key, not `utc`:
#: an `--attach-running` relay copies into a journal `civ6_play.record` wrote,
#: whose lines carry `utc`, and its record matching stays exactly as it was.
RELAY_STAMP = "relay_utc"

#: Seconds between `relay_for`'s pumps. The ladder relays at 50 ms (20 ms in its
#: `poll-20ms` arm, `civ6_play.py`'s `read_s`); a caller's half-second upkeep
#: pass costs every board up to a whole pass (hotseat-20261128T031456Z: 47 mid-turn
#: frames answered a median 523 ms apart, 45 of them one 0.5 s pass apart).
RELAY_READ_S = 0.02


def _encoded_event(event: dict) -> str:
    """Return the canonical on-disk representation for one controller event."""
    return json.dumps(event, sort_keys=True, separators=(",", ":"))


def _identity(event: dict) -> bytes:
    """Count copies by a fixed-size digest without retaining entire boards."""
    if RELAY_STAMP in event:
        event = {key: value for key, value in event.items() if key != RELAY_STAMP}
    return hashlib.sha256(_encoded_event(event).encode("ascii")).digest()


def _saved_copies(path: Path, tag: str, reopened_from: int | None = None) -> Counter[bytes]:
    """A restarted relay meets its predecessor's stamped copies in the log.

    `reopened_from` leaves out the `loaded` records and every record of that
    turn and later ones: a save reload undid them, so the log's own copies are
    news even when they are the same bytes (`EventLogBridge`).
    """
    copies: Counter[bytes] = Counter()
    with path.open(encoding="utf-8", errors="replace") as events:
        for line in events:
            try:
                event = json.loads(line)
            except json.JSONDecodeError:
                continue
            if isinstance(event, dict) and event.get("run") == tag:
                if reopened_from is not None:
                    turn = event.get("turn")
                    if event.get("kind") == "loaded" or (
                            isinstance(turn, (int, float)) and turn >= reopened_from):
                        continue
                copies[_identity(event)] += 1
    return copies


def receipt_stamp(now: datetime | None = None) -> str:
    """`now` (UTC) to the millisecond, as `civ6_play.record` stamps `utc`."""
    now = now or datetime.now(timezone.utc)
    return now.strftime("%Y-%m-%dT%H:%M:%S.%f")[:-3] + "Z"


#: A run tag the mod writes into its records character for character.
_VERBATIM_TAG = re.compile(r"[A-Za-z0-9_.-]+")
_RUN_FIELD_RE = re.compile(r'"run"\s*:\s*"([^"\\]+)"')


def splice_relay_stamp(raw_json: str, stamp: str) -> str | None:
    """Insert `"relay_utc":"<stamp>"` before the final `}` of a JSON object
    without decoding and re-encoding 100 KB board payloads. Returns None if
    `raw_json` is not a plain JSON object or already carries `RELAY_STAMP`."""
    trimmed = raw_json.rstrip()
    if not (trimmed.startswith("{") and trimmed.endswith("}")):
        return None
    if f'"{RELAY_STAMP}"' in trimmed:
        return None
    body = trimmed[:-1].rstrip()
    if body == "{":
        return f'{{"{RELAY_STAMP}":"{stamp}"}}'
    return f'{body},"{RELAY_STAMP}":"{stamp}"}}'


def run_needle(tag: str | None) -> str | None:
    """Text every record of run `tag` holds, or None when no such text is sure.

    Every CIVVISJSON writer in the mod puts the tag in a JSON string: the agent's
    and setup's encoders escape only backslash, quote and control characters,
    and the heartbeat and map view format it in with `%s`. A tag of letters,
    digits, `_`, `.` and `-` therefore always appears as `"tag"`, quotes and all,
    so a seat's tag does not match its game's (`hotseat-X` against
    `hotseat-X-p2`)."""
    if not tag or not _VERBATIM_TAG.fullmatch(tag):
        return None
    return f'"{tag}"'


class LogFollower:
    """Where the game writes one of its logs, asked again until it is heard.

    A Hot Seat run opens its logs before the game starts, in the folder the last
    start used. On Windows that was the wrong one (2026-12-16, the download of
    2026-12-14): the game wrote in another folder, and a run that never looked
    again was still waiting nine minutes later, with the game on turn 2."""

    EVERY_S = 2.0

    def __init__(self, path: Path, *, clock=time.monotonic):
        self.path, self.clock = Path(path), clock
        self.next_at = clock() + self.EVERY_S

    def moved(self) -> Path | None:
        """The log's new place, once, when it is no longer the last one given."""
        now = self.clock()
        if now < self.next_at:
            return None
        self.next_at = now + self.EVERY_S
        found = env.logs_dir() / self.path.name
        if found == self.path:
            return None
        self.path = found
        return found


# Automation.log can contain several completed games when we attach. Keep
# one block and the incomplete line, even when catching up in one pump.
_READ_BYTES = 512 * 1024


class _LogReader:
    """Read through the size observed at the start of a pump, once."""

    def __init__(self, path: Path | None):
        self.path = path or (env.logs_dir() / "Automation.log")
        self.offset = 0
        self.partial = ""
        self._decoder = codecs.getincrementaldecoder("utf-8")("replace")
        self.delivered: str | None = None
        self._draining = False

    # A reader with an outer retry loop can recover from refused calls even
    # before the first game. A missing log is normal until that game starts.
    retry_errors = False

    def _blocks(self, *, quiet_open=False, require_log=False):
        # One stat per pump even on Windows, where each stat opens the file.
        try:
            status = self.path.stat()
        except OSError as error:
            if self._draining or require_log or (self.retry_errors and not isinstance(error, FileNotFoundError)):
                raise
            return
        if not stat.S_ISREG(status.st_mode):
            if self.retry_errors or require_log:
                raise OSError(f"Expected a regular log file at {self.path}")
            return
        end = status.st_size
        if end < self.offset:  # The game restarted and truncated the log.
            self.offset = 0
            self.partial = ""
            self._decoder.reset()
            self.delivered = None
        while self.offset < end:
            try:
                with self.path.open("rb") as handle:
                    handle.seek(self.offset)
                    raw = handle.read(min(_READ_BYTES, end - self.offset))
            except OSError:
                if quiet_open and not (self._draining or self.retry_errors or require_log):
                    return
                raise
            if not raw:
                if self._draining or require_log:
                    raise OSError("Automation.log shortened during a relay")
                return
            # A refused read, including another refusal on retry, must not
            # let SoloRelay seat a game halfway through the backlog.
            last = self.offset + len(raw) == end
            if not last:
                self._draining = True
            yield raw, last
        self._draining = False

    def _lines(self, raw: bytes, last: bool) -> tuple[list[str], str]:
        self.offset += len(raw)
        text = self.partial + self._decoder.decode(raw, final=False)
        lines = text.split("\n")
        self.partial = lines.pop()
        if self.delivered is not None and lines:
            held, self.delivered = self.delivered, None
            if lines[0].rstrip("\r") == held:
                del lines[0]  # already relayed before its newline
        # Only the end of the log may release an unterminated record.
        return lines, self.partial.rstrip("\r") if last else ""


class LogTail(_LogReader):
    """Yields decoded CIVVISJSON events from Automation.log as they appear.

    `needle`: lines without it are not decoded (see `EventLogBridge`)."""

    def __init__(self, path: Path | None = None, *, needle: str | None = None):
        super().__init__(path)
        self.needle = needle
        # ★ A RESTART IN PLACE SHARES THE LOG. Civilization VI keeps writing
        # the same Automation.log when a game is restarted inside it
        # (`civ6_control.restart_handoff`), so the run before this one is in
        # it too. Set, records that name another run are dropped.
        self.run: str | None = None

    def skip_to_end(self) -> None:
        """Start from what is written next, not from what is already there."""
        try:
            self.offset = self.path.stat().st_size
        except OSError:
            self.offset = 0
        self.partial = ""
        self._decoder.reset()
        self.delivered = None

    @staticmethod
    def _decode(line: str) -> dict | None:
        index = line.find(PREFIX)
        if index < 0:
            return None
        try:
            event = json.loads(line[index + len(PREFIX):])
        except json.JSONDecodeError:
            return None
        return event if isinstance(event, dict) else None

    def poll(self) -> list[dict]:
        return [event for batch in self.batches() for event in batch]

    def batches(self):
        for raw, last in self._blocks():
            yield self._events(raw, last)

    def _events(self, raw: bytes, last: bool) -> list[dict]:
        lines, partial_clean = self._lines(raw, last)
        events = []
        for raw_line in lines:
            line = raw_line.rstrip("\r")
            event = self._read(line)
            if event is not None and self._ours(event):
                events.append(event)
        # ★ A COMPLETE RECORD LEFT WITHOUT ITS NEWLINE IS RELAYED NOW.
        # Some records sit in the file unterminated until something else is
        # logged (the AutoClose context's lines, up to 1.4 s measured
        # 2026-10-04). A JSON object cannot parse until its final brace is
        # written, so a prefixed tail that parses whole IS the complete record:
        # relay it now and drop it when its newline arrives. A half-written tail
        # still fails to parse and waits, exactly as before.
        #
        # ⚠ This does NOT release the agent's last record. The game holds that
        # record in memory and writes it -- newline and all -- only when the
        # next record is logged (in-file, G72: `export_timing` lands with the
        # record after it 73% of the time), so it never reaches this file as a
        # partial. What releases a board is the agent logging a record right
        # behind it: see `CivvisExportClock.report` in CivvisControlAgent.lua.
        if partial_clean and partial_clean != self.delivered \
                and partial_clean.rstrip().endswith("}"):
            event = self._read(partial_clean)
            if event is not None:
                if self._ours(event):
                    events.append(event)
                self.delivered = partial_clean
        return events

    def _read(self, line: str) -> dict | None:
        if self.needle is not None and self.needle not in line:
            return None
        return self._decode(line)

    def _ours(self, event: dict) -> bool:
        return self.run is None or event.get("run") in (None, self.run)


class EventLogBridge:
    """Copy one live run's Automation.log events into its ``events.jsonl``.

    The game cannot write into a run directory directly.  ``civ6_play.py``
    normally performs this relay while it owns the game, but an operator can
    also start a verified lobby by hand.  In that case CIVVIS's brain would
    otherwise wait forever for a state file despite the game exporting it.

    Starting a bridge after a game has already begun is deliberate: it tails
    the complete Automation log once, filters by the run tag, and replays every
    missing event.  Existing output is treated as a multiset rather than a
    simple set so two identical, meaningful events are never collapsed.

    ⚠ A SAVE LOADED FOR THE SECOND TIME WRITES THE SAME BYTES. The journal
    outlives the game's process and the log does not, so after a crash and a
    reload the new log's `loaded` record and opening board can equal copies the
    old process left in the journal. They were dropped as already relayed: the
    brain never saw the reload, took the turn (or its mid-turn frames) for
    answered, and the game waited for orders until its own timeout (one Windows
    Single Player game, turns 126 and 155, 2026-12-26). A caller that knows the
    game was reloaded gives the turn the save opens on as `reopened_from`.
    """

    def __init__(self, run_dir: Path, *, tag: str | None = None,
                 log_path: Path | None = None, clock=None,
                 reopened_from: int | None = None):
        self.run_dir = Path(run_dir)
        self.tag = tag or self.run_dir.name
        self.events_path = self.run_dir / "events.jsonl"
        # ★ EACH BRIDGE DECODES ONLY ITS OWN RUN'S LINES. A hotseat game relays
        # one Automation.log through six bridges (the game's and five seats'),
        # and each decoded every record in it -- boards of 76 KB on average --
        # to keep the sixth it wanted. Six bridges spent 5.7 s of CPU on 20 MB
        # of a five-seat log, about 90 s over a 300 MB, 200-turn game (Snapdragon
        # X, native Python, 2026-12-05). A line without the quoted tag cannot be
        # this run's record (`run_needle`) and is passed over undecoded; a tag
        # that might be escaped gets no needle, and every line is decoded.
        self.tail = LogTail(log_path, needle=run_needle(self.tag))
        #: Wall clock for `RELAY_STAMP` (UTC `datetime`); tests pass their own.
        self.clock = clock or (lambda: datetime.now(timezone.utc))
        self.run_dir.mkdir(parents=True, exist_ok=True)
        self.events_path.touch(exist_ok=True)
        self._already_written = _saved_copies(self.events_path, self.tag, reopened_from)

    def pump(self) -> int:
        """Append newly seen events, with one receipt stamp per pump."""
        stamp = None
        copied = 0
        for batch in self.tail.batches():
            lines: list[str] = []
            for event in batch:
                if event.get("run") != self.tag:
                    continue
                # Avoid a second encoding once we have met every old record.
                if self._already_written:
                    identity = _identity(event)
                    if self._already_written[identity]:
                        self._already_written[identity] -= 1
                        if not self._already_written[identity]:
                            del self._already_written[identity]
                        continue
                if stamp is None:
                    stamp = receipt_stamp(self.clock())
                lines.append(_encoded_event({**event, RELAY_STAMP: stamp}))
            if lines:
                with self.events_path.open("a", encoding="utf-8", newline="\n", buffering=1) as output:
                    output.write("\n".join(lines) + "\n")
                copied += len(lines)
        return copied

    def follow(self, timeout_s: float, *, poll_s: float = 0.5,
               on_write=None) -> int:
        """Relay events for ``timeout_s`` seconds and return the copied count."""
        deadline = time.monotonic() + timeout_s
        copied = 0
        while time.monotonic() < deadline:
            wrote = self.pump()
            copied += wrote
            if wrote and on_write is not None:
                on_write(wrote)
            time.sleep(poll_s)
        return copied


class HotseatLogDemux(_LogReader):
    """Single-tail demultiplexer for a Hot Seat run's Automation.log.

    Replaces N independent `EventLogBridge`s (each stat'ing, opening, seeking,
    reading, decoding, and sort-key re-encoding the same 70-150 KB log chunk)
    with ONE `stat()`, ONE read, O(1) `"run"` routing, O(1) `relay_utc` splice,
    and optional immediate per-tag wake + in-memory event dispatch.
    """

    def __init__(self, targets: dict[str, Path], *, log_path: Path | None = None,
                 clock=None, on_wake=None, on_event=None, on_move=None):
        super().__init__(log_path)
        #: Until the first record of this run; a caller's own path stays put.
        self.follower = LogFollower(self.path) if log_path is None else None
        self.on_move = on_move
        self.clock = clock or (lambda: datetime.now(timezone.utc))
        self.on_wake = on_wake
        self.on_event = on_event
        #: When set (e.g. during the human player's turn), `relay_for` can calm
        #: its sleep cadence up to this interval, dropping right back to `read_s`
        #: the instant the human ends their turn.
        self.idle_read_s: float | None = None
        self.targets: dict[str, Path] = {}
        self._handles: dict[str, object] = {}
        #: Read and not yet written, and who is told once it is (`_deliver`).
        self._unsent: dict[str, bytes] = {}
        self._wakes: set[str] = set()
        self._news: list[tuple[str, dict]] = []
        self._already_written: dict[str, Counter[bytes]] = {}
        self._unmatched: dict[str, int] = {}
        for tag, run_dir in targets.items():
            self.add_target(tag, run_dir)

    def add_target(self, tag: str, run_dir: Path) -> None:
        run_dir = Path(run_dir)
        run_dir.mkdir(parents=True, exist_ok=True)
        events_path = run_dir / "events.jsonl"
        events_path.touch(exist_ok=True)
        self.targets[tag] = events_path
        try:
            self._already_written[tag] = _saved_copies(events_path, tag)
        except OSError:
            self._already_written[tag] = Counter()
        self._unmatched[tag] = sum(self._already_written[tag].values())

    def close(self) -> None:
        for handle in list(self._handles.values()):
            try:
                handle.close()
            except OSError:
                pass
        self._handles.clear()

    def _writer(self, tag: str):
        handle = self._handles.get(tag)
        if handle is None or getattr(handle, "closed", False):
            # Unbuffered: a refused write leaves no doubt about what is in the file.
            handle = self.targets[tag].open("ab", buffering=0)
            self._handles[tag] = handle
        return handle

    def _extract_raw(self, line: str) -> tuple[str | None, str | None, dict | None]:
        index = line.find(PREFIX)
        if index < 0:
            return None, None, None
        raw = line[index + len(PREFIX):].strip()
        if not raw.startswith("{") or not raw.endswith("}"):
            return None, None, None
        match = _RUN_FIELD_RE.search(raw)
        if match is not None:
            tag = match.group(1)
            if tag not in self.targets:
                return None, None, None
            return tag, raw, None
        try:
            event = json.loads(raw)
        except json.JSONDecodeError:
            return None, None, None
        if not isinstance(event, dict):
            return None, None, None
        tag = event.get("run")
        if not isinstance(tag, str) or tag not in self.targets:
            return None, None, None
        return tag, raw, event

    def _follow(self) -> None:
        """Read the log from its start where the game writes it now. What an
        earlier game left in it names another run, and `_extract_raw` drops it."""
        before, moved = self.path, self.follower.moved()
        if moved is None:
            return
        self.path, self.offset, self.partial, self.delivered = moved, 0, "", None
        self._decoder.reset()
        if self.on_move is not None:
            self.on_move(before, moved)

    def pump(self, *, require_log: bool = False) -> int:
        """A companion with a running game can retry a refused or missing log.

        Copy what the game wrote since the last pump. Windows can refuse any
        call while memory is short (WinError 1450, 2026-12-25), so a pump that
        raises loses nothing: the next one first writes what this one could not,
        or reads again what this one had not finished reading."""
        self._deliver(last=False)
        if self.follower is not None:
            self._follow()
        total = 0
        stamp = None
        for raw, last in self._blocks(quiet_open=True, require_log=require_log):
            before = self.offset, self.partial, self.delivered, self._decoder.getstate()
            try:
                copied, stamp = self._read(raw, last, stamp)
            except BaseException:
                self.offset, self.partial, self.delivered = before[:3]
                self._decoder.setstate(before[3])
                raise
            self._deliver(last=last)
            total += copied
        if self._wakes:
            self._deliver(last=True)
        return total

    def _deliver(self, *, last: bool) -> None:
        """Write each block before its callbacks. Wake once after the whole pump."""
        for tag in list(self._unsent):
            writer = self._writer(tag)
            while self._unsent[tag]:
                written = writer.write(self._unsent[tag])
                if not written:
                    raise OSError("event journal write made no progress")
                self._unsent[tag] = self._unsent[tag][written:]
            del self._unsent[tag]
        if last:
            wakes, self._wakes = self._wakes, set()
            for tag in wakes:
                try:
                    self.on_wake(tag)
                except Exception:
                    pass
        news, self._news = self._news, []
        for tag, event in news:
            try:
                self.on_event(tag, event)
            except Exception:
                pass

    def _read(self, block: bytes, last: bool, stamp: str | None) -> tuple[int, str | None]:
        lines, partial_clean = self._lines(block, last)
        if partial_clean and partial_clean != self.delivered \
                and partial_clean.rstrip().endswith("}"):
            # Verify the partial tail is complete JSON before relaying it early.
            idx = partial_clean.find(PREFIX)
            if idx >= 0:
                tail_raw = partial_clean[idx + len(PREFIX):].strip()
                try:
                    if isinstance(json.loads(tail_raw), dict):
                        lines.append(partial_clean)
                        self.delivered = partial_clean
                except json.JSONDecodeError:
                    pass
        if not lines:
            return 0, stamp
        matched: dict[str, Counter[bytes]] = {}
        remaining = self._unmatched.copy()
        per_tag: dict[str, list[str]] = {}
        wake_tags: set[str] = set()
        dispatched: list[tuple[str, dict]] = []
        for line in lines:
            tag, raw, decoded = self._extract_raw(line.rstrip("\r"))
            if tag is None or raw is None:
                continue
            self.follower = None  # heard: this is the game's log
            if remaining[tag]:
                if decoded is None:
                    try:
                        decoded = json.loads(raw)
                    except json.JSONDecodeError:
                        continue
                identity = _identity(decoded)
                seen = matched.setdefault(tag, Counter())
                if seen[identity] < self._already_written[tag][identity]:
                    seen[identity] += 1
                    remaining[tag] -= 1
                    continue
            if stamp is None:
                stamp = receipt_stamp(self.clock())
            if decoded is not None:
                out_line = _encoded_event({**decoded, RELAY_STAMP: stamp})
            else:
                out_line = splice_relay_stamp(raw, stamp)
                if out_line is None:
                    try:
                        decoded = json.loads(raw)
                    except json.JSONDecodeError:
                        continue
                    out_line = _encoded_event({**decoded, RELAY_STAMP: stamp})
            per_tag.setdefault(tag, []).append(out_line)
            if self.on_wake is not None and (
                '"kind":"state"' in raw or '"kind": "state"' in raw
                or '"kind":"loaded"' in raw or '"kind": "loaded"' in raw
                or '"kind":"seat"' in raw or '"kind": "seat"' in raw
            ):
                wake_tags.add(tag)
            if self.on_event is not None and '"kind":"state"' not in raw \
                    and '"kind": "state"' not in raw and '"kind":"tiles"' not in raw \
                    and '"kind": "tiles"' not in raw:
                if decoded is None:
                    try:
                        decoded = json.loads(raw)
                    except json.JSONDecodeError:
                        decoded = None
                if isinstance(decoded, dict):
                    decoded_stamped = dict(decoded)
                    decoded_stamped[RELAY_STAMP] = stamp
                    dispatched.append((tag, decoded_stamped))
        # Do not consume copies until the whole block has encoded. A retry
        # after an allocation failure must still recognize those old boards.
        unsent = {tag: ("\n".join(out_lines) + "\n").encode("utf-8", "replace")
                  for tag, out_lines in per_tag.items()}
        result = sum(map(len, per_tag.values())), stamp
        wakes = self._wakes | wake_tags
        for tag, copies in matched.items():
            existing = self._already_written[tag]
            for identity, count in copies.items():
                if existing[identity] == count:
                    del existing[identity]
                else:
                    existing[identity] -= count
        self._unmatched = remaining
        self._unsent, self._wakes, self._news = unsent, wakes, dispatched
        return result


def relay_for(bridges, seconds: float, read_s: float = RELAY_READ_S, *,
              clock=time.monotonic, sleep=time.sleep) -> int:
    """Spend ``seconds`` relaying: pump every bridge every ``read_s``.

    For a caller whose loop does slow upkeep once a pass and used to sleep the
    rest of it: put this where the sleep was, and a board the mod writes reaches
    its worker within ``read_s`` instead of at the next pass. The upkeep keeps
    its cadence (this returns after ``seconds``, as the sleep did); only how
    soon a record is copied changes, never what is copied. Returns how many
    records were copied. A non-positive ``read_s`` sleeps once and pumps once.
    """
    step = read_s if read_s is not None and read_s > 0 else seconds
    until = clock() + seconds
    copied = 0
    while True:
        left = until - clock()
        if left <= 0:
            return copied
        effective = step
        if bridges:
            idle_caps = [getattr(b, "idle_read_s", None) for b in bridges]
            if all(isinstance(cap, (int, float)) and cap > 0 for cap in idle_caps):
                effective = max(step, min(idle_caps))
        sleep(min(effective, left))
        for bridge in bridges:
            copied += bridge.pump()


def turns_left_seconds(first_turn: int | None, first_turn_at: float,
                       last_turn: int | None, last_turn_at: float,
                       finish_turn: int | None) -> float | None:
    """How long the rest of the game should take at the rate observed so far.

    ``None`` when there is nothing to project from: no turns seen, only one
    turn seen, no finish line asked for, or a run already past it. A caller that
    cannot project must keep its original deadline rather than invent one.
    """
    if finish_turn is None or first_turn is None or last_turn is None:
        return None
    turns_done = last_turn - first_turn
    elapsed = last_turn_at - first_turn_at
    if turns_done <= 0 or elapsed <= 0:
        return None
    remaining = finish_turn - last_turn
    if remaining <= 0:
        return 0.0
    return remaining * (elapsed / turns_done)


class GameLiveness:
    """Whether the game still runs, without a `ps` on every relay pass.

    ★ THE RELAY READ NOTHING WHILE `ps` RAN. `follow` asked `env.game_pids()`
    on every 0.25 s pass, and the tail is read only between passes. `ps`
    lists every process on the host; at load ~100 it occasionally took
    seconds (`[env] ps did not answer in 10s` once in each of G70 and G71),
    and a `sample` of the relay found its main thread blocked in child-process
    waits 40% of a 15 s window. Boards the brain was waiting for sat in the
    log meanwhile: ~2% of `state` lines reached the relay over 1 s late,
    30-40 s a game.

    The pids the last listing returned are checked by a syscall
    (`env.pid_alive`), and `ps` runs only when there is no listing, when every
    listed pid has gone (the exit is confirmed by a real listing, exactly as
    before), or every `relist_s` to pick up a new process.

    ⚠ NOT `os.kill(pid, 0)` ON WINDOWS. There signal 0 is CTRL_C_EVENT: it
    sent a console Ctrl-C to the game's process group, failed because the game
    has no console, read the game as gone, and re-listed every process on every
    pass. A listing costs 10 ms of CPU and `pid_alive` 0.08 ms (Snapdragon X,
    native Python, 2026-12-05); `env.pid_alive` is `os.kill(pid, 0)` itself
    everywhere else.
    """

    def __init__(self, relist_s: float = 10.0, clock=time.monotonic):
        self.relist_s = relist_s
        self.clock = clock
        self.known: list[int] = []
        self.listed_at: float | None = None

    @staticmethod
    def _running(pid: int) -> bool:
        return env.pid_alive(pid)

    def alive(self) -> bool:
        now = self.clock()
        fresh = self.listed_at is not None and now - self.listed_at < self.relist_s
        if fresh and any(self._running(pid) for pid in self.known):
            return True
        self.known = list(env.game_pids())
        self.listed_at = now
        return bool(self.known)


#: How `follow` names a rival turn that hung after the mod reported it. Starts
#: with "stalled" so every caller that already handles a stall handles this.
AI_PHASE_STALL_REASON = "stalled: the AI phase hung"

#: Seconds `follow` gives the turn to advance after a reported hang whose
#: rival our seat left a dead deal session with that turn
#: (`HungRivalSessions`). The mod has already watched the turn stand still
#: for 30 s by then; this only lets a record that was in flight arrive.
AI_STALL_DEAD_SESSION_S = 5.0


class HungRivalSessions:
    """Which rivals our seat left a dead deal session with this turn.

    ★★ A RIVAL TURN THAT HANGS AFTER A DEAD SESSION NEVER COMES BACK. Every
    `ai_phase_stall` in the 483 live runs of 2026-11-10 to 11-13 (64,083
    turns, 40 reports): 36 were real hangs, and all 36 named one active rival
    whose deal session with our seat had closed that same turn with the
    rival's reply still owed: `closed` / `counter_not_sent` (32) or
    `unanswered` (4). The game's own `DiplomacyManager.csv` shows why: the
    rival's next statement to us is `Adding to pending` and is never
    processed, and its turn waits on it. None of the 36 ever reached its next
    turn. The other four reports did, 0.7 to 29.9 s after the report, and
    none of them had such a session with an idle core (two were not idle:
    `core_busy` true; one was our own turn).

    So a stall that names such a rival is not waited out: `window` gives
    `follow` `AI_STALL_DEAD_SESSION_S` for it, and None (the caller's own
    window) for every other report.
    """

    def __init__(self) -> None:
        self.turn: int | None = None
        self.dead: dict[int, str] = {}

    @staticmethod
    def _int(value) -> int | None:
        return value if isinstance(value, int) and not isinstance(value, bool) else None

    def note(self, event: dict) -> None:
        """Record one relayed event; only `deal_session` rows matter."""
        if not isinstance(event, dict) or event.get("kind") != "deal_session":
            return
        turn, target = self._int(event.get("turn")), self._int(event.get("target"))
        if turn is None or target is None:
            return
        if turn != self.turn:
            self.turn, self.dead = turn, {}
        phase, why = event.get("phase"), event.get("why")
        # `rejected_working_deal` (`DealCounterRefuse`, opt-in) is the same
        # owed counter declined instead of dropped; if it hangs all the same,
        # it is this hang.
        if phase == "unanswered" or (phase == "closed" and why in (
                "counter_not_sent", "rejected_working_deal")):
            self.dead[target] = f"{phase}/{why}"

    def hung_after(self, stall: dict) -> str | None:
        """How the dead session with the stalled rival closed, or None when
        this stall report is not that hang."""
        if not isinstance(stall, dict) or stall.get("core_busy") is not False:
            return None
        active = stall.get("active_players")
        if (self._int(stall.get("turn")) is None or stall.get("turn") != self.turn
                or not isinstance(active, list) or len(active) != 1):
            return None
        rival = self._int(active[0])
        return None if rival is None else self.dead.get(rival)

    def window(self, stall: dict) -> float | None:
        """`follow`'s `ai_stall_window`: how long this report's turn gets to
        advance, or None for the caller's own window."""
        return AI_STALL_DEAD_SESSION_S if self.hung_after(stall) else None


#: The file a run's directory carries when its attempt was ended for an
#: autosave reload. `civ6_civvis_climb.py` (`WEDGE_HANDOFF_MARKER`) reads its
#: presence as "frozen"; the wedge watchdog writes the same file when it is
#: the one that ends the attempt. `test_civ6_watch.py` pins the two names.
STALL_HANDOFF_MARKER = "wedge-handoff.json"


def write_stall_handoff(run_dir: Path, tag: str, turn, reason: str) -> Path:
    """Say in the run's own directory that this attempt ended on a hung rival
    turn and its autosave is to be reloaded.

    The climb used to learn that only from its clock: a player that exits
    with its turn stale for 240 s is frozen, anything sooner finished. The
    harness now ends a reported hang after 5 to 60 silent seconds, so it
    writes what the watchdog writes. An existing marker is left alone: the
    watchdog got there first and its record is the earlier one.
    """
    marker = Path(run_dir) / STALL_HANDOFF_MARKER
    if marker.exists():
        return marker
    detail = {
        "tag": tag,
        "turn": turn if isinstance(turn, int) and not isinstance(turn, bool) else None,
        "reason": reason,
        "by": "civ6_play",
        "utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
    }
    scratch = marker.with_name(marker.name + ".tmp")
    scratch.write_text(json.dumps(detail, sort_keys=True) + "\n")
    os.replace(scratch, marker)
    return marker


def follow(tail: LogTail, timeout_s: float, on_event, poll_s: float = 2.0,
           stop_when=None, each_poll=None, stall_s: float | None = 600.0,
           frozen_s: float | None = None, pause_when=None,
           finish_turn: int | None = None,
           ceiling_s: float | None = None,
           read_s: float | None = None,
           ai_stall_s: float | None = None,
           ai_stall_window=None) -> str:
    """Pump events to ``on_event`` until ``stop_when`` says so or time runs out.

    Returns a short reason string. The game exiting is reported as its own
    reason rather than as a timeout: a crashed run and a slow run need
    different responses, and a timeout hides which happened.

    ``each_poll`` runs once per poll and is what keeps the game in the
    foreground. macOS throttles a background application to almost no frames,
    and this controller's turn loop runs off game-core events, which are tied
    to frames -- so a browser window taking focus stops the game dead. That
    looked exactly like a machine under load, and cost a run that sat on turn
    15 for ten minutes with nothing wrong in any log.

    ★★★ ``read_s`` SPLITS THE RELAY FROM THE UPKEEP. Each pass also asks
    ``ps`` whether the game lives (28 ms), ``ioreg`` whether the console is
    locked (13 ms) and ``each_poll`` to keep focus, so the 0.25 s pass ran
    every 0.32 s, and a board the mod wrote sat 0.16 s on average in
    ``Automation.log`` before it reached ``events.jsonl`` -- on every frame,
    three a turn late in a game, where the decider itself now answers in
    0.17 s (G61, civvis-20261004T140744Z, t170-215). With ``read_s`` below ``poll_s``
    the sleep between passes is spent relaying the tail every ``read_s``;
    the upkeep and both watchdogs keep their ``poll_s`` cadence. ``None``
    keeps the single-cadence loop exactly as it was.

    ``stall_s`` and ``frozen_s`` are two DIFFERENT deaths and both are needed:

    * ``stall_s``  -- nothing emitted at all. The game crashed, exited to menu,
      or the mod stopped running.
    * ``frozen_s`` -- events keep arriving but the TURN NUMBER stops moving.
      The game is wedged on a screen the controller cannot answer while the
      harness happily polls it forever.

    The second is now the common one, and until it existed nothing could see it.

    ``finish_turn`` is the turn this run is trying to reach, and it changes what
    ``timeout_s`` means. Those two watchdogs already catch every way a run DIES,
    so the wall clock only ever fires on a run that is alive and merely slow --
    and killing one of those is pure loss. It happened three times in the day to
    2026-08-11: runs cut at turns 209, 197 and 189 of 250 after two hours on a
    host at load 53, each writing a partial score into the ladder as though it
    were a result, which is worse than recording nothing.

    So when the budget runs out, ask whether the run can still REACH its finish
    line at the rate it has actually managed, and grant it that much more time if
    it fits under ``ceiling_s``. A game at turn 209 needing fifteen more minutes
    gets them; a game at turn 60 after two hours is never going to finish and is
    stopped exactly as before. The projection is re-made at every expiry, so a
    run that slows down until it no longer fits is dropped then -- no estimate
    has to be right the first time, only honest about the rate so far.

    ``ceiling_s`` is the hard bound on all of that and defaults to ``timeout_s``,
    which reproduces the old behaviour exactly: with no ceiling above the budget
    there is no room to extend into, so a caller that passes neither argument
    cannot be changed by this. Both are needed to buy a run any extra time.
    """
    # ``monotonic`` is backed by mach_absolute_time on macOS, so closed-lid
    # sleep does not spend the run budget.  A locked-but-awake session does
    # advance that clock; pause_when explicitly refunds those intervals while
    # continuing to relay game events to the decision worker.
    now = time.monotonic()
    deadline = now + timeout_s
    ceiling = now + (ceiling_s if ceiling_s is not None else timeout_s)
    liveness = GameLiveness()
    last_event = now
    # Silence is not the only way a run dies. A wedged popup can keep emitting
    # state from one turn forever, so track actual turn progress separately.
    last_turn, last_turn_at = None, now
    # The first turn SEEN, not turn 1: a resumed or reattached run starts
    # wherever it starts, and a rate measured from a turn that never happened
    # here would be nonsense.
    first_turn, first_turn_at = None, now
    last_poll = now
    was_paused = False
    # ★ A HUNG RIVAL TURN SAYS SO, AND THEN THE TURN NEVER MOVES. The control
    # mod reports `ai_phase_stall` after 30 s without a rival handoff
    # once our own turn has ended ("PLEASE WAIT", nothing
    # queued, no session open). `stall_s` waited its full 420 s on the silence
    # that follows and the caller's dialogue rescue (there is no screen to
    # dismiss) waited 420 s more: live 2026-11-12, four hangs cost 8, 16, 15
    # and 40 minutes of lane time (civvis-20261112T064834Z t150, T092252Z
    # t116, T100013Z t71, T112009Z t90/t89/t88 across two reloads).
    # `ai_stall_s` ends the watch that long after the mod's own report, so the
    # caller can go straight to the autosave.
    #
    # ★★ REQUIRE ACTUAL PROGRESS TO CLEAR THE REPORT. "Any later event clears
    # it" was the first rule, and the game's UI keeps talking through a hung
    # core: live civvis-20261115T071444Z-cont1 reported the hang of turn 175
    # at 07:36:31, then relayed `ai_phase_stall_flush` and two
    # `controller_wake` records (the HUD pulse, woken by a person using the
    # Mac) at 07:39:01-08. Each one cleared the report and restarted the
    # silence clock, and the attempt was still waiting six and a half minutes
    # after the hang when the lane was restarted by hand. In the 483 live runs of
    # 2026-11-10 to 11-13 the four reports that were not hangs saw their next
    # turn 0.7, 1.4, 5.7 and 29.9 s later; the 36 that were never saw it.
    # A sequential rival may now hand over to the next one on the SAME
    # game turn. Only the agent's resolution for this exact warning can
    # cancel the timer early. Keep its identity after resolution so replaying
    # the warning does not arm it again. Legacy logs have no resolution.
    # `ai_stall_window(event)` may shorten the wait for one report (never
    # lengthen it, and never arm it when `ai_stall_s` is off): see
    # `HungRivalSessions`.
    stall_at: float | None = None
    stall_turn: int | None = None
    stall_run: str | None = None
    stall_id = 0
    stall_window = ai_stall_s

    def consume() -> bool:
        """Relay whatever the tail holds; True once ``stop_when`` matched."""
        nonlocal last_event, last_turn, last_turn_at, first_turn, first_turn_at
        nonlocal stall_at, stall_turn, stall_window, stall_run, stall_id
        for event in tail.poll():
            on_event(event)
            last_event = time.monotonic()
            kind = event.get("kind") if isinstance(event, dict) else None
            turn = event.get("turn") if isinstance(event, dict) else None
            if kind == "ai_phase_advanced":
                # A receipt cannot itself establish a new game turn.
                if (stall_at is not None and type(turn) is int and turn == stall_turn
                        and stall_run and event.get("run") == stall_run
                        and type(event.get("stall_id")) is int and event["stall_id"] == stall_id > 0):
                    stall_at = None
            elif type(turn) is int and (last_turn is None or turn > last_turn):
                last_turn, last_turn_at = turn, last_event
                if first_turn is None:
                    first_turn, first_turn_at = turn, last_event
                # The game moved on: whatever was reported hung was only slow.
                stall_at = None
                stall_run, stall_id = None, 0
            if (kind == "ai_phase_stall" and ai_stall_s is not None and stall_at is None
                    and type(turn) is int and turn == last_turn):
                serial = event["stall_id"] if type(event.get("stall_id")) is int else 0
                if not stall_id or (event.get("run") == stall_run and serial > stall_id):
                    stall_at, stall_turn, stall_window = last_event, turn, ai_stall_s
                    stall_run, stall_id = event.get("run"), serial
                    if ai_stall_window is not None:
                        shorter = ai_stall_window(event)
                        if shorter is not None and 0 <= shorter < stall_window:
                            stall_window = shorter
            if stop_when is not None and stop_when(event):
                return True
        return False

    def relay(seconds: float) -> bool:
        """Wait ``seconds``, relaying the tail every ``read_s`` meanwhile."""
        if read_s is None or read_s <= 0 or read_s >= seconds:
            time.sleep(seconds)
            return False
        until = time.monotonic() + seconds
        while True:
            left = until - time.monotonic()
            if left <= 0:
                return False
            time.sleep(min(read_s, left))
            if consume():
                return True

    while True:
        now = time.monotonic()
        paused = bool(pause_when is not None and pause_when())
        if paused or was_paused:
            paused_for = now - last_poll
            deadline += paused_for
            ceiling += paused_for
            last_event += paused_for
            if last_turn is not None:
                last_turn_at += paused_for
            if first_turn is not None:
                first_turn_at += paused_for
            if stall_at is not None:
                stall_at += paused_for
        last_poll = now
        was_paused = paused
        # Check only after refunding a paused interval.  Otherwise a session
        # locked longer than the remaining budget would fall out of the loop
        # before it got a chance to observe the unlock and restore that time.
        if not paused and now >= deadline:
            needed = turns_left_seconds(first_turn, first_turn_at,
                                        last_turn, last_turn_at, finish_turn)
            if needed is None or now + needed > ceiling:
                return "timeout"
            # A run already at its finish line has no turns left to project. It
            # is in the endgame -- victory screens, the final score -- so give it
            # what the ceiling allows and let the two watchdogs end it.
            deadline = ceiling if needed <= 0 else min(now + needed, ceiling)
        if consume():
            return "stopped"
        if not liveness.alive():
            for event in tail.poll():
                on_event(event)
            return "game exited"
        # ⚠ A game can end without its process ending. One run played to turn
        # 152, dropped back to the main menu, and sat there: `game_pids()` was
        # still non-empty so this loop waited another twenty-six minutes and
        # would have burned the whole timeout. A live process is not a live
        # game, and a stalled attempt costs the next one its slot.
        if paused:
            if relay(poll_s):
                return "stopped"
            continue
        if stall_at is not None and time.monotonic() - stall_at > stall_window:
            return (f"{AI_PHASE_STALL_REASON}: turn {stall_turn} had not advanced "
                    f"{stall_window:.0f}s after the game reported a hung rival turn")
        if stall_s is not None and time.monotonic() - last_event > stall_s:
            return f"stalled: no event for {stall_s:.0f}s"
        # ⚠ Only once a turn has actually been SEEN. Setup emits no turn at all, and
        # treating "no turn yet" as a frozen turn would kill every run before it
        # started — the same class of mistake as the popup clearer's own
        # "no turn recorded yet; this is setup" guard.
        if (frozen_s is not None and last_turn is not None
                and time.monotonic() - last_turn_at > frozen_s):
            return (f"stalled: turn {last_turn} has not advanced for "
                    f"{frozen_s:.0f}s while events kept arriving")
        if each_poll is not None:
            each_poll()
        if relay(poll_s):
            return "stopped"


if __name__ == "__main__":
    import argparse

    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--timeout", type=float, default=3600.0)
    ap.add_argument("--kinds", help="comma-separated event kinds to show")
    ap.add_argument("--run-dir", type=Path,
                    help="relay this run's Automation.log events into events.jsonl")
    ap.add_argument("--tag",
                    help="run tag to relay (defaults to the run directory name)")
    ap.add_argument("--poll", type=float, default=0.5,
                    help="seconds between Automation.log polls while relaying")
    args = ap.parse_args()

    if args.run_dir is not None:
        bridge = EventLogBridge(args.run_dir, tag=args.tag)

        def report(wrote: int) -> None:
            print(f"# relayed {wrote} event(s) for {bridge.tag}", flush=True)

        copied = bridge.follow(args.timeout, poll_s=args.poll, on_write=report)
        print(f"# relay finished after copying {copied} event(s)", file=sys.stderr)
        raise SystemExit(0)

    wanted = set(args.kinds.split(",")) if args.kinds else None

    def show(event: dict) -> None:
        if wanted and event.get("kind") not in wanted:
            return
        print(json.dumps(event, sort_keys=True), flush=True)

    reason = follow(LogTail(), args.timeout, show)
    print(f"# {reason}", file=sys.stderr)

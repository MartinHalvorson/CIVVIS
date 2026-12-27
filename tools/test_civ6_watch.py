#!/usr/bin/env python3
"""Focused checks for the direct-session Automation.log relay."""

from __future__ import annotations

import json
import sys
import tempfile
import time
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))

from civ6_control import watch  # noqa: E402
from civ6_control.watch import EventLogBridge, PREFIX  # noqa: E402


def line(event: dict) -> str:
    return PREFIX + json.dumps(event) + "\n"


def unstamped(event: dict) -> dict:
    """A relayed record as the game wrote it, without the relay's receipt stamp."""
    return {key: value for key, value in event.items() if key != watch.RELAY_STAMP}


class EventLogBridgeTest(unittest.TestCase):
    def test_backfills_only_the_requested_run_and_preserves_duplicates(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            log = root / "Automation.log"
            run = root / "run"
            repeated = {"kind": "await", "run": "live", "polls": 1}
            existing = {"kind": "seat", "run": "live", "leader": "LEADER_TRAJAN"}
            log.write_text(
                line({"kind": "seat", "run": "other"})
                + line(existing)
                + line(repeated)
                + line(repeated)
            )
            run.mkdir()
            (run / "events.jsonl").write_text(json.dumps(existing) + "\n")

            bridge = EventLogBridge(run, tag="live", log_path=log)
            self.assertEqual(bridge.pump(), 2)
            self.assertEqual(bridge.pump(), 0)

            events = [json.loads(row) for row in
                      (run / "events.jsonl").read_text().splitlines()]
            self.assertEqual([unstamped(event) for event in events],
                             [existing, repeated, repeated])

    def test_a_save_loaded_again_in_a_new_process_is_relayed_again(self) -> None:
        # The journal outlives the process: the second load of one autosave
        # writes the same bytes as the first, and the brain needs both records.
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            run, log = root / "run", root / "Automation.log"
            loaded = {"ctx": "agent", "kind": "loaded", "run": "live", "version": 2}
            before = {"kind": "note", "run": "live", "turn": 154}
            board = {"kind": "state", "run": "live", "turn": 155}
            frame = {"kind": "orders", "run": "live", "turn": 156, "frame": 1}
            journal = [loaded, before, board, frame]
            run.mkdir()
            (run / "events.jsonl").write_text("".join(json.dumps(row) + "\n" for row in journal))
            log.write_text("".join(PREFIX + json.dumps(row) + "\n" for row in journal))

            self.assertEqual(EventLogBridge(run, tag="live", log_path=log).pump(), 0)
            bridge = EventLogBridge(run, tag="live", log_path=log, reopened_from=155)
            self.assertEqual(bridge.pump(), 3)
            rows = [unstamped(json.loads(row)) for row in
                    (run / "events.jsonl").read_text().splitlines()]
            self.assertEqual(rows, journal + [loaded, board, frame])

    def test_keeps_a_partial_log_line_until_it_is_complete(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            log = root / "Automation.log"
            event = {"kind": "state", "run": "live", "turn": 1}
            payload = PREFIX + json.dumps(event)
            log.write_text(payload[:20])

            bridge = EventLogBridge(root / "run", tag="live", log_path=log)
            self.assertEqual(bridge.pump(), 0)
            with log.open("a") as output:
                output.write(payload[20:] + "\n")
            self.assertEqual(bridge.pump(), 1)
            self.assertEqual(
                [unstamped(json.loads(row)) for row in
                 (root / "run" / "events.jsonl").read_text().splitlines()],
                [event],
            )


class SeatBridgeTest(unittest.TestCase):
    """Six bridges share one log: each decodes only what can be its own run's."""

    TAG = "hotseat-20261205T030000Z"

    def test_a_plain_tag_is_looked_for_in_its_quotes(self) -> None:
        self.assertEqual(watch.run_needle(self.TAG), f'"{self.TAG}"')
        self.assertEqual(watch.run_needle("live"), '"live"')

    def test_a_tag_an_encoder_might_escape_gets_no_needle(self) -> None:
        for tag in (None, "", 'a"b', "a\\b", "a/b", "a b", "été", "a\tb"):
            with self.subTest(tag=tag):
                self.assertIsNone(watch.run_needle(tag))

    def _game(self, log: Path, step: int) -> None:
        p2, p3, p4 = (f"{self.TAG}-p{n}" for n in (2, 3, 4))
        compact = lambda event: PREFIX + json.dumps(event, separators=(",", ":")) + "\n"
        with log.open("a", encoding="utf-8", newline="\n") as output:
            if step == 1:
                output.write(
                    compact({"kind": "loaded", "run": self.TAG})
                    + compact({"kind": "state", "run": p2, "turn": 1})
                    + line({"kind": "state", "run": p3, "turn": 1})   # spaced, too
                    + compact({"kind": "state", "run": p4, "turn": 1})
                    + compact({"kind": "no_run"})
                    + "[12.5] Lua: not a record at all\n"
                    + compact({"kind": "orders", "run": p3, "turn": 1})
                    # Another seat's record that names this one: decoded, not kept.
                    + compact({"kind": "deal", "run": p2, "with": p3})
                    # A whole record the game has not yet ended with a newline.
                    + compact({"kind": "export_timing", "run": p3})[:-1])
            else:
                output.write("\n" + compact({"kind": "state", "run": p4, "turn": 2})
                             + compact({"kind": "state", "run": p3, "turn": 2}))

    def _relay(self, root: Path, tag: str, *, needle: bool) -> tuple[list[dict], list[str]]:
        log = root / "Automation.log"
        log.unlink(missing_ok=True)
        log.touch()
        decoded: list[str] = []
        decode = watch.LogTail._decode

        def counted(text: str):
            decoded.append(text)
            return decode(text)

        run = root / f"{tag}-{needle}"
        with patch.object(watch.LogTail, "_decode", staticmethod(counted)), \
             patch.object(watch, "run_needle", watch.run_needle if needle else (lambda _t: None)):
            bridge = EventLogBridge(run, tag=tag, log_path=log)
            for step in (1, 2):
                self._game(log, step)
                bridge.pump()
        relayed = [unstamped(json.loads(row)) for row in
                   (run / "events.jsonl").read_text(encoding="utf-8").splitlines()]
        return relayed, decoded

    def test_each_bridge_relays_exactly_what_it_did_while_decoding_only_its_lines(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            for tag in [self.TAG] + [f"{self.TAG}-p{n}" for n in (2, 3, 4, 5)]:
                with self.subTest(tag=tag):
                    everything, all_decoded = self._relay(root, tag, needle=False)
                    relayed, decoded = self._relay(root, tag, needle=True)
                    self.assertEqual(relayed, everything)
                    self.assertTrue(all(f'"{tag}"' in text for text in decoded))
                    self.assertLess(len(decoded), len(all_decoded))
            relayed, decoded = self._relay(root, f"{self.TAG}-p3", needle=True)
            self.assertEqual([(e["kind"], e.get("turn")) for e in relayed],
                             [("state", 1), ("orders", 1), ("export_timing", None),
                              ("state", 2)])
            # Its four records and the other seat's deal that names it; the held
            # record is decoded once, not again when its newline arrives.
            self.assertEqual(len(decoded), 5)
            relayed, decoded = self._relay(root, self.TAG, needle=True)
            self.assertEqual([e["kind"] for e in relayed], ["loaded"])
            self.assertEqual(len(decoded), 1, "a seat's tag is not its game's")

    def test_records_are_encoded_once_when_there_is_nothing_to_meet(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            log = root / "Automation.log"
            seen = {"kind": "state", "run": "live", "turn": 1}
            log.write_text(line(seen))
            (root / "run").mkdir()
            (root / "run" / "events.jsonl").write_text(json.dumps(seen) + "\n")
            bridge = EventLogBridge(root / "run", tag="live", log_path=log)
            identity = watch._identity
            asked: list[dict] = []
            with patch.object(watch, "_identity",
                              lambda event: (asked.append(event), identity(event))[1]):
                self.assertEqual(bridge.pump(), 0, "its predecessor's copy is met")
                with log.open("a") as output:
                    output.write(line(seen) + line({"kind": "orders", "run": "live"}))
                self.assertEqual(bridge.pump(), 2, "then every record is new")
            self.assertEqual(len(asked), 1, "the identity is asked only while one is owed")


class ReceiptStampTest(unittest.TestCase):
    """Every copied record says when it reached the relay (`RELAY_STAMP`)."""

    def _bridge(self, root: Path, *stamps):
        from datetime import datetime, timezone
        times = iter(datetime(2026, 11, 28, 3, 38, 29, ms * 1000, tzinfo=timezone.utc)
                     for ms in stamps)
        log = root / "Automation.log"
        log.touch()
        return EventLogBridge(root / "run", tag="live", log_path=log,
                              clock=lambda: next(times)), log

    def _relayed(self, root: Path) -> list[dict]:
        return [json.loads(row) for row in
                (root / "run" / "events.jsonl").read_text().splitlines()]

    def test_each_pump_stamps_what_it_found_with_its_own_time(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            bridge, log = self._bridge(root, 44, 592)
            with log.open("a") as output:
                output.write(line({"kind": "state", "run": "live", "turn": 12})
                             + line({"kind": "await", "run": "live", "polls": 1}))
            self.assertEqual(bridge.pump(), 2)
            self.assertEqual(bridge.pump(), 0, "nothing new: no stamp is taken")
            with log.open("a") as output:
                output.write(line({"kind": "orders", "run": "live", "turn": 12}))
            self.assertEqual(bridge.pump(), 1)
            self.assertEqual([(e["kind"], e[watch.RELAY_STAMP]) for e in self._relayed(root)],
                             [("state", "2026-11-28T03:38:29.044Z"),
                              ("await", "2026-11-28T03:38:29.044Z"),
                              ("orders", "2026-11-28T03:38:29.592Z")])

    def test_a_restarted_bridge_does_not_copy_its_predecessors_records_again(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            bridge, log = self._bridge(root, 44)
            with log.open("a") as output:
                output.write(line({"kind": "state", "run": "live", "turn": 1})
                             + line({"kind": "state", "run": "live", "turn": 1}))
            self.assertEqual(bridge.pump(), 2)
            again = EventLogBridge(root / "run", tag="live", log_path=log)
            self.assertEqual(again.pump(), 0, "its stamped copies are the same records")
            with log.open("a") as output:
                output.write(line({"kind": "state", "run": "live", "turn": 1}))
            self.assertEqual(again.pump(), 1, "a third identical record is new")
            self.assertEqual(len(self._relayed(root)), 3)

    def test_only_the_relays_own_stamp_is_ignored_when_matching(self) -> None:
        # An `--attach-running` relay copies into a journal `civ6_play.record`
        # wrote, whose lines carry its own `utc`; that matching is unchanged.
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            bridge, log = self._bridge(root, 44)
            (root / "run" / "events.jsonl").write_text(
                json.dumps({"kind": "seat", "run": "live", "utc": "x"}) + "\n")
            bridge = EventLogBridge(root / "run", tag="live", log_path=log,
                                    clock=bridge.clock)
            with log.open("a") as output:
                output.write(line({"kind": "seat", "run": "live"}))
            self.assertEqual(bridge.pump(), 1)

    def test_a_stamp_already_in_the_log_is_replaced_by_this_relays(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            bridge, log = self._bridge(root, 44)
            with log.open("a") as output:
                output.write(line({"kind": "state", "run": "live",
                                   watch.RELAY_STAMP: "2026-01-01T00:00:00.000Z"}))
            self.assertEqual(bridge.pump(), 1)
            self.assertEqual(self._relayed(root)[0][watch.RELAY_STAMP],
                             "2026-11-28T03:38:29.044Z")


class RelayForTest(unittest.TestCase):
    """`relay_for` is a caller's sleep that relays every `read_s` meanwhile."""

    class Clock:
        def __init__(self):
            self.now = 100.0
            self.sleeps: list[float] = []

        def __call__(self) -> float:
            return self.now

        def sleep(self, seconds: float) -> None:
            self.sleeps.append(seconds)
            self.now += seconds

    class Bridge:
        def __init__(self, clock, arrivals=()):
            self.clock, self.arrivals, self.pumped_at = clock, list(arrivals), []

        def pump(self) -> int:
            self.pumped_at.append(self.clock.now)
            due = [at for at in self.arrivals if at <= self.clock.now]
            self.arrivals = [at for at in self.arrivals if at > self.clock.now]
            return len(due)

    def test_every_bridge_is_pumped_every_read_s_for_the_whole_window(self) -> None:
        clock = self.Clock()
        bridges = [self.Bridge(clock), self.Bridge(clock)]
        # 1/16 s, so the sums are exact in binary and the count is the count.
        watch.relay_for(bridges, 0.5, 0.0625, clock=clock, sleep=clock.sleep)
        self.assertEqual(clock.now, 100.5)
        self.assertEqual(clock.sleeps, [0.0625] * 8)
        for bridge in bridges:
            self.assertEqual(bridge.pumped_at, [100 + 0.0625 * i for i in range(1, 9)])

    def test_a_board_written_mid_window_is_copied_within_read_s(self) -> None:
        clock = self.Clock()
        bridge = self.Bridge(clock, arrivals=[100.031])
        copied = watch.relay_for([bridge], 0.5, 0.02, clock=clock, sleep=clock.sleep)
        self.assertEqual(copied, 1)
        first = next(at for at in bridge.pumped_at if at >= 100.031)
        self.assertLess(first - 100.031, 0.02 + 1e-9)

    def test_the_window_ends_on_time_when_it_is_not_a_multiple_of_read_s(self) -> None:
        clock = self.Clock()
        watch.relay_for([self.Bridge(clock)], 0.05, 0.02, clock=clock, sleep=clock.sleep)
        self.assertAlmostEqual(clock.now, 100.05)
        self.assertAlmostEqual(clock.sleeps[-1], 0.01)

    def test_without_a_positive_read_s_it_sleeps_once_and_pumps_once(self) -> None:
        clock = self.Clock()
        bridge = self.Bridge(clock)
        watch.relay_for([bridge], 0.5, 0, clock=clock, sleep=clock.sleep)
        self.assertEqual(clock.sleeps, [0.5])
        self.assertEqual(bridge.pumped_at, [100.5])

    def test_idle_read_s_widens_sleep_during_quiet_human_turns(self) -> None:
        clock = self.Clock()
        bridge = self.Bridge(clock)
        bridge.idle_read_s = 0.125
        watch.relay_for([bridge], 0.5, 0.01, clock=clock, sleep=clock.sleep)
        self.assertEqual(clock.sleeps, [0.125] * 4)


class HotseatLogDemuxTest(unittest.TestCase):
    """Single-stat Automation.log demultiplexer with O(1) stamp splicing and wake hooks."""

    def test_a_hot_seat_without_a_retry_loop_still_waits_for_a_busy_log(self):
        root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        log = root / "Automation.log"
        relay = watch.HotseatLogDemux({"p": root}, log_path=log)
        self.addCleanup(relay.close)
        log.write_text(line({"run": "p", "kind": "state", "turn": 7}))
        for operation in ("stat", "open"):
            with patch.object(Path, operation, side_effect=PermissionError("busy")):
                self.assertEqual(relay.pump(), 0)
        self.assertEqual(relay.pump(), 1)

    def test_a_stalled_write_yields_for_retry_instead_of_spinning(self):
        root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        log = root / "Automation.log"
        log.write_text(line({"run": "p", "kind": "state", "turn": 4}))
        wakes = []
        relay = watch.HotseatLogDemux({"p": root}, log_path=log, on_wake=wakes.append)
        self.addCleanup(relay.close)
        with patch.object(relay, "_writer") as writer:
            writer.return_value.write.side_effect = [0, AssertionError("spinning")]
            with self.assertRaises(OSError):
                relay.pump()
        self.assertEqual(wakes, [])
        relay.pump()
        self.assertEqual(wakes, ["p"])
        self.assertEqual(json.loads((root / "events.jsonl").read_bytes())["turn"], 4)

    def test_a_refusal_after_meeting_an_old_board_does_not_duplicate_it(self):
        root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        log, events = root / "Automation.log", root / "events.jsonl"
        old = {"kind": "state", "run": "p", "turn": 4}
        new = {**old, "turn": 5}
        events.write_text(json.dumps({**old, watch.RELAY_STAMP: "earlier"}) + "\n")
        log.write_text(line(old) + line(new))
        relay = watch.HotseatLogDemux({"p": root}, log_path=log)
        self.addCleanup(relay.close)
        with patch.object(watch, "receipt_stamp", side_effect=MemoryError):
            with self.assertRaises(MemoryError):
                relay.pump()
        self.assertEqual(relay.pump(), 1)
        self.assertEqual([json.loads(row)["turn"] for row in events.read_bytes().splitlines()], [4, 5])

    def test_restarting_counts_copies_without_retaining_boards(self):
        root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        log = root / "Automation.log"
        old = {"kind": "state", "run": "p", "city": "O\u2028slo", "board": "x" * 100_000}
        stamped = json.dumps({**old, watch.RELAY_STAMP: "earlier"}, ensure_ascii=False)
        log.write_text(line(old) * 3, encoding="utf-8")
        for kind in ("bridge", "demux"):
            seat = root / kind
            seat.mkdir()
            events = seat / "events.jsonl"
            events.write_text((stamped + "\n") * 2, encoding="utf-8")
            if kind == "bridge":
                relay = EventLogBridge(seat, tag="p", log_path=log)
                copies = relay._already_written
            else:
                relay = watch.HotseatLogDemux({"p": seat}, log_path=log)
                self.addCleanup(relay.close)
                copies = relay._already_written["p"]
            self.assertEqual(sum(copies.values()), 2)
            self.assertLess(sum(map(len, copies)), 100)
            with patch.object(watch, "_identity", wraps=watch._identity) as identity:
                self.assertEqual(relay.pump(), 1)
                self.assertEqual(identity.call_count, 2, "the new board skips the lookup")
            self.assertFalse(copies)
            self.assertEqual(len(events.read_bytes().splitlines()), 3)

    def test_long_log_keeps_one_receipt_time_and_wake_across_bounded_reads(self):
        root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        log = root / "Automation.log"
        head = line({"run": "p", "kind": "state", "turn": 0}).rstrip()
        # A read boundary after a brace is not the end of the log. This
        # malformed line cannot be relayed as a complete record.
        limit = len(head)
        prefix = (head + " trailing text\r\n" + " " * limit + "\n").encode()
        name = PREFIX + '{"run":"p","kind":"loaded","city":"'
        pad = (-(len(prefix) + len(name) + 1)) % limit
        data = prefix + b" " * pad + (name + 'Óbidos"}\r\n').encode()
        data += line({"run": "p", "kind": "state", "turn": 1}).encode() * 4
        log.write_bytes(data.rstrip())
        sizes = []
        original = Path.open

        def checked(path, *args, **kwargs):
            handle = original(path, *args, **kwargs)
            if path == log:
                read = handle.read

                def bounded(size=-1):
                    sizes.append(size)
                    self.assertTrue(0 < size <= limit, size)
                    return read(size)
                handle.read = bounded
            return handle

        wakes = []
        relay = watch.HotseatLogDemux({"p": root}, log_path=log, on_wake=wakes.append)
        self.addCleanup(relay.close)
        bridge = EventLogBridge(root / "bridge", tag="p", log_path=log)
        with patch.object(watch, "_READ_BYTES", limit), patch.object(Path, "open", checked), \
                patch.object(watch, "receipt_stamp", return_value="same") as stamp:
            for reader in (relay, bridge):
                sizes.clear()
                self.assertEqual(reader.pump(), 5)
                self.assertGreater(len(sizes), 4)
            self.assertEqual(stamp.call_count, 2)
        with log.open("ab") as stream:
            stream.write(b"\r\n")
        self.assertEqual(wakes, ["p"])
        for reader, seat in ((relay, root), (bridge, root / "bridge")):
            self.assertEqual(reader.pump(), 0)
            rows = [json.loads(row) for row in (seat / "events.jsonl").read_bytes().splitlines()]
            self.assertEqual(rows[0]["city"], "Óbidos")
            self.assertEqual([r.get("turn") for r in rows], [None, 1, 1, 1, 1])
            self.assertEqual({r[watch.RELAY_STAMP] for r in rows}, {"same"})

    def test_splice_relay_stamp_inserts_or_defers_existing(self) -> None:
        raw = '{"kind":"state","run":"live","turn":3}'
        stamped = watch.splice_relay_stamp(raw, "2026-12-15T00:00:00.123Z")
        self.assertIsNotNone(stamped)
        parsed = json.loads(stamped)
        self.assertEqual(parsed[watch.RELAY_STAMP], "2026-12-15T00:00:00.123Z")
        self.assertEqual(parsed["turn"], 3)
        # Already stamped -> returns None so caller falls back to dict replace.
        self.assertIsNone(watch.splice_relay_stamp(stamped, "2026-12-15T00:00:01.000Z"))

    def test_demux_routes_tags_wakes_workers_and_skips_state_on_event(self) -> None:
        from datetime import datetime, timezone
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            log = root / "Automation.log"
            log.touch()
            wakes: list[str] = []
            events: list[tuple[str, dict]] = []
            demux = watch.HotseatLogDemux(
                {"hs": root / "base", "hs-p1": root / "p1", "hs-p2": root / "p2"},
                log_path=log,
                clock=lambda: datetime(2026, 12, 15, 2, 0, 0, 500000, tzinfo=timezone.utc),
                on_wake=wakes.append,
                on_event=lambda tag, ev: events.append((tag, ev)),
            )
            try:
                with log.open("a", encoding="utf-8") as handle:
                    handle.write(
                        PREFIX + '{"kind":"hotseat_turn","run":"hs","player":1,"turn":1}\n'
                        + PREFIX + '{"kind":"tiles","run":"hs-p1","tiles":[1,2,3]}\n'
                        + PREFIX + '{"kind":"state","run":"hs-p1","turn":1,"frame":0}\n'
                        + PREFIX + '{"kind":"orders","run":"hs-p1","applied":4}\n'
                        + PREFIX + '{"kind":"loaded","run":"hs-p2"}\n'
                        + PREFIX + '{"kind":"state","run":"other-run","turn":9}\n'
                    )
                self.assertEqual(demux.pump(), 5)
                self.assertEqual(demux.pump(), 0)
            finally:
                demux.close()
            self.assertEqual(set(wakes), {"hs-p1", "hs-p2"})
            # `state` and `tiles` bypass on_event so 100 KB boards are never re-parsed.
            self.assertEqual([(t, e["kind"]) for t, e in events],
                             [("hs", "hotseat_turn"), ("hs-p1", "orders"), ("hs-p2", "loaded")])
            p1_rows = [json.loads(r) for r in (root / "p1" / "events.jsonl").read_text().splitlines()]
            self.assertEqual([r["kind"] for r in p1_rows], ["tiles", "state", "orders"])
            self.assertTrue(all(r[watch.RELAY_STAMP] == "2026-12-15T02:00:00.500Z" for r in p1_rows))

    def test_a_refused_pump_loses_and_repeats_nothing(self) -> None:
        """Windows short of memory: a write stops halfway, then a read does."""
        root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        log, told = root / "Automation.log", []
        log.touch()
        demux = watch.HotseatLogDemux({"p1": root / "p1", "p2": root / "p2"}, log_path=log,
                                      on_wake=lambda tag: told.append(tag),
                                      on_event=lambda tag, event: told.append(event["kind"]))
        self.addCleanup(demux.close)

        def played(tag: str) -> list[tuple]:
            rows = (root / tag / "events.jsonl").read_text().splitlines()
            return [(row["kind"], row["turn"]) for row in map(json.loads, rows)]

        def play(turn: int) -> None:
            with log.open("a", encoding="utf-8") as handle:
                handle.write("".join(line({"kind": kind, "run": tag, "turn": turn})
                                     for tag in ("p1", "p2") for kind in ("turn", "state")))

        class Refused:
            """Takes ten bytes of the second seat's lines, then no more."""
            closed = False

            def write(self, data: bytes) -> int:
                if self.closed:
                    raise OSError(1450, "Insufficient system resources")
                self.closed = True
                with (root / "p2" / "events.jsonl").open("ab") as events:
                    return events.write(data[:10])

        real, refused = demux._writer, Refused()
        play(1)
        with patch.object(demux, "_writer", lambda tag: real(tag) if tag == "p1" else refused):
            with self.assertRaises(OSError):
                demux.pump()
        self.assertEqual(told, [], "nobody is told of a board that is not there")
        demux.pump()
        self.assertEqual(played("p1"), [("turn", 1), ("state", 1)])
        self.assertEqual(played("p2"), [("turn", 1), ("state", 1)])
        self.assertEqual(sorted(told), ["p1", "p2", "turn", "turn"])
        play(2)
        with patch.object(watch, "receipt_stamp", side_effect=MemoryError):
            with self.assertRaises(MemoryError):
                demux.pump()
        self.assertEqual(demux.pump(), 4)
        for tag in ("p1", "p2"):
            self.assertEqual(played(tag), [("turn", 1), ("state", 1), ("turn", 2), ("state", 2)])

    def test_the_real_bridge_relays_through_it(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            log = root / "Automation.log"
            log.write_text(line({"kind": "state", "run": "live", "turn": 3}))
            bridge = EventLogBridge(root / "run", tag="live", log_path=log)
            self.assertEqual(watch.relay_for([bridge], 0.03, 0.01), 1)
            self.assertIn('"kind":"state"', (root / "run" / "events.jsonl").read_text())

    def test_windows_crlf_and_split_crlf_never_duplicate_in_tail_or_demux(self) -> None:
        """Windows Civ VI logs may end in CRLF (`\\r\\n`), and a write can split
        between `\\r` and `\\n` or terminate an already-relayed JSON line with `\\r\\n`."""
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            log = root / "Automation.log"
            log.write_bytes(b"")
            tail = watch.LogTail(log)
            demux = watch.HotseatLogDemux({"hs-p1": root / "p1"}, log_path=log)
            try:
                # 1) Normal CRLF + UTF-8 non-ASCII + unterminated trailing JSON
                ev1 = PREFIX + '{"kind":"seat","run":"hs-p1","city":"Orléans"}\r\n'
                ev2 = PREFIX + '{"kind":"state","run":"hs-p1","turn":1}'
                with log.open("ab") as h:
                    h.write((ev1 + ev2).encode("utf-8"))
                self.assertEqual([e["kind"] for e in tail.poll()], ["seat", "state"])
                self.assertEqual(demux.pump(), 2)

                # 2) Terminating `\r\n` arrives for ev2, followed by ev3 ending in lone `\r`
                ev3 = PREFIX + '{"kind":"orders","run":"hs-p1","turn":1}\r'
                with log.open("ab") as h:
                    h.write(b"\r\n" + ev3.encode("utf-8"))
                self.assertEqual([e["kind"] for e in tail.poll()], ["orders"])
                self.assertEqual(demux.pump(), 1)

                # 3) Matching `\n` arrives for ev3, followed by ev4 with full `\r\n`
                ev4 = PREFIX + '{"kind":"await","run":"hs-p1","turn":1}\r\n'
                with log.open("ab") as h:
                    h.write(b"\n" + ev4.encode("utf-8"))
                self.assertEqual([e["kind"] for e in tail.poll()], ["await"])
                self.assertEqual(demux.pump(), 1)
            finally:
                demux.close()

            raw_out = (root / "p1" / "events.jsonl").read_bytes()
            self.assertNotIn(b"\r", raw_out, "relayed events.jsonl stays LF-terminated")
            rows = [json.loads(r) for r in raw_out.decode("utf-8").splitlines()]
            self.assertEqual([r["kind"] for r in rows], ["seat", "state", "orders", "await"])
            self.assertEqual(rows[0]["city"], "Orléans")


class HeldLastRecordTest(unittest.TestCase):
    """`Automation.Log` writes a record's newline only when the next record comes.

    The last record logged -- a replan frame's `state` -- used to wait as an
    unterminated tail until something else was logged (~0.2 s). A prefixed tail
    that parses whole is the complete record: relay it now, once.
    """

    def _tail(self, root: Path) -> "tuple[watch.LogTail, Path]":
        log = root / "Automation.log"
        log.write_text("")
        return watch.LogTail(log), log

    def _append(self, log: Path, text: str) -> None:
        with log.open("a") as output:
            output.write(text)

    def test_a_complete_record_without_its_newline_is_relayed_at_once(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            tail, log = self._tail(Path(temporary))
            state = {"kind": "state", "turn": 7, "frame": 1}
            self._append(log, line({"kind": "replan_frame", "turn": 7}) + PREFIX + json.dumps(state))
            self.assertEqual([e["kind"] for e in tail.poll()], ["replan_frame", "state"])
            self.assertEqual(tail.poll(), [], "nothing new, nothing relayed")
            self._append(log, "\n")
            self.assertEqual(tail.poll(), [], "its newline does not relay it twice")
            self._append(log, line({"kind": "await", "polls": 1}))
            self.assertEqual([e["kind"] for e in tail.poll()], ["await"])

    def test_the_newline_and_the_next_record_together_relay_only_the_next(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            tail, log = self._tail(Path(temporary))
            self._append(log, PREFIX + json.dumps({"kind": "state", "turn": 1}))
            self.assertEqual(len(tail.poll()), 1)
            self._append(log, "\n" + PREFIX + json.dumps({"kind": "export_timing", "turn": 1}))
            self.assertEqual([e["kind"] for e in tail.poll()], ["export_timing"],
                             "the next held record is relayed whole too")

    def test_a_half_written_record_still_waits(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            tail, log = self._tail(Path(temporary))
            payload = PREFIX + json.dumps({"kind": "state", "turn": 2, "units": [{"id": 1}]})
            self._append(log, payload[:payload.index("}") + 1])   # a nested object closed
            self.assertEqual(tail.poll(), [], "a nested brace is not the record's end")
            self._append(log, payload[payload.index("}") + 1:])
            self.assertEqual(len(tail.poll()), 1)
            self._append(log, "\n")
            self.assertEqual(tail.poll(), [])

    def test_a_tail_that_grows_after_relay_is_never_relayed_twice(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            tail, log = self._tail(Path(temporary))
            self._append(log, PREFIX + json.dumps({"kind": "await", "polls": 1}))
            self.assertEqual(len(tail.poll()), 1)
            self._append(log, " trailing")
            self.assertEqual(tail.poll(), [])
            self._append(log, "\n")
            self.assertEqual(tail.poll(), [])

    def test_only_objects_are_relayed_from_the_tail(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            tail, log = self._tail(Path(temporary))
            self._append(log, PREFIX + "12")
            self.assertEqual(tail.poll(), [])
            self._append(log, "3\n")
            self.assertEqual(tail.poll(), [], "a non-object record is not an event")

    def test_a_truncated_log_forgets_what_it_relayed(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            tail, log = self._tail(Path(temporary))
            record = PREFIX + json.dumps({"kind": "loaded", "version": 2})
            self._append(log, line({"kind": "seat"}) + record)
            self.assertEqual(len(tail.poll()), 2)
            log.write_text(record)   # a new game rewrote the log from the start
            self.assertEqual([e["kind"] for e in tail.poll()], ["loaded"])

    def test_the_bridge_relays_a_held_record_once(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            log = root / "Automation.log"
            event = {"kind": "state", "run": "live", "turn": 3}
            log.write_text(PREFIX + json.dumps(event))
            bridge = EventLogBridge(root / "run", tag="live", log_path=log)
            self.assertEqual(bridge.pump(), 1)
            with log.open("a") as output:
                output.write("\n")
            self.assertEqual(bridge.pump(), 0)


class RestartInPlaceTailTest(unittest.TestCase):
    """A game restarted inside Civ VI keeps writing the same Automation.log."""

    def test_the_next_run_starts_after_the_parked_runs_records(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            log = Path(temporary) / "Automation.log"
            log.write_text(line({"kind": "turn", "run": "civvis-old", "turn": 40})
                           + PREFIX + json.dumps({"kind": "restart_parked",
                                                  "run": "civvis-old"}))
            tail = watch.LogTail(log)
            tail.skip_to_end()
            self.assertEqual(tail.poll(), [])
            with log.open("a") as output:
                output.write("\n" + line({"kind": "loaded", "run": "civvis-new"}))
            self.assertEqual([e["run"] for e in tail.poll()], ["civvis-new"])

    def test_a_tail_bound_to_a_run_drops_every_other_runs_records(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            log = Path(temporary) / "Automation.log"
            log.write_text("")
            tail = watch.LogTail(log)
            tail.run = "civvis-new"
            with log.open("a") as output:
                output.write(line({"kind": "restart_called", "run": "civvis-old"})
                             + line({"kind": "autoclose_armed", "run": "civvis-new"})
                             + line({"kind": "untagged"})
                             + PREFIX + json.dumps({"kind": "loaded", "run": "civvis-old"}))
            self.assertEqual([e["kind"] for e in tail.poll()],
                             ["autoclose_armed", "untagged"])
            with log.open("a") as output:
                output.write("\n" + line({"kind": "seat", "run": "civvis-new"}))
            self.assertEqual([e["kind"] for e in tail.poll()], ["seat"],
                             "a dropped held record is not relayed when its newline comes")
            tail.run = None
            with log.open("a") as output:
                output.write(line({"kind": "loaded", "run": "civvis-old"}))
            self.assertEqual([e["run"] for e in tail.poll()], ["civvis-old"])


class GameLivenessTest(unittest.TestCase):
    """The relay asks `ps` only to (re)list; known pids are checked by syscall."""

    def _liveness(self, listings, running):
        clock = {"t": 0.0}
        calls = []

        def game_pids():
            calls.append(clock["t"])
            return listings.pop(0) if listings else []

        def alive(pid):
            # `env.pid_alive`'s answer: running, or another user's (the
            # system refuses to open it, so it exists); gone otherwise.
            outcome = running.get(pid, ProcessLookupError)
            return outcome is True or outcome is PermissionError

        live = watch.GameLiveness(relist_s=10.0, clock=lambda: clock["t"])
        return live, clock, calls, game_pids, alive

    def test_a_known_running_pid_needs_no_ps(self) -> None:
        live, clock, calls, game_pids, alive = self._liveness([[4242], [4242]], {4242: True})
        with patch.object(watch.env, "game_pids", game_pids), \
             patch.object(watch.env, "pid_alive", alive):
            for step in range(44):
                clock["t"] = step * 0.25
                self.assertTrue(live.alive())
        self.assertEqual(calls, [0.0, 0.0 + 10.0], "one listing, one 10 s refresh")

    def test_an_exit_is_confirmed_by_a_real_listing(self) -> None:
        running = {4242: True}
        live, clock, calls, game_pids, alive = self._liveness([[4242], []], running)
        with patch.object(watch.env, "game_pids", game_pids), \
             patch.object(watch.env, "pid_alive", alive):
            self.assertTrue(live.alive())
            del running[4242]
            clock["t"] = 0.25
            self.assertFalse(live.alive(), "a gone pid is re-listed, and empty is an exit")
        self.assertEqual(len(calls), 2)

    def test_a_restarted_game_is_found_by_the_relisting(self) -> None:
        running = {4242: True}
        live, clock, calls, game_pids, alive = self._liveness([[4242], [5151]], running)
        with patch.object(watch.env, "game_pids", game_pids), \
             patch.object(watch.env, "pid_alive", alive):
            self.assertTrue(live.alive())
            del running[4242]; running[5151] = True
            clock["t"] = 0.25
            self.assertTrue(live.alive())
            clock["t"] = 0.5
            self.assertTrue(live.alive())
        self.assertEqual(len(calls), 2, "the new pid is then checked by syscall")

    def test_a_pid_owned_by_another_user_is_running(self) -> None:
        live, clock, calls, game_pids, alive = self._liveness([[7]], {7: PermissionError})
        with patch.object(watch.env, "game_pids", game_pids), \
             patch.object(watch.env, "pid_alive", alive):
            self.assertTrue(live.alive())
            clock["t"] = 1.0
            self.assertTrue(live.alive())
        self.assertEqual(len(calls), 1)

    def test_a_timed_out_listing_keeps_the_last_answer(self) -> None:
        # env.game_pids returns the last known pids when `ps` times out; the
        # liveness check passes that through rather than calling it an exit.
        live, clock, calls, game_pids, alive = self._liveness([[4242], [4242]], {})
        with patch.object(watch.env, "game_pids", game_pids), \
             patch.object(watch.env, "pid_alive", alive):
            self.assertTrue(live.alive())
            clock["t"] = 0.25
            self.assertTrue(live.alive())

    def test_the_game_is_never_sent_a_signal(self) -> None:
        # On Windows `os.kill(pid, 0)` is a console Ctrl-C, not a probe.
        live, clock, calls, game_pids, alive = self._liveness([[4242]], {4242: True})
        with patch.object(watch.env, "game_pids", game_pids), \
             patch.object(watch.env, "pid_alive", alive), \
             patch.object(watch.os, "kill", side_effect=AssertionError("signalled")):
            for step in range(8):
                clock["t"] = step * 0.5
                self.assertTrue(live.alive())
        self.assertEqual(len(calls), 1, "one listing, then the syscall")


class FollowTest(unittest.TestCase):
    def test_locked_interval_does_not_consume_timeout(self) -> None:
        class Tail:
            def __init__(self) -> None:
                self.polls = 0

            def poll(self) -> list[dict]:
                self.polls += 1
                return [{"kind": "done"}] if self.polls == 3 else []

        seen: list[dict] = []
        with patch.object(watch.time, "monotonic",
                          side_effect=[0.0, 0.0, 2.0, 4.0, 4.0]), \
             patch.object(watch.time, "sleep") as sleep, \
             patch.object(watch.env, "game_pids", return_value=[123]):
            reason = watch.follow(
                Tail(), 1.0, seen.append, poll_s=0.25,
                stop_when=lambda event: event["kind"] == "done",
                pause_when=iter([True, True, False]).__next__,
            )

        self.assertEqual(reason, "stopped")
        self.assertEqual(seen, [{"kind": "done"}])
        self.assertEqual(sleep.call_count, 2)
class RelayCadenceTest(unittest.TestCase):
    """`read_s` relays the board between upkeep passes without adding upkeep."""

    def _run(self, tail, **kw):
        now = {"t": 0.0}
        passes = {"calls": 0}
        self.ps_calls = 0

        def game_pids():
            self.ps_calls += 1
            return [1]

        def each_poll():
            passes["calls"] += 1

        # The listed game keeps running: pid 1 exists on POSIX, not on Windows.
        with patch.object(watch.time, "monotonic", lambda: now["t"]), \
             patch.object(watch.time, "sleep",
                          lambda s: now.__setitem__("t", now["t"] + s)), \
             patch.object(watch.env, "game_pids", game_pids), \
             patch.object(watch.env, "pid_alive", lambda pid: pid == 1):
            reason = watch.follow(tail, on_event=lambda _e: None,
                                  each_poll=each_poll, **kw)
        return reason, now["t"], passes["calls"]

    def test_a_board_written_mid_sleep_is_relayed_before_the_next_pass(self) -> None:
        class Tail:
            polls = 0

            def poll(self):
                Tail.polls += 1
                return [{"kind": "state", "turn": 9}] if Tail.polls == 4 else []

        reason, elapsed, upkeep = self._run(
            Tail(), timeout_s=60.0, poll_s=1.0, read_s=0.05, stall_s=None,
            stop_when=lambda event: event["kind"] == "state")
        self.assertEqual(reason, "stopped")
        # One upkeep pass, then the board three reads (0.15 s) into its sleep
        # rather than at the second pass a whole second later.
        self.assertEqual(upkeep, 1)
        self.assertAlmostEqual(elapsed, 0.15, places=6)

    def test_upkeep_keeps_its_cadence_while_the_tail_is_read_fast(self) -> None:
        class Tail:
            polls = 0

            def poll(self):
                Tail.polls += 1
                return []

        reason, elapsed, upkeep = self._run(
            Tail(), timeout_s=2.0, poll_s=0.5, read_s=0.05, stall_s=None)
        self.assertEqual(reason, "timeout")
        self.assertEqual(upkeep, 4)
        # Ten reads per half-second sleep plus one per pass.
        self.assertGreaterEqual(Tail.polls, 40)
        # The game's pid is re-checked by syscall; `ps` lists once per 10 s.
        self.assertEqual(self.ps_calls, 1)

    def test_without_read_s_the_loop_sleeps_once_per_pass(self) -> None:
        class Tail:
            polls = 0

            def poll(self):
                Tail.polls += 1
                return []

        reason, elapsed, upkeep = self._run(
            Tail(), timeout_s=2.0, poll_s=0.5, stall_s=None)
        self.assertEqual(reason, "timeout")
        self.assertEqual((upkeep, Tail.polls), (4, 4))


class FakeTail:
    """Emits whatever the test scripts, one batch per poll."""

    def __init__(self, batches):
        self.batches = list(batches)

    def poll(self):
        return self.batches.pop(0) if self.batches else []


def _follow(batches, **kw):
    # `env.game_pids()` is consulted every pass and must look alive, or the loop
    # returns "game exited" before either watchdog is reached.
    #
    # ⚠ THE CLOCK IS FAKE, AND THAT IS NOT A SHORTCUT — it is the only way these
    # assertions mean anything. A test that waits out a real five-second budget
    # is asserting on whatever the machine happened to manage in five seconds,
    # so under load it can reach a different pass count than it did when it was
    # written. Pinned to `poll_s`, "the budget expired on pass 500" is a fact.
    #
    # It is also 10 of the Python suite's 25 seconds, on every PR's CI gate and
    # every local validation, spent asleep.
    now = {"t": 0.0}
    original = watch.env.game_pids
    watch.env.game_pids = lambda: [1]
    try:
        with patch.object(watch.time, "monotonic", lambda: now["t"]), \
             patch.object(watch.time, "sleep",
                          lambda s: now.__setitem__("t", now["t"] + s)):
            return watch.follow(FakeTail(batches), timeout_s=5.0,
                                on_event=lambda e: None, poll_s=0.01, **kw)
    finally:
        watch.env.game_pids = original


def test_a_frozen_turn_is_caught_even_though_events_keep_arriving():
    # The exact shape of the congress wedge: a turn record, then the same turn
    # over and over, forever.
    batches = [[{"kind": "turn", "turn": 209}]] + [[{"kind": "state", "turn": 209}]] * 400
    reason = _follow(batches, stall_s=None, frozen_s=0.05)
    assert reason.startswith("stalled"), reason
    assert "209" in reason and "not advanced" in reason, reason


class RisingTail:
    """A game that never stops advancing, so the loop can only end on timeout.

    ⚠ A finite script cannot test this: once it runs out the turn really has
    stopped, and the watchdog fires — correctly. My first version of this test
    asserted the bug back.
    """

    def __init__(self):
        self.turn = 0

    def poll(self):
        self.turn += 1
        return [{"kind": "turn", "turn": self.turn}]


def test_a_run_whose_turn_is_advancing_is_never_called_frozen():
    now = {"t": 0.0}
    original = watch.env.game_pids
    watch.env.game_pids = lambda: [1]
    try:
        with patch.object(watch.time, "monotonic", lambda: now["t"]), \
             patch.object(watch.time, "sleep",
                          lambda s: now.__setitem__("t", now["t"] + s)):
            reason = watch.follow(RisingTail(), timeout_s=0.5,
                                  on_event=lambda e: None, poll_s=0.01,
                                  stall_s=None, frozen_s=0.05)
    finally:
        watch.env.game_pids = original
    assert reason == "timeout", reason


def test_setup_emits_no_turn_and_must_not_be_killed():
    """⚠ Before a turn is ever seen there is nothing to freeze.

    Setup emits no turn at all. Treating "no turn yet" as a frozen turn would kill
    every run before it started — the same mistake `popup_clear.py` guards with its
    own "no turn recorded yet; this is setup" refusal.
    """
    batches = [[{"kind": "seat", "civ": "CIVILIZATION_CANADA"}]] * 400
    reason = _follow(batches, stall_s=None, frozen_s=0.05)
    assert "not advanced" not in reason, reason


def test_silence_is_still_caught_by_its_own_watchdog():
    """The original death must keep working; the two are independent."""
    reason = _follow([[]], stall_s=0.05, frozen_s=None)
    assert reason.startswith("stalled: no event"), reason


class AiPhaseStallTest(RelayCadenceTest):
    """`ai_stall_s`: a rival turn the mod reported hung is not given the full
    silence window (civvis-20261112T112009Z hung at t90, t89 and t88)."""

    def test_a_reported_hang_ends_the_watch_after_its_own_window(self) -> None:
        class Tail:
            polls = 0

            def poll(self):
                Tail.polls += 1
                if Tail.polls == 2:
                    return [{"kind": "state", "turn": 90},
                            {"kind": "ai_phase_stall", "turn": 90, "waited": 30.5}]
                return []

        reason, elapsed, _ = self._run(
            Tail(), timeout_s=3600.0, poll_s=1.0, stall_s=420.0, ai_stall_s=240.0)
        self.assertTrue(reason.startswith(watch.AI_PHASE_STALL_REASON), reason)
        self.assertTrue(reason.startswith("stalled"), reason)
        self.assertGreater(elapsed, 240.0)
        self.assertLess(elapsed, 250.0)

    def test_a_slow_rival_turn_that_resumes_is_not_a_stall(self) -> None:
        class Tail:
            polls = 0

            def poll(self):
                Tail.polls += 1
                if Tail.polls == 2:
                    return [{"kind": "ai_phase_stall", "turn": 90, "waited": 30.5}]
                if Tail.polls == 100:
                    return [{"kind": "state", "turn": 91}]
                return []

        reason, elapsed, _ = self._run(
            Tail(), timeout_s=3600.0, poll_s=1.0, stall_s=420.0, ai_stall_s=240.0)
        # The later event cleared the report; only the ordinary silence
        # window ends the watch, 420 s after that event.
        self.assertEqual(reason, "stalled: no event for 420s")
        self.assertGreater(elapsed, 500.0)

    def test_without_the_window_a_reported_hang_waits_as_before(self) -> None:
        class Tail:
            polls = 0

            def poll(self):
                Tail.polls += 1
                return ([{"kind": "ai_phase_stall", "turn": 90}]
                        if Tail.polls == 2 else [])

        reason, elapsed, _ = self._run(
            Tail(), timeout_s=3600.0, poll_s=1.0, stall_s=420.0)
        self.assertEqual(reason, "stalled: no event for 420s")
        self.assertGreater(elapsed, 420.0)


#: The record the live seat wrote at 2026-11-15 07:27:34Z (civvis-20261115T071444Z
#: turn 159) and the two session rows before it, fields as relayed.
T159_UNANSWERED = {"kind": "deal_session", "phase": "unanswered", "queued": False,
                   "sent": True, "target": 4, "turn": 159, "unanswered": 1,
                   "why": "session_closed"}
T159_STALL = {"kind": "ai_phase_stall", "turn": 159, "waited": 30, "core_busy": False,
              "processing": False, "queued": False, "active_players": [4],
              "open_sessions": [], "visible": [], "held_locks": [], "lock_overflow": 0}


class HungRivalSessionsTest(RelayCadenceTest):
    """A stall report naming the rival of a dead deal session is not waited
    out; every other report keeps the caller's window."""

    def _tracker(self, *events):
        tracker = watch.HungRivalSessions()
        for event in events:
            tracker.note(event)
        return tracker

    def test_the_live_hang_of_turn_159_is_recognised(self) -> None:
        tracker = self._tracker(
            {"kind": "deal_session", "action": "EQUALIZE", "phase": "opening",
             "target": 4, "turn": 159},
            {"kind": "deal_session", "action": "EQUALIZE", "hold": 30, "phase": "asked",
             "sent": True, "session": 4, "target": 4, "turn": 159},
            T159_UNANSWERED)
        self.assertEqual(tracker.hung_after(T159_STALL), "unanswered/session_closed")
        self.assertEqual(tracker.window(T159_STALL), watch.AI_STALL_DEAD_SESSION_S)

    def test_a_refusal_whose_counter_never_came_is_recognised(self) -> None:
        tracker = self._tracker(
            {"kind": "deal_session", "phase": "counter_wait", "session": 4,
             "target": 4, "turn": 51, "hold": 4},
            {"kind": "deal_session", "phase": "closed", "target": 4, "turn": 51,
             "why": "counter_not_sent"})
        stall = dict(T159_STALL, turn=51)
        self.assertEqual(tracker.hung_after(stall), "closed/counter_not_sent")

    def test_a_declined_refusal_that_still_hangs_is_recognised(self) -> None:
        tracker = self._tracker(
            {"kind": "deal_session", "phase": "refusing", "session": 4,
             "target": 4, "turn": 51, "screen": "DiplomacyDealView"},
            {"kind": "deal_session", "phase": "closed", "target": 4, "turn": 51,
             "why": "rejected_working_deal", "closer": "game"})
        stall = dict(T159_STALL, turn=51)
        self.assertEqual(tracker.hung_after(stall), "closed/rejected_working_deal")
        self.assertEqual(tracker.window(stall), watch.AI_STALL_DEAD_SESSION_S)

    def test_every_other_report_keeps_the_callers_window(self) -> None:
        dead = self._tracker(T159_UNANSWERED)
        for name, tracker, stall in (
            ("no session this turn", self._tracker(), T159_STALL),
            ("a session that closed answered",
             self._tracker(dict(T159_UNANSWERED, phase="closed", why="answered")),
             T159_STALL),
            ("a counter that was answered",
             self._tracker(dict(T159_UNANSWERED, phase="closed", why="counter_answered")),
             T159_STALL),
            ("another rival's turn", dead, dict(T159_STALL, active_players=[2])),
            ("two active players", dead, dict(T159_STALL, active_players=[4, 2])),
            ("our own turn", dead, dict(T159_STALL, active_players=[0])),
            ("a busy core", dead, dict(T159_STALL, core_busy=True)),
            ("no core reading", dead, {k: v for k, v in T159_STALL.items()
                                       if k != "core_busy"}),
            ("the dead session was a turn earlier", dead, dict(T159_STALL, turn=160)),
            ("no active list", dead, dict(T159_STALL, active_players=None)),
            ("a boolean player", dead, dict(T159_STALL, active_players=[True])),
        ):
            with self.subTest(name):
                self.assertIsNone(tracker.hung_after(stall))
                self.assertIsNone(tracker.window(stall))

    def test_a_new_turn_forgets_the_last_turns_sessions(self) -> None:
        tracker = self._tracker(
            T159_UNANSWERED,
            {"kind": "deal_session", "phase": "closed", "target": 2, "turn": 160,
             "why": "answered"})
        self.assertIsNone(tracker.hung_after(dict(T159_STALL, turn=160)))
        self.assertIsNone(tracker.hung_after(T159_STALL))

    def test_rows_that_are_not_sessions_or_carry_no_rival_are_ignored(self) -> None:
        tracker = self._tracker(
            {"kind": "deal_active_hold", "phase": "holding", "target": 4, "turn": 159},
            {"kind": "deal_session", "phase": "unanswered", "turn": 159},
            {"kind": "deal_session", "phase": "unanswered", "target": "4", "turn": 159},
            "not an event")
        self.assertIsNone(tracker.hung_after(T159_STALL))

    def _tail(self, events, later=None):
        class Tail:
            polls = 0

            def poll(self):
                Tail.polls += 1
                if Tail.polls == 2:
                    return list(events)
                if later is not None and Tail.polls == later[0]:
                    return list(later[1])
                return []

        return Tail()

    def test_the_hang_behind_a_dead_session_ends_the_watch_in_seconds(self) -> None:
        tracker = watch.HungRivalSessions()
        tail = self._tail([T159_UNANSWERED, {"kind": "end_turn_wait", "turn": 159},
                           T159_STALL])
        now = {"t": 0.0}
        with patch.object(watch.time, "monotonic", lambda: now["t"]), \
             patch.object(watch.time, "sleep",
                          lambda s: now.__setitem__("t", now["t"] + s)), \
             patch.object(watch.env, "game_pids", lambda: [1]):
            reason = watch.follow(tail, on_event=tracker.note, timeout_s=3600.0,
                                  poll_s=0.25, stall_s=420.0, ai_stall_s=60.0,
                                  ai_stall_window=tracker.window)
        self.assertTrue(reason.startswith(watch.AI_PHASE_STALL_REASON), reason)
        self.assertIn("turn 159 had not advanced 5s after", reason)
        self.assertGreater(now["t"], watch.AI_STALL_DEAD_SESSION_S)
        self.assertLess(now["t"], watch.AI_STALL_DEAD_SESSION_S + 1.0)

    def test_a_report_without_a_dead_session_waits_the_callers_window(self) -> None:
        tracker = watch.HungRivalSessions()
        reason, elapsed, _ = self._run(
            self._tail([dict(T159_UNANSWERED, phase="closed", why="answered"),
                        T159_STALL]),
            timeout_s=3600.0, poll_s=0.25, stall_s=420.0, ai_stall_s=60.0,
            ai_stall_window=tracker.window)
        self.assertTrue(reason.startswith(watch.AI_PHASE_STALL_REASON), reason)
        self.assertIn("had not advanced 60s after", reason)
        self.assertGreater(elapsed, 60.0)
        self.assertLess(elapsed, 61.0)

    def test_a_record_inside_the_short_window_clears_the_report(self) -> None:
        tracker = watch.HungRivalSessions()
        now = {"t": 0.0}
        # Poll 2 is the stall; poll 10 (2 s later at 0.25 s a pass) is the
        # rival's turn going on after all.
        tail = self._tail([T159_UNANSWERED, T159_STALL],
                          later=(10, [{"kind": "state", "turn": 160}]))
        with patch.object(watch.time, "monotonic", lambda: now["t"]), \
             patch.object(watch.time, "sleep",
                          lambda s: now.__setitem__("t", now["t"] + s)), \
             patch.object(watch.env, "game_pids", lambda: [1]):
            reason = watch.follow(tail, on_event=tracker.note, timeout_s=3600.0,
                                  poll_s=0.25, stall_s=420.0, ai_stall_s=60.0,
                                  ai_stall_window=tracker.window)
        self.assertEqual(reason, "stalled: no event for 420s")
        self.assertGreater(now["t"], 420.0)

    def test_the_records_of_a_hung_game_do_not_clear_the_report(self) -> None:
        """Live civvis-20261115T071444Z-cont1, turn 175: the flush record and
        two HUD wakes arrived 150 s after the report and the old rule (any
        later event clears it) then waited on a hang for good."""
        stall = dict(T159_STALL, turn=175, active_players=[1])
        after = [{"kind": "ai_phase_stall_flush", "turn": 175},
                 {"kind": "controller_wake", "active": False, "frame": 1, "pending": 0,
                  "source": "TopPanel", "turn": 175},
                 {"kind": "ui_heartbeat", "frames": 600, "screen": "TopPanel"},
                 {"kind": "combat", "turn": 175, "our_turn": False},
                 {"kind": "order_verified", "turn": 174, "checked_on": 175}]
        # The report is poll 2; the later records land 10 s into a 60 s window.
        reason, elapsed, _ = self._run(
            self._tail([{"kind": "state", "turn": 175}, stall], later=(12, after)),
            timeout_s=3600.0, poll_s=1.0, stall_s=420.0, ai_stall_s=60.0)
        self.assertTrue(reason.startswith(watch.AI_PHASE_STALL_REASON), reason)
        self.assertIn("turn 175 had not advanced 60s after", reason)
        self.assertGreater(elapsed, 60.0)
        self.assertLess(elapsed, 63.0)

    def test_a_later_rival_resolves_only_the_current_warning(self) -> None:
        report = dict(T159_STALL, turn=103, run="slow", stall_id=1, active_players=[3])
        advanced = {"kind": "ai_phase_advanced", "run": "slow", "turn": 103,
                    "stall_id": 1, "why": "rival", "previous": 3, "rival": 4}

        def follow(*later):
            return self._run(self._tail([report], later=(12, later)),
                             timeout_s=3600, poll_s=1, stall_s=420, ai_stall_s=60)[:2]

        for update in (advanced, dict(advanced, why="congress"), dict(advanced, why="handback")):
            self.assertEqual(follow(update)[0], "stalled: no event for 420s")
        for changed in ({"turn": 102}, {"turn": 104}, {"turn": True}, {"run": "old"},
                        {"stall_id": None}, {"stall_id": True}, {"stall_id": 0}, {"stall_id": 2}):
            with self.subTest(changed):
                reason, elapsed = follow(dict(advanced, **changed))
                self.assertTrue(reason.startswith(watch.AI_PHASE_STALL_REASON), reason)
                self.assertLess(elapsed, 63)
        # A turn can stall twice. A late copy of the first receipt cannot
        # rescue the next seat or restart the first seat's deadline.
        reason, elapsed = follow(advanced, dict(report, stall_id=2, active_players=[4]), advanced)
        self.assertTrue(reason.startswith(watch.AI_PHASE_STALL_REASON), reason)
        self.assertGreater(elapsed, 70)
        self.assertLess(follow(report)[1], 63)
        self.assertEqual(follow(advanced, report)[0], "stalled: no event for 420s")

    def test_ordinary_same_turn_events_cannot_clear_the_report(self) -> None:
        stall = dict(T159_STALL, turn=175, active_players=[1])
        for name, later, cleared in (
            ("the next turn's board", {"kind": "state", "turn": 176}, True),
            ("the next turn's first small record", {"kind": "moves_restored", "turn": 176}, True),
            ("the same turn again", {"kind": "state", "turn": 175}, False),
            ("a record with no turn", {"kind": "autoclose", "screen": "InGamePopup"}, False),
            ("a boolean turn", {"kind": "turn", "turn": True}, False),
        ):
            with self.subTest(name):
                reason, elapsed, _ = self._run(
                    self._tail([{"kind": "state", "turn": 175}, stall], later=(12, [later])),
                    timeout_s=3600.0, poll_s=1.0, stall_s=420.0, ai_stall_s=60.0)
                if cleared:
                    self.assertEqual(reason, "stalled: no event for 420s")
                else:
                    self.assertTrue(reason.startswith(watch.AI_PHASE_STALL_REASON), reason)
                    self.assertLess(elapsed, 63.0)

    def test_a_locked_console_or_an_operator_pause_holds_the_window(self) -> None:
        """`pause_when` credits its time to the report as to every other clock."""
        stall = dict(T159_STALL, turn=175, active_players=[1])
        now = {"t": 0.0}
        tail = self._tail([{"kind": "state", "turn": 175}, stall])
        with patch.object(watch.time, "monotonic", lambda: now["t"]), \
             patch.object(watch.time, "sleep",
                          lambda s: now.__setitem__("t", now["t"] + s)), \
             patch.object(watch.env, "game_pids", lambda: [1]):
            reason = watch.follow(tail, on_event=lambda _e: None, timeout_s=3600.0,
                                  poll_s=1.0, stall_s=420.0, ai_stall_s=60.0,
                                  pause_when=lambda: 10.0 <= now["t"] < 310.0)
        self.assertTrue(reason.startswith(watch.AI_PHASE_STALL_REASON), reason)
        self.assertGreater(now["t"], 360.0)
        self.assertLess(now["t"], 364.0)

    def test_the_window_is_only_ever_shortened_and_never_armed_from_off(self) -> None:
        stall = [{"kind": "ai_phase_stall", "turn": 90}]
        reason, elapsed, _ = self._run(
            self._tail(stall), timeout_s=3600.0, poll_s=1.0, stall_s=420.0,
            ai_stall_s=60.0, ai_stall_window=lambda _event: 900.0)
        self.assertIn("had not advanced 60s after", reason)
        reason, elapsed, _ = self._run(
            self._tail(stall), timeout_s=3600.0, poll_s=1.0, stall_s=420.0,
            ai_stall_s=60.0, ai_stall_window=lambda _event: -1.0)
        self.assertIn("had not advanced 60s after", reason)
        reason, elapsed, _ = self._run(
            self._tail(stall), timeout_s=3600.0, poll_s=1.0, stall_s=420.0,
            ai_stall_window=lambda _event: 5.0)
        self.assertEqual(reason, "stalled: no event for 420s")

    def test_a_second_report_gets_its_own_window(self) -> None:
        """A short window chosen for one report does not leak into the next."""
        tracker = watch.HungRivalSessions()
        # Stall with a dead session, cleared 2 s later; then a plain stall.
        tail = self._tail([T159_UNANSWERED, T159_STALL],
                          later=(10, [{"kind": "state", "turn": 160},
                                      dict(T159_STALL, turn=160)]))
        now = {"t": 0.0}
        with patch.object(watch.time, "monotonic", lambda: now["t"]), \
             patch.object(watch.time, "sleep",
                          lambda s: now.__setitem__("t", now["t"] + s)), \
             patch.object(watch.env, "game_pids", lambda: [1]):
            reason = watch.follow(tail, on_event=tracker.note, timeout_s=3600.0,
                                  poll_s=0.25, stall_s=420.0, ai_stall_s=60.0,
                                  ai_stall_window=tracker.window)
        self.assertIn("had not advanced 60s after", reason)
        self.assertGreater(now["t"], 62.0)


class StallHandoffTest(unittest.TestCase):
    """The marker that tells the climb a quickly-ended attempt was frozen."""

    def test_the_marker_is_the_one_the_climb_and_the_watchdog_use(self) -> None:
        import civ6_civvis_climb as climb
        self.assertEqual(watch.STALL_HANDOFF_MARKER, climb.WEDGE_HANDOFF_MARKER)
        script = (Path(__file__).resolve().parent / "ops"
                  / "civvis-agent-wedge-watchdog.sh").read_text()
        self.assertIn(f":-{watch.STALL_HANDOFF_MARKER}}}", script)

    def test_the_climb_reads_the_harness_marker_as_frozen_at_any_staleness(self) -> None:
        import civ6_civvis_climb as climb

        class Exited:
            def wait(self, timeout=None):
                return 0

        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root / "run").mkdir()
            (root / "run" / "events.jsonl").write_text(
                json.dumps({"kind": "turn", "turn": 159}) + "\n")
            original = climb.RUN_ROOT
            climb.RUN_ROOT = root
            try:
                # No marker and a fresh turn: the exit is a finished game.
                self.assertEqual(climb.wait_watching_the_turn(
                    Exited(), "run", 1000.0, 900.0,
                    locked_probe=lambda: False, paused_probe=lambda: False), "exited")
                reason = (f"{watch.AI_PHASE_STALL_REASON}: turn 159 had not advanced "
                          "5s after the game reported a hung rival turn")
                marker = watch.write_stall_handoff(root / "run", "run", 159, reason)
                self.assertEqual(marker.name, climb.WEDGE_HANDOFF_MARKER)
                self.assertEqual(climb.wedge_handoff("run"), {
                    "tag": "run", "turn": 159, "reason": reason, "by": "civ6_play",
                    "utc": json.loads(marker.read_text())["utc"]})
                self.assertEqual(climb.wait_watching_the_turn(
                    Exited(), "run", 1000.0, 900.0,
                    locked_probe=lambda: False, paused_probe=lambda: False), "frozen")
            finally:
                climb.RUN_ROOT = original

    def test_an_existing_marker_is_left_alone(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            run = Path(temporary)
            first = '{"tag":"run","turn":88,"reason":"NO GAME PROGRESS","utc":"x"}\n'
            (run / watch.STALL_HANDOFF_MARKER).write_text(first)
            watch.write_stall_handoff(run, "run", 90, "later")
            self.assertEqual((run / watch.STALL_HANDOFF_MARKER).read_text(), first)
            self.assertEqual([p.name for p in run.iterdir()],
                             [watch.STALL_HANDOFF_MARKER])

    def test_an_unreadable_turn_is_recorded_as_none(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            marker = watch.write_stall_handoff(Path(temporary), "run", True, "r")
            self.assertIsNone(json.loads(marker.read_text())["turn"])


class ProjectionTest(unittest.TestCase):
    """`turns_left_seconds` is the whole decision, so test it on its own."""

    def test_it_reports_the_time_the_remaining_turns_should_take(self) -> None:
        # 100 turns in 200 s is 2 s a turn; 50 turns are left.
        self.assertEqual(
            watch.turns_left_seconds(1, 0.0, 101, 200.0, 151), 100.0)

    def test_a_run_past_its_finish_line_has_nothing_left_to_project(self) -> None:
        self.assertEqual(watch.turns_left_seconds(1, 0.0, 260, 100.0, 250), 0.0)

    def test_nothing_is_projected_without_two_turns_to_measure(self) -> None:
        """One turn is a point, not a rate, and setup has not even that."""
        self.assertIsNone(watch.turns_left_seconds(None, 0.0, None, 0.0, 250))
        self.assertIsNone(watch.turns_left_seconds(7, 5.0, 7, 5.0, 250))

    def test_no_finish_line_means_no_projection(self) -> None:
        self.assertIsNone(watch.turns_left_seconds(1, 0.0, 101, 200.0, None))


class ProgressBudgetTest(unittest.TestCase):
    """The three runs cut short on 2026-08-10/11, and the ones that deserve it."""

    class Rising:
        """Advances one turn per poll, forever."""

        def __init__(self, start=0):
            self.turn = start

        def poll(self):
            self.turn += 1
            return [{"kind": "turn", "turn": self.turn}]

    @staticmethod
    def _fake_clock():
        """A clock that moves only when the loop sleeps.

        ⚠ Real time makes these tests both slow and a coin toss: a run scripted
        to reach its finish line in 40 polls of 1 ms may or may not beat a 50 ms
        budget depending on the machine. With the clock pinned to `poll_s`, "the
        budget expired at poll 5" is a fact rather than a hope.
        """
        now = {"t": 0.0}
        return (lambda: now["t"]), (lambda s: now.__setitem__("t", now["t"] + s))

    def _follow(self, tail, **kw):
        monotonic, sleep = self._fake_clock()
        with patch.object(watch.time, "monotonic", monotonic), \
             patch.object(watch.time, "sleep", sleep), \
             patch.object(watch.env, "game_pids", return_value=[1]):
            return watch.follow(tail, on_event=lambda _e: None, poll_s=1.0,
                                stall_s=None, frozen_s=None, **kw)

    def test_a_run_that_can_still_reach_its_limit_is_given_the_time(self) -> None:
        """Turn 209 of 250 with the clock up: fifteen more minutes, not a kill.

        One turn a second, a 5 s budget and a finish line at turn 40. The old
        loop returned "timeout" at t=5 however healthy the run was. Projected
        from the rate actually managed, turn 40 arrives at t=39, inside a 60 s
        ceiling -- so the run keeps going and ends on its OWN terms.
        """
        reason = self._follow(
            self.Rising(), timeout_s=5.0, ceiling_s=60.0, finish_turn=40,
            stop_when=lambda event: event.get("turn", 0) >= 40)
        self.assertEqual(reason, "stopped")

    def test_a_run_that_cannot_get_there_is_still_stopped_on_time(self) -> None:
        """A game at turn 60 after two hours is not going to finish.

        This is the case the wall clock is FOR and it has to keep working: at
        one turn a second a finish line a million turns away does not fit under
        any ceiling, so the budget expires exactly as it used to.
        """
        reason = self._follow(self.Rising(), timeout_s=5.0, ceiling_s=600.0,
                              finish_turn=10 ** 6)
        self.assertEqual(reason, "timeout")

    def test_without_a_ceiling_the_budget_is_exactly_what_it_was(self) -> None:
        """The default must not be able to change any existing caller.

        `ceiling_s` defaults to `timeout_s`, so there is no room to extend into
        and every projection is refused -- whatever `finish_turn` says.
        """
        reason = self._follow(self.Rising(), timeout_s=5.0, finish_turn=40)
        self.assertEqual(reason, "timeout")

    def test_a_stalled_run_is_never_bought_more_time(self) -> None:
        """Extensions are for slow runs, not dead ones.

        A wedged game emits its turn forever without advancing. The rate stops
        with it, the projected finish runs off past any ceiling, and the frozen
        watchdog still gets it -- the ceiling must not become a way to sit in
        front of a wedge for longer than the old budget allowed.
        """
        batches = [[{"kind": "turn", "turn": 209}]] + \
                  [[{"kind": "state", "turn": 209}]] * 400
        monotonic, sleep = self._fake_clock()
        with patch.object(watch.time, "monotonic", monotonic), \
             patch.object(watch.time, "sleep", sleep), \
             patch.object(watch.env, "game_pids", return_value=[1]):
            reason = watch.follow(FakeTail(batches), timeout_s=5.0,
                                  on_event=lambda _e: None, poll_s=1.0,
                                  stall_s=None, frozen_s=3.0,
                                  finish_turn=250, ceiling_s=600.0)
        self.assertTrue(reason.startswith("stalled"), reason)
        self.assertIn("209", reason)


class FrozenFollowTest(unittest.TestCase):
    def test_frozen_turn_is_caught_while_events_keep_arriving(self) -> None:
        test_a_frozen_turn_is_caught_even_though_events_keep_arriving()

    def test_advancing_turn_is_never_called_frozen(self) -> None:
        test_a_run_whose_turn_is_advancing_is_never_called_frozen()

    def test_setup_without_a_turn_is_not_called_frozen(self) -> None:
        test_setup_emits_no_turn_and_must_not_be_killed()

    def test_silence_keeps_its_independent_watchdog(self) -> None:
        test_silence_is_still_caught_by_its_own_watchdog()


if __name__ == "__main__":
    failures = 0
    for name, fn in sorted(globals().items()):
        if name.startswith("test_") and callable(fn):
            started = time.time()
            try:
                fn()
                print(f"PASS {name}  ({time.time() - started:.2f}s)")
            except AssertionError as exc:
                failures += 1
                print(f"FAIL {name}: {exc}")
    raise SystemExit(1 if failures else 0)

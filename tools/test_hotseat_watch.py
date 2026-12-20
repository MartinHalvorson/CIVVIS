#!/usr/bin/env python3
"""`hotseat_watch.py` groups a watched hotseat game's records by turn and seat, and times its chapters."""

from __future__ import annotations

import contextlib
import io
import json
import re
import sys
import tempfile
import unittest
from datetime import datetime, timezone
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import hotseat_watch  # noqa: E402

TAG = "hs-watch"
#: The fixture's first record, on the wall clock.
T0 = datetime(2026, 12, 3, 5, 0, 0, tzinfo=timezone.utc).timestamp()
MOD = Path(__file__).resolve().parent / "civ6_control" / "mod" / "CivvisWatch.lua"


def stamp(offset: float) -> str:
    """The relay's receipt stamp `offset` seconds after T0."""
    when = datetime.fromtimestamp(T0 + offset, timezone.utc)
    return when.strftime("%Y-%m-%dT%H:%M:%S.%f")[:-3] + "Z"


def record(kind: str, offset: float | None, **fields) -> dict:
    row = {"kind": kind, "ctx": "watch", "run": TAG, **fields}
    if offset is not None:
        row["relay_utc"] = stamp(offset)
    return row


def seat_turn(pid: int, turn: int, name: str, offset: float, person: bool = False, **fields) -> dict:
    fields = {"moved": 1, "new": 0, "lost": 0, "research": "Pottery", "civic": None,
              "policies_in": [], "policies_out": [], "founded": [], "builds": [],
              "diplomacy": [], **fields}
    line = f"{name}: researching {fields['research']} · units: {fields['moved']} moved, 0 new, 0 lost"
    return record("watch_seat_turn", offset, pid=pid, turn=turn, person=person, line=line, **fields)


def person_turn(turn: int, offset: float) -> dict:
    """The autoclose context's record of the person's turn beginning."""
    return {"kind": "hotseat_turn", "ctx": "autoclose", "run": TAG, "phase": "begin", "player": 0,
            "human": True, "civvis": False, "turn": turn, "ui": 100.0 + offset,
            "relay_utc": stamp(offset)}


def game() -> list[dict]:
    """A person on seat 0 and two CIVVIS seats, two turns, written as the relay writes them."""
    return [
        {"kind": "hotseat_armed", "ctx": "autoclose", "run": TAG, "relay_utc": stamp(0)},
        record("watch_armed", 0.5, pace=1.5, budget=75, round=True, seats=[1, 2], people=[0]),
        person_turn(1, 10),
        record("watch_beat", 14, pid=0, turn=1, text="Research: Pottery", mine=True),
        seat_turn(0, 1, "Ada", 30, person=True),
        record("watch_seat_begin", 31, pid=1, turn=1, banner="Turn 1 · Hammurabi of Babylon · CIVVIS 1 (holy)"),
        record("watch_beat", 31.2, pid=1, turn=1, text="Research: Mining"),
        record("watch_beat", 33, pid=1, turn=1, text="Policies: slots Discipline", card="Policies"),
        record("watch_action", 35, pid=1, unit=65536, verb="MOVE_TO", at=[3, 4], to=[5, 4],
               text="Warrior moves 2 tiles"),
        seat_turn(1, 1, "Babylon", 40),
        record("watch_seat_begin", 41, pid=2, turn=1, banner="Turn 1 · Cleopatra of Egypt · CIVVIS 2 (jack)"),
        record("watch_action", 42, pid=2, unit=131072, verb="FOUND_CITY", at=[9, 9], to=[-1, -1],
               text="Settler founds a city"),
        seat_turn(2, 1, "Egypt", 45, diplomacy=["Sends an envoy to Geneva"]),
        person_turn(2, 3700),
        record("watch_round", 3700.2, turn=1, seats=3,
               lines=["Ada: researching Pottery", "Babylon: researching Mining", "Egypt: founded Thebes"]),
        record("watch_seat_begin", 3725, pid=1, turn=2, banner="Turn 2 · Hammurabi of Babylon · CIVVIS 1 (holy)"),
        record("watch_action", 3726, pid=1, unit=65536, verb="FORTIFY", at=[5, 4], to=[-1, -1],
               text="Warrior fortifies"),
    ]


def write_run(root: Path, rows: list, extra_lines: list[str] = (), config: dict | None = None) -> Path:
    (root / "config.json").write_text(json.dumps(config if config is not None else {
        "RunTag": TAG, "HotseatSeats": [1, 2], "HotseatHumanSeats": [0], "HotseatPersonName": "Ada",
        "HotseatNames": {"0": "Ada", "1": "CIVVIS 1", "2": "CIVVIS 2"}}))
    lines = [json.dumps(row, sort_keys=True) for row in rows] + list(extra_lines)
    (root / "events.jsonl").write_text("\n".join(lines) + "\n")
    return root


def run_main(*argv) -> tuple[int, str]:
    out = io.StringIO()
    with contextlib.redirect_stdout(out):
        code = hotseat_watch.main([str(arg) for arg in argv])
    return code, out.getvalue()


class Grouping(unittest.TestCase):
    def setUp(self):
        self.holder = tempfile.TemporaryDirectory()
        self.root = write_run(Path(self.holder.name), game())
        self.watch = hotseat_watch.Watch(self.root)

    def tearDown(self):
        self.holder.cleanup()

    def test_turns_hold_their_seats_in_seat_order(self):
        turns = self.watch.turn_list()
        self.assertEqual([t["turn"] for t in turns], [1, 2])
        self.assertEqual([s["pid"] for s in turns[0]["seats"]], [0, 1, 2])
        self.assertEqual([s["pid"] for s in turns[1]["seats"]], [1])

    def test_each_seat_has_its_own_actions_in_the_order_shown(self):
        seats = {s["pid"]: s for s in self.watch.turn_list(1)[0]["seats"]}
        self.assertEqual([a["text"] for a in seats[1]["actions"]],
                         ["Research: Mining", "Policies: slots Discipline", "Warrior moves 2 tiles"])
        self.assertEqual(seats[1]["actions"][1]["card"], "Policies")
        self.assertEqual(seats[1]["actions"][2]["verb"], "MOVE_TO")
        self.assertEqual(seats[1]["actions"][2]["to"], [5, 4])
        self.assertEqual([a["text"] for a in seats[2]["actions"]], ["Settler founds a city"])

    def test_camera_changes_are_per_seat_and_do_not_add_actions_or_chapters(self):
        rows = game()
        rows[8:8] = [record("watch_camera", 34, turn=1, pid=1, center=[4, 5], zoom=0.84),
                     record("watch_camera", 34.5, turn=1, pid=1, center=[3])]
        watch = hotseat_watch.Watch(write_run(self.root, rows))
        seats = watch.as_json(1)["turns"][0]["seats"]
        self.assertEqual(seats[1]["camera"], [{"at": 34.0, "center": [4, 5], "zoom": 0.84}])
        self.assertNotIn("camera", seats[2])
        self.assertNotIn("camera", watch.turn_list(2)[0]["seats"][0])
        self.assertEqual(seats[1]["actions"], self.watch.turn_list(1)[0]["seats"][1]["actions"])
        self.assertEqual(watch.chapter_list(), self.watch.chapter_list())

    def test_an_action_without_a_turn_belongs_to_its_seats_latest_banner(self):
        """`watch_action` carries no turn: seat 1's turn-2 fortify is not turn 1's."""
        turn2 = self.watch.turn_list(2)[0]["seats"][0]
        self.assertEqual([a["text"] for a in turn2["actions"]], ["Warrior fortifies"])

    def test_an_action_before_any_banner_is_dropped_not_misfiled(self):
        rows = [record("watch_action", 1, pid=1, verb="SKIP_TURN", text="Warrior holds its ground")] + game()
        write_run(self.root, rows)
        watch = hotseat_watch.Watch(self.root)
        texts = [a["text"] for t in watch.turn_list() for s in t["seats"] for a in s["actions"]]
        self.assertNotIn("Warrior holds its ground", texts)

    def test_the_summary_keeps_every_field_diplomacy_included(self):
        seats = {s["pid"]: s for s in self.watch.turn_list(1)[0]["seats"]}
        self.assertEqual(seats[2]["summary"]["diplomacy"], ["Sends an envoy to Geneva"])
        self.assertEqual(seats[2]["name"], "Egypt")
        self.assertEqual(seats[1]["banner"], "Turn 1 · Hammurabi of Babylon · CIVVIS 1 (holy)")

    def test_the_round_panel_lines_go_to_the_turn_they_describe(self):
        self.assertEqual(self.watch.turns[1]["round"]["lines"][2], "Egypt: founded Thebes")
        self.assertIsNone(self.watch.turns[2]["round"])

    def test_the_report_prints_side_by_side_then_actions(self):
        code, text = run_main(self.root, "--turn", 1)
        self.assertEqual(code, 0)
        side = text.index("side by side")
        self.assertLess(side, text.index("[seat 0, person] Ada: researching Pottery"))
        self.assertLess(text.index("[seat 2, CIVVIS] Egypt"), text.index("Turn 1 · Hammurabi of Babylon"))
        self.assertLess(text.index("Turn 1 · Hammurabi of Babylon"), text.index("- Warrior moves 2 tiles"))
        self.assertIn("* Policies: slots Discipline [Policies]", text)
        self.assertNotIn("Warrior fortifies", text, "--turn 1 keeps turn 1 only")

    def test_json_carries_the_same_structure(self):
        code, text = run_main(self.root, "--json")
        self.assertEqual(code, 0)
        data = json.loads(text)
        self.assertTrue(data["watched"])
        self.assertEqual(data["armed"]["seats"], [1, 2])
        self.assertEqual([t["turn"] for t in data["turns"]], [1, 2])
        self.assertEqual(len(data["chapters"]), 5)


class ThePersonsSeat(unittest.TestCase):
    def test_the_persons_turn_is_a_seat_with_their_own_beats(self):
        with tempfile.TemporaryDirectory() as holder:
            watch = hotseat_watch.Watch(write_run(Path(holder), game()))
            person = watch.turn_list(1)[0]["seats"][0]
            self.assertTrue(person["person"])
            self.assertEqual(person["name"], "Ada")
            self.assertEqual([a["text"] for a in person["actions"]], ["Research: Pottery"])
            self.assertTrue(person["actions"][0]["mine"])
            self.assertEqual(person["begin"], 10.0, "the person's turn begins at their hotseat_turn")
            code, text = run_main(holder, "--turn", 1)
            self.assertIn("Turn 1 · Ada (person)", text)

    def test_a_person_seat_known_only_from_its_summary(self):
        """No config seat list and no beats: `person: true` alone marks it."""
        with tempfile.TemporaryDirectory() as holder:
            rows = [seat_turn(3, 7, "Rome", 1, person=True), seat_turn(1, 7, "Babylon", 2)]
            watch = hotseat_watch.Watch(write_run(Path(holder), rows, config={}))
            seats = {s["pid"]: s for s in watch.turn_list()[0]["seats"]}
            self.assertTrue(seats[3]["person"])
            self.assertFalse(seats[1]["person"])
            self.assertEqual(seats[3]["name"], "Rome")


class Chapters(unittest.TestCase):
    def test_chapters_are_timed_from_the_first_record(self):
        with tempfile.TemporaryDirectory() as holder:
            watch = hotseat_watch.Watch(write_run(Path(holder), game()))
            self.assertEqual(watch.clock, "relay")
            self.assertEqual(watch.chapter_lines(), [
                "0:00:00 Start",
                "0:00:10 Turn 1 · Ada",
                "0:00:31 Turn 1 · Hammurabi of Babylon · CIVVIS 1 (holy)",
                "0:00:41 Turn 1 · Cleopatra of Egypt · CIVVIS 2 (jack)",
                "1:01:40 Turn 2 · Ada",
                "1:02:05 Turn 2 · Hammurabi of Babylon · CIVVIS 1 (holy)",
            ])
            code, text = run_main(holder, "--chapters", "--turn", 2)
            self.assertEqual(code, 0)
            self.assertTrue(text.startswith("# t0 2026-12-03T05:00:00.000Z"), text)
            self.assertEqual(text.splitlines()[1:], [
                "0:00:00 Start", "1:01:40 Turn 2 · Ada",
                "1:02:05 Turn 2 · Hammurabi of Babylon · CIVVIS 1 (holy)"])

    def test_no_start_line_when_the_first_chapter_is_at_zero(self):
        rows = [record("watch_seat_begin", 0.4, pid=1, turn=1, banner="Turn 1 · Babylon · CIVVIS 1")]
        with tempfile.TemporaryDirectory() as holder:
            watch = hotseat_watch.Watch(write_run(Path(holder), rows))
            self.assertEqual(watch.chapter_lines(), ["0:00:00 Turn 1 · Babylon · CIVVIS 1"])

    def test_without_receipt_stamps_the_mods_clock_is_used(self):
        rows = [record("watch_seat_begin", None, pid=1, turn=4, banner="Turn 4 · A", t=500),
                record("watch_seat_begin", None, pid=2, turn=4, banner="Turn 4 · B", t=590)]
        with tempfile.TemporaryDirectory() as holder:
            watch = hotseat_watch.Watch(write_run(Path(holder), rows))
            self.assertEqual(watch.clock, "mod")
            self.assertEqual(watch.chapter_lines(), ["0:00:00 Turn 4 · A", "0:01:30 Turn 4 · B"])


class EdgeCases(unittest.TestCase):
    def test_a_run_with_no_watch_records_says_so_and_succeeds(self):
        rows = [person_turn(1, 5), {"kind": "hotseat_cover", "ctx": "cover", "run": TAG, "up": True}]
        with tempfile.TemporaryDirectory() as holder:
            write_run(Path(holder), rows)
            code, text = run_main(holder)
            self.assertEqual(code, 0)
            self.assertIn("no watch records", text)
            code, text = run_main(holder, "--chapters")
            self.assertEqual(code, 0)
            self.assertIn("no watch records", text)
            code, text = run_main(holder, "--json")
            self.assertEqual(code, 0)
            self.assertFalse(json.loads(text)["watched"])
            self.assertEqual(json.loads(text)["turns"], [])
            self.assertEqual(json.loads(text)["chapters"], [], "the person's turns alone are no watch")

    def test_an_empty_run_directory_is_not_an_error(self):
        with tempfile.TemporaryDirectory() as holder:
            code, text = run_main(holder)
            self.assertEqual(code, 0)
            self.assertIn("no watch records", text)

    def test_a_missing_run_is_an_error(self):
        with tempfile.TemporaryDirectory() as holder:
            err = io.StringIO()
            with contextlib.redirect_stderr(err):
                code, _ = run_main(Path(holder) / "nope")
            self.assertEqual(code, 2)

    def test_malformed_lines_are_skipped_and_counted(self):
        junk = ['{"kind": "watch_beat", "pid": 1, "tu', "not json at all", "[1, 2, 3]", "", "null"]
        with tempfile.TemporaryDirectory() as holder:
            watch = hotseat_watch.Watch(write_run(Path(holder), game(), junk))
            self.assertEqual(watch.skipped, 4)
            self.assertEqual([t["turn"] for t in watch.turn_list()], [1, 2])
            code, text = run_main(holder)
            self.assertEqual(code, 0)
            self.assertIn("4 unreadable line(s) skipped", text)

    def test_fields_of_the_wrong_type_do_not_break_the_report(self):
        rows = [record("watch_seat_begin", 1, pid="1", turn=3.0, banner=None),
                record("watch_beat", 2, pid=1, turn=3, text=None),
                record("watch_seat_turn", 3, pid=1, turn=3, line=None, founded="Ur", builds=None),
                record("watch_round", 4, turn=3, lines="one line")]
        with tempfile.TemporaryDirectory() as holder:
            write_run(Path(holder), rows)
            code, text = run_main(holder)
            self.assertEqual(code, 0)
            self.assertIn("founded Ur", text)
            self.assertIn("Turn 3 · CIVVIS 1", text)


class TheModWritesWhatThisReads(unittest.TestCase):
    """Discovered, not listed: the kinds the overlay reports are the kinds this
    reads, and `watch_seat_turn`'s fields are the ones it prints."""

    def test_every_watch_kind_the_mod_reports_is_read_here(self):
        source = MOD.read_text(encoding="utf-8")
        reported = set(re.findall(r'W\.report\("(watch_[a-z_]+)"', source))
        self.assertGreaterEqual(len(reported), 5, "the scrape found the mod's reports")
        self.assertEqual(sorted(reported - set(hotseat_watch.WATCH_KINDS)), [],
                         "the overlay reports a kind this report ignores")
        self.assertEqual(sorted(set(hotseat_watch.WATCH_KINDS) - reported), [],
                         "this reads a kind the overlay no longer reports")

    def test_the_seat_turn_fields_read_here_are_reported(self):
        source = MOD.read_text(encoding="utf-8")
        call = source[source.index('W.report("watch_seat_turn"'):]
        call = call[:call.index("});") + 3]
        fields = set(re.findall(r'\{ "([a-z_]+)",', call))
        for field in ("pid", "turn", "person", "line", "moved", "new", "lost", "research", "civic",
                      *hotseat_watch.LIST_FIELDS):
            self.assertIn(field, fields)


if __name__ == "__main__":
    unittest.main()

"""Exercise the lab-only visibility observer against Lua 5.1 and captured events."""
import json
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest
import zlib

from civ6_embedded_orders import lua_command
import workshop_sight as sight


class SightTests(unittest.TestCase):
    def setUp(self):
        self.log = Path(self.enterContext(tempfile.TemporaryDirectory())) / "Automation.log"

    def frame(self, seat=1, index=0, how="PlayersVisibility"):
        plots = [dict(x=2, y=7, vis=True), dict(x=3, y=7)]
        foreign = dict(x=2, y=7, id=44)
        header = dict(seat=seat, turn=8, frame=index)
        tiles = dict(kind="tiles", turn=8, frame=index, chunk=1, plots=plots)
        board = dict(kind="state", turn=8, frame=index, rivals=[dict(player=4, units=[foreign])],
                     minors=[dict(player=62, units=[foreign])], hostiles=[dict(foreign, player=63)])

        def encode(value):
            return json.dumps(value, ensure_ascii=False).encode()

        raw = [encode(header)]
        if not index:
            raw.append(encode(dict(kind="revealed_api", how=how)))
        raw.extend([encode(tiles), encode(board)])
        prefix = f"{sight.PREFIX}{seat} 8 {index} "
        records = (f"{prefix}tiles {len(raw[-2])} {zlib.adler32(raw[-2])} 1 2 1\n"
                   f"{prefix}state {len(raw[-1])} {zlib.adler32(raw[-1])} 1 1 1\n")
        return (b"\n".join(raw) + b"\n", b""), records

    def test_every_packet_including_replans_and_separate_seats(self):
        a, left = self.frame()
        b, right = self.frame(2)
        c, again = self.frame(index=1)
        self.log.write_text(left + right + "other messages\n" + again)
        result = sight.verify(self.log, {1: [a, c], 2: [b]})
        self.assertEqual(result[2], dict(plots=2, visible=1, remembered=1, boards=1,
                                         rivals=1, minors=1, hostiles=1))
        self.assertEqual(result[1], {k: v * 2 for k, v in result[2].items()})

    def test_reject_missing_extra_wrong_seat_wrong_frame_or_failed_receipts(self):
        frame, good = self.frame()
        for bad in ("", good + good, good.splitlines()[0], good.replace("1 8 0", "3 8 0"),
                    good.replace("8 0 state", "8 1 state"), good.replace(" 1 2 1", " 1 2 2"),
                    good.replace(" 1 1 1", " 1 -1 1"), good.replace(" 1 2 1", " unrevealed"),
                    good.replace(" 1 1 1", " hostile"), good + sight.PREFIX + "error\n"):
            self.log.write_text(bad)
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                sight.verify(self.log, {1: [frame]})

    def test_reject_changed_coordinates_of_the_same_length_and_wrong_decision(self):
        (frame, answer), log = self.frame()
        self.log.write_text(log)
        for old, new in [(b'"x": 2', b'"x": 5'), (b'"id": 44', b'"id": 45'), (b'"turn": 8', b'"turn": 7')]:
            other = frame.replace(old, new, 1)
            self.assertNotEqual(other, frame)
            with self.subTest(change=new), self.assertRaises(ValueError):
                sight.verify(self.log, {1: [(other, answer)]})

    def test_host_receipts_are_required_alongside_the_seats_own_api_selection(self):
        for how in ("plot", "none", None):
            frame, good = self.frame(how=how)
            self.log.write_text(good)
            with self.subTest(how=how), self.assertRaises(ValueError):
                sight.verify(self.log, {1: [frame]})

    def observations(self, events):
        program = """
local seat, hidden, spy = 1, false, false
Automation = { Log = function(text) io.write(text) end }
local unit = { GetX = function() return 2 end, GetY = function() return 7 end }
UnitManager = { GetUnit = function(owner, id)
    if owner ~= 1 and id == 44 then return unit end
end }
PlayersVisibility = {[seat] = {
    IsRevealed = function(_, x) return not hidden or x == 2 end,
    IsVisible = function(_, x) return x == 2 end,
    IsUnitVisible = function(_, u) return not spy and u == unit end,
}}
local w = {events={}}
local function observe(kind, payload, line)
    w.events[#w.events + 1] = line
""" + sight.TRACE + """
end
local plots = {{x=2, y=7, vis=true}, {x=3, y=7}}
local packet = {turn=8, chunk=1, plots=plots}
""" + events
        run = subprocess.run([lua_command(), "-"], input=program, text=True, capture_output=True, check=True)
        return run.stdout.splitlines()

    @unittest.skipUnless(shutil.which("lua5.1"), "requires Lua 5.1")
    def test_failed_tile_check_still_surfaces_without_another_board(self):
        seen = self.observations("""
hidden = true
observe("tiles", packet, "abc")
PlayersVisibility = nil
observe("tiles", packet, "abc")
""")
        self.assertEqual(seen, [sight.PREFIX + "1 8 0 tiles 3 38600999 unrevealed", sight.PREFIX + "error"])

    @unittest.skipUnless(shutil.which("lua5.1"), "requires Lua 5.1")
    def test_last_turn_can_end_between_a_tile_update_and_the_next_board(self):
        # Deity start and reload both closed seat 3 on turn 4 after a
        # one-tile update for frame 2. The last request was frame 1.
        seen = self.observations("""
observe("tiles", packet, "abc")
observe("state", {turn=8}, "ab")
assert(table.concat(w.events, "\\n") == "abc\\nab")
w.events = {}
packet.frame = 2
observe("tiles", packet, "abc")
""")
        self.assertEqual(seen, [sight.PREFIX + "1 8 0 tiles 3 38600999 1 2 1",
                                sight.PREFIX + "1 8 0 state 2 19267780 0 0 0"])

    @unittest.skipUnless(shutil.which("lua5.1"), "requires Lua 5.1")
    def test_late_tile_follows_its_packet_with_the_original_sight(self):
        seen = self.observations("""
packet.frame = 2
observe("tiles", packet, "abc")
hidden = true
local late = w.events
w.events = {}
observe("state", {turn=9}, "ab")
w.events = late
observe("state", {turn=9}, "ab")
assert(table.concat(w.events, "\\n") == "abc\\nab")
""")
        self.assertEqual(seen, [sight.PREFIX + "1 9 0 state 2 19267780 0 0 0",
                                sight.PREFIX + "1 8 2 tiles 3 38600999 1 2 1",
                                sight.PREFIX + "1 9 0 state 2 19267780 0 0 0"])

    @unittest.skipUnless(shutil.which("lua5.1"), "requires Lua 5.1")
    def test_real_observer_checks_tile_sight_and_individual_unit_sight(self):
        seen = self.observations("""
observe("tiles", packet, "abc")
hidden = true
observe("tiles", packet, "abc")
hidden = false
plots[2].vis = true
observe("tiles", packet, "abc")
local other = {x=2,y=7,id=44,player=63}
local board = {turn=8, frame=1, hostiles={other}, rivals={{player=4,units={other}}}}
observe("state", board, "ab")
spy = true
observe("state", board, "ab")
board.hostiles = nil
observe("state", board, "ab")
spy = false
other.y = 6
observe("state", board, "ab")
PlayersVisibility = nil
observe("state", board, "ab")
""")
        self.assertEqual(seen, [sight.PREFIX + row for row in (
            "1 8 0 tiles 3 38600999 1 2 1", "1 8 0 tiles 3 38600999 unrevealed", "1 8 0 tiles 3 38600999 visibility",
            "1 8 1 state 2 19267780 1 0 1", "1 8 1 state 2 19267780 hostile", "1 8 1 state 2 19267780 -1 0 0",
            "1 8 1 state 2 19267780 -1 0 0", "error")])

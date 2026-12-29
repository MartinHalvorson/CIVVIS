"""Exercise the real Lua 5.1 tap independently of the Rust and Lua planners."""
from __future__ import annotations

import json
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

from civ6_embedded_orders import lua_command
import workshop_dispatch as dispatch


def decision(turn, rows, *, seat=1, frame=0, government=None):
    stamp = dict(seat=seat, turn=turn, frame=frame)
    state = dict(kind="state", government=government, **stamp)
    events = [stamp, dict(kind="turn_verified"), state]
    request = "".join(json.dumps(row) + "\n" for row in events)
    return request.encode(), (f"{turn}\t{frame}\t{len(rows)}\n" + "".join(rows)).encode()


def record(reply, seat=1):
    return f"{dispatch.PREFIX}{seat} 1 {len(reply)} {reply.hex()}\n"


MOVE = "unit\t0\tMOVE_TO\t0\t11\n"
STRIKE = "city_strike\t21\tRANGE_ATTACK\t3\t4\n"


class DispatchTests(unittest.TestCase):
    def setUp(self):
        self.log = Path(self.enterContext(tempfile.TemporaryDirectory())) / "Automation.log"

    def test_same_count_wrong_order_duplicate_subject_target_seat_or_frame_fails(self):
        expected = decision(51, [MOVE, STRIKE])
        for rows in ([STRIKE, MOVE], [MOVE, MOVE], [MOVE.replace("11", "12"), STRIKE],
                     [MOVE.replace("\t0\tMOVE", "\t\tMOVE"), STRIKE], [STRIKE]):
            self.log.write_text(record(decision(51, rows)[1]))
            with self.assertRaisesRegex(ValueError, "dispatch differs"):
                dispatch.verify(self.log, {1: [expected]})
        for malformed in ("", record(expected[1], 2), record(expected[1]) * 2,
                          record(decision(51, [MOVE, STRIKE], frame=1)[1]),
                          record(expected[1])[:-3], record(expected[1]).replace(" 1 1 ", " 1 9 ")):
            self.log.write_text(malformed)
            with self.assertRaises(ValueError):
                dispatch.verify(self.log, {1: [expected]})

    def test_guard_uses_actual_government_history_separately_for_each_seat(self):
        switch = "government\t\tMONARCHY\t\t\n"
        first = decision(10, [], government="MONARCHY")
        second = decision(11, [switch, MOVE], government="FASCISM")
        third = decision(11, [switch], frame=2)
        fourth = decision(11, [switch], seat=2, government="FASCISM")
        # Seat one used Monarchy, then entered transition. Seat two never did.
        before = record(first[1]) + record(decision(11, [MOVE])[1])
        after = record(decision(11, [], frame=2)[1]) + record(fourth[1], 2)
        streams = {1: [first, second, third], 2: [fourth]}
        self.log.write_text(before + after)
        proof = dispatch.verify(self.log, streams)
        self.assertEqual((proof["frames"], proof["rows"], proof["government_held"]), (4, 2, 2))
        # The raw reply is correct but the dispatcher let the old government through.
        self.log.write_text(record(first[1]) + record(second[1]) + after)
        with self.assertRaisesRegex(ValueError, "seat 1, turn 11"):
            dispatch.verify(self.log, streams)

    @unittest.skipUnless(shutil.which("lua5.1"), "requires Lua 5.1")
    def test_lua_preserves_long_text_sequence_zeroes_and_empty_replans(self):
        code = r'''
local Automation = {Log=io.write}
local cfg = {RunTag="trial", SoloEmbedded=true}
local awaiting = {frame=2}
''' + dispatch.ANCHOR + dispatch.TRACE + r'''
end
local a = {kind="unit",subject=0,verb="MOVE_TO",x=0,y=11,run="trial",seq=20000,turn=7,frame=2}
local b = {kind="note",verb=string.rep("Québec",800),run="trial",seq=20001,turn=7,frame=2}
applyOrders(nil,1,7,{a,b})
awaiting.frame=3
applyOrders(nil,1,7,{})
'''
        script = self.log.with_suffix(".lua")
        first = decision(7, [MOVE, "note\t\t" + "Québec" * 800 + "\t\t\n"], frame=2)
        streams = {1: [first, decision(7, [], frame=3)]}
        for change in ("", "seq=20003", 'run="wrong"', "frame=3", "turn=8"):
            script.write_text(code.replace("seq=20001,turn=7,frame=2",
                                          "seq=20001,turn=7,frame=2," + change), encoding="utf-8")
            self.log.write_bytes(subprocess.check_output([lua_command(), str(script)]))
            if change:
                with self.assertRaises(ValueError):
                    dispatch.verify(self.log, streams)
            else:
                self.assertEqual(dispatch.verify(self.log, streams)["rows"], 2)

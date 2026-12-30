"""The private trial can withhold changes to remembered tiles."""
import json
import shutil
import subprocess
import unittest
from pathlib import Path

import workshop_live_replay as live
import workshop_memory as memory

LUA = shutil.which("lua5.1")


def packet(seat, *plots, turn=1):
    event = dict(kind="tiles", run=f"embedded-p{seat}", turn=turn, plots=list(plots))
    return (json.dumps(dict(seat=seat)).encode() + b"\n" + json.dumps(event).encode() + b"\n", b"")


PLOT = dict(x=5, y=2, t="TERRAIN_GRASS", w=False)
CALL = "CivvisSolo.channel.emit(kin,pa2,en5(pa2,mem),qu2);"


class MemoryTests(unittest.TestCase):
    def test_cold_start_replan_contact_loss_and_reacquisition_are_per_seat(self):
        a = dict(PLOT, o=3, yl=[1, 2], im="IMPROVEMENT_FARM", dh={"g": 5})
        b = dict(PLOT, o=2, yl=[2, 1], future_field=True)
        stream = {1: [packet(1, PLOT), packet(1, PLOT), packet(1, dict(a, vis=True)),
                      packet(1, a), packet(1, a, turn=2), packet(1, dict(b, vis=True), turn=3),
                      packet(1, b, turn=4)], 2: [packet(2, PLOT), packet(2, dict(PLOT, vis=True))]}
        report = memory.verify(stream, strict=True)
        self.assertEqual(report[1], dict(visible=2, cold=1, repeated=4, changed=0, changed_in_fog=0))
        self.assertEqual(report[2]["cold"], 1)

    def test_unknown_fields_owner_and_nested_changes_fail_even_on_full_sweeps(self):
        known = dict(PLOT, o=4, dh={"g": 5})
        changed = dict(known, dh={"g": 7}, im="IMPROVEMENT_FARM")
        trace = {1: [packet(1, dict(known, vis=True)), packet(1, changed), packet(1, known, turn=2)]}
        self.assertEqual(memory.verify(trace, strict=False)[1]["changed_in_fog"], 1)
        for row in [trace, {1: [packet(1, known)]}, {1: [packet(1, dict(PLOT, unknown=True))]},
                    {1: [packet(1, dict(known, vis=True)), packet(1, dict(known, o=0))]}]:
            with self.assertRaisesRegex(ValueError, "remembered"):
                memory.verify(row, strict=True)
        with self.assertRaisesRegex(ValueError, "seat"):
            memory.verify({1: [packet(2, PLOT)]}, strict=True)

    def test_filter_precedes_the_acknowledgment_assignment(self):
        for prefix in ("local sent=", "local accepted = "):
            with self.subTest(prefix=prefix):
                self.assertTrue(memory.instrument(prefix + CALL).endswith(prefix + CALL))

    def test_refuse_unchecked_or_ambiguous_insertions(self):
        for body in ("", CALL + CALL, CALL.replace("en5(pa2", "en5(other")):
            with self.assertRaisesRegex(ValueError, "tile memory"):
                memory.instrument(body)
        with self.assertRaisesRegex(ValueError, "sight"):
            live.instrument(Path(), Path(), Path(), last_seen=True)

    @unittest.skipUnless(LUA, "requires Lua 5.1")
    def test_body_hook_masks_before_encoding_and_keeps_cache_isolated(self):
        program = """
CivvisK = {}
CivvisSolo = {channel = {}}
local function en5(p) return p.plots and p.plots[1] or p end
local sent
function CivvisSolo.channel.emit(kind, p, encoded)
    assert(encoded == en5(p))
    sent = encoded
end
local function emit(kin,pa2,mem,qu2)
""" + memory.instrument(CALL) + """
end
local function send(pid, row)
    emit("tiles", {run="embedded-p"..pid, plots={row}})
    return sent
end
local a = {x=5,y=2,vis=true,t="grass",o=4,yl={1,2},dh={g=5},future=true}
local b = {x=5,y=2,t="grass",o=1,yl={3,2},dh={g=8},im="farm"}
assert(send(1,a).vis and a.vis)
a.yl[1]=77
local previous = send(1,b)
assert(not previous.vis and previous.o==4 and previous.yl[1]==1 and previous.dh.g==5)
assert(previous.future and not previous.im and b.o==1)
previous.dh.g=9
assert(send(1,b).dh.g==5)
local cold=send(2,b)
assert(cold.x==5 and cold.t=="grass" and not cold.yl and not cold.o and not cold.im)
assert(not send(1,{x=5,y=3,t="grass"}).o)
b.vis=true
assert(send(1,b).o==1)
b.vis=nil
assert(send(1,b).im=="farm" and not send(2,b).im)
emit("state",{unit=7})
assert(sent.unit==7)
"""
        result = subprocess.run([LUA, "-"], input=program, encoding="utf-8", capture_output=True)
        self.assertEqual(result.returncode, 0, result.stderr)

"""Regressions for the private city sight and memory comparison."""
from __future__ import annotations

import json
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

from civ6_embedded_orders import lua_command
import workshop_cities as cities

CALL = "CivvisSolo.channel.emit(kind,event,encode(event,memo),queued);"
CITY = dict(id=7, x=1, y=2, pop=3, wall_damage=4, faiths=[dict(pressure=10)])


class Cities(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.log = Path(folder.name) / "trial.log"

    def verify(self, frames, *, strict=True, change=None, totals=None):
        streams = {}
        notes = []
        for index, (seat, major, minor, marks) in enumerate(frames):
            board = dict(kind="state", run=f"embedded-p{seat}", turn=5, frame=index,
                         rivals=[dict(player=4, cities=major)], minors=[dict(player=8, cities=minor)])
            if totals is not None:
                group, stats = totals
                board[group][0]["public_stats"] = stats
            line = json.dumps(board, separators=(",", ":")).encode()
            header = json.dumps(dict(seat=seat, turn=5, frame=index)).encode()
            streams.setdefault(seat, []).append((header + b"\n" + line + b"\n", b""))
            notes.append(f"{cities.PREFIX}{seat} 5 {index} {len(line)} {len(major)+len(minor)} {marks}\n")
        self.log.write_text("".join(change(notes) if change else notes))
        return cities.verify(self.log, streams, strict=strict)

    def test_ordinary_view_counts_changes_by_seat_without_crediting_them_as_sight(self):
        changed = dict(CITY, faiths=[dict(pressure=11)])
        rows = [(1, [CITY], [], "v"), (1, [CITY], [], "h"), (2, [CITY], [], "h"),
                (1, [changed], [], "h"), (1, [], [changed], "h")]
        result = self.verify(rows, strict=False)
        self.assertEqual(result[1], dict(visible=1, repeated=3, changed=2, changed_in_fog=2, cold=0))
        self.assertEqual(result[2]["cold"], 1)
        for case in (rows[:3], rows[:2] + rows[3:4], rows[:2] + rows[-1:]):
            with self.assertRaisesRegex(ValueError, "fog"):
                self.verify(case)

    def test_only_a_fresh_sighting_can_replace_an_old_record(self):
        rival = dict(CITY, x=3)
        newer = dict(CITY, new_field=True)
        frames = [(2, [], [], ""), (1, [rival], [CITY], "vv"), (1, [rival], [newer], "hv"),
                  (1, [rival], [newer], "hh")]
        self.assertEqual(self.verify(frames)[1]["repeated"], 3)
        for update in ([(1, [], [], ""), (1, [], [newer], "h")],
                       [(1, [dict(rival, pop=6)], [], "h")], [(1, [rival], [rival], "vh")],
                       [(4, [rival], [], "v")]):
            with self.assertRaises(ValueError):
                self.verify(frames + update)

    def test_strict_replay_rejects_foreign_totals_even_without_a_visible_city(self):
        rows = [(1, [], [], "")]
        for group in ("rivals", "minors"):
            self.verify(rows, totals=(group, {"wonder_count": 1}))
            for key in ("suzerain_count", "population", "city_count"):
                with self.subTest(group=group, key=key):
                    self.verify(rows, strict=False, totals=(group, {key: 0}))
                    with self.assertRaisesRegex(ValueError, "foreign totals"):
                        self.verify(rows, totals=(group, {key: 0}))

    def test_refuse_wrong_or_missing_host_receipts(self):
        for change in (lambda rows: rows[1:], lambda rows: rows * 2, lambda rows: rows[::-1],
                       lambda rows: [rows[0].replace("1 5 0", "1 5 1"), *rows[1:]],
                       lambda _: [cities.PREFIX + "error\n"], lambda rows: [r.replace(" v", " vv") for r in rows],
                       lambda rows: [r.replace(" v", " ?") for r in rows]):
            with self.assertRaises(ValueError):
                self.verify([(1, [CITY], [], "v"), (1, [], [], "")], change=change)

    def test_cannot_attach_to_an_ambiguous_hook(self):
        for body in ["", CALL + CALL, CALL.replace("encode(event,", "encode(other,")]:
            with self.assertRaises(ValueError):
                cities.instrument(body)

    @unittest.skipUnless(shutil.which("lua5.1"), "requires Lua 5.1")
    def test_city_memory_is_private_and_survives_changes_behind_fog(self):
        script = r'''
CivvisK = {}
CivvisSolo = {channel={}}
local visible, owner, last, logged = true, 2
local sight = {IsVisible=function() return visible end, IsRevealed=function() return true end}
PlayersVisibility = {[1]=sight,[3]=sight}
Cities = {GetCityInPlot=function() return {GetOwner=function() return owner end,GetID=function() return 7 end} end}
Automation = {Log=function(line) logged=line end}
local seat
local function encode(event) return string.rep("x",#event.minors[1].cities+1) end
function CivvisSolo.channel.emit(kind,payload,line)
    assert(line==encode(payload))
    last=payload
''' + cities.TRACE + r'''
end
local function tell(kind,event)
''' + cities.instrument(CALL) + r'''
end
local function play(as, send, pressure)
    seat = as
    local c = {id=7,x=1,y=2,faiths={{pressure=pressure}},future=pressure}
    local group = {player=2, suzerain=0, cities=send and {c} or {}}
    local totals = {city_count=5,population=33,wonder_count=1,suzerain_count=3}
    tell("state",{turn=3,run="embedded-p"..seat,minors={group},public_stats={population=4,suzerain_count=1},
        rivals={{player=0,cities={},public_stats=totals}}})
    local public = last.rivals[1].public_stats
    assert(not public.city_count and not public.population and public.wonder_count==1)
    assert(not public.suzerain_count and last.minors[1].suzerain==0)
    assert(last.public_stats.suzerain_count==1 and totals.suzerain_count==3)
    assert(last.public_stats.population==4 and totals.population==33)
    return last.minors[1].cities[1]
end
local first=play(1,true,4)
assert(first.future==4 and logged:find(" 1 v"))
first.faiths[1].pressure=25
visible=false
assert(play(3,true,55)==nil and logged:find(" 0 "))
assert(play(1,true,8).faiths[1].pressure==4 and logged:find(" 1 h"))
assert(play(1,false).future==4)
visible=true
assert(play(1,true,9).future==9)
assert(play(1,false)==nil)
visible=false
assert(play(1,true,5)==nil)
visible=true
owner=0
play(1,true,6)
assert(logged:find("cities error"))
'''
        subprocess.run([lua_command(), "-"], input=script, text=True, check=True)


if __name__ == "__main__":
    unittest.main()

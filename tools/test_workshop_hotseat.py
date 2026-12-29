"""The Hot Seat rehearsal is local, opt-in and separate from the shipped mod."""
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch
from xml.etree import ElementTree

sys.path.insert(0, str(Path(__file__).resolve().parent))
import workshop_hotseat as h  # noqa: E402

MODULE = "a" * 64


class Rehearsal(unittest.TestCase):
    def setUp(self):
        self.home = Path(self.enterContext(tempfile.TemporaryDirectory(prefix="civvis-trial-")))
        self.enterContext(patch.object(h.lab, "LAB", self.home))
        self.root = self.home / "homes/1"
        self.content = self.home / "payload"
        self.content.mkdir()
        self.worker = self.home / "worker"
        self.settings = dict(h.CONFIG, MapSeed=37, GameSeed=37)
        self.log = self.home / "log"
        self.control = self.root / h.lab.DOCUMENTS / "Mods/CivvisControl"

    def build(self):
        base = self.home / "assets"
        self.enterContext(patch.object(h.lab, "assets", return_value=base))
        for path, code in (
            ("FrontEnd/MainMenu.lua", "-- menu"),
            ("FiraxisLive/My2K.lua", "function CreateMessageDialog() end -- m_cancelFunction"),
            ("FrontEnd/Multiplayer/StagingRoom.lua", "function OnReadyButton() end"),
        ):
            file = base / "Base/Assets/UI" / path
            file.parent.mkdir(parents=True, exist_ok=True)
            file.write_text(code)
        (self.content / "CivvisPlanner.lua").write_text('local image={module="' + MODULE + '"}\n')
        (self.content / "CivvisPlanner0000.lua").write_bytes(b"-- test page")
        config = h.controller(self.root, self.settings)
        self.control.parent.mkdir(parents=True)
        h.lab.install_mods(self.root, None, config, self.settings)

    def test_only_the_second_script_receives_the_planner(self):
        self.build()
        standin = self.control / "CivvisControlAgentSeat0.lua"
        saved = standin.read_bytes()
        self.assertEqual(h.stage(self.control, self.settings, self.content, turns=2), MODULE)
        self.assertEqual(standin.read_bytes(), saved)
        body = (self.control / "CivvisControlAgentSeat1.lua").read_text()
        self.assertIn("CivvisPracticePort", body)
        self.assertIn("CivvisK.trialMemory", body)
        self.assertIn("CivvisK.trialCities", body)
        self.assertNotIn("CivvisSolo.channel.", body)
        self.assertNotIn("MODULE_SHA", body)
        self.assertNotIn("CivvisPracticePort", standin.read_text())
        self.assertEqual((self.control / "CivvisPlanner0000.lua").read_bytes(), b"-- test page")
        info = ElementTree.parse(self.control / "CivvisControl.modinfo")
        self.assertEqual([x.text for x in info.findall('.//ImportFiles[@id="CivvisLabImage"]/File')],
                         ["CivvisPlanner.lua", "CivvisPlanner0000.lua"])
        if shutil.which("lua5.1"):
            subprocess.run(["lua5.1", "-e", "assert(loadstring(io.read('*a')))"], input=body, text=True, check=True)

    def test_only_a_local_fresh_table_can_launch(self):
        menu = h.menu()
        self.assertEqual(menu.count("Network.HostGame("), 1)
        self.assertIn("Network.HostGame(ServerType.SERVER_TYPE_HOTSEAT)", menu)
        self.assertNotIn("Network.LoadGame(", menu)
        self.assertIn("GameModeTypes.HOTSEAT", menu)
        self.assertIn("GameConfiguration.IsHotseat()", h.READY)
        self.assertIn("Network.IsGameHost()", h.READY)
        self.assertNotIn("Network.LaunchGame", h.READY)
        with patch.object(h.lab, "MENU", menu):
            with self.assertRaises(ValueError):
                h.menu()
        table = h.Table(self.content, self.worker, 2, 37)
        self.root.mkdir(parents=True)
        with patch.object(h.trial, "available"), self.assertRaisesRegex(ValueError, "new trial home"):
            table.prepare()
        with patch.object(h.trial, "available", side_effect=RuntimeError("desktop in use")):
            with self.assertRaisesRegex(RuntimeError, "desktop"):
                table.launch_command()

    def test_reload_uses_only_the_recent_local_hot_seat_save(self):
        menu = h.menu(reload=True)
        self.assertNotIn("Network.HostGame(", menu)
        self.assertIn("Network.LoadGame(file, ServerType.SERVER_TYPE_HOTSEAT)", menu)
        self.assertIn("Network.GetGameConfigurationSaveType()", menu)
        self.assertIn("assert(saveType and saveType ~= SaveTypes.SINGLE_PLAYER)", menu)
        for n, keep, body in ((2, False, b"save"), (7, True, b"save"), (7, False, b"")):
            with self.assertRaisesRegex(ValueError, "one Hot Seat reload"):
                h.Table(self.content, self.worker, n, 37, opening=body, keep_opening=keep)
        for first, settings in [(1, dict(Save=h.SLOT)), (2, {}), (2, dict(Save="user-save")), ("2", {})]:
            with self.assertRaisesRegex(ValueError, "unexpected Hot Seat start"):
                h.stage(self.control, settings, self.content, first, turns=24)
        self.settings["Save"] = h.SLOT
        self.build()
        h.stage(self.control, self.settings, self.content, 23, turns=24)
        text = (self.control / "CivvisControlAgentSeat1.lua").read_text()
        self.assertIn("assert(turn == 23 and frame == 0);", text)
        self.assertNotIn("FIRST_TURN", text)

    def test_stage_rejects_external_and_shared_files(self):
        self.build()
        with self.assertRaisesRegex(ValueError, "private lab"):
            h.stage(self.home, self.settings, self.content, turns=2)
        file = self.control / "MainMenu.lua"
        (self.home / "copy").hardlink_to(file)
        with self.assertRaisesRegex(ValueError, "private lab"):
            h.stage(self.control, self.settings, self.content, turns=2)
        self.assertFalse((self.control / "CivvisPlanner.lua").exists())

    @unittest.skipUnless(shutil.which("lua5.1"), "requires Lua 5.1")
    def test_the_port_does_not_reuse_a_decision_across_people_or_turns(self):
        self.build()
        h.stage(self.control, self.settings, self.content, turns=2)
        body = (self.control / "CivvisControlAgentSeat1.lua").read_text().split("local cfg=CivvisControlConfig or{};")[0]
        program = r"""
local here, round, hotseat, active, calls, ending = 1, 1, true, true, 0, nil
Automation = {Log=function() end}
Players = {[1]={IsTurnActive=function() return active end}}
PlayersVisibility = {[1]={}}
Game = {GetLocalPlayer=function() return here end, GetCurrentGameTurn=function() return round end}
GameConfiguration = {IsHotseat=function() return hotseat end}
Events = {LocalPlayerTurnEnd={Add=function(cb) ending=cb end}}
function include(name)
    assert(name=="CivvisPlanner")
    CivvisPlanner={module=string.rep("a",64),new=function(seat)
        assert(seat==1)
        return {decide=function(_, input)
            calls=calls+1
            assert(input:find('"table":"jack:me"',1,true))
            return "1\t0\t1\nunit\t5\tSKIP\t\t\n"
        end}
    end}
end
""" + body + r"""
local p=CivvisPracticePort
assert(p.discards("builder_naval_land_clear",{}))
assert(p.discards("order_verified",{order_kind="unit"}))
assert(not p.discards("order_verified",{order_kind="buy"}))
assert(not p.discards("orders",{}))
p.emit("state",{turn=1},"{}")
assert(calls==1 and p.ready(1,0)==1 and p.rows(1,0)[1].subject==5)
here=0
assert(not p.ready(1,0))
here=1
hotseat=false
assert(not p.ready(1,0))
hotseat=true
round=2
assert(not p.ready(1,0))
round=1
active=false
assert(not p.ready(1,0))
active=true
ending()
assert(not p.ready(1,0))
here=0
p.emit("state",{turn=2},"{}")
assert(calls==1 and p.closing())
"""
        subprocess.run(["lua5.1", "-"], input=program, text=True, check=True)

    def records(self, first=1):
        rows = [h.PREFIX + "ready", h.PREFIX + "installed"]
        for seat in range(2):
            event = dict(kind="seat", map="Pangaea.lua", size="MAPSIZE_DUEL", ruleset="RULESET_EXPANSION_2",
                         difficulty="DIFFICULTY_PRINCE", speed="GAMESPEED_ONLINE", start_era="ERA_ANCIENT",
                         map_seed=37, game_seed=37, players=2, city_states=3, rival_mods=[], local_player=seat,
                         run=f"embedded-p{seat}", max_turns=250, is_human=True, order_queue=True)
            rows.append(("CIVVISJSON " if seat == 0 else h.PREFIX + "seat ") + json.dumps(event))
        rows.append(h.PREFIX + "loaded " + MODULE)
        for count, turn in enumerate((first, first + 1), 1):
            for p in (0, 1):
                rows.append("CIVVISJSON " + json.dumps(dict(kind="hotseat_start_turn", turn=turn, player=p, pressed=True)))
            for frame in range(count):
                rows.append(h.PREFIX + f"read {turn} {frame}")
                rows.append(h.PREFIX + "orders " + json.dumps(dict(
                    source="civvis", run="embedded-p1", turn=turn, frame=frame, applied=3, refused=1)))
        return "\n".join(rows)

    def test_handoff_stops_a_reload_before_statistics_advance(self):
        table = h.Table(self.content, self.worker, 24, 37, opening=b"save")
        table.logs.mkdir(parents=True)
        log = table.logs / "Automation.log"

        def handoff(**overrides):
            event = dict(kind="hotseat_turn", screen="PlayerChange", phase="begin", player=0, turn=25, run="embedded")
            event.update(overrides)
            return b"CIVVISJSON " + json.dumps(event).encode() + b"\n"

        # Delayed writes can split a line at any byte boundary.
        log.write_bytes(b"".join(handoff(**change) for change in [
            dict(turn=24), dict(turn=26), dict(player=1), dict(phase="end"), dict(run="other"),
            dict(screen="other"), dict(kind="other"),
        ]) + handoff()[:-2])
        self.assertIsNone(table.result(24))
        # Automation.log ends at the closing brace until another event arrives.
        with log.open("ab") as f:
            f.write(b"}")
        self.assertEqual(table.result(24), "turn 25")
        with log.open("ab") as f:
            f.write(b"\n" + handoff())
        self.assertEqual(table.result(24), "turn 25")
        self.assertIsNone(table.result(24))
        with log.open("ab") as f:
            f.write(handoff() + (h.PREFIX + "failed\n").encode())
        self.assertEqual(table.result(24), "planner failure")

    def test_cutoff_rejects_either_extra_press_even_without_a_planner_receipt(self):
        # On a fast reload the poll can arrive after the next sight snapshot
        # but before its planner response. Neither seat should have started.
        game = self.records(first=23)
        for seat in (0, 1):
            for again in (False, True):
                with self.subTest(seat=seat, again=again):
                    event = dict(kind="hotseat_start_turn", turn=25, player=seat, pressed=True, again=again)
                    self.log.write_text(game + "\nCIVVISJSON " + json.dumps(event))
                    with self.assertRaisesRegex(ValueError, "handoff"):
                        h.inspect(self.log, MODULE, 37, 24, 23)

    @unittest.skipUnless(shutil.which("lua5.1"), "requires Lua 5.1")
    def test_staged_dialog_stays_closed_to_both_seats_past_the_last_round(self):
        self.settings["Save"] = h.SLOT
        self.build()
        for bad in (True, "24", 22, 41):
            with self.assertRaisesRegex(ValueError, "unexpected Hot Seat"):
                h.stage(self.control, self.settings, self.content, 23, turns=bad)
        h.stage(self.control, self.settings, self.content, 23, turns=24)
        source = (self.control / "CivvisControlAutoClose.lua").read_text()
        start = source.index("function CivvisHotseatScreen.press(")
        press = source[start:source.index("\nend", start) + 4]
        program = """
local calls, saves, reports = 0, 0, 0
function OnOk() calls=calls+1 end
function report() reports=reports+1 end
cfg={HotseatHumanSeats={}}
CivvisHotseatScreen={save=function() saves=saves+1 end, listed=function() return false end,
    clock=function() return "" end}
""" + press + """
for _, via in ipairs({"dialog","cover"}) do
    for pid=0,1 do
        assert(CivvisHotseatScreen.press(pid,24,via))
        assert(not CivvisHotseatScreen.press(pid,25,via))
        assert(not CivvisHotseatScreen.press(pid,26,via))
    end
end
assert(calls==4 and saves==4 and reports==4)
"""
        subprocess.run(["lua5.1", "-"], input=program, text=True, check=True)

    def test_receipts_must_follow_their_read_on_the_same_turn(self):
        events = self.records().splitlines()
        i = events.index(h.PREFIX + "read 1 0")
        # The lists of turn starts, reads and receipts still match when
        # taken separately in each of these broken logs.
        for name, rows in [
            ("before handoff", events[:i - 1] + events[i:i + 2] + events[i - 1:i] + events[i + 2:]),
            ("late receipt", events[:i + 1] + events[i + 2:i + 3] + events[i + 1:i + 2] + events[i + 3:]),
            ("dispatch first", events[:i] + [events[i + 1], events[i]] + events[i + 2:]),
            ("unconfirmed last frame", events[:-1]),
        ]:
            with self.subTest(name=name):
                self.log.write_text("\n".join(rows))
                with self.assertRaises(ValueError):
                    h.inspect(self.log, MODULE, 37, 2)

    @unittest.skipUnless(shutil.which("lua5.1"), "requires Lua 5.1")
    def test_only_the_empty_hidden_deal_view_can_finish_a_handoff(self):
        program = """
local callback, calls, sent, hidden = nil, 0, true, true
local live, holds, message, fading, playing, session, queued = true, false, false, false, false, false, false
NAME="DiplomacyActionView"
cfg={Hotseat=true,HotseatSeats={1},HotseatStubSeats={0},HotseatHumanSeats={}}
LuaEvents={CivvisTableCheck={Add=function(f) callback=f end}}
ExposedMembers={CivvisEventLocks={count=1,overflow=0,held={[9]={ctx=NAME,turn=27}}}}
local lock=ExposedMembers.CivvisEventLocks
function Close() calls=calls+1;lock.held[9]=nil;lock.count=0 end
function operatorHolds() return holds end
Automation={Log=function(line) assert(line=="CIVVISLAB hotseat handoff 27\\n") end}
Game={GetLocalPlayer=function() return 1 end,GetCurrentGameTurn=function() return 27 end}
GameConfiguration={IsHotseat=function() return live end}
Players={[1]={IsTurnActive=function() return playing end}}
PlayerManager={GetAliveMajorIDs=function() return {0,1} end}
ContextPtr={IsHidden=function() return hidden end}
UI={HasSentTurnComplete=function() return sent end}
CivvisHotseatScreen={listed=function(list,p) return list[1]==p end,personTurn=function() return false end}
Controls={BlackFadeAnim={IsStopped=function() return not fading end}}
m_PopupDialog={IsOpen=function() return message end}
DiplomacyManager={IsSessionIDOpen=function() return true end,HasQueuedSession=function() return queued end,
    FindOpenSessionID=function() if session then return 7 end end}
""" + h.DEAL + """
assert(callback)
callback(0,27);callback(1,28)
local function test() callback(1,27);assert(calls==0) end
cfg.HotseatHumanSeats={0};test();cfg.HotseatHumanSeats={}
cfg.HotseatStubSeats={};test();cfg.HotseatStubSeats={0}
live=false;test();live=true
holds=true;test();holds=false
sent=false;test();sent=true
playing=true;test();playing=false
hidden=false;test();hidden=true
message=true;test();message=false
fading=true;test();fading=false
session=true;test();session=false
queued=true;test();queued=false
ms_ActiveSessionID=1;test();ms_ActiveSessionID=nil
lock.overflow=1;test();lock.overflow=0
lock.count=2;test();lock.count=1
lock.held[9].ctx="WonderBuiltPopup";test();lock.held[9].ctx=NAME
lock.held[9].turn=26;test();lock.held[9].turn=27
callback(1,27);callback(1,27);assert(calls==1)
"""
        subprocess.run(["lua5.1", "-"], input=program, text=True, check=True)

    def test_diplomacy_is_accounted_for_only_on_its_own_turn(self):
        self.log.write_text(self.records() + "\n" + h.PREFIX + "handoff 2")
        self.assertEqual(h.inspect(self.log, MODULE, 37, 2)["diplomacy"], [2])
        for extra in ("handoff 1", "handoff 2\n" + h.PREFIX + "handoff 2"):
            self.log.write_text(self.records() + "\n" + h.PREFIX + extra)
            with self.assertRaisesRegex(ValueError, "unexpected diplomacy"):
                h.inspect(self.log, MODULE, 37, 2)

    def test_a_resumed_game_must_match_the_save_round(self):
        self.log.write_text(self.records(35))
        report = h.inspect(self.log, MODULE, 37, 36, 35)
        self.assertEqual((report["first"], report["last"], report["rounds"], report["replans"]), (35, 36, 2, 1))
        for first, last in [(1, 2), (1, 36), (34, 36), (35, 37)]:
            with self.subTest(first=first, last=last), self.assertRaises(ValueError):
                h.inspect(self.log, MODULE, 37, last, first)

    def test_only_a_complete_matching_game_counts(self):
        log = self.records()
        self.log.write_text(log)
        result = h.inspect(self.log, MODULE, 37, 2)
        self.assertEqual((result["decisions"], result["replans"], result["applied"], result["refused"]), (3, 1, 9, 3))
        for old, new in [(MODULE, "b" * 64), ('"player": 1', '"player": 0'), ("embedded-p0", "embedded-p1"),
                         ("DIFFICULTY_PRINCE", "DIFFICULTY_DEITY"), ('"map_seed": 37', '"map_seed": 9'),
                         ('"refused": 1', '"refused": -1'), ("read 2 1", "read 2 0"), ('"civvis"', '"fallback"'), ("ready", "failed"),
                         ('"rival_mods": []', '"rival_mods": ["foreign"]')]:
            with self.subTest(old=old):
                self.assertIn(old, log)
                self.log.write_text(log.replace(old, new, 1))
                with self.assertRaises(ValueError):
                    h.inspect(self.log, MODULE, 37, 2)


if __name__ == "__main__":
    unittest.main()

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
        self.assertEqual(h.stage(self.control, self.settings, self.content), MODULE)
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

    def test_stage_rejects_external_and_shared_files(self):
        self.build()
        with self.assertRaisesRegex(ValueError, "private lab"):
            h.stage(self.home, self.settings, self.content)
        file = self.control / "MainMenu.lua"
        (self.home / "copy").hardlink_to(file)
        with self.assertRaisesRegex(ValueError, "private lab"):
            h.stage(self.control, self.settings, self.content)
        self.assertFalse((self.control / "CivvisPlanner.lua").exists())

    @unittest.skipUnless(shutil.which("lua5.1"), "requires Lua 5.1")
    def test_the_port_does_not_reuse_a_decision_across_people_or_turns(self):
        self.build()
        h.stage(self.control, self.settings, self.content)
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

    def records(self):
        rows = [h.PREFIX + "ready", h.PREFIX + "installed"]
        for seat in range(2):
            event = dict(kind="seat", map="Pangaea.lua", size="MAPSIZE_DUEL", ruleset="RULESET_EXPANSION_2",
                         difficulty="DIFFICULTY_PRINCE", speed="GAMESPEED_ONLINE", start_era="ERA_ANCIENT",
                         map_seed=37, game_seed=37, players=2, city_states=3, rival_mods=[], local_player=seat,
                         run=f"embedded-p{seat}", max_turns=250, is_human=True, order_queue=True)
            rows.append(("CIVVISJSON " if seat == 0 else h.PREFIX + "seat ") + json.dumps(event))
        rows.append(h.PREFIX + "loaded " + MODULE)
        for turn in (1, 2):
            for p in (0, 1):
                rows.append("CIVVISJSON " + json.dumps(dict(kind="hotseat_start_turn", turn=turn, player=p, pressed=True)))
            for frame in range(turn):
                rows.append(h.PREFIX + f"read {turn} {frame}")
                rows.append(h.PREFIX + "orders " + json.dumps(dict(
                    source="civvis", run="embedded-p1", turn=turn, frame=frame, applied=3, refused=1)))
        return "\n".join(rows)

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

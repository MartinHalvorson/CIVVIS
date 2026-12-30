"""Prove a no-bonus Workshop trial from the lab's own observations."""
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_embedded_orders import lua_command  # noqa: E402
import workshop_fair as fair  # noqa: E402


class NoBonuses(unittest.TestCase):
    def setUp(self):
        self.log = Path(self.enterContext(tempfile.TemporaryDirectory())) / "Automation.log"

    @staticmethod
    def records(reload=False):
        status = "carried level=0" if reload else "applied level=0 attachments=0"
        lines = ["CIVVIS_HOTSEAT_HANDICAP seat=-1 loaded\n"]
        lines.extend(f"CIVVIS_HOTSEAT_HANDICAP seat={seat} {status}\n" for seat in (1, 2))
        for turn in (209, 210):
            for seat in (0, 1, 2):
                level = "4" if seat else "nil"
                lines.append(f"CIVVISLAB fair {turn} fair4 1 off off {seat} DIFFICULTY_PRINCE {level} nil nil nil\n")
        return "".join(lines)

    def check(self, text, reload=False):
        self.log.write_text(text, encoding="utf-8-sig")
        return fair.verify(self.log, 3, 208, 210, reload=reload)

    def test_every_seat_and_each_round_even_on_a_late_start(self):
        for reload in (True, False):
            report = self.check(self.records(reload), reload)
            self.assertEqual(report["rivals"], [1, 2])
            self.assertEqual(report["seat_observations"], 6)
            with self.assertRaisesRegex(ValueError, "receipt"):
                self.check(self.records(reload), not reload)

    def test_missing_duplicate_or_contradictory_observations_cannot_fill_a_gap(self):
        text = self.records()
        for old, new in (("seat=-1 loaded", "no script"), ("seat=2", "seat=1"), ("seat=1", "seat=0"), ("applied", "refused"),
                         ("attachments=0", "attachments=1"), ("209", "210"), ("level=0", "level=1"),
                         ("fair4", "ai4"), ("fair4 1", "fair4 0"), ("off off", "on off"),
                         ("off off", "off on"), ("DIFFICULTY_PRINCE", "DIFFICULTY_SETTLER"),
                         ("off 2", "off 1"), ("off 1", "off 3"), ("nil nil nil nil", "4 nil nil nil"),
                         ("4 nil nil nil", "nil nil nil nil"), ("4 nil nil nil", "4 0 nil nil"),
                         ("4 nil nil nil", "4 nil 0 nil"), ("4 nil nil nil", "4 nil nil partial")):
            with self.subTest(change=(old, new)), self.assertRaises(ValueError):
                self.check(text.replace(old, new, 1))
        with self.assertRaisesRegex(ValueError, "properties"):
            self.check(text + text.splitlines()[-1].replace("4 nil nil nil", "4 0 nil nil"))

    @unittest.skipUnless(shutil.which("lua5.1"), "requires Lua 5.1")
    def test_observer_reads_saved_values_even_when_the_selection_says_fair(self):
        setup = r"""
Game = {GetCurrentGameTurn=function() return 209 end, GetLocalPlayer=function() return 0 end}
GameInfo = {Difficulties={[44]={DifficultyType="DIFFICULTY_PRINCE"}}}
GlobalParameters = {CIVVIS_EXACT_OPENING=1}
GameConfiguration = {GetValue=function(k) if k=="CIVVIS_BONUSES" then return "fair4" end return false end}
PlayerConfigurations, Players = {}, {}
for i=0,2 do
    PlayerConfigurations[i] = {GetHandicapTypeID=function() return 44 end}
    Players[i] = {GetProperty=function(self,key)
        if i>0 and key=="CivvisHandicapDifficulty" then return 4 end
        if i==2 and key=="CivvisHandicapLevel" then return 0 end
    end}
end
Events = {LocalPlayerTurnBegin={Add=function(f) f() end}}
Automation = {Log=io.write}
"""
        script = setup + fair.OBSERVER.replace("LAST_SEAT", "2")
        result = subprocess.run([lua_command(), "-"], input=script, text=True, capture_output=True, check=True, timeout=10)
        text = self.records().splitlines(keepends=True)
        self.assertEqual(result.stdout, "".join(text[3:6]).replace("2 DIFFICULTY_PRINCE 4 nil",
                                                                  "2 DIFFICULTY_PRINCE 4 0"))
        with self.assertRaisesRegex(ValueError, "properties"):
            self.check("".join(text[:3]) + result.stdout + "".join(text[6:]))

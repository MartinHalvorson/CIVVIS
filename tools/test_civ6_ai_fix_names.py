"""Every engine function CIVVIS AI fix calls is one that part of Civ VI has."""

from __future__ import annotations

import json
import sys
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_ai_fix_names as names  # noqa: E402
import civ6_env as env  # noqa: E402
from civ6_control import rivals  # noqa: E402


class EngineNames(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.files = rivals.files()
        cls.record = json.loads(names.RECORD.read_text())

    def planted(self, script: str, line: str, **known: str) -> list[str]:
        """The faults one more line in a script adds."""
        record, files = {**self.record, **known}, {**self.files, script: self.files[script] + "\n" + line + "\n"}
        before = names.faults(self.files, record)
        return [fault for fault in names.faults(files, record) if fault not in before]

    def test_the_scripts_call_only_what_the_game_has(self) -> None:
        self.assertEqual(names.faults(self.files, self.record), [])

    def test_a_call_the_gameplay_script_does_not_have_is_found(self) -> None:
        # Hot Seat had no CIVVIS opponents from the first version on because of such a line.
        line = "local open = GameConfiguration.IsStagingRoom()"
        found = self.planted(names.GAMEPLAY, line, IsStagingRoom="a")
        self.assertEqual(len(found), 1)
        self.assertIn("only the interface has it", found[0])
        self.assertEqual(self.planted(names.INTERFACE, line, IsStagingRoom="a"), [])
        for looked in ("local open = GameConfiguration.IsStagingRoom and GameConfiguration.IsStagingRoom()",
                       "if GameConfiguration.IsStagingRoom then return GameConfiguration.IsStagingRoom() end"):
            with patch.dict(names.WITHOUT, IsStagingRoom="nobody waits"):
                self.assertEqual(self.planted(names.GAMEPLAY, looked, IsStagingRoom="a"), [])

    def test_a_question_only_the_interface_can_answer_is_found(self) -> None:
        # The words are all in the engine, and read() hides that the game script's city has no such function.
        for line in ('local first = read(Players[1]:GetCities():GetCapitalCity(), "IsOriginalCapital", false)',
                     "local points = Players[1]:GetStats():GetMilitaryStrength()"):
            found = self.planted(names.GAMEPLAY, line)
            self.assertEqual(len(found), 1, line)
            self.assertIn("which only the interface has", found[0])
            self.assertEqual(self.planted(names.INTERFACE, line), [])
        absent = json.loads(names.INTERFACE_ONLY.read_text())
        self.assertGreater(len(absent), 500)
        self.assertTrue({"CanProgress", "GetGoldYield", "HasTech", "MoveUnit", "GetNumPolicySlots"} & set(absent) == {"CanProgress"})

    def test_a_call_only_one_ruleset_has_is_found(self) -> None:
        found = self.planted(names.GAMEPLAY, "local favor = Players[1]:GetFavor()")
        self.assertEqual(len(found), 1)
        self.assertIn("the standard rules, Rise and Fall does not have it", found[0])
        self.assertEqual(self.planted(names.GAMEPLAY, 'local favor = read(Players[1], "GetFavor", 0)'), [])

    def test_what_a_rival_does_without_a_function_has_to_be_said(self) -> None:
        # Outside Gathering Storm no rival chose a policy card until version 8: this line ended the script.
        line = "if not culture.CanSlotFuture then return end"
        self.assertEqual(self.planted(names.INTERFACE, line + " culture:CanSlotFuture(1)", CanSlotFuture="brg"), [])
        found = self.planted(names.INTERFACE, line + " culture:CanSlotFuture(1)", CanSlotFuture="g")
        self.assertEqual(len(found), 1)
        self.assertIn("what a rival does under the standard rules, Rise and Fall, which does not have it", found[0])
        with patch.dict(names.WITHOUT, CanSlotFuture="any card fits"):
            self.assertEqual(self.planted(names.INTERFACE, line + " culture:CanSlotFuture(1)", CanSlotFuture="g"), [])

    def test_the_list_of_what_is_missing_is_not_stale(self) -> None:
        called = {name for script in (names.GAMEPLAY, names.INTERFACE) for name in names.calls(self.files[script])}
        for name in names.WITHOUT:
            self.assertIn(name, called)
            self.assertFalse(set(names.RULESETS) <= set(self.record[name]), f"every ruleset has {name}")

    def test_a_new_call_has_to_be_recorded(self) -> None:
        for line in ("Players[1]:GetFutureThings()", "Game.GetFutureThings(1)", 'local x = read(Game, "GetFutureThings", 0)',
                     "local ok = pcall(diplo.GetFutureThings, diplo, 1)"):
            for script in (names.GAMEPLAY, names.INTERFACE):
                self.assertEqual(len(self.planted(script, line)), 1, line)
                self.assertIn("calls GetFutureThings, which is not in", self.planted(script, line)[0])

    def test_comments_tables_and_our_own_functions_are_not_calls(self) -> None:
        for line in ("-- Players[1]:GetFutureThings()", "for row in GameInfo.FutureThings() do end",
                     "GameEvents.FutureThing.Add(print)", "local function FutureThing() end FutureThing()"):
            self.assertEqual(self.planted(names.GAMEPLAY, line), [], line)

    def test_the_record_is_what_the_installed_game_says(self) -> None:
        try:
            folder = env.assets_dir().parent / "MacOS"
        except (FileNotFoundError, SystemExit):
            self.skipTest("Civ VI is not installed here")
        if not all((folder / file).is_file() for file in names.PARTS.values()):
            self.skipTest("Civ VI for macOS is not installed here")
        found = names.recorded(self.files)
        self.assertEqual({name: self.record.get(name) for name in found}, found)
        if (env.assets_dir() / names.SYMBOLS).is_file():
            self.assertEqual(json.loads(names.INTERFACE_ONLY.read_text()), names.interface_only())


if __name__ == "__main__":
    unittest.main()

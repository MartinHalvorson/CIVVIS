"""civ6_solo.py: the CIVVIS engine as a Single Player game's computer rivals."""

from __future__ import annotations

import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import civ6_solo as solo  # noqa: E402

MOD = HERE / "civ6_control" / "mod"


class Command(unittest.TestCase):
    def command(self, *argv: str) -> list[str]:
        args = solo.parser().parse_args(list(argv))
        return solo.play_command(args, "solo-t", Path("/runs/solo-t/orders.sqlite"))

    def test_the_rivals_seats_and_their_settings_reach_the_game(self) -> None:
        command = self.command("--seats", "1,3", "--max-turns", "40")
        self.assertEqual(command[command.index("--solo-seats") + 1], "1,3")
        self.assertEqual(command[command.index("--solo-settings") + 1], "/runs/solo-t/solo-settings.json")
        self.assertEqual(command[command.index("--max-turns") + 1], "40")
        self.assertEqual(command[command.index("--difficulty") + 1], "DIFFICULTY_DEITY")

    def test_seat_zero_has_no_engine_unless_asked(self) -> None:
        self.assertNotIn("--civvis-decides", self.command())
        with tempfile.NamedTemporaryFile() as binary:
            command = self.command("--seat0-engine", "--bin", binary.name)
        self.assertIn("--civvis-decides", command)

    def test_further_arguments_go_to_the_game(self) -> None:
        self.assertEqual(self.command("--seats", "1", "--", "--speed", "x")[-2:], ["--speed", "x"])

    def test_a_missing_engine_is_an_error(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            here, solo.HERE = solo.HERE, Path(folder) / "tools"
            try:
                with self.assertRaises(SystemExit):
                    solo.engine(Path(folder) / "none")
            finally:
                solo.HERE = here


class Record(unittest.TestCase):
    def test_a_game_of_the_rivals_is_never_a_result_of_ours(self) -> None:
        import civ6_ladder
        with tempfile.TemporaryDirectory() as folder:
            solo.off_the_record(Path(folder))
            summary = civ6_ladder.with_diagnostic(
                {"tag": "solo-t", "difficulty": "DIFFICULTY_DEITY", "outcome": {"kind": "defeat"}},
                Path(folder) / "summary.json")
        state = {"attempts": [], "wins": {}}
        self.assertFalse(civ6_ladder.apply(state, summary))
        self.assertEqual(state["attempts"], [])


class TurnScripts(unittest.TestCase):
    def test_a_seats_turn_opens_plays_and_closes(self) -> None:
        done = subprocess.run(["lua5.1", str(MOD / "solo_seat_test.lua")], capture_output=True, text=True)
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)


if __name__ == "__main__":
    unittest.main()

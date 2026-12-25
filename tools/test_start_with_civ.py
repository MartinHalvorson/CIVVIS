"""The engine started by macOS whenever Civ VI starts (tools/start_with_civ.py), with no
launchd in it: what is asked of it, and when."""
import plistlib
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_solo  # noqa: E402
import start_with_civ as start  # noqa: E402

APP = "/Applications/CIVVIS.app/Contents/MacOS/civvis-hotseat"


class WithCiv(unittest.TestCase):
    def setUp(self) -> None:
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.home, self.asked, self.answer = Path(scratch.name), [], 0
        self.logs = self.home / "Logs"
        self.logs.mkdir()

        def launchctl(*what: str) -> subprocess.CompletedProcess:
            self.asked.append(what[0])
            return subprocess.CompletedProcess(what, self.answer, "", "Bootstrap failed: 5")
        for target, name, value in ((start.Path, "home", lambda: self.home), (start, "launchctl", launchctl),
                                    (start.sys, "executable", APP)):
            patch = mock.patch.object(target, name, value)
            patch.start()
            self.addCleanup(patch.stop)

    def test_on_and_off(self) -> None:
        self.assertFalse(start.is_on())
        start.turn_on(self.logs)
        self.assertTrue(start.is_on())
        asked = plistlib.loads(start.agent().read_bytes())
        self.assertEqual((asked["ProgramArguments"][0], asked["WatchPaths"]), (APP, [str(self.logs)]))
        command, *arguments = asked["ProgramArguments"][1:]
        self.assertEqual(command, "single-player")
        self.assertTrue(civ6_solo.parser().parse_args(["--person", "--with-game", *arguments]).from_game)
        start.turn_on(self.logs)
        start.turn_off()
        self.assertFalse(start.is_on())
        self.assertEqual(self.asked, ["bootstrap", "bootout", "bootstrap", "bootout"])
        start.turn_off()
        self.assertEqual(len(self.asked), 4, "nothing is asked of macOS about what is not there")

    def test_a_copy_that_was_moved_is_not_on(self) -> None:
        start.turn_on(self.logs, "/Users/me/Downloads/CIVVIS.app/Contents/MacOS/civvis-hotseat")
        self.assertFalse(start.is_on())

    def test_what_cannot_work_is_said_and_leaves_nothing(self) -> None:
        for program, logs, why in (
                ("/private/var/folders/x/AppTranslocation/1/d/CIVVIS.app/Contents/MacOS/civvis-hotseat", self.logs,
                 "Applications"), (APP, self.home / "none", "once first")):
            with self.assertRaisesRegex(start.NotHere, why):
                start.turn_on(logs, program)
        self.answer = 5
        with self.assertRaisesRegex(start.NotHere, "Bootstrap failed"):
            start.turn_on(self.logs)
        self.assertFalse(start.agent().exists())

    def test_without_a_game_the_program_ends_at_once(self) -> None:
        """The log folder also changes as the game closes, and as somebody tidies it."""
        with mock.patch.object(civ6_solo.sys, "platform", "darwin"), \
                mock.patch.object(civ6_solo.env, "game_pids", return_value=[]), \
                mock.patch.object(civ6_solo.gamelock, "acquire") as lock:
            self.assertEqual(civ6_solo.main(["--person", "--with-game", "--from-game"]), 0)
        lock.assert_not_called()


if __name__ == "__main__":
    unittest.main()

"""Keep observer installs and status checks inside a temporary game tree."""

import io
import json
import shutil
import subprocess
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_run as run  # noqa: E402


class ObserverRunTests(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        game = patch.object(run, "env")
        self.env = game.start()
        self.addCleanup(game.stop)
        self.env.assets_dir.return_value = self.root
        self.env.user_dir.return_value = self.root
        self.env.logs_dir.return_value = self.root
        self.env.game_pids.return_value = []

    def test_retired_strategy_does_not_start_an_install(self):
        with self.assertRaisesRegex(SystemExit, "retired"):
            run.install(7, -1, 0, True, "test", strategy="old")
        self.assertFalse(run.install_dir().exists())

    def test_reject_before_quitting_or_removing_an_existing_install(self):
        self.env.game_pids.return_value = [42]
        target = run.install(7, -1, 0, True, "earlier")
        previous = (target / run.CONFIG_FILE).read_bytes()
        with self.assertRaisesRegex(SystemExit, "retired"), redirect_stdout(io.StringIO()):
            run.main(["--uninstall", "--install", "--strategy", "old", "--launch"])
        self.env.quit_game.assert_not_called()
        self.env.launch_game.assert_not_called()
        self.assertEqual((target / run.CONFIG_FILE).read_bytes(), previous)

    def test_install_without_launch_never_quits_a_new_game(self):
        self.env.game_pids.side_effect = [[], [42]]
        with redirect_stdout(io.StringIO()):
            self.assertEqual(run.main(["--install"]), 0)
        self.env.quit_game.assert_not_called()
        self.env.launch_game.assert_not_called()

    def test_install_and_launch_restarts_after_replacing_the_config(self):
        self.env.game_pids.side_effect = [[42], []]
        db = self.root / "Mods.sqlite"
        db.write_bytes(b"old index")
        with redirect_stdout(io.StringIO()):
            self.assertEqual(run.main(["--install", "--launch", "--turns", "7"]), 0)
        self.env.quit_game.assert_called_once_with()
        self.env.launch_game.assert_called_once_with()
        self.assertFalse(db.exists())
        self.assertIn(b"AutoplayTurns = 7", (run.install_dir() / run.CONFIG_FILE).read_bytes())

    def test_running_game_requires_launch(self):
        self.env.game_pids.return_value = [42]
        with redirect_stderr(io.StringIO()):
            self.assertEqual(run.main(["--install"]), 2)
        self.env.quit_game.assert_not_called()
        self.assertFalse(run.install_dir().exists())

    def test_installed_script_logs_the_exact_tag_as_one_json_record(self):
        lua = shutil.which("lua5.1")
        if not lua:
            self.skipTest("needs lua5.1")
        tag = 'café 地图 "quoted" \\turn1 ' + "".join(chr(i) + "42" for i in range(32))
        target = run.install(7, -1, 0, True, tag)
        config = (target / run.CONFIG_FILE).read_bytes()
        script = (target / run.SCRIPT_FILE).read_bytes()
        self.assertTrue(script.startswith(config))
        events = b"""
local event = {Add = function() end}
Events = { LoadGameViewStateDone = event, TurnBegin = event }
"""
        result = subprocess.run([lua, "-"], input=events + script, capture_output=True)
        self.assertEqual(result.returncode, 0, result.stderr)
        line, = result.stdout.decode("utf-8").splitlines()
        self.assertTrue(line.startswith("CIVVISJSON "))
        row = json.loads(line.removeprefix("CIVVISJSON "))
        self.assertEqual((row["kind"], row["run"]), ("loaded", tag))

    def test_status_reads_utf8_and_counts_matching_lines_as_it_goes(self):
        target = run.install(7, -1, 0, True, "地图")
        self.assertIn("地图", (target / run.CONFIG_FILE).read_text(encoding="utf-8"))
        log = self.root / "Automation.log"
        log.write_bytes(b"before\xff\r\nCIVVISJSON CIVVISJSON\r\nidle\nCIVVISJSON")
        read = Path.read_text

        def read_config(path, *args, **kwargs):
            self.assertNotEqual(path, log, "read the whole log into memory")
            return read(path, *args, **kwargs)

        output = io.StringIO()
        with patch.object(Path, "read_text", read_config), redirect_stdout(output):
            run.status()
        self.assertIn('RunTag = "地图"', output.getvalue())
        self.assertIn("CIVVISJSON lines: 2", output.getvalue())


if __name__ == "__main__":
    unittest.main()

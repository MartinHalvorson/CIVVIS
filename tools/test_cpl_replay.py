"""Exercise both engines on a local, private game directory. No game data leaves it."""
from __future__ import annotations

import copy
import hashlib
import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control import cpl_board, cpl_draft  # noqa: E402

CLI = os.environ.get("CIVVIS_CPL_CLI")
BOARD = os.environ.get("CIVVIS_CPL_OPENING")


class SharedTranscript(unittest.TestCase):
    def test_simulator_example_uses_the_same_seats_as_the_firaxis_fixture(self):
        draft = cpl_draft.generate("PremierStandard01", cpl_draft.rotation([]))
        case = json.loads(cpl_draft.CATALOG.with_name("fixtures.json").read_text())["rounds"][0][0]
        self.assertEqual(draft, case)
        self.assertEqual(draft["map"], "pangaea")
        self.assertEqual(len(set(draft["seats"])), 8)


@unittest.skipUnless(CLI and BOARD, "supply a local CLI and private opening")
class ReplayChecks(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.source = Path(BOARD)
        cls.game = json.loads(cls.source.with_name("match.json").read_text())
        cls.grid = json.loads(cls.source.read_text())
        cpl_board.archive(cls.source.parent, cls.game, verify=True)

    def run_cli(self, *args, reject=False):
        p = subprocess.run([CLI, "scrimmage", "--side-a", "siege,jack,holy,moonshot",
                            "--side-b", "swing,foundry,tourist,forward", "--inspect-starts",
                            *args], capture_output=True, text=True, timeout=30)
        if reject:
            self.assertNotEqual(p.returncode, 0, p.stdout[:120])
            self.assertNotIn("panicked", p.stderr)
            self.assertEqual(p.stdout, "")
            return
        self.assertEqual(p.returncode, 0, p.stderr)
        return json.loads(p.stdout)

    def test_compare_host_and_simulator(self):
        result = self.run_cli("--opening", self.source.parent, "--require-clear-start")
        grid = self.grid
        self.assertEqual(result["map"], grid["map"])
        self.assertEqual(result["seed"], grid["map_seed"])
        self.assertEqual(result["teams"], grid["teams"])
        self.assertEqual(result["draft"]["seats"], grid["leaders"])
        self.assertEqual(result["starts"]["city_states"], 12)
        self.assertEqual(result["starts"]["settlers"], [[x - y // 2, y] for x, y in grid["starts"]])
        self.assertEqual(result["opening"]["sha256"], self.game["opening"]["sha256"])
        self.assertEqual(result["opening"]["board"], grid["board"])
        self.assertFalse(any(result["cheat_levels"].values()))
        self.assertNotIn("games", result)
        self.assertNotIn("outcome", result)
        self.assertNotIn("tiles", result["starts"])

    def test_wrong_settings_and_history_do_not_play(self):
        with tempfile.TemporaryDirectory() as directory:
            arm = Path(directory)
            (arm / "opening.json").write_bytes(self.source.read_bytes())
            for path, value in [
                    (("errors",), ["wrong mods"]), (("technical_review",), ["bad start"]),
                    (("opening", "sha256"), "0" * 64), (("observed", "cheat.1"), "2"),
                    (("observed", "start.0"), "10000,-1"), (("observed", "minors"), ""),
                    (("observed", "minor_seats"), ""), (("observed", "game.MPH_OFFICIAL_GAME"), "true"),
                    (("inputs", "database", "victories", "profile"), "stock"),
                    (("inputs", "draft", "actions"), [])]:
                with self.subTest(path=path):
                    record = copy.deepcopy(self.game)
                    node = record
                    for key in path[:-1]:
                        node = node[key]
                    node[path[-1]] = value
                    (arm / "match.json").write_text(json.dumps(record))
                    self.run_cli("--opening", arm, reject=True)
            (arm / "match.json").write_text(json.dumps(self.game))
            self.run_cli("--opening", arm, "--pairs", "2", reject=True)
            self.run_cli("--opening", arm, "--seed", str(self.grid["map_seed"] + 1), reject=True)
            # Even a self-consistent digest cannot legitimize two settlers at one site.
            record, grid = copy.deepcopy(self.game), copy.deepcopy(self.grid)
            grid["starts"][0] = grid["starts"][1]
            record["observed"]["start.0"] = record["observed"]["start.1"]
            changed = json.dumps(grid).encode()
            (arm / "opening.json").write_bytes(changed)
            record["opening"]["sha256"] = hashlib.sha256(changed).hexdigest()
            (arm / "match.json").write_text(json.dumps(record))
            self.run_cli("--opening", arm, reject=True)

    def test_draft_only_preserves_seats_but_uses_the_generator(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "draft.json"
            draft = self.game["inputs"]["draft"]
            path.write_text(json.dumps(draft))
            result = self.run_cli("--draft", path, "--seed", "64302")
            self.assertEqual(result["draft"], draft)
            self.assertNotIn("opening", result)
            self.run_cli("--opening", self.source.parent, "--draft", path, reject=True)
            other = next(name for name in cpl_draft.MAPS if name != draft["map"])
            self.run_cli("--draft", path, "--map", other, reject=True)


if __name__ == "__main__":
    unittest.main()

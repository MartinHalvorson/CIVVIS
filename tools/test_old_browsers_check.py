#!/usr/bin/env python3
"""What the old-browser check calls a fault, and that its workflow asks for browsers it knows."""

import json
import re
import shutil
import subprocess
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CHECK = ROOT / "tools/old_browsers_check.mjs"
WORKFLOW = (ROOT / ".github/workflows/old-browsers-auto-6h.yml").read_text(encoding="utf-8")
SEEN = {
    "plays": ["", {"status": 200, "turn": 2}, []],
    "stands still": ["", {"status": 200, "turn": 1}, []],
    "black page": ["", {"status": 200, "turn": 0}, ["Invalid regular expression: x", "Invalid regular expression: x"]],
    "plays, a script failed": ["", {"status": 200, "turn": 9}, ["cx.roundRect is not a function"]],
    "goes on without": ["", {"status": 200, "turn": 9}, ["Can't find variable: OffscreenCanvas"]],
    "no table": ["home/", {"status": 200, "turn": 0, "ranked": 0}, []],
    "table": ["home/", {"status": 200, "turn": 0, "ranked": 12}, []],
    "down": ["debugger", {"status": 503}, []],
}
ASK = """import { BROWSERS, PAGES, faults } from %s;
const seen = %s, said = {};
for (const [name, [path, ...rest]] of Object.entries(seen)) said[name] = faults(PAGES.find((page) => page.path === path), ...rest);
console.log(JSON.stringify({ said, browsers: Object.keys(BROWSERS) }));"""


@unittest.skipUnless(shutil.which("node"), "node is not installed")
class TheCheck(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        script = ASK % (json.dumps(CHECK.as_uri()), json.dumps(SEEN))
        answer = subprocess.run(["node", "--input-type=module", "-e", script], capture_output=True, text=True, check=True)
        cls.answer = json.loads(answer.stdout)

    def test_what_is_a_fault(self):
        said = self.answer["said"]
        for name in ("plays", "goes on without", "table"):
            self.assertEqual(said[name], [], name)
        self.assertEqual(said["stands still"], ["never showed a game that plays on"])
        self.assertEqual(said["black page"], ["never showed a game that plays on",
                                              "script error: Invalid regular expression: x"])
        self.assertEqual(said["plays, a script failed"], ["script error: cx.roundRect is not a function"])
        self.assertEqual(said["no table"], ["never showed the rankings"])
        self.assertEqual(said["down"], ["answers 503"])

    def test_the_workflow_asks_for_browsers_it_knows(self):
        asked = {browser for listed in re.findall(r'browsers: "([^"]+)"', WORKFLOW) for browser in listed.split()}
        self.assertEqual(asked, set(self.answer["browsers"]))


if __name__ == "__main__":
    unittest.main()

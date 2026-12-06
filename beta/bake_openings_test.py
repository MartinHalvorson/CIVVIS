#!/usr/bin/env python3
"""A first visit's opening turns: `beta/bake_openings.mjs`, run in node.

A first visit's world is drawn from the build's bank while the engine
downloads, and its first turns are shown from the build's recording of them
until the engine is in (`beta/bake_openings.mjs` records them at publish,
`beta/shim.js` hands them over). `bake_openings_test.mjs` holds the checks:
what is written is read back exactly by `shim.js` itself, and a recording is
only made of an engine that plays those turns the same whatever else it is
asked. So are the worlds the simulator's other pages open on: the request each
posts is read out of `shim.js` itself. `shim_test.py` runs the page's half in
a browser.
"""

from __future__ import annotations

import pathlib
import shutil
import subprocess
import sys
import unittest

HERE = pathlib.Path(__file__).resolve().parent


@unittest.skipUnless(shutil.which("node"), "needs node, as baking the openings does")
class OpeningTurns(unittest.TestCase):
    def test_written_read_back_and_recorded(self) -> None:
        ran = subprocess.run(
            ["node", str(HERE / "bake_openings_test.mjs")], capture_output=True, text=True, timeout=300)
        sys.stdout.write(ran.stdout)
        self.assertEqual(ran.returncode, 0, ran.stderr)


if __name__ == "__main__":
    unittest.main()

#!/usr/bin/env python3
"""What a build bakes for a first visit: `beta/bake_openings.mjs`, run in node.

A first visit's world is drawn from the build's bank while the engine
downloads, and stands still until that engine plays it: a build records none
of a world's turns (`beta/bake_openings.mjs` bakes where each world starts,
`beta/shim.js` draws it). `bake_openings_test.mjs` holds the checks: nothing
in the bake or the shim records or hands over a turn, the worlds the
simulator's other pages open on are asked for as `shim.js` asks, and the
brotli copies the site sends are their files' text. `shim_test.py` runs the
page's half in a browser.
"""

from __future__ import annotations

import pathlib
import shutil
import subprocess
import sys
import unittest

HERE = pathlib.Path(__file__).resolve().parent


@unittest.skipUnless(shutil.which("node"), "needs node, as baking the openings does")
class BakedOpenings(unittest.TestCase):
    def test_baked_and_nothing_recorded(self) -> None:
        ran = subprocess.run(
            ["node", str(HERE / "bake_openings_test.mjs")], capture_output=True, text=True, timeout=300)
        sys.stdout.write(ran.stdout)
        self.assertEqual(ran.returncode, 0, ran.stderr)


if __name__ == "__main__":
    unittest.main()

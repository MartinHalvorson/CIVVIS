#!/usr/bin/env python3
"""The engine in two parts: `beta/engine_halves.mjs`, run in node.

A first visit's world plays on the first part of the engine while the second
is on its way (`beta/engine_halves.mjs` makes them at publish, `beta/worker.js`
runs them). `engine_halves_test.mjs` holds the checks, on an engine made by
hand: the parts answer as the engine does and are the engine again, byte for
byte; and `worker.js` itself is given a second part that is late, broken, gone
or another build's.
"""

from __future__ import annotations

import pathlib
import shutil
import subprocess
import sys
import unittest

HERE = pathlib.Path(__file__).resolve().parent


@unittest.skipUnless(shutil.which("node"), "needs node, as publishing the parts does")
class TheEngineInTwoParts(unittest.TestCase):
    def test_the_same_answers_and_the_engine_again(self) -> None:
        ran = subprocess.run(
            ["node", str(HERE / "engine_halves_test.mjs")], capture_output=True, text=True, timeout=120)
        sys.stdout.write(ran.stdout)
        self.assertEqual(ran.returncode, 0, ran.stderr)


if __name__ == "__main__":
    unittest.main()

#!/usr/bin/env python3
"""The engine's differences: `beta/engine_delta.mjs`, run in node.

A returning visit downloads what turns the engine its browser holds into this
build's, in place of the engine (`beta/engine_delta.mjs` writes it at publish,
`beta/worker.js` applies it). `engine_delta_test.mjs` holds the checks: the
format read forwards by `worker.js` itself and backwards by the publisher, and
a site's lanes carried from build to build with nothing but what the site
serves. `engine_download_test.py` runs the browser's half in a browser.
"""

from __future__ import annotations

import pathlib
import shutil
import subprocess
import sys
import unittest

HERE = pathlib.Path(__file__).resolve().parent


@unittest.skipUnless(shutil.which("node"), "needs node, as publishing the differences does")
class EngineDifferences(unittest.TestCase):
    def test_made_read_back_and_carried_from_build_to_build(self) -> None:
        ran = subprocess.run(
            ["node", str(HERE / "engine_delta_test.mjs")], capture_output=True, text=True, timeout=300)
        sys.stdout.write(ran.stdout)
        self.assertEqual(ran.returncode, 0, ran.stderr)


if __name__ == "__main__":
    unittest.main()

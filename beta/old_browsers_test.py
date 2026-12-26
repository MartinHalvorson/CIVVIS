#!/usr/bin/env python3
"""The pages can be read by the browsers that can run the engine.

The engine needs nothing newer than Safari 15. The pages did: on 2026-12-26 one
expression that looks behind itself (`(?<=`, `(?<!`) stood in app_setup.js.
Safari before 16.4 cannot read such a script at all, so on an iPhone 6s or 7,
which stay on iOS 15, civvis.ai was a black page. Chrome 101 and Firefox 97
played.

    python3 beta/old_browsers_test.py
"""
from __future__ import annotations

import json
import pathlib
import re
import unittest

from headless import Chrome, chrome_installed

ROOT = pathlib.Path(__file__).resolve().parents[1]
STAND_IN = re.search(r"^for \(const kind of \[globalThis\.CanvasRenderingContext2D, globalThis\.Path2D\]\) \{\n.*?^\}\n",
                     (ROOT / "web/assets/app_palette.js").read_text(encoding="utf-8"), re.DOTALL | re.MULTILINE).group(0)
#: The rounded rectangles the map draws, and two that are asked for more than fits.
BOXES = [[10, 10, 80, 30, 5], [10, 50, 80, 30, 15], [110, 10, 40, 60, [12, 12, 0, 0]], [170, 10, 60, 30, [4, 9]],
         [170, 50, 60, 30, 40], [110, 80, 90, 14, [30, 3, 9, 1]], [10, 90, 50, 20]]
DRAW = """(() => {
  const draw = (path) => {
    const canvas = document.createElement("canvas");
    canvas.width = 240; canvas.height = 120;
    const cx = canvas.getContext("2d");
    for (const box of %s) {
      const at = path ? new Path2D() : cx;
      if (!path) cx.beginPath();
      at.roundRect(...box);
      path ? cx.fill(at) : cx.fill();
    }
    return cx.getImageData(0, 0, 240, 120).data;
  };
  const own = [draw(false), draw(true)];
  delete CanvasRenderingContext2D.prototype.roundRect;
  delete Path2D.prototype.roundRect;
  %s
  return JSON.stringify([draw(false), draw(true)].map((ours, i) => {
    let most = 0, ink = 0;
    ours.forEach((value, at) => { most = Math.max(most, Math.abs(value - own[i][at])); ink += value; });
    return { most, ink: ink > 0 };
  }));
})()"""


class WhatIsPublished(unittest.TestCase):
    def test_no_expression_looks_behind_itself(self):
        pages = [path for folder in ("web", "beta") for kind in ("*.js", "*.mjs", "*.html")
                 for path in (ROOT / folder).rglob(kind)
                 if "vendor" not in path.parts and "node_modules" not in path.parts and "_test." not in path.name]
        self.assertGreater(len(pages), 20)
        for path in pages:
            for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
                self.assertNotRegex(line, r"\(\?<[=!]", f"{path.relative_to(ROOT)}:{number}: Safari before 16.4 cannot "
                                    "read this script; match the character before and put it back")


@unittest.skipUnless(chrome_installed(), "Chrome is not installed")
class ARoundedRectangle(unittest.TestCase):
    def test_ours_is_drawn_as_the_browsers_own(self):
        chrome = Chrome("old-browsers")
        self.addCleanup(chrome.close)
        for drawn in json.loads(chrome.dev.evaluate(DRAW % (json.dumps(BOXES), STAND_IN))):
            self.assertTrue(drawn["ink"])
            self.assertLessEqual(drawn["most"], 24, "a shade at the edge of a curve is all that may differ")


if __name__ == "__main__":
    unittest.main()

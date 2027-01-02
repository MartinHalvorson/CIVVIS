#!/usr/bin/env python3
"""The lines of the technology and civics trees meet their nodes, and an open tree is laid out once.

A node's text is fitted after the tree is written (`responsiveFit`), and its
box grows with it. The lines were drawn before that and stood up to 244 pixels
off (2027-01-02, docs/VIEWER_SMOOTHNESS.md, "A tree opens at once, and its lines
meet its nodes"). And a node moved everything it has in 120 ms, its new text size
too, so each of the pictures in between laid the whole tree out. What is held
here:

  * the lines are drawn when the browser has laid the nodes out, and again when
    a node comes to another size, and the old lines go;
  * a browser that cannot say when draws them at once;
  * no rule of the page moves everything: a transition names what it moves.

`onceTreeIsLaid` is cut out of `web/assets/app_moments.js` as it ships and runs in node
on stand-ins for the browser.
"""

from __future__ import annotations

import json
import pathlib
import re
import shutil
import subprocess
import unittest

WEB = pathlib.Path(__file__).resolve().parent.parent / "web"
APP, MOMENTS = ((WEB / "assets" / name).read_text(encoding="utf-8").replace("\r\n", "\n")
                for name in ("app.js", "app_moments.js"))


def body(script: str, name: str) -> str:
    start = script.index(f"\nfunction {name}(") + 1
    return script[start:script.index("\n}\n", start) + 2]


def once_laid(observer: str, then: str):
    start = MOMENTS.index("let treeIsLaid = null;")
    script = """
      let open = true, sizes = null; const watched = [], drawn = [];
      const document = {getElementById: () => ({classList: {contains: () => open}})};
      const holder = {querySelectorAll: () => ["a node", "another"]};
    """ + observer + MOMENTS[start:MOMENTS.index("\n}\n", MOMENTS.index("function onceTreeIsLaid(", start)) + 2] + then
    return json.loads(subprocess.run(["node", "-e", script], check=True, capture_output=True, text=True).stdout)


WATCHES = """
      class ResizeObserver {
        constructor(act) { sizes = act; }
        disconnect() { watched.length = 0; }
        observe(node) { watched.push(node); }
      }
"""


class TheTreesLines(unittest.TestCase):
    @unittest.skipUnless(shutil.which("node"), "node runs the page's own functions")
    def test_they_are_drawn_once_the_nodes_are_laid_and_when_one_changes(self):
        got = once_laid(WATCHES, """
          onceTreeIsLaid(holder, () => drawn.push("techs")); const early = [...drawn];
          sizes(); sizes(); const laid = [...drawn];
          onceTreeIsLaid(holder, () => drawn.push("civics")); sizes(); const other = [...drawn];
          open = false; sizes();
          console.log(JSON.stringify({early, laid, other, shut: drawn.length, watched}));
        """)
        self.assertEqual(got, {"early": [], "laid": ["techs", "techs"], "other": ["techs", "techs", "civics"],
                               "shut": 3, "watched": ["a node", "another"]})

    @unittest.skipUnless(shutil.which("node"), "node runs the page's own functions")
    def test_a_browser_that_cannot_say_when_draws_them_at_once(self):
        self.assertEqual(once_laid("", """
          onceTreeIsLaid(holder, () => drawn.push("techs")); console.log(JSON.stringify(drawn));
        """), ["techs"])

    def test_the_tree_waits_for_them_and_the_old_ones_go(self):
        opening = body(APP, "openTree")
        self.assertEqual(opening.count("drawTreeLines("), 1)
        self.assertLess(opening.index("onceTreeIsLaid("), opening.index("drawTreeLines("))
        # Nothing is measured while the tree is written, but for the place it is kept at.
        self.assertNotRegex(opening[:opening.index("onceTreeIsLaid(")], r"offset(Left|Top|Width|Height)|getBoundingClientRect")
        self.assertIn('holder.querySelector(".tlines")?.remove();', body(MOMENTS, "drawTreeLines"))

    def test_a_transition_names_what_it_moves(self):
        rules = 0
        for page in [WEB / "index.html", *sorted((WEB / "assets").glob("*.js"))]:
            text = page.read_text(encoding="utf-8")
            for found in re.finditer(r"(?<![\w-])transition:\s*([^;}\"`]+)", text):
                for part in re.split(r",(?![^(]*\))", found[1].split("!important")[0]):
                    rules += 1
                    self.assertRegex(part.strip(), r"^(--)?[a-z][a-z-]*( |$)", f"{page.name}: transition: {found[1]}")
                    self.assertNotRegex(part.strip(), r"^all\b", f"{page.name}: transition: {found[1]}")
        self.assertGreater(rules, 40)


if __name__ == "__main__":
    unittest.main()

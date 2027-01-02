#!/usr/bin/env python3
"""An order in a played game lays the page out once: the rules that keep it so, run as they ship.

A box read after the page has changed makes the browser lay the page out
before it can answer. Traced in a played game (2027-01-02,
docs/VIEWER_SMOOTHNESS.md, "An order lays the page out once"), scripts did so
twice for each order and five times for each end of a turn, a third of the
page's work for an order on an old laptop, for heights and edges that were what
they had been. What is held here:

  * a corner's height is read by the drawing only while none is published, and
    both corners' heights are read before either is written;
  * the unit bar is patched, and the focus leaves it first;
  * the turn button's words are written when they change;
  * the debugger's bar is measured once its picture stands, and at once only
    when it has no place yet or belongs to a split.

The functions are cut out of `web/assets/app.js` and
`web/assets/app_debugger.js` as they ship and run in node on stand-ins for the
browser.
"""

from __future__ import annotations

import json
import pathlib
import shutil
import subprocess
import unittest

ASSETS = pathlib.Path(__file__).resolve().parent.parent / "web" / "assets"


def source(script: str) -> str:
    return (ASSETS / script).read_text(encoding="utf-8").replace("\r\n", "\n")


def function(script: str, name: str) -> str:
    text = source(script)
    start = text.index(f"\nfunction {name}(") + 1
    return text[start:text.index("\n}\n", start) + 2]


def node(script: str):
    out = subprocess.run(["node", "-e", script], check=True, capture_output=True, text=True).stdout
    return json.loads(out)


# A page that writes down what is read of it and what is written to it.
PAGE = """
const did = [], css = {};
const box = (name, height) => ({name, height, hidden: false, style: {display: "block"},
  getBoundingClientRect() { did.push("read " + name); return {height: this.height, left: 0}; }});
const boxes = {actionpanel: box("actionpanel", 90), ubar: box("ubar", 180),
  maparea: {style: {getPropertyValue: key => css[key] || ""}}};
const area = boxes.maparea;
const document = {getElementById: id => boxes[id]};
const getComputedStyle = () => ({display: "block"});
const civ6Frame = () => true;
const setCssProp = (style, key, value) => { if (css[key] !== value) { css[key] = value; did.push("write " + key); } };
"""


@unittest.skipUnless(shutil.which("node"), "node runs the page's own functions")
class AnOrderLaysThePageOutOnce(unittest.TestCase):
    def test_a_height_that_is_published_is_the_watchers_to_keep(self):
        got = node(PAGE + function("app.js", "soloHeight") + function("app.js", "publishSoloHeight") +
                   "let cornersWatched = true;\n" + function("app.js", "publishCornerHeight") + """
          const said = [];
          const publish = () => { did.length = 0; publishCornerHeight(boxes.ubar, "--solo-unit-height"); said.push([...did]); };
          publish(); publish();                       // none yet, and then one
          css["--solo-unit-height"] = "0px"; publish(); // the bar was away
          cornersWatched = false; publish();          // a browser with no ResizeObserver
          console.log(JSON.stringify(said));
        """)
        read = ["read ubar", "write --solo-unit-height"]
        self.assertEqual(got, [read, [], read, ["read ubar"]])

    def test_the_watcher_reads_both_corners_before_it_writes_either(self):
        text = source("app.js")
        block = text[text.index("{\n  const corner = typeof ResizeObserver"):]
        block = block[:block.index("\n}\n") + 2]
        got = node(PAGE + function("app.js", "soloHeight") + """
          let cornersWatched = false, changed = null;
          class ResizeObserver { constructor(act) { changed = act; } observe() {} }
        """ + block + """
          changed();
          console.log(JSON.stringify([cornersWatched, did, css]));
        """)
        self.assertEqual(got, [True, ["read actionpanel", "read ubar",
                                      "write --solo-action-height", "write --solo-unit-height"],
                               {"--solo-action-height": "90px", "--solo-unit-height": "180px"}])

    def test_the_unit_bar_is_patched_and_the_focus_leaves_it(self):
        drawn = function("app.js", "drawUbar")
        self.assertNotIn("bar.innerHTML", drawn)
        ending = drawn[drawn.index("  if (bar.contains(document.activeElement))"):]
        self.assertLess(ending.index(".blur()"), ending.index("patchHudMarkup(bar, h);"))
        self.assertLess(ending.index("patchHudMarkup(bar, h);"), ending.index('publishCornerHeight(bar, "--solo-unit-height");'))
        # A line with a style of its own is never made out of another box, which
        # would keep that style (`HUD_PATCH_KEEPS`).
        self.assertNotRegex(drawn, r'<div(?![^>]*data-key)[^>]* style=')

    def test_the_turn_button_is_written_when_its_words_change(self):
        got = node(function("app.js", "sayOnTurnButton") + """
          const wrote = [], button = {set innerHTML(html) { wrote.push(html); }};
          for (const words of ["Next turn", "Next turn", "Please wait", "Next turn"]) sayOnTurnButton(button, words);
          console.log(JSON.stringify(wrote));
        """)
        self.assertEqual(got, ["Next turn", "Please wait", "Next turn"])
        self.assertNotIn("button.innerHTML", function("app.js", "drawTurnButton"))

    def test_the_debuggers_bar_is_measured_once_its_picture_stands(self):
        text = source("app_debugger.js")
        self.assertIn("try { drawDebugBar(false); debugDockSoon();", text)
        got = node("""
          const did = [], frames = [], later = [];
          const requestAnimationFrame = act => frames.push(act), setTimeout = act => later.push(act);
          let debugBar = null, debugDocked = 0, debugSplit = null, debugDockDue = false;
          const debugDock = () => did.push("dock");
          const take = () => did.splice(0).length;
        """ + function("app_debugger.js", "debugDockSoon") + """
          const said = [];
          debugDockSoon(); said.push(take());                        // no bar
          debugBar = {hidden: true}; debugDockSoon(); said.push(take()); // put away
          debugBar.hidden = false; debugDockSoon(); said.push(take());   // no place yet
          debugDocked = 96;
          debugDockSoon(); debugDockSoon(); said.push(take(), frames.length);
          frames.splice(0).forEach(act => act()); said.push(take());     // the picture
          later.splice(0).forEach(act => act()); said.push(take());      // and after it
          debugDockSoon(); said.push(frames.length);                     // the next state's
          debugSplit = {}; debugDockSoon(); said.push(take());
          console.log(JSON.stringify(said));
        """)
        self.assertEqual(got, [0, 0, 1, 0, 1, 0, 1, 1, 1])


if __name__ == "__main__":
    unittest.main()

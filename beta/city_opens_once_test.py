#!/usr/bin/env python3
"""A city opens with the page laid out once: the rules that keep it so, run as they ship.

Traced in a played game (2027-01-02, docs/VIEWER_SMOOTHNESS.md, "A city opens
with one layout"), opening a city had the page laid out five times by its own
scripts. What is held here:

  * where the open map's middle is, is read before the page is changed, and the
    map is painted by the next frame and not in between;
  * the two columns are written when they say something else than they did, so
    the answer about goods out of reach, mostly nothing new, costs nothing;
  * the place in the list is what the list last said, not asked while drawing;
  * a panel that was put away is not fitted, and comes back with the width it
    had.

The functions are cut out of `web/assets/app.js` as they ship and run in node
on stand-ins for the browser.
"""

from __future__ import annotations

import json
import pathlib
import re
import shutil
import subprocess
import unittest

APP = (pathlib.Path(__file__).resolve().parent.parent / "web" / "assets" / "app.js").read_text(
    encoding="utf-8").replace("\r\n", "\n")


def function(name: str) -> str:
    start = APP.index(f"\nfunction {name}(") + 1
    return APP[start:APP.index("\n}\n", start) + 2]


def node(script: str):
    out = subprocess.run(["node", "-e", script], check=True, capture_output=True, text=True).stdout
    return json.loads(out)


OPENING = """
const did = [], names = new Set();
const classes = id => ({add(name) { did.push(`${id} ${name}`); names.add(id); }, contains: () => names.has(id)});
const document = {getElementById: id => ({classList: classes(id)}), body: {classList: classes("body")}};
const window = {}, SPEC = false;
let cityScreenId = null, selCity = null, sel = {id: 3}, gpuNeedsSettledPaint = false;
const state = {cities: [{id: 7, pos: [1, 2]}, {id: 8, pos: [4, 5]}]};
const cityScreenOpen = () => names.has("cityscreen"), cityCanBeRead = () => true;
const closeScreens = () => did.push("others away"), bringToFront = () => did.push("in front");
const centerOn = pos => did.push(`centre ${pos}`), draw = () => did.push("draw");
const clearUnitIntel = () => {}, drawUbar = () => did.push("unit bar"), drawCityScreen = () => did.push("columns");
"""


@unittest.skipUnless(shutil.which("node"), "node runs the page's own functions")
class ACityOpensWithOneLayout(unittest.TestCase):
    def test_the_middle_is_read_before_the_page_is_changed(self):
        got = node(OPENING + function("openCityScreen") + """
          openCityScreen(7); const first = [...did], owed = gpuNeedsSettledPaint;
          did.length = 0; gpuNeedsSettledPaint = false; openCityScreen(7); const again = [...did, gpuNeedsSettledPaint];
          did.length = 0; openCityScreen(8); const other = [...did, gpuNeedsSettledPaint];
          console.log(JSON.stringify({first, owed, again, other}));
        """)
        self.assertEqual(got["first"], ["others away", "in front", "centre 1,2", "unit bar",
                                        "cityscreen open", "body city-open", "columns"])
        self.assertTrue(got["owed"], "the next frame paints the city's tiles")
        self.assertEqual(got["again"], ["cityscreen open", "body city-open", "columns", False])
        self.assertIn("centre 4,5", got["other"])
        self.assertIs(got["other"][-1], True)

    def test_a_column_is_written_when_it_says_something_else(self):
        got = node(function("writeWhereNew") + """
          let writes = 0; const column = {set innerHTML(words) { writes++; this.words = words; }};
          const said = ["a", "a", "b", "b", "a"].map(words => writeWhereNew(column, words));
          console.log(JSON.stringify({said, writes, words: column.words}));
        """)
        self.assertEqual(got, {"said": [True, False, True, False, True], "writes": 3, "words": "a"})

    def test_both_columns_go_through_it_and_nothing_is_read_while_drawing(self):
        drawing = function("drawCityScreen")
        self.assertEqual(drawing.count("writeWhereNew("), 3)
        self.assertNotIn("innerHTML", drawing)
        self.assertIsNone(re.search(r"scrollTop(?! = cityBuildScrolled)|getBoundingClientRect|client(Width|Height)", drawing))

    def test_the_list_says_how_far_it_is_scrolled(self):
        start = APP.index("let cityBuildScrolled = 0;")
        got = node("""
          let heard; const document = {getElementById: () => ({addEventListener: (kind, act, how) => { heard = {kind, act, how}; }})};
        """ + APP[start:APP.index("\n}, ", start)] + "\n}, {capture:true, passive:true});\n" + """
          heard.act({target: {isConnected: true, scrollTop: 240}}); const moved = cityBuildScrolled;
          heard.act({target: {isConnected: false, scrollTop: 0}});   // the list that was replaced
          console.log(JSON.stringify([heard.kind, heard.how, moved, cityBuildScrolled]));
        """)
        self.assertEqual(got, ["scroll", {"capture": True, "passive": True}, 240, 240])

    def test_a_panel_put_away_is_not_fitted_and_comes_back_as_it_was(self):
        start = APP.index("const responsiveTypeWidths = new WeakMap();")
        got = node("""
          let sizes; class ResizeObserver { constructor(act) { sizes = act; } }
          const did = [], paintMapOnceAfter = work => work();
          const syncResponsiveTypeBox = (root, width) => did.push(`band ${width}`);
          const recheckResponsiveType = () => did.push("gone over"), scheduleResponsiveType = () => did.push("from nothing");
        """ + APP[start:APP.index("function registerResponsiveTypeRoot(", start)] + """
          const panel = {}, told = [];
          for (const [width, height] of [[600, 400], [0, 0], [600, 400], [600, 300], [0, 0], [500, 400]]) {
            did.length = 0; sizes([{target: panel, contentRect: {width, height}}]); told.push([...did]);
          }
          console.log(JSON.stringify(told));
        """)
        self.assertEqual(got, [["band 600", "from nothing"], [], ["band 600", "gone over"],
                               ["band 600", "gone over"], [], ["band 500", "from nothing"]])


if __name__ == "__main__":
    unittest.main()

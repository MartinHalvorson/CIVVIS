#!/usr/bin/env python3
"""A size the standings have held is not measured again.

Every turn some rows change places and some figures gain a digit, and each
time the type fitter set those cells to their largest type, laid the page out,
sized them, laid it out again and looked once more: about 16 cells a turn, of
which 84 in 100 asked for a size their column had already had (2026-12-23,
docs/VIEWER_SMOOTHNESS.md). What a remembered size stands on is checked here:
the words of the cell, the cell's own marks, the rest of its column where the
column is one size, and the width of the tracks.

The functions are cut out of `web/assets/*.js` as they ship and run in node on
stand-ins for the browser.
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
    return text[start:text.index("\n}\n", start) + 3]


def cut(script: str, start: str, end: str) -> str:
    text = source(script)
    at = text.index(start)
    return text[at:text.index(end, at)]


def node(script: str):
    done = subprocess.run(["node", "-"], input=script, capture_output=True, text=True)
    if done.returncode:
        raise AssertionError(done.stderr[-3000:])
    return json.loads(done.stdout)


#: A table of cells whose words are as wide as they are long, with the fitter's
#: own bookkeeping around them. `turn()` is one pass; it says what was measured.
TABLE = (
    "const performance = {now: () => 1000}, leanEffects = () => true;\n"
    "const RESPONSIVE_TYPE_WHOLE_EVERY_MS = 4000, RESPONSIVE_TYPE_SETTLE_MS = 4000;\n"
    "const responsiveTypeFits = new WeakMap(), responsiveTypeRoots = new Set(), responsiveTypeWholeRoots = new Set();\n"
    "const responsiveTypeWholeAt = new WeakMap(), responsiveTypeSettling = new Set();\n"
    "let responsiveTypeFrame = 0, responsiveTypeSettleTimer = 0, boxes = 0, measured = [];\n"
    "const setTimeout = () => 1, clearTimeout = () => {}, settleResponsiveType = () => {};\n"
    "const responsiveTypeRootEpoch = new WeakMap();\n"
    + function("app_setup.js", "bumpResponsiveTypeEpoch")
    + cut("app_standings.js", "const TABULAR_HUD_SELECTOR = ", "function hudNumericTickKeepsShape(")
    + cut("app_standings.js", "const hudFitsKnown = ", "// A paused poll that returns")
    + function("app.js", "responsiveFitHolds")
    + function("app.js", "responsiveFitWithColumns")
    + function("app.js", "fitResponsiveType") + r"""
const hud = {id: "playerhud", isConnected: true, className: "", dataset: {}};
const responsiveFitBox = element => { boxes++; return `${element.box},${element.textContent.length}`; };
// The largest type that fits the room, and one size for a `together` column.
const responsiveFit = (elements, targets) => {
  const sizes = new Map(), shared = new Map();
  for (const element of elements) {
    measured.push(element.textContent);
    const rule = targets.get(element), size = Math.min(rule.max, Math.floor(element.room / element.textContent.length));
    sizes.set(element, size); shared.set(rule, Math.min(shared.get(rule) ?? size, size));
  }
  for (const element of elements) if (targets.get(element).together) sizes.set(element, shared.get(targets.get(element)));
  for (const [element, size] of sizes) {
    element.style.fontSize = `${size}px`;
    responsiveTypeFits.set(element, {rule: targets.get(element), text: element.textContent, look: element.className,
                                     css: element.style.fontSize, clipped: false, box: null});
  }
};
const cell = (column, words, room, mark = "", tabular = false) => {
  const row = {className: "diplomacy-card", dataset: {}, parentElement: hud};
  const button = {className: "", dataset: {hudCol: column}, parentElement: row, get textContent() { return button.mark + element.textContent; }, mark};
  const element = {className: "", dataset: {}, style: {fontSize: ""}, textContent: words, room, box: 80, isConnected: true,
    parentElement: button, matches: () => tabular,
    closest: selector => selector === "[data-hud-col]" ? (column ? button : null) : selector === ".victory-turn" ? element.plate : null};
  return Object.assign(element, {button, row});
};
let targets = new Map();
const responsiveTextTargets = () => targets;
const turn = () => {
  measured = []; boxes = 0; responsiveTypeRoots.add(hud); fitResponsiveType();
  return {measured: [...measured].sort(), boxes};
};
const sizes = () => [...targets.keys()].map(element => element.style.fontSize).join();
"""
)


@unittest.skipUnless(shutil.which("node"), "needs node to run the page's code")
class ARememberedSize(unittest.TestCase):
    def test_a_figure_that_gains_a_digit_its_column_has_had_is_not_measured(self):
        out = node(TABLE + r"""
            const rule = {max: 15}, a = cell("gold", "99", 30, "", true), b = cell("gold", "100", 30, "", true), c = cell("food", "99", 30, "", true);
            targets = new Map([[a, rule], [b, rule], [c, rule]]);
            const first = turn(); const still = (a.textContent = "98", turn());
            a.textContent = "104"; const known = turn(), css = a.style.fontSize;
            c.textContent = "104"; const other = turn();
            console.log(JSON.stringify({first, still, known, css, other}));""")
        self.assertEqual(out["first"]["measured"], ["100", "99", "99"])
        # As wide as it was: nothing is asked at all.
        self.assertEqual(out["still"], {"measured": [], "boxes": 0})
        # As wide as another in its column has been: that size, and every box gone over.
        self.assertEqual(out["known"], {"measured": [], "boxes": 3})
        self.assertEqual(out["css"], "10px")
        # Another column is another width.
        self.assertEqual(out["other"]["measured"], ["104"])

    def test_two_rows_that_change_places_keep_their_columns_one_size(self):
        out = node(TABLE + r"""
            const rule = {max: 13, together: true}, a = cell("civ", "Macedon", 77), b = cell("civ", "Mali", 77), c = cell("civ", "Rome", 77);
            targets = new Map([[a, rule], [b, rule], [c, rule]]);
            turn(); const before = sizes();
            [a.textContent, b.textContent] = [b.textContent, a.textContent];
            const swapped = turn(), after = sizes();
            // A longer name: the whole column is measured, not the one cell.
            c.textContent = "Netherlands"; const longer = turn(), tighter = sizes();
            // The old names again, at a size that is no longer theirs.
            c.textContent = "Rome"; const back = turn(), last = sizes();
            console.log(JSON.stringify({before, swapped, after, longer, tighter, back, last}));""")
        self.assertEqual(out["before"], "11px,11px,11px")
        self.assertEqual((out["swapped"]["measured"], out["after"]), ([], out["before"]))
        self.assertEqual((len(out["longer"]["measured"]), out["tighter"]), (3, "7px,7px,7px"))
        self.assertEqual((len(out["back"]["measured"]), out["last"]), (3, out["before"]))

    def test_a_size_is_forgotten_with_what_it_stood_on(self):
        out = node(TABLE + r"""
            const rule = {max: 15}, said = {};
            const look = change => {
              const a = cell("civ", "Rome", 40), b = cell("civ", "Korea", 40);
              targets = new Map([[a, rule], [b, rule]]); bumpResponsiveTypeEpoch(hud); turn();
              a.textContent = "Korea"; change(a); return turn().measured;
            };
            said.nothing = look(() => {});
            said.mark = look(a => a.button.mark = "▲");
            said.row = look(a => a.row.className += " focus-player");
            said.tracks = look(() => bumpResponsiveTypeEpoch(hud));
            // A box that is not the one the size was measured in is measured after all.
            said.box = look(a => a.box = 60);
            // Off the table a cell's room is its neighbours' too.
            const a = cell("", "Rome", 40), b = cell("", "Korea", 40);
            targets = new Map([[a, rule], [b, rule]]); turn(); a.textContent = "Korea"; said.loose = turn().measured;
            console.log(JSON.stringify(said));""")
        self.assertEqual(out.pop("nothing"), [])
        for what, measured in out.items():
            self.assertEqual(measured, ["Korea"], what)

    def test_the_turn_plate_is_measured_as_one(self):
        out = node(TABLE + r"""
            const plate = {}, rule = {max: 15}, name = {max: 13}, era = cell("", "Ancient Age", 200), count = cell("", "Turn9/ 250", 200, "", true), far = cell("", "Rome", 50);
            era.plate = count.plate = plate; targets = new Map([[era, rule], [count, rule], [far, name]]); turn();
            count.textContent = "Turn8/ 250"; const ticked = turn();
            count.textContent = "Turn10/ 250"; const grew = turn();
            console.log(JSON.stringify({ticked, grew}));""")
        # The count has a word in it, and is as wide as it was all the same.
        self.assertEqual(out["ticked"], {"measured": [], "boxes": 0})
        self.assertEqual(out["grew"]["measured"], ["Ancient Age", "Turn10/ 250"])


@unittest.skipUnless(shutil.which("node"), "needs node to run the page's code")
class TheVictoryTrackersNames(unittest.TestCase):
    def test_names_that_change_places_on_a_path_are_not_measured_again(self):
        out = node(r"""
            let widths = 0, victoryTypeGuard = {key: "", type: 0};
            const DEDICATED_DISPLAY = false, DEDICATED_VICTORY_LEADERS = 2, VICTORY_TYPE_FLOOR = 8, applyVictoryType = () => {};
            const entry = name => ({hidden: false, dataset: {}, name, querySelector() { const its = this; return {get textContent() { return its.name; },
              get scrollWidth() { widths++; return 50; }, clientWidth: 100}; }});
            const paths = [["Rome", "Mali", "Korea"], ["Mali", "Rome", "Korea"]].map(names => names.map(entry));
            const tracks = paths.map(entries => ({querySelectorAll: () => entries}));
            const hud = {dataset: {typeShape: "rail"}, querySelectorAll: () => tracks};
            const fitVictoryTracker = () => ({rows: 2, type: 11, focusRank: -1, width: 200, columns: 1, trackEntries: paths});
            """ + function("app.js", "syncVictoryLeaderCapacity") + r"""
            const reads = () => { widths = 0; syncVictoryLeaderCapacity(hud); return widths; };
            const first = reads(), still = reads();
            [paths[0][0].name, paths[0][1].name] = ["Mali", "Rome"]; const swapped = reads();
            [paths[0][1].name, paths[0][2].name] = ["Korea", "Rome"]; const another = reads();
            console.log(JSON.stringify({first, still, swapped, another}));""")
        self.assertEqual(out, {"first": 4, "still": 0, "swapped": 0, "another": 4})


if __name__ == "__main__":
    unittest.main()

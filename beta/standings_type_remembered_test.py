#!/usr/bin/env python3
"""A size the standings have held is not measured again.

Every turn some rows change places and some figures gain a digit, and each
time the type fitter set those cells to their largest type, laid the page out,
sized them, laid it out again and looked once more: about 16 cells a turn, of
which 84 in 100 asked for a size their column had already had (2026-12-23,
docs/VIEWER_SMOOTHNESS.md). What a remembered size stands on is checked here:
the words of the cell, the cell's own marks, the rest of its column where the
column is one size, and the width of the tracks.

A turn of remembered sizes reads nothing off the page either (2026-12-25): the
first box read had all of it laid out, ahead of the layout its picture needs.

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
    "const responsiveTypeColumnCells = new Map(); let responsiveTypeReady = true, responsiveTypeFrame = 0, responsiveTypeSettleTimer = 0, boxes = 0, measured = [];\n"
    "const setTimeout = () => 1, clearTimeout = () => {}, settleResponsiveType = () => {};\n"
    "const responsiveTypeRootEpoch = new WeakMap();\n"
    + function("app_setup.js", "bumpResponsiveTypeEpoch")
    + cut("app_standings.js", "const TABULAR_HUD_SELECTOR = ", "function hudNumericTickKeepsShape(")
    + cut("app_standings.js", "const hudFitsKnown = ", "// A paused poll that returns")
    + function("app.js", "responsiveFitHolds")
    + function("app.js", "responsiveFitWithColumns")
    + function("app.js", "fitResponsiveType") + r"""
const hud = {id: "playerhud", isConnected: true, className: "", dataset: {}};
const document = {getElementById: id => id === "playerhud" ? hud : null}, scheduleResponsiveType = root => bumpResponsiveTypeEpoch(root);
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
const cell = (column, words, room, mark = "", tabular = false, look = "") => {
  const row = {className: "diplomacy-card", dataset: {}, parentElement: hud};
  const button = {className: look, dataset: {hudCol: column}, parentElement: row, get textContent() { return button.mark + element.textContent; }, mark};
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
        # As wide as another in its column has been: that size, and nothing read.
        self.assertEqual(out["known"], {"measured": [], "boxes": 0})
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

    def test_a_mark_that_comes_and_goes_brings_back_a_column_it_knows(self):
        out = node(TABLE + r"""
            const rule = {max: 13, together: true}, a = cell("civ", "Macedon", 77), b = cell("civ", "Mali", 77);
            targets = new Map([[a, rule], [b, rule]]); turn(); const look = mark => {
              a.button.mark = mark; a.textContent = a.textContent === "Macedon" ? "Hungary" : "Macedon"; return turn(); };
            const marked = look("▼"), plain = look(""), again = look("▼"), css = sizes();
            // Of the sets of cells a column has held a few are kept, the newest.
            for (let i = 0; i < HUD_COLUMNS_KEPT + 3; i++) { a.textContent = "x".repeat(7) + String.fromCharCode(65 + i); turn(); }
            const kept = hudFitsOf(hud).columns.get(rule).size;
            console.log(JSON.stringify({marked, plain, again, css, kept, most: HUD_COLUMNS_KEPT}));""")
        self.assertEqual(len(out["marked"]["measured"]), 2)
        self.assertEqual(out["plain"], {"measured": [], "boxes": 0})
        self.assertEqual((out["again"], out["css"]), ({"measured": [], "boxes": 0}, "11px,11px"))
        self.assertEqual(out["kept"], out["most"])

    def test_a_figure_fits_where_a_longer_one_stood_at_full_size(self):
        out = node(TABLE + r"""
            const rule = {max: 15}, said = {};
            const look = (had, then, room = 60, {mark = "", tabular = true, was = "ribbon-stat gold", now = was, column = "gold", other = "ab"} = {}) => {
              const a = cell("gold", had, room, "", tabular, was), b = cell(column, other, room, "", tabular, now);
              targets = new Map([[a, rule], [b, rule]]); bumpResponsiveTypeEpoch(hud); turn();
              b.button.mark = mark; b.textContent = then; const seen = turn(); return [seen.measured.length, b.style.fontSize];
            };
            said.shorter = look("1000", "99");
            said.point = look("10.0", "9.9");
            said.leads = look("1000", "99", 60, {now: "ribbon-stat gold category-leader"});
            said.longer = look("99", "1000");
            said.otherwise = look("1000", "9.9");
            // A longer figure that had to shrink says nothing of a shorter one.
            said.shrunk = look("10000", "9999", 60);
            said.elsewhere = look("1000", "99", 60, {column: "food"});
            said.beside = look("1000", "99", 60, {mark: "▲"});
            const marks = [cell("gold", "1000", 60, "▲", true), cell("gold", "9", 60, "▼", true)];
            targets = new Map(marks.map(a => [a, rule])); bumpResponsiveTypeEpoch(hud); turn();
            marks[1].button.mark = "▲"; marks[1].textContent = "99"; said.marked = [turn().measured.length, ""];
            // Of what fitted at full size the longest is kept, whichever came first.
            const kept = first => { const a = cell("gold", first[0], 60, "", true); targets = new Map([[a, rule]]); bumpResponsiveTypeEpoch(hud); turn();
              a.textContent = first[1]; turn(); a.textContent = "999"; return turn().measured.length; };
            said.longest = [kept(["1000", "9.9"]) + kept(["99", "1000"]) + 1, ""];
            said.uneven = look("1000", "99", 60, {tabular: false});
            said.another = look("1000", "99", 60, {now: "ribbon-stat cities"});
            console.log(JSON.stringify(said));""")
        for what in ("shorter", "point", "leads"):
            self.assertEqual(out.pop(what), [0, "15px"], what)
        self.assertEqual(out.pop("shrunk"), [1, "15px"])
        for what, (measured, _) in out.items():
            self.assertEqual(measured, 1, what)

    def test_what_a_cell_says_is_measured_in_that_cell(self):
        out = node(TABLE + r"""
            const rule = {max: 15}, a = cell("gold", "9", 60, "", true), b = cell("gold", "8", 60, "", true), name = cell("", "Rome", 60);
            targets = new Map([[a, rule], [b, rule], [name, rule]]); const first = turn();
            a.textContent = "100"; const grew = turn();
            // Taken as fitting, its box is read when the boxes next are, and it is not measured for that.
            b.textContent = "75"; const held = turn(), next = turn();
            name.textContent = "Korea"; const loose = turn(); const still = (a.textContent = "11", turn());
            console.log(JSON.stringify({first, grew, held, next, loose, still}));""")
        self.assertEqual(out["first"]["boxes"], 3)
        self.assertEqual(out["grew"], {"measured": ["100"], "boxes": 1})
        self.assertEqual((out["held"], out["next"]), ({"measured": [], "boxes": 0},) * 2)
        # Words that are in no cell can move any box.
        self.assertEqual(out["loose"], {"measured": ["Korea"], "boxes": 3})
        self.assertEqual(out["still"], {"measured": [], "boxes": 0})

    def test_the_other_words_of_a_cell_are_known_beside_these(self):
        out = node(TABLE + r"""
            const rule = {max: 13}, a = cell("city", "Rome", 70), note = {...a, textContent: "7"};
            a.button = a.parentElement; Object.defineProperty(a.button, "textContent", {get: () => a.textContent + note.textContent});
            note.closest = a.closest; note.style = {fontSize: ""}; note.dataset = {};
            targets = new Map([[a, rule], [note, rule]]); turn();
            // New beside it: what stands there is looked at, and measured if it moved.
            a.textContent = "Ostia"; const fresh = turn();
            a.textContent = "Rome"; const back = turn();
            a.textContent = "Arretium"; note.box = 60; const pushed = turn();
            console.log(JSON.stringify({fresh, back, pushed}));""")
        self.assertEqual(out["fresh"], {"measured": ["Ostia"], "boxes": 2})
        self.assertEqual(out["back"], {"measured": [], "boxes": 0})
        self.assertEqual(out["pushed"]["measured"], ["7", "Arretium"])

    def test_the_parents_width_counts_where_the_figure_is_measured_against_it(self):
        out = node(function("app.js", "responsiveFitBox") + r"""
            const at = wide => ({clientWidth: 18, clientHeight: 14, scrollWidth: 18, scrollHeight: 15, parentElement: {clientWidth: wide, clientHeight: 22}});
            const same = rule => responsiveFitBox(at(35), rule) === responsiveFitBox(at(36), rule);
            const tall = {...at(35), parentElement: {clientWidth: 35, clientHeight: 21}};
            console.log(JSON.stringify([same({max: 13}), same({max: 15, parentWidth: true}), responsiveFitBox(tall, {}) === responsiveFitBox(at(35), {})]));""")
        self.assertEqual(out, [True, False, False])
        fit = function("app.js", "responsiveFit")
        self.assertEqual((fit.count("parent.clientWidth"), fit.count("if (rule.parentWidth && parent) {")), (1, 1))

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
            // The table has another width: the watcher of its size says so.
            const width = wide => noteStandingsWidth([{target: {classList: {contains: () => false}}},
              {target: {classList: {contains: name => name === "diplomacy-ribbon"}, offsetWidth: 1000, clientWidth: 994,
                        getBoundingClientRect: () => ({width: wide + 6})}}]);
            width(994);
            said.width = look(() => width(991));
            said.nothing.push(...look(() => width(991.2)));
            // Off the table a cell's room is its neighbours' too.
            const a = cell("", "Rome", 40), b = cell("", "Korea", 40);
            targets = new Map([[a, rule], [b, rule]]); turn(); a.textContent = "Korea"; said.loose = turn().measured;
            console.log(JSON.stringify(said));""")
        self.assertEqual(out.pop("nothing"), [])
        watcher = cut("app.js", "const playerRibbonSizeObserver = ", "\n  : null;")
        self.assertIn("new ResizeObserver(entries => {\n      noteStandingsWidth(entries);", watcher)
        for what, measured in out.items():
            self.assertEqual(measured, ["Korea"], what)

    def test_the_width_a_table_is_fitted_for_is_not_news(self):
        """The first world was fitted, and then the watcher of the table's width
        told of it for the first time and all of it was fitted again."""
        out = node(TABLE + r"""
            const table = {classList: {contains: name => name === "diplomacy-ribbon"}, offsetWidth: 1000, clientWidth: 994, wide: 1000,
                           getBoundingClientRect() { return {width: this.wide}; }};
            const asked = [], tell = () => { noteStandingsWidth([{target: table}]);
                                             asked.push(responsiveTypeRootEpoch.get(hud) || 0); };
            tell();                              // never fitted: it is
            standingsWidthFitted = standingsWidth(table); tell();
            table.wide = 1000.3; tell(); table.wide = 997; tell(); tell();
            table.clientWidth = 989; tell();     // a scroll bar
            console.log(JSON.stringify(asked));""")
        self.assertEqual(out, [1, 1, 1, 2, 2, 3])
        fit = function("app.js", "responsiveFit")
        # Read where the sizes are, between the largest type and the fitted one.
        read = fit.index("if (standings) standingsWidthFitted = standingsWidth(standings);")
        self.assertLess(fit.index("element.style.fontSize = maxCss;"), read)
        self.assertLess(read, fit.index("element.clientWidth"))
        self.assertIn("responsiveFit(stale, targets, round ? null : standings);", function("app.js", "fitResponsiveType"))

    def test_a_panel_that_is_only_taller_has_its_boxes_gone_over(self):
        out = node("const calls = [], paintMapOnceAfter = run => run(), state = null;\n"
                   "let watch; class ResizeObserver { constructor(run) { watch = run; } }\n"
                   "const syncResponsiveTypeBox = (root, width, height) => calls.push(`${width}x${height}`);\n"
                   "const scheduleResponsiveType = () => calls.push('all'), recheckResponsiveType = () => calls.push('boxes');\n"
                   + cut("app.js", "const responsiveTypeWidths = ", "function registerResponsiveTypeRoot(") + r"""
            const panel = {}, size = (width, height) => watch([{target: panel, contentRect: {width, height}}]);
            size(191, 221); size(191, 220); size(191, 240); size(190.5, 240); size(191, 240);
            console.log(JSON.stringify(calls));""")
        self.assertEqual(out, ["191x221", "all", "191x220", "boxes", "191x240", "boxes", "190.5x240", "all", "191x240", "all"])
        again = function("app.js", "recheckResponsiveType")
        self.assertIn("responsiveTypeRoots.add(root); responsiveTypeSettling.add(root);", again)
        self.assertNotIn("responsiveTypeWholeRoots", again)
        # A text that was cut down, whose parent is wider now, is measured again.
        out = node("const kept = new Map(), responsiveTypeFits = kept, responsiveTypeRoots = new Set(), responsiveTypeSettling = new Set();\n"
                   "let responsiveTypeFrame = 0; const requestAnimationFrame = () => 7, fitResponsiveType = () => {};\n" + again + r"""
            const text = (css, room, now) => { const element = {parentElement: {clientWidth: now}}; kept.set(element, {rule: {max: 13}, css, room, box: "b"}); return element; };
            const texts = [text("11px", 200, 200), text("11px", 200, 215), text("13px", 200, 215)];
            const responsiveTextTargets = () => new Map(texts.map(element => [element, {max: 13}]));
            recheckResponsiveType({isConnected: true});
            console.log(JSON.stringify([texts.map(element => kept.get(element).box), responsiveTypeFrame]));""")
        self.assertEqual(out, [["b", None, "b"], 7])
        # Going over the boxes finds the text whose room is another now, and no other.
        out = node(TABLE + r"""
            const rule = {max: 15}, a = cell("", "Rome", 40), b = cell("", "Korea", 40);
            targets = new Map([[a, rule], [b, rule]]); turn();
            bumpResponsiveTypeEpoch(hud); const same = turn();
            bumpResponsiveTypeEpoch(hud); a.box = 60; a.room = 20; const moved = turn();
            console.log(JSON.stringify([same, moved.measured, sizes()]));""")
        self.assertEqual(out, [{"measured": [], "boxes": 2}, ["Rome"], "5px,8px"])

    def test_a_column_that_loses_its_longest_name_is_measured_again(self):
        """Three of the four empires of Three Fronts leave the standings with the
        second turn, and "Rome" stood at the size of the longest name of them."""
        out = node(TABLE + r"""
            const rule = {max: 13, together: true}, a = cell("civ", "Macedon", 77), b = cell("civ", "Rome", 77), other = cell("gold", "9", 77);
            targets = new Map([[a, rule], [b, rule], [other, {max: 15}]]); turn(); const four = b.style.fontSize;
            targets.delete(a); const left = turn(), alone = b.style.fontSize, after = turn();
            targets = new Map([[a, rule], ...targets]); const back = turn();
            console.log(JSON.stringify([four, left.measured, alone, after, b.style.fontSize, back.measured]));""")
        self.assertEqual(out[:4], ["11px", ["Rome"], "13px", {"measured": [], "boxes": 0}])
        self.assertEqual(out[4], "11px")

    def test_nothing_is_fitted_before_it_is_known_what_to_leave_out(self):
        """`app_setup.js` leaves out the text of shut sections. The fitter ran at
        the end of `app.js`, before that, and measured all of it."""
        out = node(TABLE + r"""
            targets = new Map([[cell("", "Rome", 40), {max: 15}]]);
            responsiveTypeReady = false; const early = turn().measured, waiting = responsiveTypeRoots.size;
            responsiveTypeReady = true; console.log(JSON.stringify([early, waiting, turn().measured]));""")
        self.assertEqual(out, [[], 1, ["Rome"]])
        self.assertIn("\nlet responsiveTypeReady = false;\n", source("app.js"))
        setup = source("app_setup.js")
        ready = setup.index("\nresponsiveTypeReady = true;\n")
        self.assertGreater(ready, setup.rindex("responsiveTextTargets = function (root) {"))
        self.assertIn("requestAnimationFrame(fitResponsiveType);", setup[ready:ready + 200])

    def test_the_turn_plate_is_measured_as_one(self):
        out = node(TABLE + r"""
            const live = cell("", "Live time9", 200, "", true); live.matches = selector => selector.split(", ").includes(".turn-live");
            targets = new Map([[live, {max: 14}]]); turn(); live.textContent = "Live time8"; const second = turn(); live.textContent = "Live time10"; const wider = turn();
            const plate = {}, rule = {max: 15}, name = {max: 13}, era = cell("", "Ancient Age", 200), count = cell("", "Turn9/ 250", 200, "", true), far = cell("", "Rome", 50);
            era.plate = count.plate = plate; targets = new Map([[era, rule], [count, rule], [far, name]]); turn();
            count.textContent = "Turn8/ 250"; const ticked = turn();
            count.textContent = "Turn10/ 250"; const grew = turn();
            console.log(JSON.stringify({ticked, grew, second, wider}));""")
        # The stopwatch's row moves its figures every second, and holds as they do.
        self.assertEqual((out["second"], out["wider"]["measured"]), ({"measured": [], "boxes": 0}, ["Live time10"]))
        # The count has a word in it, and is as wide as it was all the same.
        self.assertEqual(out["ticked"], {"measured": [], "boxes": 0})
        self.assertEqual(out["grew"]["measured"], ["Ancient Age", "Turn10/ 250"])


@unittest.skipUnless(shutil.which("node"), "needs node to run the page's code")
class TheVictoryTrackersNames(unittest.TestCase):
    def test_names_that_change_places_on_a_path_are_not_measured_again(self):
        out = node(r"""
            let widths = 0, victoryTypeGuard = {key: "", stretch: new Map()};
            const DEDICATED_DISPLAY = false, DEDICATED_VICTORY_LEADERS = 2, VICTORY_TYPE_FLOOR = 8, applyVictoryType = () => {};
            const entry = name => ({dataset: {}, name, figure: "12/50", querySelector(of) { const its = this; return {
              get textContent() { return of === ".victory-value" ? its.figure : its.name; },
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
            [paths[0][1].name, paths[0][2].name] = ["Rome", "Korea"]; const back = reads();
            paths[0][0].figure = "34/50"; const figure = reads(); paths[0][0].figure = "134/50"; const wider = reads();
            hud.dataset.typeShape = "wide"; const shape = reads();
            console.log(JSON.stringify({first, still, swapped, another, back, figure, wider, shape}));""")
        # A name new to its path is measured and the others are not; one that
        # was there before is known. A figure with another digit takes room
        # from the name beside it, and another arrangement is measured whole.
        self.assertEqual(out, {"first": 4, "still": 0, "swapped": 0, "another": 1, "back": 0, "figure": 0, "wider": 1, "shape": 4})

    def test_a_row_over_the_count_is_away_and_the_watched_one_stays(self):
        out = node(r"""
            let victoryTypeGuard = {key: "", stretch: new Map()};
            const DEDICATED_DISPLAY = false, DEDICATED_VICTORY_LEADERS = 2, VICTORY_TYPE_FLOOR = 8, applyVictoryType = () => {};
            const row = focus => ({dataset: {victoryFocus: String(focus)}, querySelector: () => ({textContent: "Rome", scrollWidth: 50, clientWidth: 100})});
            const entries = [row(false), row(false), row(false), row(true)];
            let rows = 2;
            const hud = {dataset: {}, querySelectorAll: () => [{}]}, fitVictoryTracker = () => ({rows, type: 11, focusRank: 3, width: 200, columns: 1, trackEntries: [entries]});
            """ + function("app.js", "syncVictoryLeaderCapacity") + r"""
            const away = () => { syncVictoryLeaderCapacity(hud); return entries.map(entry => "away" in entry.dataset); };
            const two = away(); rows = 3; const three = away();
            console.log(JSON.stringify({two, three}));""")
        self.assertEqual(out, {"two": [False, False, True, False], "three": [False, False, False, False]})
        # Set as `hidden` it cost Safari 0.2 ms a row (docs/VIEWER_SMOOTHNESS.md).
        page = (ASSETS.parent / "index.html").read_text(encoding="utf-8")
        self.assertIn(".victory-entry[data-away] { display: none; }", page)
        self.assertNotIn(".victory-entry[hidden]", page)


if __name__ == "__main__":
    unittest.main()

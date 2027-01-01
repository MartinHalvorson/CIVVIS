#!/usr/bin/env python3
"""A standings table that was only re-sorted is not measured again.

Operator, 2026-12-06, from a 4 GB Windows on ARM laptop: "optimize the
performance of www.civvis.ai to load immediately and run fast on less
powerful machines, such as this one." On that laptop a turn's repaint held
the page for about half a second, most of it the browser laying the page out
again and again (docs/VIEWER_SMOOTHNESS.md, "A turn's repaint on a 4 GB
laptop").

One of the things it laid the page out for: the Player and Elo columns are
held to their widest content, "measured when the table changes rather than on
every repaint". The measurement was kept under a key that listed the names
and ratings in the table's order, and the rows of a close game change places
on most turns, so the same four names in another order were a changed table:
18 repaints of 28 put a probe for every cell into the page, forced a layout
to read them, and took them out, twice. The key lists the texts in their own
order now.

`syncRatedPlayerFloors` is cut out of `web/assets/app.js` as it ships and run
in node on stand-ins for the document, so what is checked is the page's own
code.
"""

from __future__ import annotations

import json
import pathlib
import shutil
import subprocess
import unittest

APP = pathlib.Path(__file__).resolve().parent.parent / "web" / "assets" / "app.js"


def cut(begin: str, end: str) -> str:
    text = APP.read_text(encoding="utf-8")
    start = text.index(begin)
    return text[start:text.index(end, start)]


def node(script: str):
    out = subprocess.run(["node", "-e", script], check=True, capture_output=True, text=True).stdout
    return json.loads(out)


# The table's cells and the two custom properties the floors are written to,
# with the measurement itself replaced by a count of how often it was asked.
FLOORS = """
let named = true;
function namedTableInPlay() { return named; }
const HUD_ELO_MAX_TYPE_SIZE = 13;
const measured = [];
function widestPlayerHudText(cells, typeSize) {
  measured.push(cells.map(cell => cell.textContent).join());
  return Math.max(...cells.map(cell => cell.textContent.length)) * typeSize;
}
const document = {fonts: {status: "loaded"}}, pageFontsStatus = () => document.fonts.status;
const written = {};
const table = (names, ratings) => ({
  querySelectorAll: selector => (selector === ".diplomacy-player" ? names : ratings).map(textContent => ({textContent})),
  style: {getPropertyValue: name => written[name] || "", setProperty(name, value) { written[name] = value; },
          removeProperty(name) { delete written[name]; }},
});
"""


@unittest.skipUnless(shutil.which("node"), "needs node to run the page's code")
class FloorsAreMeasuredForATableNotAnOrder(unittest.TestCase):
    def run_floors(self, steps: str):
        return node(FLOORS + cut("const HUD_PLAYER_MIN_TYPE_SIZE", "// A heading cell *is* its column") + "\n" + steps)

    def test_the_same_names_in_another_order_are_not_measured_again(self):
        out = self.run_floors("""
            const moved = [];
            moved.push(syncRatedPlayerFloors(table(["LeapOfFaith", "CultureShock", "JackOfAllTrades", "ForwardSettle"], ["1564", "1286", "1152", "1144"])));
            const first = measured.length, floors = {...written};
            // The table of 2026-12-06, a turn later: the same four, re-sorted.
            moved.push(syncRatedPlayerFloors(table(["ForwardSettle", "CultureShock", "JackOfAllTrades", "LeapOfFaith"], ["1144", "1286", "1152", "1564"])));
            moved.push(syncRatedPlayerFloors(table(["CultureShock", "LeapOfFaith", "JackOfAllTrades", "ForwardSettle"], ["1286", "1564", "1152", "1144"])));
            console.log(JSON.stringify({first, after: measured.length, moved, same: JSON.stringify(floors) === JSON.stringify(written), written}));
        """)
        # Both columns once, for the table; nothing for either re-sorting.
        self.assertEqual((out["first"], out["after"]), (2, 2))
        self.assertEqual(out["moved"], [True, False, False])
        self.assertTrue(out["same"])
        self.assertEqual(set(out["written"]), {"--hud-player-min", "--hud-elo-min"})

    def test_a_new_name_a_new_rating_or_a_font_arriving_measures_again(self):
        out = self.run_floors("""
            const counts = [];
            const names = ["LeapOfFaith", "CultureShock"], ratings = ["1564", "1286"];
            syncRatedPlayerFloors(table(names, ratings)); counts.push(measured.length);
            syncRatedPlayerFloors(table(["LeapOfFaith", "JackOfAllTrades"], ratings)); counts.push(measured.length);
            syncRatedPlayerFloors(table(["LeapOfFaith", "JackOfAllTrades"], ["1564", "1301"])); counts.push(measured.length);
            document.fonts.status = "loading";
            syncRatedPlayerFloors(table(["LeapOfFaith", "JackOfAllTrades"], ["1564", "1301"])); counts.push(measured.length);
            // Two seats under one name are not one seat: the count is part of the table.
            syncRatedPlayerFloors(table(["LeapOfFaith", "LeapOfFaith", "JackOfAllTrades"], ["1564", "1564", "1301"])); counts.push(measured.length);
            console.log(JSON.stringify({counts}));
        """)
        self.assertEqual(out["counts"], [2, 4, 6, 8, 10])

    def test_a_name_and_a_rating_are_not_mistaken_for_each_other(self):
        # The two columns are keyed apart, so a text leaving one for the other
        # is a changed table even though the texts on the page are the same.
        out = self.run_floors("""
            syncRatedPlayerFloors(table(["1564", "CultureShock"], ["LeapOfFaith", "1286"]));
            const first = measured.length;
            syncRatedPlayerFloors(table(["LeapOfFaith", "CultureShock"], ["1564", "1286"]));
            console.log(JSON.stringify({first, after: measured.length}));
        """)
        self.assertEqual((out["first"], out["after"]), (2, 4))

    def test_a_table_of_no_named_players_gives_the_floors_back_once(self):
        out = self.run_floors("""
            syncRatedPlayerFloors(table(["LeapOfFaith"], ["1564"]));
            named = false;
            const moved = [syncRatedPlayerFloors(table([], [])), syncRatedPlayerFloors(table([], []))];
            console.log(JSON.stringify({moved, written, measured: measured.length}));
        """)
        self.assertEqual(out["moved"], [True, False])
        self.assertEqual(out["written"], {})
        self.assertEqual(out["measured"], 2)


@unittest.skipUnless(shutil.which("node"), "needs node to run the page's code")
class EverythingIsReadBeforeAnythingIsWritten(unittest.TestCase):
    """A floor written between two readings has the browser style the whole
    table again for the second one, and a first visit's table did that five
    times over (2026-12-22)."""

    #: The page's own two functions over a table of one row, noting in order
    #: what is measured, what is written and when the tracks are laid.
    ORDER = """
const did = [], written = {};
const HUD_ELO_MIN_FLOOR = 24, HUD_ELO_MAX_TYPE_SIZE = 13;
const cells = {".diplomacy-player": ["CultureShock"], ".diplomacy-elo-value": ["1286"], ".diplomacy-elo-delta-value": ["+12"]};
const hud = {
  querySelectorAll: selector => cells[selector].map(textContent => ({textContent})),
  style: {getPropertyValue: name => written[name] || "", setProperty(name, value) { did.push(`write ${name}`); written[name] = value; }},
};
const document = {fonts: {status: "loaded"}, getElementById: () => hud}, pageFontsStatus = () => document.fonts.status;
const namedTableInPlay = () => true;
const playerHudColumnBias = () => { did.push("read bias"); return 1; };
const widestPlayerHudText = cells => { did.push(`read ${cells[0].textContent}`); return 40; };
const syncPlayerHudColumns = () => did.push("tracks");
const bumpResponsiveTypeEpoch = () => did.push("sizes forgotten");
"""

    def test_no_reading_follows_a_floor(self):
        out = node(self.ORDER + cut("let eloDeltaFloorKey =", "// A heading cell *is* its column") + """
            const first = syncPlayerHudEloFloor(), firstDid = did.splice(0);
            const again = syncPlayerHudEloFloor(), againDid = did.splice(0);
            console.log(JSON.stringify({first, firstDid, again, againDid}));
        """)
        self.assertEqual((out["first"], out["again"]), (True, False))
        self.assertEqual(out["firstDid"], [
            "read bias", "read +12", "read CultureShock", "read 1286",
            "write --hud-player-min", "write --hud-elo-min", "write --hud-ident-num-min", "sizes forgotten", "tracks"])
        # A table that says what it said writes nothing.
        self.assertEqual(out["againDid"], ["read bias"])

    def test_a_first_table_that_must_lose_a_column_is_built_again_before_it_is_measured(self):
        draw = cut("function drawPlayerHud() {", "\n}\n")
        floors = draw.index("const eloFloorMoved = syncPlayerHudEloFloor();")
        again = draw.index("if (!standingsExisted && eloFloorMoved && syncPlayerHudShedColumns()) {\n    drawPlayerHud();")
        self.assertLess(floors, again)
        for later in ("observePlayerRibbon();", "syncPlayerHudColumns();", "syncTurnPlateWidth(", "measureTurnPlateNeed(hud)"):
            self.assertLess(again, draw.index(later), later)


class TheKeyIsTheTablesContent(unittest.TestCase):
    def test_the_key_sorts_each_column_and_keeps_the_fonts_state(self):
        rule = cut("function syncRatedPlayerFloors(hud) {", "\n}\n")
        self.assertIn("const texts = cells => cells.map(cell => cell.textContent).sort().join();", rule)
        self.assertIn("const key = `${pageFontsStatus()}|${texts(names)}|${texts(ratings)}`;", rule)
        # What the Rust suite pins, and what makes the key worth having.
        self.assertIn("if (key === ratedPlayerFloorKey || (!names.length && !ratings.length)) return false;", rule)

    def test_elo_delta_floor_is_memoized_and_probes_are_deduplicated(self):
        probe_block = cut("const HUD_PROBE_FACE =", "let eloDeltaFloorKey =")
        elo_block = cut("let eloDeltaFloorKey =", "const HUD_PLAYER_MIN_TYPE_SIZE")
        out = node(
            "const HUD_ELO_MIN_FLOOR = 24, HUD_ELO_MAX_TYPE_SIZE = 13;\n"
            "let colSyncs = 0, probesCreated = 0, measuredCalls = 0;\n"
            "const getComputedStyle = () => ({fontFamily:'ui',fontWeight:'700',fontStyle:'normal',fontStretch:'normal',"
            "fontVariant:'normal',fontKerning:'auto',fontOpticalSizing:'auto',fontVariantNumeric:'tabular-nums',"
            "letterSpacing:'0px',paddingLeft:'2px',paddingRight:'2px',borderLeftWidth:'0px',borderRightWidth:'0px'});\n"
            "const body = { append(...els) { probesCreated += els.length; } };\n"
            "let deltas = ['0', '+12', '0', '0', '+12', '-4'];\n"
            "const styleBag = {};\n"
            "const hud = { querySelectorAll: () => deltas.map(t => ({textContent: t, parentElement: {}})),\n"
            "  style: { getPropertyValue: k => styleBag[k] || '', setProperty(k, v) { styleBag[k] = v; } } };\n"
            "const document = { body, fonts: {status: 'loaded'}, getElementById: () => hud,\n"
            "  createElement: () => ({ style: {}, textContent: '', remove(){},\n"
            "    getBoundingClientRect() { return {width: this.textContent.length * 10}; } }) };\n"
            "const syncRatedPlayerFloors = () => false;\n"
            "const syncPlayerHudColumns = () => { colSyncs++; };\n"
            "const bumpResponsiveTypeEpoch = () => {};\n"
            "const playerHudColumnBias = () => 1;\n"
            + probe_block + "\n"
            "const origWidest = widestPlayerHudText;\n"
            "widestPlayerHudText = (cells, sz) => { measuredCalls++; return origWidest(cells, sz); };\n"
            + elo_block + "\n"
            "const m1 = syncPlayerHudEloFloor(), p1 = probesCreated, c1 = measuredCalls;\n"
            "deltas = ['-4', '0', '+12', '0', '+12', '0'];\n"
            "const m2 = syncPlayerHudEloFloor(), p2 = probesCreated, c2 = measuredCalls;\n"
            "deltas = ['-4', '0', '+125', '0', '+12', '0'];\n"
            "const m3 = syncPlayerHudEloFloor(), p3 = probesCreated, c3 = measuredCalls;\n"
            "console.log(JSON.stringify({m1, m2, m3, p1, p2, p3, c1, c2, c3, colSyncs, floor: styleBag['--hud-ident-num-min']}));\n"
        )
        # First pass deduplicates 6 cells into 3 unique text probes ('0', '+12', '-4').
        self.assertEqual((out["m1"], out["m2"], out["m3"]), (True, False, True))
        self.assertEqual((out["c1"], out["c2"], out["c3"]), (1, 1, 2))
        self.assertEqual((out["p1"], out["p2"]), (3, 3))
        self.assertEqual(out["p3"], 7)  # +4 unique texts ('-4', '0', '+125', '+12')
        self.assertEqual(out["floor"], "45px")


if __name__ == "__main__":
    unittest.main()

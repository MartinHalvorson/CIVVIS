#!/usr/bin/env python3
"""Two reads a turn that no longer lay the page out: the rules that keep it so, run as they ship.

A box read after the page has changed makes the browser lay the page out
before it can answer, and every one of the page's layouts starts at the
document. Traced in play on a 4 GB laptop (2026-12-08,
docs/VIEWER_SMOOTHNESS.md, "A turn laid the page out eleven times"), scripts
laid the page out about eleven times for each state it drew. Two of those
reads had nothing new to learn:

  * the sky's frame asked for the canvas's box on every call to see where the
    live research box stands, and the research box is hidden in the
    spectator's viewer;
  * the victory tracker asked its rail for its size, and a path for its width,
    after every turn had patched the standings, when only a resize changes
    them.

The functions are cut out of `web/assets/app.js` and `web/assets/app_camera.js`
as they ship and run in node on stand-ins for the browser.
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


def statement(script: str, prefix: str) -> str:
    text = source(script)
    start = text.index(f"\n{prefix}") + 1
    end = start
    while True:
        end = text.index(";\n", end) + 2
        if end >= len(text) or not text[end].isspace() or text[end] == "\n":
            return text[start:end]


def code(body: str) -> str:
    return "\n".join(line for line in body.split("\n") if not line.strip().startswith("//"))


def node(script: str):
    out = subprocess.run(["node", "-e", script], check=True, capture_output=True, text=True).stdout
    return json.loads(out)


LIVE_STAND_INS = """
let canvasReads = 0, live = null;
const cv = {getBoundingClientRect() { canvasReads++; return {left: 100, top: 50}; }};
const document = {getElementById(id) { return id === "livepause" ? live : null; }};
"""


@unittest.skipUnless(shutil.which("node"), "needs node to run the page's code")
class TheSkysFrameReadsNoCanvasWhileTheResearchBoxIsHidden(unittest.TestCase):
    def ask(self, steps: str):
        return node(LIVE_STAND_INS + function("app.js", "liveControlsBox") + steps)

    def test_a_hidden_research_box_reads_nothing(self):
        said = self.ask('live = {hidden: true}; const box = liveControlsBox();'
                        'console.log(JSON.stringify({box, canvasReads}));')
        self.assertEqual(said, {"box": None, "canvasReads": 0})
        said = self.ask('const box = liveControlsBox(); console.log(JSON.stringify({box, canvasReads}));')
        self.assertEqual(said, {"box": None, "canvasReads": 0})

    def test_a_showing_box_is_placed_on_the_canvas(self):
        said = self.ask(
            'live = {hidden: false, getBoundingClientRect: () => ({left: 600, right: 800, top: 300, bottom: 500,'
            ' width: 200, height: 200})};'
            'const own = liveControlsBox(); const reads = canvasReads;'
            'const given = liveControlsBox({left: 0, top: 0});'
            'console.log(JSON.stringify({own, reads, given, canvasReads}));')
        self.assertEqual(said["own"], {"left": 500, "right": 700, "top": 250, "bottom": 450})
        self.assertEqual(said["reads"], 1)
        # A caller that already holds its origin is not read for it again.
        self.assertEqual(said["given"], {"left": 600, "right": 800, "top": 300, "bottom": 500})
        self.assertEqual(said["canvasReads"], 1)

    def test_the_frame_lets_the_box_read_the_canvas(self):
        frame = code(function("app_camera.js", "observedFrameRect"))
        self.assertIn("openBesideBox({left, right, top, bottom}, liveControlsBox())", frame)
        self.assertNotIn("getBoundingClientRect", frame)


RAIL_STAND_INS = """
let reads = 0, refits = 0, observers = [];
const state = {};
class ResizeObserver {
  constructor(callback) { this.callback = callback; this.targets = []; observers.push(this); }
  observe(target, options) { this.targets.push({target, options}); }
  disconnect() { this.targets = []; }
}
function rail(width, height) {
  return {w: width, h: height,
          get clientWidth() { reads++; return this.w; }, get clientHeight() { reads++; return this.h; }};
}
function syncVictoryLeaderCapacity() { refits++; }
"""


@unittest.skipUnless(shutil.which("node"), "needs node to run the page's code")
class TheVictoryRailIsMeasuredWhenItMoves(unittest.TestCase):
    def run_rail(self, steps: str):
        return node(RAIL_STAND_INS + statement("app.js", "let victoryRail = null;") +
                    statement("app.js", "const victoryRailObserver = ") +
                    function("app.js", "victoryRailBox") + steps)

    def test_a_turn_reads_the_box_the_last_layout_left(self):
        said = self.run_rail(
            'const r = rail(240, 400); const first = victoryRailBox(r); const once = reads;'
            'const again = victoryRailBox(r);'
            'console.log(JSON.stringify({first: [first.width, first.height], once, reads, refits,'
            ' box: observers[0].targets[0].options.box}));')
        self.assertEqual(said["first"], [240, 400])
        self.assertEqual(said["once"], 2)
        self.assertEqual(said["reads"], 2)
        self.assertEqual(said["refits"], 0)
        # Hidden rows can take a scrollbar away; that must not ask for a fit.
        self.assertEqual(said["box"], "border-box")

    def test_a_resized_rail_is_read_and_fitted_again(self):
        said = self.run_rail(
            'const r = rail(240, 400); victoryRailBox(r);'
            'const ro = observers[0]; ro.callback([{target: r}]); const still = refits;'
            'r.h = 300; ro.callback([{target: r}]);'
            'const box = victoryRailBox(r);'
            'console.log(JSON.stringify({still, refits, box: [box.width, box.height]}));')
        self.assertEqual(said["still"], 0)
        self.assertEqual(said["refits"], 1)
        self.assertEqual(said["box"], [240, 300])

    def test_a_new_rail_is_measured_and_watched_instead(self):
        said = self.run_rail(
            'const a = rail(240, 400), b = rail(200, 380); victoryRailBox(a); const box = victoryRailBox(b);'
            'console.log(JSON.stringify({box: [box.width, box.height], watched: observers[0].targets.length,'
            ' isB: observers[0].targets[0].target === b}));')
        self.assertEqual(said, {"box": [200, 380], "watched": 1, "isB": True})


class TheTrackerAsksNoLayoutOnATurn(unittest.TestCase):
    def test_the_fit_reads_the_kept_box(self):
        fit = code(function("app.js", "fitVictoryTracker"))
        self.assertIn("const room = rail ? victoryRailBox(rail) : null;", fit)
        self.assertNotIn("clientHeight", fit)
        self.assertNotIn("clientWidth", fit)

    def test_the_type_guard_key_asks_no_layout(self):
        sync = code(function("app.js", "syncVictoryLeaderCapacity"))
        key = sync[sync.index("const key = "):sync.index("if (key !== victoryTypeGuard.key)")]
        self.assertIn("${width}|${columns}", key)
        self.assertNotIn("clientWidth", key)
        # The names are measured only when the key moves.
        self.assertLess(sync.index("if (key !== victoryTypeGuard.key)"), sync.index("name.scrollWidth"))


@unittest.skipUnless(shutil.which("node"), "needs node to run the page's code")
class MastheadAndSidebarAvoidPerTurnLayouts(unittest.TestCase):
    def standings_tail(self) -> str:
        text = source("app_standings.js")
        return text[text.index("function setTextIfChanged("):]

    def test_turn_plate_need_and_chrome_cache_across_turns_and_invalidate_on_resize(self):
        script = (
            "let rectReads = 0, styleReads = 0, observers = [];\n"
            "const SPEC = true, livePause = {available: false};\n"
            "const PLAYER_HUD_ROW_HEIGHT = 26, PLAYER_HUD_ROW_GAP = 2, PLAYER_HUD_MIN_HEIGHT = 80, PLAYER_HUD_DEFAULT_MAP_SHARE = 0.42, PLAYER_HUD_DEFAULT_ROWS = 6;\n"
            "let playerHudChrome = 24;\n"
            "class ResizeObserver {\n"
            "  constructor(cb) { this.cb = cb; observers.push(this); }\n"
            "  observe() {} disconnect() {}\n"
            "}\n"
            "const getComputedStyle = () => { styleReads++; return { rowGap: '2', getPropertyValue: k => k === '--hud-row-height' ? '26' : '2' }; };\n"
            "const countEl = { getBoundingClientRect() { rectReads++; return {bottom: 90}; } };\n"
            "const plateEl = { querySelector: s => s === '.turn-count' ? countEl : null, getBoundingClientRect() { rectReads++; return {top: 10, height: 120}; } };\n"
            "const ribbonEl = { style: { getPropertyValue: () => '6' }, getClientRects() { return [1]; }, getBoundingClientRect() { rectReads++; return {height: 160}; } };\n"
            "const hud = { dataset: {typeSize: 'standard'}, className: 'hud', style: { getPropertyValue: () => '180px' },\n"
            "  querySelector: s => s === '.victory-turn' ? plateEl : (s === '.diplomacy-ribbon' ? ribbonEl : null),\n"
            "  getBoundingClientRect() { rectReads++; return {height: 200}; } };\n"
            "const document = { getElementById: id => id === 'playerhud' ? hud : null };\n"
            + self.standings_tail() + "\n"
            "const p1 = measureTurnPlateNeed(hud), c1 = measurePlayerHudChrome(hud), r1 = playerHudRowPitch();\n"
            "const after1 = {rectReads, styleReads};\n"
            "for (let i = 0; i < 4; i++) { measureTurnPlateNeed(hud); measurePlayerHudChrome(hud); playerHudRowPitch(); }\n"
            "const after5 = {rectReads, styleReads};\n"
            "observers[0].cb();\n"
            "measureTurnPlateNeed(hud); measurePlayerHudChrome(hud); playerHudRowPitch();\n"
            "const afterResize = {rectReads, styleReads};\n"
            "hud.dataset.typeSize = 'compact';\n"
            "measureTurnPlateNeed(hud);\n"
            "const afterBand = {rectReads, styleReads};\n"
            "console.log(JSON.stringify({p1, c1, r1, after1, after5, afterResize, afterBand}));\n"
        )
        out = node(script)
        self.assertEqual(out["after5"], out["after1"])
        self.assertGreater(out["afterResize"]["rectReads"], out["after5"]["rectReads"])
        self.assertGreater(out["afterResize"]["styleReads"], out["after5"]["styleReads"])
        self.assertGreater(out["afterBand"]["rectReads"], out["afterResize"]["rectReads"])

    def test_hud_numeric_tick_skips_same_digit_shape_and_refits_width_changes(self):
        script = (
            self.standings_tail() + "\n"
            "const tick = (was, next, inTabular = true) => {\n"
            "  const target = { nodeValue: was, parentElement: { closest: () => inTabular ? {} : null } };\n"
            "  noteHudTextBeforeWrite(target);\n"
            "  target.nodeValue = next;\n"
            "  return hudNumericTickKeepsShape({ type: 'characterData', oldValue: null, target });\n"
            "};\n"
            "const multi = { nodeValue: '9', parentElement: { closest: () => ({}) } };\n"
            "noteHudTextBeforeWrite(multi); multi.nodeValue = '10';\n"
            "noteHudTextBeforeWrite(multi); multi.nodeValue = '11';\n"
            "const multiGrew = hudNumericTickKeepsShape({ type: 'characterData', oldValue: null, target: multi });\n"
            "noteHudTextBeforeWrite(multi); multi.nodeValue = '12';\n"
            "const multiSteady = hudNumericTickKeepsShape({ type: 'characterData', oldValue: null, target: multi });\n"
            "console.log(JSON.stringify({\n"
            "  same2: tick('89', '91'),\n"
            "  same3: tick('220', '229'),\n"
            "  ratio: tick('1/20', '2/20'),\n"
            "  signed: tick('+1.2', '+1.4'),\n"
            "  grew: tick('99', '100'),\n"
            "  ratioGrew: tick('9/20', '10/20'),\n"
            "  words: tick('Russia', 'Poland'),\n"
            "  outside: tick('89', '91', false),\n"
            "  multiGrew, multiSteady,\n"
            "}));\n"
        )
        out = node(script)
        self.assertTrue(out["same2"] and out["same3"] and out["ratio"] and out["signed"] and out["multiSteady"])
        self.assertFalse(out["grew"] or out["ratioGrew"] or out["words"] or out["outside"] or out["multiGrew"])

    def test_same_paused_snapshot_skips_unchanged_polls_and_renders_changes(self):
        script = (
            "const stateFrameSequence = st => st.frame_sequence ?? 0;\n"
            "let paintedFrame = {seed: 7, turn: 40, sequence: 39};\n"
            + self.standings_tail() + "\n"
            "const base = {seed: 7, turn: 40, frame_sequence: 39, paused: true, winner: null, victory_type: null,\n"
            "  view_player: null, spectate: true, pace: 0, players: [1,2], cities: [1], units: [1,2], events: [1],\n"
            "  map: {tiles_changed: []}};\n"
            "console.log(JSON.stringify({\n"
            "  identical: samePausedSnapshot(base, {...base, map: {tiles_changed: []}}),\n"
            "  resumed: samePausedSnapshot(base, {...base, paused: false}),\n"
            "  turnAdvanced: samePausedSnapshot(base, {...base, turn: 41}),\n"
            "  viewSwitched: samePausedSnapshot(base, {...base, view_player: 0}),\n"
            "  tileChanged: samePausedSnapshot(base, {...base, map: {tiles_changed: [[0, {}]]}}),\n"
            "  fullTiles: samePausedSnapshot(base, {...base, map: {tiles: [{}]}}),\n"
            "}));\n"
        )
        out = node(script)
        self.assertTrue(out["identical"])
        self.assertFalse(out["resumed"] or out["turnAdvanced"] or out["viewSwitched"] or out["tileChanged"] or out["fullTiles"])

    def test_tile_sight_reuses_tmap_for_sight_from_tiles_frames(self):
        script = (
            "let keyCalls = 0;\n"
            "const key = p => { keyCalls++; return p.join(','); };\n"
            "const TMAP = new Map([['0,0', {}], ['1,0', {}]]);\n"
            "let tileSightState = null, tileSightVisible = null, tileSightTurn = null;\n"
            "let state = {_sightFromTiles: true, map: {tiles: [{}, {}]}, visible: [[0,0],[1,0]], turn_visible: [[0,0],[1,0]]};\n"
            + function("app.js", "tileSight") + "\n"
            "const fast = tileSight();\n"
            "const fastKeys = keyCalls, fastIsTmap = fast.visible === TMAP && fast.turnVisible === TMAP;\n"
            "state = {map: {tiles: [{}, {}]}, visible: [[0,0]], turn_visible: [[0,0]]};\n"
            "const fog = tileSight();\n"
            "console.log(JSON.stringify({fastKeys, fastIsTmap, fogKeys: keyCalls, fogHas0: fog.visible.has('0,0'), fogHas1: fog.visible.has('1,0')}));\n"
        )
        out = node(script)
        self.assertEqual(out["fastKeys"], 0)
        self.assertTrue(out["fastIsTmap"])
        self.assertEqual(out["fogKeys"], 2)
        self.assertTrue(out["fogHas0"])
        self.assertFalse(out["fogHas1"])

    def test_closed_sidebar_guards_and_mutation_observer_shape_skip(self):
        war = code(function("app.js", "drawWarLog"))
        self.assertIn("const closed = inClosedSidebarSection(el);", war)
        self.assertIn("if (closed) return;", war)
        strat = code(function("app.js", "drawStrategyPanel"))
        self.assertIn("const closed = inClosedSidebarSection(planEl);", strat)
        self.assertIn("if (closed) return;", strat)
        opened = code(function("app.js", "drawOpenedSidebarSection"))
        self.assertIn('if (section.id === "strategysec") drawStrategyPanel();', opened)
        self.assertIn('else if (section.id === "warsec") drawWarLog();', opened)


if __name__ == "__main__":
    unittest.main()

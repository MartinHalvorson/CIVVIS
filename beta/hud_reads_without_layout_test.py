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
        key = sync[sync.index("const key = "):sync.index("if (key !== victoryTypeGuard.key")]
        self.assertIn("${width}|${columns}", key)
        self.assertNotIn("clientWidth", key)
        # Only a name this arrangement has not shown yet is measured.
        self.assertLess(sync.index("if (unread.length)"), sync.index("civ.scrollWidth"))


@unittest.skipUnless(shutil.which("node"), "needs node to run the page's code")
class ATurnOfFiguresAsksTheStandingsNothing(unittest.TestCase):
    """A turn that changes only figures moves no box, so nothing is asked after the first write (Safari, 2027-01-01)."""

    def test_the_fonts_are_asked_until_they_are_in_and_again_when_more_come(self):
        said = node(
            "let asked = 0, status = 'loading'; const told = [];"
            "const document = {fonts: {get status() { asked++; return status; },"
            " addEventListener: (kind, tell, how) => told.push([kind, tell, how.once])}};"
            + statement("app.js", "let pageFontsIn") + function("app.js", "pageFontsStatus") + "\n"
            "const ask = () => [pageFontsStatus(), asked];"
            "const waits = [ask(), ask()]; status = 'loaded'; const came = [ask(), ask(), ask()];"
            "status = 'loading'; told[0][1](); const more = ask(); status = 'loaded'; const again = [ask(), ask()];"
            "console.log(JSON.stringify({waits, came, more, again, told: told.map(t => [t[0], t[2]])}));")
        self.assertEqual(said["waits"], [["loading", 1], ["loading", 2]])
        self.assertEqual(said["came"], [["loaded", 3]] * 3)
        self.assertEqual(said["more"], ["loading", 4])
        self.assertEqual(said["again"], [["loaded", 5]] * 2)
        self.assertEqual(said["told"], [["loading", True]] * 2)
        for script in ASSETS.glob("*.js"):
            asks = code(source(script.name)).count("fonts?.status")
            self.assertEqual(asks, 1 if script.name == "app.js" else 0, script.name)

    def plate(self, steps: str):
        text = source("app.js")
        return node(
            "let asked = 0, wide = 1000, turnPlateWidth = null; const attributes = {}, props = {};"
            "const TURN_PLATE_MIN_WIDTH = 148, TURN_PLATE_SPLIT_WIDTH = 252, TURN_PLATE_AUTO_WIDE_HUD_WIDTH = 1500, TURN_PLATE_AUTO_WIDE_MAX_WIDTH = 304;"
            "const setCssProp = (style, name, value) => style.setProperty(name, value);"
            "const seam = {getAttribute: n => attributes[n] ?? null, setAttribute(n, v) { attributes[n] = v; }};"
            "const plate = {getBoundingClientRect() { asked++; return {width: wide < 480 ? 148 : 164}; }};"
            "const hud = {get clientWidth() { asked++; return wide; }, dataset: {typeSize: 'standard'}, className: 'hud',"
            " style: {getPropertyValue: n => props[n] || '', setProperty(n, v) { props[n] = v; }, removeProperty(n) { delete props[n]; }},"
            " classList: {contains: () => false, toggle() {}}, querySelector: of => of === '.victory-turn' ? plate : seam};"
            "const document = {getElementById: () => hud};"
            + text[text.index("function turnPlateMaxWidth("):text.index("function applyTurnPlateWidth(")]
            + "const turn = width => { asked = 0; syncTurnPlateWidth(width); return [asked, attributes['aria-valuenow'], attributes['aria-valuemax'], props['--turn-plate-width'] ?? null]; };"
            + steps)

    def test_the_plates_width_is_read_once_for_a_panel_that_stands(self):
        said = self.plate(
            "const first = turn(1000), still = turn(1000); delete attributes['aria-valuenow']; const stripped = turn(1000);"
            "hud.className = 'hud turnplate-collapsed'; const folded = turn(1000), resized = turn(null);"
            "const roomy = turn(1600), roomyStill = turn(1600);"
            "console.log(JSON.stringify({first, still, stripped, folded, resized, roomy, roomyStill}));")
        self.assertEqual(said["first"], [1, "164", "760", None])
        # A repaint takes the seam's range with it; it is written again unasked.
        self.assertEqual((said["still"], said["stripped"]), ([0, "164", "760", None],) * 2)
        self.assertEqual(said["folded"][0], 1)
        # Called by the observer: both widths are read.
        self.assertEqual(said["resized"][0], 2)
        self.assertEqual((said["roomy"], said["roomyStill"]), ([0, "288", "1360", "288px"],) * 2)

    def test_the_standings_ask_before_they_write_and_leave_when_no_box_moved(self):
        draw = code(function("app.js", "drawPlayerHud"))
        asked = draw.index("const refitted = boxes !== null && refitMapAreaToChrome();")
        self.assertLess(draw.index("const hudWidth = hud.clientWidth"), asked)
        for write in ("holdNukesColumn();", "drawVictoryTracker();", "pickPlayerHudHeight(mapHeight);", "patchHudMarkup(hud, html);"):
            self.assertLess(asked, draw.index(write), write)
        leaves = draw.index("if (steadyTurn && !refitted && !rosterChanged && !needMoved && boxes === playerHudBoxes(hud, mapArea)) return;")
        self.assertLess(draw.index("patchHudMarkup(hud, html);"), leaves)
        self.assertLess(leaves, draw.index("if (!fitted) refitMapAreaToChrome();"))
        self.assertIn("syncTurnPlateWidth(steadyTurn ? hudWidth : null);", draw)

    def test_what_moves_a_box_is_in_the_key(self):
        said = node(
            "const props = {'--player-hud-height': '200px'}, hudProps = {}, rows = {'--hud-rows': '6'};"
            "const style = of => ({getPropertyValue: n => of[n] || ''});"
            "const tracker = {className: '', dataset: {typeShape: 'rail'}, _vtApplied: '11|3|-1'};"
            "const hud = {className: 'hud', dataset: {typeSize: 'standard'}, style: style(hudProps), querySelector: () => ({style: style(rows)})};"
            "const mapArea = {style: style(props)}, document = {getElementById: () => tracker};"
            + function("app.js", "playerHudBoxes") + "\n"
            "const seen = [playerHudBoxes(hud, mapArea)], changed = [];"
            "const after = change => { change(); const now = playerHudBoxes(hud, mapArea); changed.push(now !== seen.at(-1)); seen.push(now); };"
            "after(() => {}); after(() => { props['--player-hud-height'] = '226px'; }); after(() => { rows['--hud-rows'] = '7'; });"
            "after(() => { hud.className = 'hud standings-collapsed'; }); after(() => { hud.dataset.typeSize = 'roomy'; });"
            "after(() => { hudProps['--turn-plate-width'] = '288px'; }); after(() => { tracker._vtApplied = '10|4|-1'; });"
            "after(() => { tracker.dataset.typeShape = 'wide'; }); after(() => { tracker.className = 'sim-stats-none'; });"
            "console.log(JSON.stringify(changed));")
        self.assertEqual(said, [False] + [True] * 8)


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

    def test_a_finished_world_is_painted_once_and_only_its_count_moves(self):
        script = (
            "const stateFrameSequence = st => st.frame_sequence ?? 0;\n"
            "let paintedFrame = {seed: 7, turn: 161, sequence: 160}, card = {}, counted = [];\n"
            "const document = {getElementById: id => id === 'respawn' ? card : null};\n"
            "const updateBetweenGameCountdownControl = () => {}, syncExhibitionCountdown = st => counted.push(st.restart_in_ms);\n"
            "const heard = [], syncAlwaysPlayOn = st => heard.push(st.always_play_on);\n"
            + function("app.js", "gameFinished") + "\n" + self.standings_tail() + "\n"
            "const base = {seed: 7, turn: 161, frame_sequence: 160, paused: false, finished: true, winner: 2,\n"
            "  victory_type: 'science', view_player: null, spectate: true, pace: 0, players: [1,2], cities: [1],\n"
            "  units: [1,2], events: [1], restart_in: 5, restart_in_ms: 4900, restart_hold: 1,\n"
            "  between_game_countdown_ms: 5000, ai_reasoning: {thoughts: []}, map: {tiles_changed: []}};\n"
            "const held = (next, cur = {}) => heldFinishedWorld({...base, ...cur}, {...base, restart_in_ms: 3700, restart_in: 4, ...next});\n"
            "const shown = {...base}, later = {...base, restart_in: 9, restart_in_ms: 8800, restart_hold: 2, always_play_on: true};\n"
            "const out = {count: held({}), counted: [...counted], end: held({restart_in: 1, restart_in_ms: 60})};\n"
            "out.rearmed = heldFinishedWorld(shown, later); out.shown = [shown.restart_in_ms, shown.restart_hold];\n"
            "out.always = [shown.always_play_on, heard.at(-1)];\n"
            "counted.length = 0;\n"
            "Object.assign(out, {\n"
            "  first: held({}, {finished: false, winner: null, restart_in: undefined}),\n"
            "  uncounted: held({restart_in: undefined, restart_in_ms: undefined}), spent: held({restart_in: 0, restart_in_ms: 0}),\n"
            "  paused: held({paused: true}), resumed: held({}, {paused: true}), playedOn: held({finished: false, winner: null}),\n"
            "  turn: held({turn: 162}), seat: held({view_player: 0}), tile: held({map: {tiles_changed: [[0, {}]]}}),\n"
            "  thought: held({ai_reasoning: {thoughts: [{}]}}),\n"
            "});\n"
            "card = null; out.noCard = held({}); out.countedAgain = counted.length;\n"
            "console.log(JSON.stringify(out));\n"
        )
        out = node(script)
        self.assertEqual(out.pop("count"), 200)
        self.assertEqual(out.pop("counted"), [3700])
        self.assertEqual(out.pop("end"), 60, "the next game waited past the end of the count")
        self.assertEqual(out.pop("rearmed"), 200)
        self.assertEqual(out.pop("shown"), [8800, 2], "the clock belongs to a hold the page does not hold")
        self.assertEqual(out.pop("always"), [True, True], "Always on turned on elsewhere is not heard under a result")
        self.assertEqual(set(out.values()), {0}, out)
        app = (ASSETS / "app.js").read_text(encoding="utf-8")
        self.assertIn("if (!st) { if (performance.now() >= specRestUntil) specFetch(); return; }", app)
        self.assertLess(app.index("const rest = heldFinishedWorld(state, st);"), app.index("    adoptTiles(st);\n    // The ground it changes"))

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

    def test_build_marker_skips_redundant_dom_and_layout_on_steady_turns(self):
        script = (
            "let nowMs = Date.parse('2026-12-15T08:00:00Z');\n"
            "Date.now = () => nowMs;\n"
            "let rectReads = 0, spanCreates = 0, styleWrites = 0, textWrites = 0;\n"
            "const styleBag = {};\n"
            "const markerStyle = new Proxy({}, { get: (t, k) => t[k] || '', set: (t, k, v) => { styleWrites++; t[k] = v; return true; } });\n"
            "const marker = { hidden: true, title: '', style: markerStyle,\n"
            "  getClientRects() { return [1]; },\n"
            "  getBoundingClientRect() { rectReads++; return {height: 18}; } };\n"
            "const commitLink = { _t: '', href: '', attrs: {}, get textContent() { return this._t; },\n"
            "  set textContent(v) { textWrites++; this._t = v; }, setAttribute(k, v) { this.attrs[k] = v; } };\n"
            "const details = { _t: '', children: [], get textContent() { return this._t; },\n"
            "  set textContent(v) { textWrites++; this._t = v; this.children = []; }, append(el) { this.children.push(el); } };\n"
            "const area = { style: { getPropertyValue: k => styleBag[k] || '', setProperty(k, v) { styleBag[k] = v; } },\n"
            "  getBoundingClientRect() { rectReads++; return {right: 1200, bottom: 800, width: 1000}; } };\n"
            "const window = { innerWidth: 1200, innerHeight: 800 };\n"
            "const responsivePanelGeometry = { edge: 7, gap: 6 };\n"
            "const document = { body: { classList: { contains: () => false } },\n"
            "  getElementById: id => ({buildmark: marker, 'buildmark-commit': commitLink, 'buildmark-details': details}[id] || null),\n"
            "  createElement() { spanCreates++; return {id: '', textContent: '', title: ''}; } };\n"
            "const syncResponsivePanelGeometry = () => {}, refitMapAreaToChrome = () => {};\n"
            + function("app.js", "formatBuildAge") + "\n"
            + function("app.js", "formatBinarySize") + "\n"
            + function("app.js", "syncBuildMarkerPosition") + "\n"
            + function("app.js", "formatBuildSize") + "\n"
            + statement("app.js", "const BUILD_SIZE_MEANING = ")
            + statement("app.js", "let lastBuildMarkerKey = ")
            + function("app.js", "updateBuildMarker") + "\n"
            "const st = { server_commit: 'abcdef1234567', server_commit_time: '2026-12-15T07:59:00Z',\n"
            "  server_built_at: '2026-12-15T07:59:00Z', server_artifact_bytes: 4800000, server_artifact_kind: 'download' };\n"
            "updateBuildMarker(st);\n"
            "const after1 = {rectReads, spanCreates, styleWrites, textWrites};\n"
            "for (let i = 0; i < 4; i++) updateBuildMarker(st);\n"
            "const after5 = {rectReads, spanCreates, styleWrites, textWrites};\n"
            "nowMs += 120000;\n"
            "updateBuildMarker(st);\n"
            "const after2m = {rectReads, spanCreates, styleWrites, textWrites, details: details.textContent};\n"
            "syncBuildMarkerPosition();\n"
            "const styleWritesAfterSteadySync = styleWrites;\n"
            "console.log(JSON.stringify({after1, after5, after2m, styleWritesAfterSteadySync}));\n"
        )
        out = node(script)
        self.assertEqual(out["after5"], out["after1"])
        self.assertEqual(out["after2m"]["spanCreates"], 2)
        self.assertIn("3m old", out["after2m"]["details"])
        self.assertEqual(out["styleWritesAfterSteadySync"], out["after2m"]["styleWrites"])

    def test_controls_dock_height_caches_and_set_css_prop_guards_writes(self):
        script = (
            "let rectReads = 0, propWrites = 0, observers = [];\n"
            "class ResizeObserver {\n"
            "  constructor(cb) { this.cb = cb; observers.push(this); }\n"
            "  observe() {} disconnect() {}\n"
            "}\n"
            "let h = 52;\n"
            "const dock = { getBoundingClientRect() { rectReads++; return {height: h}; } };\n"
            "const document = { getElementById: id => id === 'map-controls-dock' ? dock : null };\n"
            + function("app.js", "setCssProp") + "\n"
            + statement("app.js", "let controlsDockBox = ")
            + statement("app.js", "const controlsDockObserver = ")
            + function("app.js", "controlsDockHeight") + "\n"
            "const h1 = controlsDockHeight(), r1 = rectReads;\n"
            "const h2 = controlsDockHeight(), h3 = controlsDockHeight(), r3 = rectReads;\n"
            "h = 68; observers[0].cb([{target: dock}]);\n"
            "const h4 = controlsDockHeight(), r4 = rectReads;\n"
            "const bag = {};\n"
            "const style = { getPropertyValue: k => bag[k] || '', setProperty(k, v) { propWrites++; bag[k] = v; } };\n"
            "setCssProp(style, '--panel-edge', '8px');\n"
            "setCssProp(style, '--panel-edge', '8px');\n"
            "setCssProp(style, '--panel-edge', '10px');\n"
            "console.log(JSON.stringify({h1, h2, h3, h4, r1, r3, r4, propWrites}));\n"
        )
        out = node(script)
        self.assertEqual(out["h1"], 52)
        self.assertEqual(out["h2"], 52)
        self.assertEqual(out["r1"], 1)
        self.assertEqual(out["r3"], 1)
        self.assertEqual(out["h4"], 68)
        self.assertEqual(out["r4"], 2)
        self.assertEqual(out["propWrites"], 2)

    def test_patch_hud_attributes_avoids_get_attribute_names_and_keeps_guarded_attrs(self):
        script = (
            "function makeEl(initial) {\n"
            "  const map = new Map(Object.entries(initial));\n"
            "  return {\n"
            "    get attributes() { return [...map.entries()].map(([name, value]) => ({name, value})); },\n"
            "    getAttribute: k => map.has(k) ? map.get(k) : null,\n"
            "    hasAttribute: k => map.has(k),\n"
            "    setAttribute(k, v) { map.set(k, v); },\n"
            "    removeAttribute(k) { map.delete(k); },\n"
            "    getAttributeNames() { throw new Error('must not allocate getAttributeNames'); },\n"
            "    dump: () => Object.fromEntries(map),\n"
            "  };\n"
            "}\n"
            + statement("app.js", "const HUD_PATCH_KEEPS = ")
            + function("app.js", "patchHudAttributes") + "\n"
            "const live = makeEl({class: 'a', title: 'old', hidden: '', style: 'font-size:10px', 'data-old': '1', 'data-old2': '2'});\n"
            "const fresh = makeEl({class: 'b', title: 'old', 'data-new': '3'});\n"
            "patchHudAttributes(live, fresh);\n"
            "console.log(JSON.stringify(live.dump()));\n"
        )
        out = node(script)
        self.assertEqual(out, {"class": "b", "title": "old", "hidden": "", "style": "font-size:10px", "data-new": "3"})

    def test_wave9_layout_read_ordering_and_sidebar_fast_paths(self):
        hud = code(function("app.js", "drawPlayerHud"))
        self.assertLess(hud.index("const mapHeight = mapArea.clientHeight;"),
                        hud.index("drawVictoryTracker();"))
        self.assertIn('setCssProp(mapArea.style, "--player-hud-height",', hud)
        reasoning = code(function("app.js", "drawReasoning"))
        self.assertLess(reasoning.index("if (keepViewport) {"),
                        reasoning.index("el.getBoundingClientRect().top"))
        events = code(function("app.js", "drawEvents"))
        self.assertIn('if (!closed || eventFilters.player !== "all") syncEventOptions();', events)
        self.assertLess(events.index("if (keepViewport) {"),
                        events.index("el.getBoundingClientRect().top"))
        side = code(function("app.js", "drawSide"))
        self.assertIn('const noGov = fullMapSpectator || watchingBattlefield();', side)
        self.assertIn('const govs = noGov ? [] : legalFor("government")', side)

    def test_wave12_steady_turn_skips_grips_and_hidden_dom_mutations(self):
        script = (
            "let gripCalls = 0, cssWrites = 0, compReads = 0, innerWrites = 0, attrWrites = 0;\n"
            "const bag = {};\n"
            "const makeStyle = () => ({ getPropertyValue: k => bag[k] || '', setProperty(k, v) { cssWrites++; bag[k] = v; } });\n"
            "let gripLeft = '20px';\n"
            "const hud = { style: makeStyle(), querySelector: sel => sel === '.hud-col-grip' ? {style: {left: gripLeft}} : null };\n"
            "const areaStyle = makeStyle();\n"
            "const tradeModal = { classList: { contains: () => false } };\n"
            "const tradeList = { set innerHTML(v) { innerWrites++; } };\n"
            "const statusEl = { hidden: false, textContent: '', title: '', setAttribute() { attrWrites++; } };\n"
            "const searchEl = { classList: { toggle() { attrWrites++; } } };\n"
            "const soloEl = { style: {display: 'none'}, hidden: false, getBoundingClientRect() { compReads++; return {height: 50}; } };\n"
            "const document = {\n"
            "  getElementById: id => ({playerhud: hud, maparea: {style: areaStyle}, trade: tradeModal,\n"
            "    tradelist: tradeList, tradebalance: tradeList, 'map-search': searchEl, 'map-search-status': statusEl}[id] || null),\n"
            "};\n"
            "const getComputedStyle = () => { compReads++; return {display: 'none'}; };\n"
            "let playerHudColumnCss = '';\n"
            "const PLAYER_HUD_TABLE_CHROME = 10;\n"
            "const playerHudColumnBias = () => 1, visiblePlayerHudColumns = () => [{key:'a', min:'--a', fixed:false}];\n"
            "const playerHudColumnMinExpr = () => 'var(--a)', playerHudColumnFlex = () => 1;\n"
            "const scheduleResponsiveType = () => {};\n"
            "const syncPlayerHudColumnGrips = () => { gripCalls++; };\n"
            "const mapPaintHold = null;\n"
            "const civ6Frame = () => false;\n"
            "const state = { quick_deals: [], me: {gold: 10} };\n"
            "let mapSearchQuery = '', mapSearchCivId = '', mapSearchExclude = '';\n"
            "const normalizeMapSearch = s => s.trim().toLowerCase();\n"
            + function("app.js", "setCssProp") + "\n"
            + statement("app.js", "let playerHudSteadyTurn = ")
            + function("app.js", "syncPlayerHudColumns") + "\n"
            + function("app.js", "drawQuickDeals") + "\n"
            + function("app.js", "soloHeight") + "\n"
            + function("app.js", "publishSoloHeight") + "\n"
            + function("app.js", "syncMapSearchStatus") + "\n"
            "syncPlayerHudColumns();\n"  # initial tracks changed -> places grips
            "const g1 = gripCalls;\n"
            "playerHudSteadyTurn = true; syncPlayerHudColumns();\n"  # steady turn -> skips grips
            "const g2 = gripCalls;\n"
            "syncPlayerHudColumns();\n"  # non-steady resize -> places grips
            "const g3 = gripCalls;\n"
            "gripLeft = ''; playerHudSteadyTurn = true; syncPlayerHudColumns();\n"  # unplaced grips -> places grips
            "const g4 = gripCalls;\n"
            "drawQuickDeals();\n"  # closed trade modal -> zero writes
            "publishSoloHeight(soloEl, '--solo-unit-height');\n"
            "const cw1 = cssWrites;\n"
            "publishSoloHeight(soloEl, '--solo-unit-height');\n"  # unchanged 0px -> zero writes
            "const cw2 = cssWrites;\n"
            "syncMapSearchStatus(new Set());\n"
            "const aw1 = attrWrites;\n"
            "syncMapSearchStatus(new Set());\n"  # unchanged inactive search -> zero writes
            "const aw2 = attrWrites;\n"
            "console.log(JSON.stringify({g1, g2, g3, g4, innerWrites, compReads, cw1, cw2, aw1, aw2}));\n"
        )
        out = node(script)
        self.assertEqual((out["g1"], out["g2"], out["g3"], out["g4"]), (1, 1, 2, 3))
        self.assertEqual(out["innerWrites"], 0)
        self.assertEqual(out["compReads"], 0)
        self.assertEqual(out["cw2"], out["cw1"])
        self.assertEqual(out["aw2"], out["aw1"])

    def test_identical_turn_notices_keep_their_buttons_but_act_on_the_latest_orders(self):
        script = "\n".join(function("app.js", name) for name in (
            "sayOnTurnButton", "drawTurnButton", "noticeAct", "noticeDismiss", "escapeAttr",
        )) + """
const assert = require("node:assert/strict");
const state = {players: [{alive:true}]}, autoplaying = false;
const debuggerView = () => false, gameFinished = () => false, wakeSleepers = () => {};
let SPEC = false, turnAdvancePending = false, writes = 0, acted = [], stopped = false;
let noticeChips = [], noticeLog = [{kind:"city", tone:"good", icon:"C", label:"Founded"}];
const noticeDismissed = new Set(), standingNotices = () => [];
let order = {icon:"U", label:"Move", detail:'Unit "A"', act:() => acted.push("old")};
const turnBlockers = () => [order], drawTurnLoop = drawTurnButton;
function panel() {
  return {classList:{toggle(_, on) { this.on = on; }, remove() { this.on = false; }},
    contains(node) { return node === this.child; },
    set innerHTML(text) { writes++; this.text = text; this.child = {}; }};
}
let rail = panel();
const button = {classList:panel().classList, setAttribute(k, v) { this[k] = v; }};
const document = {activeElement:null, getElementById:id => id === "notify" ? rail : button};
drawTurnButton();
assert.ok(rail.text.includes("Unit &quot;A&quot;") && rail.text.includes("Founded"));
turnAdvancePending = true;
order = {...order, act:() => acted.push("current")};
drawTurnButton();
assert.equal(button["aria-busy"], "true");
assert.match(button.innerHTML, /Please wait/);
turnAdvancePending = false;
noticeAct(0);
assert.deepEqual(acted, ["current"]);
assert.equal(button.disabled, false);
assert.equal(writes, 1);
order.count = 2;
drawTurnButton();
assert.equal(writes, 2);
assert.match(rail.text, /notice-count">2/);
noticeDismiss(1, {stopPropagation() { stopped = true; }});
assert.ok(stopped && noticeDismissed.has("city") && !rail.text.includes("Founded"));
SPEC = true; drawTurnButton(); assert.ok(!rail.classList.on);
SPEC = false; drawTurnButton(); assert.ok(rail.classList.on);
assert.equal(writes, 3);
document.activeElement = rail.child;
drawTurnButton();
assert.notEqual(rail.child, document.activeElement);
rail = panel(); drawTurnButton();
assert.match(rail.text, /notice-count">2/);
console.log(JSON.stringify(writes));
"""
        self.assertEqual(node(script), 5)

    def test_the_action_corner_is_measured_only_while_no_height_is_published(self):
        script = (
            "let reads = 0, height = 120, framed = true;\n"
            "const bag = {}, area = {style: {getPropertyValue: k => bag[k] || '', setProperty(k, v) { bag[k] = v; }}};\n"
            "const panel = {style: {}, hidden: false, getBoundingClientRect() { reads++; return {height}; }};\n"
            "const document = {getElementById: id => id === 'maparea' ? area : null};\n"
            "const getComputedStyle = () => ({display: 'block'}), civ6Frame = () => framed;\n"
            + function("app.js", "setCssProp") + "\n"
            + function("app.js", "soloHeight") + "\n"
            + function("app.js", "publishSoloHeight") + "\n"
            + statement("app.js", "let cornersWatched = ") + "\n"
            + function("app.js", "publishCornerHeight") + "\n"
            "const said = () => [reads, bag['--solo-action-height']], out = {};\n"
            "publishCornerHeight(panel, '--solo-action-height'); height = 150; publishCornerHeight(panel, '--solo-action-height'); out.unwatched = said();\n"
            "cornersWatched = true; height = 180;\n"
            "for (let i = 0; i < 4; i++) publishCornerHeight(panel, '--solo-action-height');\n"
            "out.watched = said();\n"
            # The watcher's own call, which measures whatever is published.
            "publishSoloHeight(panel, '--solo-action-height'); out.resized = said();\n"
            # The frame is left, which publishes nothing at all, and come back to.
            "framed = false; publishSoloHeight(panel, '--solo-action-height'); out.left = said();\n"
            "framed = true; publishCornerHeight(panel, '--solo-action-height'); out.back = said();\n"
            "console.log(JSON.stringify(out));\n"
        )
        self.assertEqual(node(script), {
            "unwatched": [2, "150px"],
            "watched": [2, "150px"],
            "resized": [3, "180px"],
            "left": [3, "0px"],
            "back": [4, "180px"],
        })
        # The way out of the frame publishes for itself, and the watcher is what `cornersWatched` says.
        corner = code(function("app.js", "paintActionCorner"))
        self.assertEqual(corner.count('publishSoloHeight(panel, "--solo-action-height");'), 1)
        self.assertEqual(corner.count('publishCornerHeight(panel, "--solo-action-height");'), 1)
        self.assertIn("  cornersWatched = !!corner;\n", source("app.js"))

    def test_wave13_tabular_fit_holds_and_settle_timer_only_arms_for_stale_roots(self):
        script = (
            "let lean = true, nowMs = 5000, boxReads = 0, fitCalls = 0;\n"
            "const leanEffects = () => lean;\n"
            "const performance = { now: () => nowMs };\n"
            "const RESPONSIVE_TYPE_WHOLE_EVERY_MS = 4000, RESPONSIVE_TYPE_SETTLE_MS = 4000;\n"
            "const responsiveTypeFits = new WeakMap();\n"
            "const responsiveTypeRoots = new Set(), responsiveTypeWholeRoots = new Set();\n"
            "const responsiveTypeWholeAt = new WeakMap(), responsiveTypeSettling = new Set();\n"
            "const responsiveTypeColumnCells = new Map(); let responsiveTypeReady = true, responsiveTypeFrame = 1, responsiveTypeSettleTimer = 0, timers = [];\n"
            "const setTimeout = (fn, ms) => { timers.push(ms); return timers.length; };\n"
            "const clearTimeout = () => {};\n"
            "const settleResponsiveType = () => {};\n"
            "const responsiveFitBox = el => { boxReads++; return el.box; };\n"
            "const responsiveFitWithColumns = stale => stale;\n"
            "const responsiveFit = stale => { fitCalls += stale.length; for (const el of stale) responsiveTypeFits.set(el, {rule: 'r', text: el.textContent, look: el.className, css: el.style.fontSize, clipped: false, box: el.box}); };\n"
            + statement("app_standings.js", "const TABULAR_HUD_SELECTOR = ")
            + statement("app_standings.js", "const tabularHudLastValue = ")
            + function("app_standings.js", "hudTextSameTabularShape") + "\n"
            + function("app_standings.js", "hudNumericTickKeepsShape") + "\n"
            + function("app.js", "responsiveFitHolds") + "\n"
            + function("app.js", "fitResponsiveType") + "\n"
            "const hudColumnsThisPass = new Map(), recallHudFit = () => false, rememberHudFit = () => {};\n"
            "const makeEl = (text, cls, box='100x20') => ({ textContent: text, className: cls, style: {fontSize: '12px'}, dataset: {}, box,\n"
            "  matches: sel => sel.includes('.diplomacy-elo-value') && cls.includes('diplomacy-elo-value') });\n"
            "const eloEl = makeEl('1420', 'diplomacy-elo-value');\n"
            "const rootA = { isConnected: true, els: [[eloEl, 'r']] };\n"
            "const responsiveTextTargets = root => root.els;\n"
            "responsiveTypeFits.set(eloEl, {rule: 'r', text: '1420', look: 'diplomacy-elo-value', css: '12px', clipped: false, box: '100x20'});\n"
            "responsiveTypeWholeAt.set(rootA, nowMs);\n"
            # Same-shape numeric tick on .diplomacy-elo-value holds without refitting and does NOT arm settle timer.
            "eloEl.textContent = '1425';\n"
            "responsiveTypeRoots.add(rootA);\n"
            "fitResponsiveType();\n"
            "const afterHold = { fitCalls, settling: responsiveTypeSettling.size, timers: timers.slice() };\n"
            # Class mismatch rejects BEFORE reading responsiveFitBox.
            "const boxBefore = boxReads;\n"
            "eloEl.className = 'diplomacy-elo-value changed';\n"
            "const holdsAfterLookChange = responsiveFitHolds(eloEl, 'r');\n"
            "const boxReadOnLookChange = boxReads - boxBefore;\n"
            "eloEl.className = 'diplomacy-elo-value';\n"
            # Digit-count growth (1420 -> 999) makes rootA stale, arming settle timer at 3x lean delay (12000ms).
            "eloEl.textContent = '999';\n"
            "responsiveTypeRoots.add(rootA);\n"
            "fitResponsiveType();\n"
            "const afterStaleLean = { fitCalls, settling: responsiveTypeSettling.size, timers: timers.slice() };\n"
            # Non-lean uses 1x settle delay (4000ms).
            "lean = false; responsiveTypeSettling.clear(); eloEl.textContent = '1234';\n"
            "responsiveTypeRoots.add(rootA);\n"
            "fitResponsiveType();\n"
            "const afterStaleFull = { fitCalls, settling: responsiveTypeSettling.size, timers: timers.slice() };\n"
            "const selHasAll = ['.diplomacy-rank', '.diplomacy-elo-value', '.diplomacy-elo-delta-value', '.diplomacy-expected span'].every(s => TABULAR_HUD_SELECTOR.includes(s));\n"
            "console.log(JSON.stringify({afterHold, holdsAfterLookChange, boxReadOnLookChange, afterStaleLean, afterStaleFull, selHasAll}));\n"
        )
        out = node(script)
        self.assertTrue(out["selHasAll"])
        self.assertEqual(out["afterHold"], {"fitCalls": 0, "settling": 0, "timers": []})
        self.assertFalse(out["holdsAfterLookChange"])
        self.assertEqual(out["boxReadOnLookChange"], 0)
        self.assertEqual(out["afterStaleLean"], {"fitCalls": 1, "settling": 1, "timers": [12000]})
        self.assertEqual(out["afterStaleFull"], {"fitCalls": 2, "settling": 1, "timers": [12000, 4000]})

    def test_wave16_row_level_hud_patching_skips_unchanged_rows_and_reuses_template(self):
        standings = source("app_standings.js")
        fast_block = standings[standings.index("let hudPatchTemplate = null;"):]
        script = (
            "let templateCreates = 0, fullPatches = 0;\n"
            "const parsedStrings = [], patchedTargets = [], cssWrites = [];\n"
            "const makeEl = (tag, id) => ({\n"
            "  nodeName: tag, id, classList: { toggle() {} },\n"
            "  style: { bag: {}, getPropertyValue(k) { return this.bag[k] || ''; }, setProperty(k, v) { this.bag[k] = v; cssWrites.push([k, v]); } },\n"
            "});\n"
            "const plate = makeEl('SECTION', 'plate');\n"
            "const rows = [0, 1, 2, 3].map(i => makeEl('DIV', 'row' + i));\n"
            "const ribbon = { ...makeEl('DIV', 'ribbon'), children: rows };\n"
            "const hud = { id: 'hud', querySelector: s => s === 'section.victory-turn' ? plate : s === '.diplomacy-ribbon' ? ribbon : null, querySelectorAll: () => [plate, ...rows] };\n"
            "let lastTemplateHtml = '';\n"
            "const document = {\n"
            "  createElement(tag) {\n"
            "    if (tag !== 'template') throw new Error('unexpected tag ' + tag);\n"
            "    templateCreates++;\n"
            "    const tpl = { content: { firstElementChild: null, childElementCount: 0 } };\n"
            "    Object.defineProperty(tpl, 'innerHTML', {\n"
            "      get() { return lastTemplateHtml; },\n"
            "      set(v) {\n"
            "        lastTemplateHtml = v;\n"
            "        if (!v) { tpl.content = { firstElementChild: null, childElementCount: 0 }; return; }\n"
            "        parsedStrings.push(v);\n"
            "        const isMulti = v.includes('CITY_ROW');\n"
            "        const tagName = v.startsWith('<section') ? 'SECTION' : 'DIV';\n"
            "        tpl.content = { firstElementChild: { nodeName: tagName, html: v }, childElementCount: isMulti ? 2 : 1, html: v };\n"
            "      }\n"
            "    });\n"
            "    return tpl;\n"
            "  }\n"
            "};\n"
            "function patchHudAttributes(live) { patchedTargets.push('attr:' + live.id); }\n"
            "function patchHudChildren(live) { if (live === hud) fullPatches++; else patchedTargets.push('child:' + live.id); }\n"
            + function("app.js", "setCssProp") + "\n"
            + fast_block + "\n"
            + function("app.js", "patchHudMarkup") + "\n"
            # Turn 1: cold cache -> full fallback parse + caches parts + clears template.
            "pendingHudParts = { root: hud, turnPlate: '<section>T1</section>', rowStrings: ['<div>A1</div>', '<div>B1</div>', '<div>C1</div>', '<div>D1</div>'], rows: 4, windowed: false };\n"
            "patchHudMarkup(hud, 'FULL_1');\n"
            "const after1 = { templateCreates, fullPatches, parsed: parsedStrings.splice(0), cleared: lastTemplateHtml === '', pendingCleared: pendingHudParts === null };\n"
            # Turn 2: only turnPlate + row 1 changed -> parses ONLY those 2 fragments, skips rows 0/2/3!
            "pendingHudParts = { root: hud, turnPlate: '<section>T2</section>', rowStrings: ['<div>A1</div>', '<div>B2</div>', '<div>C1</div>', '<div>D1</div>'], rows: 4, windowed: false };\n"
            "patchHudMarkup(hud, 'FULL_2');\n"
            "const after2 = { templateCreates, fullPatches, parsed: parsedStrings.splice(0), patched: patchedTargets.splice(0), cleared: lastTemplateHtml === '' };\n"
            # Turn 3: city list opens on row 1 (2 elements) -> safely falls back to full patch.
            "pendingHudParts = { root: hud, turnPlate: '<section>T2</section>', rowStrings: ['<div>A1</div>', '<div>B2</div>CITY_ROW', '<div>C1</div>', '<div>D1</div>'], rows: 5, windowed: false };\n"
            "patchHudMarkup(hud, 'FULL_3');\n"
            "const after3 = { templateCreates, fullPatches, parsed: parsedStrings.splice(0), cleared: lastTemplateHtml === '' };\n"
            "console.log(JSON.stringify({after1, after2, after3}));\n"
        )
        out = node(script)
        self.assertEqual(out["after1"], {"templateCreates": 1, "fullPatches": 1, "parsed": ["FULL_1"], "cleared": True, "pendingCleared": True})
        self.assertEqual(out["after2"], {
            "templateCreates": 1, "fullPatches": 1,
            "parsed": ["<section>T2</section>", "<div>B2</div>"],
            "patched": ["attr:plate", "child:plate", "attr:row1", "child:row1"],
            "cleared": True,
        })
        self.assertEqual(out["after3"]["templateCreates"], 1)
        self.assertEqual(out["after3"]["fullPatches"], 2)
        self.assertEqual(out["after3"]["parsed"], ["<div>B2</div>CITY_ROW", "FULL_3"])
        self.assertTrue(out["after3"]["cleared"])

    def test_wave_d_epoch_gated_text_fitter_target_cache_and_probe_width_cache(self):
        script = (
            "let lean = true, nowMs = 5000, boxReads = 0, fitCalls = 0, scanCalls = 0, probeCreates = 0;\n"
            "const leanEffects = () => lean;\n"
            "const performance = { now: () => nowMs };\n"
            "const RESPONSIVE_TYPE_WHOLE_EVERY_MS = 4000, RESPONSIVE_TYPE_SETTLE_MS = 4000;\n"
            "const responsiveTypeFits = new WeakMap();\n"
            "const responsiveTypeRoots = new Set(), responsiveTypeWholeRoots = new Set();\n"
            "const responsiveTypeWholeAt = new WeakMap(), responsiveTypeSettling = new Set();\n"
            "const responsiveTypeColumnCells = new Map(); let responsiveTypeReady = true, responsiveTypeFrame = 0, responsiveTypeSettleTimer = 0;\n"
            "const setTimeout = () => 1, clearTimeout = () => {}, settleResponsiveType = () => {};\n"
            "const requestAnimationFrame = () => 1;\n"
            "const responsiveFitBox = el => { boxReads++; return el.box; };\n"
            "const responsiveFitWithColumns = stale => stale;\n"
            "const responsiveFit = stale => { fitCalls += stale.length; for (const el of stale)\n"
            "  responsiveTypeFits.set(el, {rule: 'r', text: el.textContent, look: el.className, css: el.style.fontSize, clipped: false, box: null}); };\n"
            "const makeEl = (text, cls, box='100x20') => ({ isConnected: true, textContent: text, className: cls,\n"
            "  style: {fontSize: '12px'}, dataset: {}, box,\n"
            "  matches: sel => sel.includes('.diplomacy-elo-value') && cls.includes('diplomacy-elo-value') });\n"
            "const eloEl = makeEl('1420', 'diplomacy-elo-value');\n"
            "const rootA = { isConnected: true, els: new Map([[eloEl, 'r']]) };\n"
            "let responsiveTextTargets = root => { scanCalls++; return root.els; };\n"
            "const responsiveTypeRootEpoch = new WeakMap();\n"
            "const responsiveTextTargetsCache = new WeakMap();\n"
            + function("app_setup.js", "bumpResponsiveTypeEpoch") + "\n"
            + function("app_setup.js", "clearResponsiveTextTargetsCache") + "\n"
            + "{\n  const scanTargets = responsiveTextTargets;\n  responsiveTextTargets = function (root) {\n"
            "    const cached = responsiveTextTargetsCache.get(root);\n"
            "    if (cached) { let live = true; for (const el of cached.keys()) { if (!el.isConnected) { live = false; break; } } if (live) return cached; }\n"
            "    const fresh = scanTargets(root);\n"
            "    if (root && typeof root === 'object') responsiveTextTargetsCache.set(root, fresh);\n"
            "    return fresh;\n  };\n}\n"
            + statement("app_standings.js", "const TABULAR_HUD_SELECTOR = ")
            + statement("app_standings.js", "const tabularHudLastValue = ")
            + function("app_standings.js", "hudTextSameTabularShape") + "\n"
            + function("app.js", "scheduleResponsiveType") + "\n"
            + function("app.js", "responsiveFitHolds") + "\n"
            + function("app.js", "fitResponsiveType") + "\n"
            "const hudColumnsThisPass = new Map(), recallHudFit = () => false, rememberHudFit = () => {};\n"
            # Initial whole pass populates fit.box, fit.epoch, and target cache.
            "scheduleResponsiveType(rootA); fitResponsiveType();\n"
            "const afterInitial = { fitCalls, boxReads, scanCalls };\n"
            # Steady-turn same-shape numeric tick (1420 -> 1429): ZERO box reads, ZERO scans, ZERO fits!
            "eloEl.textContent = '1429';\n"
            "responsiveTypeRoots.add(rootA); fitResponsiveType();\n"
            "const afterSteady = { fitCalls, boxReads, scanCalls };\n"
            # Root resize bumps epoch + clears target cache -> next pass rescans & refits!
            "scheduleResponsiveType(rootA); fitResponsiveType();\n"
            "const afterResize = { fitCalls, boxReads, scanCalls };\n"
            # Disconnected element auto-invalidates target cache.
            "eloEl.isConnected = false;\n"
            "responsiveTextTargets(rootA);\n"
            "const scansAfterDisconnect = scanCalls;\n"
            # widestPlayerHudText caches widths per font status + sig without creating DOM probes.
            "const HUD_PROBE_FACE = ['fontFamily', 'fontWeight'];\n"
            "const HUD_TEXT_WIDTH_CACHE = new Map();\n"
            "let hudTextWidthFontStatus = '';\n"
            "const pageFontsStatus = () => document.fonts.status;\n"
            "const document = { fonts: { status: 'loaded' }, body: { append() {} },\n"
            "  createElement() { probeCreates++; return { style: {}, textContent: '', getBoundingClientRect() { return { width: this.textContent.length * 7 }; }, remove() {} }; } };\n"
            "const getComputedStyle = () => ({ fontFamily: 'sans', fontWeight: '700', paddingLeft: '4px', paddingRight: '4px', borderLeftWidth: '0', borderRightWidth: '0' });\n"
            + function("app_setup.js", "widestPlayerHudTextCached") + "\n"
            "const cells = [{textContent: 'JackOfAllTrades', parentElement: {}}, {textContent: 'LeapOfFaith', parentElement: {}}];\n"
            "const w1 = widestPlayerHudTextCached(cells, 10), p1 = probeCreates;\n"
            "const w2 = widestPlayerHudTextCached(cells, 10), p2 = probeCreates;\n"
            "document.fonts.status = 'loading';\n"
            "const w3 = widestPlayerHudTextCached(cells, 10), p3 = probeCreates;\n"
            "console.log(JSON.stringify({afterInitial, afterSteady, afterResize, scansAfterDisconnect, w1, w2, w3, p1, p2, p3}));\n"
        )
        out = node(script)
        self.assertEqual(out["afterInitial"], {"fitCalls": 1, "boxReads": 1, "scanCalls": 1})
        # Steady turn: 0 additional fits, 0 box reads, 0 selector scans!
        self.assertEqual(out["afterSteady"], {"fitCalls": 1, "boxReads": 1, "scanCalls": 1})
        self.assertEqual(out["afterResize"], {"fitCalls": 2, "boxReads": 2, "scanCalls": 2})
        self.assertEqual(out["scansAfterDisconnect"], 3)
        self.assertEqual((out["w1"], out["w2"], out["w3"]), (out["w1"], out["w1"], out["w1"]))
        self.assertEqual((out["p1"], out["p2"], out["p3"]), (2, 2, 4))

    def test_a_turn_wakes_the_type_fitter_only_for_type_it_sizes(self):
        # The Pause button's label was written again on every turn, and every
        # write had the whole side panel scanned and measured.
        out = node(
            "let writes = 0; const els = {};\n"
            "const make = counted => ({held: '', get textContent() { return this.held; }, set textContent(v) { writes += counted; this.held = v; }, setAttribute() {}});\n"
            # The result card's own Pause stands only while a finished game is shown.
            "for (const id of ['specpause', 'collapsepause', 'finale-pause']) els[id] = make(id === 'finale-pause' ? 0 : 1);\n"
            "const document = {getElementById: id => els[id]}, SPEC = true, gameFinished = () => false, TURN_SEEK = {step: null};\n"
            "let specPaused = false, state = {turn: 1, current: 0};\n"
            + function("app.js", "updateSpecPauseButtons") + "\n"
            "updateSpecPauseButtons(); const first = writes; state = {turn: 9, current: 0};\n"
            "for (let i = 0; i < 20; i++) updateSpecPauseButtons(); const steady = writes - first;\n"
            "specPaused = true; updateSpecPauseButtons();\n"
            + function("app_standings.js", "hudOutsideTheFitter") + "\n"
            "const at = inside => ({closest: s => inside && s.split(', ').includes('.victory-ribbon') ? {} : null});\n"
            "console.log(JSON.stringify({first, steady, paused: writes - first - steady, label: els.specpause.held,\n"
            "  held: els['finale-pause'].held, row: hudOutsideTheFitter({target: at(true)}),\n"
            "  text: hudOutsideTheFitter({target: {parentElement: at(true)}}), heading: hudOutsideTheFitter({target: at(false)}),\n"
            "  loose: hudOutsideTheFitter({target: {parentElement: null}})}));\n")
        self.assertEqual(out, {"first": 2, "steady": 0, "paused": 2, "label": "\u25b6 Resume", "held": "Unpause",
                               "row": True, "text": True, "heading": False, "loose": False})
        self.assertIn("|| hudOutsideTheFitter(record)) continue;", source("app.js"))
        rules = statement("app.js", "const RESPONSIVE_TEXT_RULES = [")
        outside = function("app_standings.js", "hudOutsideTheFitter")
        for part in (".victory-ribbon", ".reason-list", ".event-list"):
            self.assertIn(part, outside)
            self.assertNotIn(part, rules)
        for part in (".reason-item", ".reason-head", ".reason-topic", ".event-item", ".event-text", ".event-turn"):
            self.assertNotIn(part, rules)
        self.assertNotIn(".victory-track", rules)
        self.assertNotIn(".victory-entry", rules)

    # A panel's markup and the nodes it became, small enough to build here: what
    # `hudWriteChanges` may ask of a node, and a count of every write.
    PANEL = r"""
let writes = 0;
const noteHudTextBeforeWrite = () => {};
class Nodes {
  constructor(type, name, value) { this.nodeType = type; this.localName = name; this.held = value; this.kids = []; this.attrs = new Map(); this.parentNode = null; }
  get nodeValue() { return this.held; } set nodeValue(v) { writes++; this.held = v; }
  get firstChild() { return this.kids[0] ?? null; }
  get nextSibling() { const all = this.parentNode?.kids; return all?.[all.indexOf(this) + 1] ?? null; }
  get isConnected() { let at = this; while (at.parentNode) at = at.parentNode; return at.top === true; }
  getAttribute(n) { return this.attrs.get(n) ?? null; }
  setAttribute(n, v) { writes++; this.attrs.set(n, v); } removeAttribute(n) { writes++; this.attrs.delete(n); }
  insertBefore(node, next) { writes++; const from = node.parentNode.kids; from.splice(from.indexOf(node), 1);
    node.parentNode = this; this.kids.splice(next ? this.kids.indexOf(next) : this.kids.length, 0, node); }
  querySelectorAll() { return this.kids; }
}
const plain = t => t.replace(/&lt;/g, "<").replace(/&gt;/g, ">").replace(/&quot;/g, '"').replace(/&nbsp;/g, "\u00a0").replace(/&times;/g, "\u00d7").replace(/&amp;/g, "&");
function read(html, top = new Nodes(1, "div")) {
  let at = top;
  for (const [, shut, name, rest, text] of html.matchAll(/<(\/?)([a-z]+)((?:\s+[a-z-]+(?:="[^"]*")?)*)>|([^<]+)/g)) {
    if (text) { const n = new Nodes(3, undefined, plain(text)); n.parentNode = at; at.kids.push(n); continue; }
    if (shut) { at = at.parentNode; continue; }
    const n = new Nodes(1, name); n.parentNode = at; at.kids.push(n);
    for (const [, a, v] of rest.matchAll(/([a-z-]+)(?:="([^"]*)")?/g)) n.attrs.set(a, plain(v ?? ""));
    if (name !== "br") at = n;
  }
  return top;
}
const show = n => n.nodeType === 3 ? `[${n.nodeValue}]` : `<${n.localName} ${[...n.attrs].sort().join(";")}>${n.kids.map(show).join("")}</>`;
"""

    def panel(self, body: str):
        standings = source("app_standings.js")
        block = standings[standings.index("let hudPatchTemplate = null;"):]
        return node(self.PANEL + statement("app.js", "const HUD_PATCH_KEEPS = ") + block + body)

    def test_a_change_of_rank_moves_the_cards_with_their_markup_and_leaves_focus_alone(self):
        out = self.panel(r"""
const document = {activeElement: null};
const labels = ["A", "B", "C", "D"];
const prev = {rowStrings: labels, rowSeats: [4, 7, 1, 8]};
function align(rowSeats, focus = false) {
  const ribbon = read(labels.map(x => '<b title="' + x + '">' + x + '</b>').join(""));
  ribbon.children = ribbon.kids;
  ribbon.contains = node => ribbon.children.includes(node);
  document.activeElement = focus ? ribbon.firstChild : null;
  const prior = writes;
  const order = alignPlayerHudRows(ribbon, prev, {rowSeats});
  return [order.join(""), ribbon.children.map(n => n.getAttribute("title")).join(""), writes - prior];
}
function allOrders(ids) {
  if (!ids.length) return [[]];
  return ids.flatMap(id => allOrders(ids.filter(i => i !== id)).map(tail => [id, ...tail]));
}
for (const ids of allOrders(prev.rowSeats)) {
  const [strings, cards] = align(ids);
  const order = ids.map(id => labels[prev.rowSeats.indexOf(id)]).join("");
  if (order !== cards || order !== strings) throw Error(order);
}
const next = [8, 7, 1, 4];
console.log(JSON.stringify({
  sorted: align(next), same: align(prev.rowSeats), focused: align(next, true),
  moreThanCards: align(null), missing: align([8, 7, 1, 2]), repeated: align([8, 7, 1, 7]),
  fewer: align([4, 7, 1]), stored: labels.join(""),
}));
""")
        self.assertEqual(out.pop("stored"), "ABCD")
        self.assertEqual(out.pop("sorted"), ["DBCA", "DBCA", 2])
        for why, got in out.items():
            self.assertEqual(got, ["ABCD", "ABCD", 0], why)

    def test_changed_labels_keep_bare_names_empty_values_and_the_first_copy(self):
        out = self.panel(r"""
const attributes = text => {
  const attrs = hudAttributes(text, "button");
  return attrs && [...attrs];
};
console.log(JSON.stringify({
  ok: attributes('<button data-hud-jersey  title="A &amp; B" aria-label="" title="second"   >'),
  extra: attributes('<button title="A" !="value" broken=="" class="next">'),
  gap: attributes('<button title="A"aria-label="B">'),
  open: attributes('<button title="A>'),
  empty: attributes('<button>'),
}));
""")
        self.assertEqual(out, {
            "ok": [["data-hud-jersey", ""], ["title", "A &amp; B"], ["aria-label", ""]],
            "extra": None, "gap": None, "open": None, "empty": [],
        })

    def test_a_panels_changes_written_from_its_text_are_the_page_its_html_would_make(self):
        # 400 turns of a tracker whose figures, colours, marks and order all
        # move: every one the text can carry ends as the parsed markup would,
        # with the nodes it started with, and most are carried.
        out = self.panel(r"""
let seed = 7; const roll = n => { seed = (seed * 48271) % 0x7fffffff; return (seed >>> 7) % n; };
let order = ["1", "2", "3", "4", "5"];
function markup(turn) {
  if (!roll(3)) { const i = roll(4); [order[i], order[i + 1]] = [order[i + 1], order[i]]; }
  const track = name => `<section data-key="${name}" title="${name} &quot;${roll(4)}&quot; &gt; &amp;"><b>${name}</b>` +
    order.map(k => `<div data-key="${k}" style="--civ:#${roll(3)}"${roll(5) ? "" : ' data-lead="yes"'}${roll(9) ? "" : " inert"}>` +
      `<span class="n${roll(3)}">Civ ${k} &lt;${roll(6)}&gt;</span><br><i>${roll(3)}&nbsp;of 9</i></div>`).join("") + `</section>`;
  return `<p class="t">${turn}</p>` + track("science") + track("culture") + `<em>${roll(40) ? "x" : "<u>y</u>"}</em>`;
}
let was = markup(0), wrong = 0, carried = 0, left = 0, swapped = 0;
let live = read(was); live.top = true; hudRemember(live, was, true);
let nodes = new Set(live.kids[1].kids);
for (let turn = 1; turn <= 400; turn++) {
  const now = markup(turn), before = show(live), count = writes;
  if (hudWriteChanges(live, now, null, true)) {
    carried++;
    if (show(live) !== show(read(now))) wrong++;
    if (!live.kids[1].kids.every(n => nodes.has(n))) swapped++;
  } else {
    left++;
    if (writes !== count || show(live) !== before) wrong++;
    live = read(now); live.top = true; hudRemember(live, now, true); nodes = new Set(live.kids[1].kids);
  }
}
const last = markup(401); const redo = read(last); redo.top = true; hudRemember(redo, last, true);
const count = writes; hudWriteChanges(redo, last, null, true);
console.log(JSON.stringify({wrong, swapped, carried, left, idle: writes - count}));
""")
        self.assertEqual((out["wrong"], out["swapped"], out["idle"]), (0, 0, 0))
        self.assertGreater(out["carried"], 350)
        self.assertGreater(out["left"], 0)

    def test_a_change_the_text_cannot_carry_is_left_whole_to_the_parsed_patch(self):
        out = self.panel(r"""
function tried(was, now, meddle = () => {}, before = null) {
  const live = read(was); live.top = true; hudRemember(live, was, true); meddle(live);
  const count = writes, ok = hudWriteChanges(live, now, before, true);
  return [ok, writes - count];
}
const row = `<b>1</b><i title="a">2</i>`;
console.log(JSON.stringify({
  text: tried(row, `<b>3</b><i title="b">2</i>`),
  shape: tried(row, `<b>3</b><i title="b">2</i><u>4</u>`),
  tag: tried(row, `<b>3</b><u title="a">2</u>`),
  menu: tried(`<b>1</b><option value="1">2</option>`, `<b>3</b><option value="1" selected>2</option>`),
  bracket: tried(row, `<b>3</b><i title="a > b">2</i>`),
  bare: tried(row, `<b>3</b><i title=b>2</i>`),
  entity: tried(row, `<b>3</b><i title="a">2&times;</i>`),
  newkey: tried(`<b>1</b><p data-key="a">x</p>`, `<b>3</b><p data-key="c">x</p>`),
  replaced: tried(row, `<b>3</b><i title="a">4</i>`, live => { live.kids[1].kids[0].parentNode = null; }),
  otherMarkup: tried(row, `<b>3</b><i title="a">2</i>`, () => {}, `<b>9</b>`),
  notWhatItSays: (() => { const live = read("<b>1</b><i>2</i>"); live.top = true; hudRemember(live, row + "<u>3</u>", true);
    return [hudWriteChanges(live, row, null, true), 0]; })(),
  forgotten: tried(row, `<b>3</b><i title="a">2</i>`, live => { hudForgetRows({querySelectorAll: () => [live]}); }),
}));
""")
        self.assertEqual(out.pop("text"), [True, 2])
        for why, got in out.items():
            self.assertEqual(got, [False, 0], why)


class ATurnWritesNothingItHasWritten(unittest.TestCase):
    """A turn that changes nothing of a control must leave it alone (2026-12-24).

    Chrome's form tracker answers every script that sets a picker, to a new
    choice or the one it held, by reading all 465 controls on the page: 11 ms on
    a page at a quarter speed, on most turns. And text written over itself is a
    new text node, which lays the page out from the document down."""

    PAGE = r"""
const writes = [];
const control = (id, extra = {}) => {
  const own = {value: "", text: "", title: "", hidden: false, disabled: false, dataset: {}, options: [],
               setAttribute() {}, closest: () => null, ...extra};
  return {...own,
    get value() { return own.value; }, set value(next) { writes.push(`${id} value`); own.value = next; },
    get textContent() { return own.text; }, set textContent(next) { writes.push(`${id} text`); own.text = next; },
    set innerHTML(next) { writes.push(`${id} html`); },
    replaceChildren(...list) { writes.push(`${id} options`); this.options = list; }};
};
const elements = {viewplayer: control("viewplayer"), "map-search-civ": control("map-search-civ"),
                  swapmaps: control("swapmaps"), "dbg-agent": control("dbg-agent"), modeline: control("modeline", {style: {}})};
const document = {activeElement: null, getElementById: id => elements[id] || null,
                  createElement: () => ({value: "", textContent: ""})};
const window = {};
const escapeAttr = text => String(text);
const state = {seed: 7, view_player: null, players: [{id: 0, civ: "Rome"}, {id: 1, civ: "Egypt"}]};
let viewChanging = false, mapSearchCivId = "", mapLens = null, unitIntel = null, tackMode = false, interfaceMode = null;
const mapSearchCache = {}, MAP_LENS_INFO = {}, INTERFACE_MODE_NOTE = {};
const mapSearchKnownCivilizations = st => st.players, districtLensDistrict = () => null;
const tetrahedronMap = () => false, tetraNetSyncSwapControl = () => false, mobiusSyncSwapControl = () => false;
const mapProjectionsCanSwap = () => true, mapProjectionsSwapped = () => false, debugOfferName = () => {};
const turn = seat => { writes.length = 0; syncViewPlayer(); syncMapSearchCivilizations(state); syncMapProjectionSwapControl();
  modeline(); debugOfferAgents(elements["dbg-agent"], seat); return [...writes]; };
const first = turn("anvil"), again = turn("anvil");
state.view_player = 1; mapSearchCivId = "1";
const moved = turn("hammer");
// The menu's filters shut and nothing picked: it is not filled, and it is
// when they are opened.
const menu = elements["map-search-civ"], filters = {open: false};
menu.closest = () => filters; mapSearchCivId = menu.value = ""; state.players.push({id: 2, civ: "Mali"});
const shut = turn("hammer").filter(write => write.startsWith("map-search"));
filters.open = true;
const opened = [turn("hammer").filter(write => write.startsWith("map-search")), menu.options.length];
filters.open = false; mapSearchCivId = "2"; state.players.pop();
const picked = turn("hammer").filter(write => write.startsWith("map-search"));
console.log(JSON.stringify({first, again, moved, shut, opened, picked, seat: elements.viewplayer.value, civ: elements["map-search-civ"].value,
                            swap: elements.swapmaps.textContent}));
"""

    def test_a_turn_that_changes_nothing_sets_no_control_and_no_words(self):
        parts = [function("app_standings.js", "setTextIfChanged"), function("app_debugger.js", "debugOfferAgents")]
        parts += [function("app.js", name) for name in ("syncViewPlayer", "mapSearchCivilizationOptions",
                                                        "syncMapSearchCivilizations", "syncMapProjectionSwapControl",
                                                        "modeline")]
        out = node("\n".join(parts) + self.PAGE)
        self.assertIn("viewplayer value", out["first"])
        self.assertIn("swapmaps text", out["first"])
        self.assertEqual(out["again"], [])
        # A choice that did move is still shown.
        self.assertEqual(sorted(out["moved"]), ["dbg-agent value", "map-search-civ value", "viewplayer value"])
        # For a menu written anew Chrome reads every control on the page, in
        # case one is to be filled in, so one shut away waits to be opened,
        # unless it is what the map is searched by.
        self.assertEqual((out["shut"], out["opened"]), ([], [["map-search-civ options"], 4]))
        self.assertIn("map-search-civ options", out["picked"])
        self.assertEqual((out["seat"], out["swap"]), ("1", "Swap maps"))


class StandingsGeometry(unittest.TestCase):
    def test_only_the_name_gives_way_and_the_number_stays_centered(self):
        from headless import Chrome, chrome_installed

        if not chrome_installed():
            self.skipTest("needs a browser for layout")
        page = (ASSETS.parent / "index.html").read_text(encoding="utf-8")
        style = page.split("<style>", 1)[1].split("</style>", 1)[0]
        chrome = Chrome("standings-geometry", "--disable-gpu")
        self.addCleanup(chrome.dev.ws.sock.close)
        self.addCleanup(chrome.close)
        dev = chrome.dev
        dev.evaluate("document.head.appendChild(document.createElement('style')).textContent = "
                     + json.dumps(style) + "; void 0")
        rows = dev.evaluate("""(() => {
          document.body.innerHTML = '<div id="playerhud" style="display:block">' +
            '<button class="ribbon-stat" style="width:64px;height:24px"><b>123</b>' +
            '<span class="founded-religion-marker">*</span></button></div>' +
            '<div class="victory-line"><span class="victory-civ-dot"></span>' +
            '<button class="victory-civ">An exceptionally long civilization name</button>' +
            '<span class="victory-value">12/15</span></div>';
          const button = document.querySelector(".ribbon-stat"), line = document.querySelector(".victory-line");
          const [dot, name, value] = line.children;
          const box = e => e.getBoundingClientRect();
          return [220, 110, 68].map(width => {
            line.style.width = width + "px";
            const b = box(button), n = box(button.firstChild);
            return [getComputedStyle(button).display, getComputedStyle(line).display,
              Math.abs(b.left + b.right - n.left - n.right) < 1, Math.abs(b.top + b.bottom - n.top - n.bottom) < 1,
              box(dot).width, box(name).width, box(value).width, Math.abs(box(line).right - box(value).right) < 1];
          });
        })()""")
        for flow, line, x, y, dot, name, value, flush in rows:
            self.assertEqual((flow, line, x, y, flush), ("flex", "flex", True, True, True))
            self.assertEqual((dot, value), (rows[0][4], rows[0][6]))
        self.assertGreater(rows[0][5], rows[1][5])
        self.assertGreater(rows[1][5], rows[2][5])


if __name__ == "__main__":
    unittest.main()

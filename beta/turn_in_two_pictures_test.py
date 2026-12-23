#!/usr/bin/env python3
"""A turn is drawn in two pictures, and the globe turns in both.

Every turn the exhibition plays is still shown in one complete picture before
the next is asked for (docs/SPECTATOR_DEPLOY.md): the second. What is checked
here is the page's own frame loop, driven a refresh at a time: which turns are
taken in two, that none is acknowledged before its panels are drawn, that a
world let go of in between is not completed, and that the globe is owed a
picture in each refresh that has room for one.
"""
import json
from pathlib import Path
import re
import shutil
import subprocess
import unittest

APP = (Path(__file__).resolve().parents[1] / "web" / "assets" / "app.js").read_text(encoding="utf-8")


def cut(begin, end):
    start = APP.index(begin)
    return APP[start:APP.index(end, start)]


def function(name):
    return cut(f"function {name}(", "\n}\n") + "\n}\n"


LOOP = cut("let answerOwed = false", "// Take over a replacement server process")
RENDER = function("render")

STAGE = r"""
const assert = require('node:assert/strict');
let clock = 1000, next = null, said = [], asked = 0, broken = '';
const performance = {now: () => clock}, on = {}, window = {};
const addEventListener = (kind, act) => { on[kind] = act; }, requestAnimationFrame = frame => { next = frame; };
let state = {seed: 1, turn: 0}, specPending = null, specRestUntil = 0, lastSpecFrameAt = 0, lastSeed2 = 1, tileStore = {}, sel = null, selCity = null;
let turnGivesWayUntil = 0, lastIdleDraw = 0, lastMiniDraw = 0, dragOwesPaint = false, renderOwesMapPaint = false, drawCost = 2;
const HAND_TURN_WAIT = 2, HAND_TURN_WAIT_MS = 400, HAND_ON_CAMERA_MS = 150, SPEC = true;
const handOnCamera = () => false, samePausedSnapshot = () => false, heldFinishedWorld = () => 0, adoptTiles = () => {};
let MAP = 20, PANELS = 20, turn = 0;
const paint = (what, ms) => { if (broken === what) throw new Error(what); said.push(what); clock += ms; };
const draw = () => paint('map', MAP), drawMini = () => {}, drawPlayerHud = () => paint('panels', PANELS), drawSide = () => {}, drawSoloHud = () => {};
const drawUbar = () => {}, drawQuickDeals = () => {}, drawCaptureChoice = () => {}, refreshTileTip = () => {};
const gameFinished = st => !!st.over, finishTurnPicture = st => said.push('turn ' + st.turn + ' complete');
const specFetch = () => { asked++; said.push('ask'); specPending = {seed: 1, turn: ++turn, ...give}; };
let give = {};
// The end of the page's own `render`, for a turn of a world already on screen.
const render = st => {
  panelsOwed = null;
  const newWorld = st.seed !== state.seed, viewChanged = !!st.viewChanged; state = st;
"""
STAGE += cut("  if (mapFirst && SPEC", "\n") + r"""
  drawPlayerHud(); draw(); finishTurnPicture(st);
};
""" + function("paintTurnMapFirst") + function("paintTurnPanels")
# A refresh: the loop's own frame, then the globe's, as `animTick` reads its clock.
STAGE_END = r"""
let globes = 0;
const refresh = (ms = 16.7) => {
  const now = clock; said = []; next(now);
  if (now - lastIdleDraw > 15) { globes++; lastIdleDraw = now; clock += drawCost; }
  clock = Math.max(clock, now + ms); return said.join(', ');
};
"""


@unittest.skipUnless(shutil.which("node"), "needs node to run the viewer")
class TurnInTwoPictures(unittest.TestCase):
    def run_page(self, script):
        run = subprocess.run(["node", "-"], input=STAGE + LOOP + STAGE_END + script, text=True, capture_output=True, timeout=30)
        self.assertEqual(run.returncode, 0, run.stderr[-2500:])
        return run.stdout

    def test_the_map_then_the_panels_and_only_then_the_next_turn(self):
        self.run_page(r"""
// The loop's own first run, as the page loads, asked for the first turn.
assert.equal(refresh(), 'panels, map, turn 1 complete, ask', 'nothing is known of what a turn costs yet');
for (let i = 2; i < 40; i++) {
  globes = 0;
  assert.equal(refresh(), 'map');
  assert.equal(globes, 0, 'the turn painted the globe in this one');
  assert.equal(refresh(), `panels, turn ${i} complete, ask`);
  assert.equal(globes, 1, 'and it moves in the other');
}
""")

    def test_a_turn_in_one_picture_leaves_the_next_refresh_to_the_globe(self):
        self.run_page(r"""
MAP = 4; PANELS = 4;
for (let i = 1; i < 40; i++) {
  globes = 0;
  assert.equal(refresh(), `panels, map, turn ${i} complete, ask`, 'a light turn');
  specPending = null; const fetch = asked; assert.equal(refresh(), 'ask'); assert.equal(asked, fetch + 1);
  turn = i; specPending = {seed: 1, turn: ++turn};
  assert.equal(globes, 1, 'the refresh after a turn is not too soon');
}
""")

    def test_what_is_never_split(self):
        self.run_page(r"""
const whole = why => { refresh(); refresh(); refresh(); const did = refresh(); assert.match(did, /panels, map/, why); };
const settle = () => { while (panelsOwed) refresh(); };
refresh(); refresh(); refresh();
drawCost = 30; settle(); whole('a globe that costs as much as a third of the turn'); drawCost = 2;
window.CIVVIS_PAGE_MODE = 'fronts'; settle(); whole('another page draws on what render leaves'); window.CIVVIS_PAGE_MODE = 'watch';
give = {over: true}; settle(); whole('a finished world'); give = {viewChanged: true}; settle(); whole('another view'); give = {};
settle(); refresh(); refresh(); settle();
assert.match(refresh(), /^map$/, 'and a watched world is again');
""")

    def test_a_world_let_go_of_in_between_is_not_completed(self):
        self.run_page(r"""
refresh(); assert.equal(refresh(), 'map');
state = null;
assert.equal(refresh(), 'ask', 'nothing is painted, nothing is claimed, and the page goes on');
state = {seed: 1, turn: 3}; assert.equal(refresh(), 'map'); render({seed: 1, turn: 99});
assert.equal(panelsOwed, null, 'a whole picture since then has the panels');
""")

    def test_panels_that_fail_ask_for_the_world_again_and_whole(self):
        self.run_page(r"""
refresh(); assert.equal(refresh(), 'map');
broken = 'panels'; assert.equal(refresh(), 'ask'); assert.equal(tileStore, null);
broken = ''; assert.match(refresh(), /map/);
""")

    def test_a_press_between_the_two_is_shown_first_and_once(self):
        self.run_page(r"""
refresh(); assert.equal(refresh(), 'map');
on.click(); assert.equal(refresh(), '', 'the picture after a press is its own');
on.click(); assert.equal(refresh(), 'panels, turn 2 complete, ask', 'and the turn is complete in the next, whatever is pressed');
""")

    def test_what_turns_take_from_a_hand_counts_both_pictures(self):
        self.run_page(r"""
refresh(); refresh(); refresh();
assert.equal(turnCost, 40); assert.ok(turnGivesWayUntil >= clock - 16.7 - 2 + 80 - 1);
""")


class TheRestOfThePage(unittest.TestCase):
    def test_render_leaves_for_the_second_picture_only_after_everything_it_decides(self):
        split = RENDER.index("  if (mapFirst && SPEC && !newWorld && !viewChanged && !gameFinished(st)) { paintTurnMapFirst(st); return; }\n")
        self.assertLess(RENDER.index("  state = st;\n"), split)
        self.assertLess(RENDER.index("if (hasWinner) {"), split)
        self.assertLess(split, RENDER.index("  drawSide(newWorld); drawPlayerHud();\n"))
        # Whatever else draws the world in between has drawn the panels too: none are owed after it.
        self.assertLess(RENDER.index("panelsOwed = null;"), RENDER.index("if (!acceptingSupervisedSuccessor"))

    def test_both_ways_paint_the_same_things(self):
        """What the one picture draws, the two draw between them, in the same order but for the map."""
        calls = lambda text: re.findall(r"\b(draw\w*|refreshTileTip|finishTurnPicture)\(", text)
        one = calls(RENDER[RENDER.index("paintTurnMapFirst(st); return; }"):])
        two = calls(function("paintTurnMapFirst")) + calls(function("paintTurnPanels"))
        self.assertEqual(sorted(one), sorted(two))
        self.assertEqual([call for call in one if call not in ("draw", "drawMini")], two[2:])

    def test_a_turn_is_claimed_as_painted_in_one_place(self):
        self.assertEqual(APP.count("paintedFrame = {seed:st.seed, turn:st.turn,"), 1)
        self.assertIn("paintedFrame = {seed:st.seed, turn:st.turn,", function("finishTurnPicture"))

    @unittest.skipUnless(shutil.which("node"), "needs node to run the viewer")
    def test_the_first_picture_timed_takes_the_guess_s_place(self):
        script = "let drawCost = 8, drawCosts = 0;" + cut("function noteDrawCost(", "\n") + \
            "const out = []; for (const ms of [1, 1, 3, ...Array(40).fill(2)]) { noteDrawCost(ms); out.push(drawCost); } console.log(JSON.stringify(out));"
        out = json.loads(subprocess.run(["node", "-"], input=script, text=True, capture_output=True, check=True).stdout)
        self.assertEqual(out[:2], [1, 1])
        self.assertAlmostEqual(out[2], 5 / 3)
        self.assertAlmostEqual(out[-1], 2, 2)


if __name__ == "__main__":
    unittest.main(verbosity=2)

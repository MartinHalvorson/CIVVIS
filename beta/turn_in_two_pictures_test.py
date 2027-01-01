#!/usr/bin/env python3
"""A turn is drawn in two pictures, a heavy one in three, and the globe turns in each.

Every turn the exhibition plays is still shown in one complete picture before
the next is asked for (docs/SPECTATOR_DEPLOY.md): the last. What is checked
here is the page's own frame loop, driven a refresh at a time: which turns are
taken in two or three, that none is acknowledged before its panels are drawn, that a
world let go of in between is not completed, and that the globe is owed a
picture in each refresh that has room for one.
"""
import json
from pathlib import Path
import re
import shutil
import subprocess
import unittest

ASSETS = Path(__file__).resolve().parents[1] / "web" / "assets"
APP = (ASSETS / "app.js").read_text(encoding="utf-8")
DEBUGGER = (ASSETS / "app_debugger.js").read_text(encoding="utf-8")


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
let worldTurnsAlone = false, touching = false;
const handOnCamera = () => touching, samePausedSnapshot = () => false, heldFinishedWorld = () => 0, adoptTiles = () => {};
let MAP = 11, SIDES = 0, PANELS = 10, turn = 0;
const paint = (what, ms) => { if (broken === what) throw new Error(what); said.push(what); clock += ms; };
const draw = () => paint('map', MAP), drawMini = () => { minis++; }, drawSoloHud = () => { solos++; }, drawSide = () => paint('side', SIDES);
const drawPlayerHud = () => { if (!trackerIsDrawn) drawVictoryTracker(); paint('panels', PANELS); }, drawVictoryTracker = () => { trackers++; };
let minis = 0, solos = 0, trackers = 0, kept = [], away = false;
const mapFocusIsKept = () => true, mapFocusBounds = () => 'bounds', mapFocusWorldIn = bounds => 'ground in ' + bounds, reframeIfMapFocusBoundsChanged = (...was) => kept.push(was.join());
const phonePanelsAway = () => away;
const drawUbar = () => {}, drawQuickDeals = () => {}, drawCaptureChoice = () => {}, refreshTileTip = () => {};
const gameFinished = st => !!st.over;
let finishTurnPicture = st => said.push('turn ' + st.turn + ' complete');
const specFetch = () => { asked++; said.push('ask'); specPending = {seed: 1, turn: ++turn, ...give}; };
let give = {};
// The end of the page's own `render`, for a turn of a world already on screen.
const render = st => {
  panelsOwed = null;
  const newWorld = st.seed !== state.seed, viewChanged = !!st.viewChanged; state = st;
"""
STAGE += cut("  if (mapFirst && SPEC", "\n") + r"""
  drawSoloHud(); drawSide(); drawPlayerHud(); draw(); drawMini(); finishTurnPicture(st);
};
""" + function("paintTurnMapFirst") + function("paintTurnSides") + function("paintTurnPanels")
# A refresh: the loop's own frame, then the globe's, as `animTick` reads its clock.
STAGE_END = r"""
let globes = 0;
const settled = () => { while (panelsOwed) refresh(); };
const refresh = (ms = 16.7) => {
  const now = clock; said = []; next(now);
  if (now - lastIdleDraw > 15) { globes++; lastIdleDraw = now; clock += drawCost; }
  clock = Math.max(clock, now + ms); return said.join(', ').replace('side, panels', 'panels');
};
"""


@unittest.skipUnless(shutil.which("node"), "needs node to run the viewer")
class TurnInTwoPictures(unittest.TestCase):
    def run_page(self, script):
        run = subprocess.run(["node", "-"], input=STAGE + LOOP + STAGE_END + script, text=True, capture_output=True, timeout=30)
        self.assertEqual(run.returncode, 0, run.stderr[-2500:])
        return run.stdout

    def test_pause_and_speed_leave_the_current_picture_to_finish(self):
        self.run_page("async " + function("setPace") + r"""
window.__civvisBeta = {};
let pauseSent = 0, pauseSettled = 0;
const pauseAtRead = new WeakMap(), posts = [];
const fetchJSON = async (url, opts) => {
  const body = JSON.parse(opts.body);
  posts.push([url, body]);
  return body.state === false ? null : {seed:1, turn:3, paused:true};
};
(async () => {
  give = {trail:{}, pace:0};
  refresh(80);
  assert.equal(refresh(), 'map');
  const current = state;
  for (const opts of [{paused:true}, {paused:false}, {ms:500}]) {
    await setPace(opts);
    assert.deepEqual(posts.at(-1), ['/pace', {...opts, state:false}]);
    assert.equal(state, current);
    assert.equal(panelsOwed, current);
  }
  assert.equal(pauseSettled, 2);
  assert.equal(refresh(), 'panels, turn 2 complete, ask');
  assert.equal(asked, 3);
  // A result can be resting and a socket page can be waiting on
  // another computer. Both still take the reply as their next state.
  state.over = true;
  await setPace({paused:true});
  assert.deepEqual(posts.at(-1), ['/pace', {paused:true}]);
  assert.equal(state.turn, 3);
  assert.equal(pauseAtRead.get(state), 3);
  state.trail = {};
  delete window.__civvisBeta;
  await setPace({paused:false});
  assert.deepEqual(posts.at(-1), ['/pace', {paused:false}]);
  assert.equal(pauseAtRead.get(state), 4);
})().catch(error => { console.error(error); process.exitCode=1; });
""")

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
window.CIVVIS_PAGE_MODE = 'strange'; settle(); whole('another page draws on what render leaves'); window.CIVVIS_PAGE_MODE = 'watch';
give = {over: true}; settle(); whole('a finished world'); give = {viewChanged: true}; settle(); whole('another view'); give = {};
settle(); refresh(); refresh(); settle();
assert.match(refresh(), /^map$/, 'and a watched world is again');
""")

    def test_three_fronts_adds_its_panel_to_the_complete_picture(self):
        """Its news is what changed since the last frame, so each turn is read once, and before the next is asked for."""
        start = DEBUGGER.index("  const finishPicture = finishTurnPicture;\n")
        panel = DEBUGGER[start:DEBUGGER.index("\n  };\n", start) + len("\n  };\n")]
        self.run_page("window.CIVVIS_PAGE_MODE = 'fronts';\n"
                      "const frontsRead = () => said.push('news'), frontsDraw = () => paint('fronts', 3);\n" + panel + r"""
MAP = PANELS = 8;
assert.equal(refresh(), 'panels, map, turn 1 complete, news, fronts, ask', 'a whole picture has it');
for (let i = 2; i < 20; i++) {
  assert.equal(refresh(), 'map');
  assert.equal(refresh(), `panels, turn ${i} complete, news, fronts, ask`);
}
MAP = 20; SIDES = 12; PANELS = 14; do refresh(); while (turnCost < 40 || panelsOwed);
assert.equal(refresh(), 'map'); assert.equal(refresh(), 'side');
assert.match(refresh(), /^panels, turn \d+ complete, news, fronts, ask$/, 'and the last of three');
console.error = () => said.push('told'); broken = 'fronts';
assert.equal(refresh(), 'map'); assert.equal(refresh(), 'side');
assert.match(refresh(), /^panels, turn \d+ complete, news, told, ask$/, 'a panel that fails does not hold the turn');
""")

    def test_a_world_let_go_of_in_between_is_not_completed(self):
        self.run_page(r"""
refresh(); assert.equal(refresh(), 'map');
state = null;
assert.equal(refresh(), 'ask', 'nothing is painted, nothing is claimed, and the page goes on');
state = {seed: 1, turn: 3}; assert.equal(refresh(), 'map'); render({seed: 1, turn: 99});
assert.equal(panelsOwed, null, 'a whole picture since then has the panels');
""")

    def test_a_busy_browser_keeps_the_next_turn_until_there_is_room_for_it(self):
        self.run_page(r"""
window.__civvisBeta = {};
give = {trail: {}, pace: 0};
MAP = 20; SIDES = 12; PANELS = 14;
refresh(); // a 46ms turn
const pending = specPending, reads = asked;
assert.equal(refresh(), '');
assert.equal(specPending, pending);
assert.equal(asked, reads);
while (clock < 1115) assert.equal(refresh(), '');
assert.equal(refresh(), 'map');
assert.equal(refresh(), 'side');
assert.equal(refresh(), 'panels, turn 2 complete, ask');
assert.equal(asked, reads + 1);
assert.equal(refresh(), '', 'all three pictures count towards the next wait');
specPending.paused = true;
assert.equal(refresh(), 'map', 'the pause is shown right away');
""")

    def test_lightning_spends_the_rest_of_a_refresh_without_skipping_a_turn(self):
        self.run_page(r"""
window.__civvisBeta = {};
give = {trail: {}, pace: 0};
Object.assign(specPending, give);
MAP = PANELS = 4;
const painted = [];
for (let i = 0; i < 60; i++) {
  const line = refresh();
  if (line) painted.push(line);
}
// 8 ms at 40% is 20 ms per turn. Rounding each wait up to two
// refreshes would have shown only 30 of them.
assert.equal(painted.length, 50);
painted.forEach((line, i) => assert.equal(line, `panels, map, turn ${i + 1} complete, ask`));
assert.equal(asked, painted.length + 1);
""")

    def test_a_slow_globe_moves_with_the_turn_and_gives_the_panels_the_next_picture(self):
        self.run_page(cut("const WATCH_ANIMATION_SHARE =", "\n") + r"""
window.__civvisBeta = {};
worldTurnsAlone = true;
const angles = [], costs = [], spinRunning = () => true;
const advanceUserCameraMotion = now => angles.push(now);
const noteDrawCost = ms => costs.push(ms);
give = {trail: {}, pace: 0};
Object.assign(specPending, give);
drawCost = MAP = 28; PANELS = 18;
turnCost = MAP + PANELS;
const start = clock, reads = asked;
assert.equal(refresh(), 'map');
assert.equal(asked, reads);
assert.equal(minis, 1);
assert.equal(refresh(), 'panels, turn 1 complete, ask');
assert.equal(globes, 0, 'the panels do not force a second map');
assert.equal(asked, reads + 1);
assert.deepEqual(costs, [28], 'the map cost is measured even without a second draw');
assert.equal(refresh(), '', 'the two pictures together still have a budget');
clock = start + 72; // 46 ms at 65%, earlier than 46 ms at 40%
assert.equal(refresh(), 'map');
assert.deepEqual(angles, [start, start + 72]);
assert.equal(refresh(), 'panels, turn 2 complete, ask');
assert.equal(asked, reads + 2);
""")

    def test_a_light_map_already_moved_with_the_camera(self):
        picture = cut("const WATCH_ANIMATION_SHARE =", "\n") + r"""
window.__civvisBeta = {};
worldTurnsAlone = true;
const spinRunning = () => true, angles = [], advanceUserCameraMotion = now => angles.push(now);
give = {trail: {}, pace: 0};
Object.assign(specPending, give);
drawCost = MAP = 4; PANELS = 16; turnCost = MAP + PANELS;
const start = clock, reads = asked;
assert.equal(refresh(), 'map');
assert.equal(asked, reads);
assert.equal(refresh(), 'panels, turn 1 complete, ask');
assert.equal(asked, reads + 1);
assert.equal(turnCost, 20);
assert.equal(refresh(0), '', 'the panels still cost their full 16 ms');
clock = start + 41;
"""
        self.run_page("const animationRefreshMs = 1000 / 60;\n" + picture + r"""
assert.equal(refresh(), 'map', 'at 40 percent, 16 ms of panels earn a turn after 40 ms');
assert.deepEqual(angles, [start, start + 41]);
assert.equal(asked, reads + 1);
""")
        self.run_page("const animationRefreshMs = 1000 / 120;\n" + picture + r"""
assert.equal(refresh(0), '', '4 ms is more than a quarter of a refresh at 120 Hz');
clock = start + 51;
assert.equal(refresh(), 'map', 'the full 20 ms earned a turn after 50 ms');
assert.deepEqual(angles, [start, start + 51]);
assert.equal(asked, reads + 1);
""")

    def test_a_hand_or_a_stopped_globe_keeps_the_animation_time(self):
        self.run_page(r"""
window.__civvisBeta = {};
worldTurnsAlone = true;
let spinning = true;
const spinRunning = () => spinning;
const advanceUserCameraMotion = () => assert.fail('the hand owns the camera');
give = {trail: {}, pace: 0};
Object.assign(specPending, give);
MAP = drawCost = 24; PANELS = 16; turnCost = 40;
touching = true;
const start = clock;
assert.equal(refresh(), 'panels, map, turn 1 complete, ask');
clock = start + 70;
assert.equal(refresh(), '');
touching = spinning = false;
assert.equal(refresh(), '');
assert.equal(refresh(), 'panels, map, turn 2 complete, ask');
""")

    def test_a_turn_uses_this_refreshes_angle_and_the_globe_steps_only_once(self):
        self.run_page(function("advanceUserCameraMotion") + r"""
const steps = [], spinRunning = () => true, worldSpinStep = dt => dt;
const advanceWorldSpin = dt => { steps.push(dt); return true; };
const cameraZoom = null, cameraFlight = null, dragState = null;
const stoppedCameraInertia = () => ({vx:0, vy:0, vrot:0, vtilt:0});
let cameraInertia = stoppedCameraInertia(), cameraMotionLast = 980;
const settleCameraBounce = () => false;
window.__civvisBeta = {};
worldTurnsAlone = true;
give = {trail: {}, pace: 0};
Object.assign(specPending, give);
MAP = PANELS = 4;
const now = clock;
assert.match(refresh(), /turn 1 complete/);
assert.deepEqual(steps, [20], 'the paint has the new angle');
assert.ok(advanceUserCameraMotion(now), 'animation still sees motion');
assert.deepEqual(steps, [20], 'no second step in this refresh');
advanceUserCameraMotion(now + 17);
assert.deepEqual(steps, [20, 17], 'the next refresh still moves');
""")

    def test_a_stall_cannot_build_up_a_run_of_overdue_turns(self):
        self.run_page(r"""
window.__civvisBeta = {};
give = {trail: {}, pace: 0};
Object.assign(specPending, give);
MAP = PANELS = 5;
refresh();
clock += 5000;
const count = asked;
for (let i = 0; i < 30; i++) refresh();
assert.ok(asked - count <= 21, 'a single spare refresh at most');
assert.ok(asked - count >= 20, 'still using the budget');
specPending.pace = 100;
assert.match(refresh(), /complete/, 'a speed ceiling is timed by the engine');
""")

    def test_panels_that_fail_ask_for_the_world_again_and_whole(self):
        self.run_page(r"""
refresh(); assert.equal(refresh(), 'map');
broken = 'panels'; assert.equal(refresh(), 'side, ask'); assert.equal(tileStore, null);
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
assert.equal(turnCost, 21); assert.ok(turnGivesWayUntil >= clock - 16.7 - 2 + 42 - 1);
""")

    def test_a_heavy_turn_takes_three_and_each_thing_is_drawn_once(self):
        self.run_page(r"""
MAP = 20; SIDES = 12; PANELS = 14; refresh();
for (let i = 2; i < 40; i++) {
  globes = minis = solos = trackers = 0; kept = [];
  assert.equal(refresh(), 'map');
  assert.deepEqual([globes, minis, turnCost], [0, 0, 20], 'the map alone');
  assert.equal(refresh(), 'side', 'nothing is acknowledged, and nothing asked for');
  assert.deepEqual([globes, minis, solos, trackers], [1, 1, 1, 1]);
  assert.deepEqual(kept, ['bounds,ground in bounds'], 'the ground stays put where the tracker changes its size');
  assert.equal(refresh(), `panels, turn ${i} complete, ask`);
  assert.deepEqual([globes, minis, solos, trackers, Math.round(turnCost)], [2, 1, 1, 1, 46]);
  assert.equal(trackerIsDrawn, false, 'whoever draws the standings next draws the tracker with them');
}
MAP = 6; SIDES = 0; PANELS = 6; settled(); refresh(); settled(); refresh(); settled();
for (let i = 0; i < 4; i++) {
  minis = solos = trackers = 0; assert.equal(refresh(), 'map'); assert.equal(minis, 1);
  assert.match(refresh(), /^panels, turn/); assert.deepEqual([minis, solos, trackers], [1, 1, 1], 'two pictures again, and nothing left out');
}
""")

    def test_three_pictures_let_go_of_broken_and_pressed_upon(self):
        self.run_page(r"""
MAP = 20; SIDES = 12; PANELS = 14;
// To the first picture of a turn that takes three: the cost of the turn before says so.
const begun = () => { settled(); do refresh(); while (!panelsOwed); settled(); assert.equal(refresh(), 'map'); };
begun(); state = null; assert.equal(refresh(), 'ask', 'no world, no sides'); state = {seed: 1, turn: 3};
begun(); assert.equal(refresh(), 'side'); state = null; assert.equal(refresh(), 'ask', 'nor its standings'); state = {seed: 1, turn: 3};
begun(); broken = 'side'; assert.equal(refresh(), 'ask'); assert.equal(tileStore, null); assert.equal(panelsOwed, null); broken = '';
begun(); assert.equal(refresh(), 'side');
on.click(); assert.equal(refresh(), '', 'the picture after a press is its own');
on.click(); assert.match(refresh(), /^panels, turn \d+ complete, ask$/);
begun(); assert.equal(refresh(), 'side'); render({seed: 1, turn: 99}); assert.equal(panelsOwed, null);
begun(); trackers = 0; render({seed: 1, turn: 100}); assert.equal(trackers, 1, 'a whole picture has its own tracker');
window.CIVVIS_PHONE_STAGE = away = true;
begun(); trackers = 0; assert.equal(refresh(), 'side'); assert.equal(trackers, 0, 'put away on a phone');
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
        # Of three, the second draws what the other two leave out, and the tracker ahead of the standings.
        self.assertIn("  if (!sidesOwed) drawMini();\n", function("paintTurnMapFirst"))
        self.assertIn("  if (!sidesDrawn) { drawSoloHud(); drawSide(false); }\n", function("paintTurnPanels"))
        self.assertIn("  if (!trackerIsDrawn) drawVictoryTracker();\n", function("drawPlayerHud"))
        self.assertEqual(calls(function("paintTurnSides")), ["drawMini", "drawSoloHud", "drawSide", "drawVictoryTracker"])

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

    @unittest.skipUnless(shutil.which("node"), "needs node to run the viewer")
    def test_one_costly_picture_does_not_put_turns_back_into_one_lump(self):
        script = "let drawCost = 8, drawCosts = 0;" + cut("function noteDrawCost(", "\n") + \
            "const play = (times, ...ms) => { let most = 0; for (let i = 0; i < times; i++) for (const one of ms) { noteDrawCost(one); most = Math.max(most, drawCost); } return most; };" \
            "console.log(JSON.stringify([play(20, 4), play(1, 50, 4), play(20, 17, 4, 4), play(20, 40)]));"
        steady, once, one_in_three, slow = json.loads(subprocess.run(["node", "-"], input=script, text=True, capture_output=True, check=True).stdout)
        self.assertEqual(steady, 4)
        self.assertLess(once, 5, "ground painted anew once, in 50 ms, is not what a picture costs")
        self.assertLess(one_in_three, 9, "nor are the marks, one picture in three")
        self.assertGreater(slow, 35, "a page whose every picture is slow is found out")


if __name__ == "__main__":
    unittest.main(verbosity=2)

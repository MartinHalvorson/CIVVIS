#!/usr/bin/env python3
"""A unit sets off when it is told to, and the engine still decides where it gets to.

The page knows the tiles of this turn's walk from the line it drew while the
order was aimed, so the walk begins with the order and the engine's answer
finds the unit on its way (docs/VIEWER_SMOOTHNESS.md, "A unit sets off when it
is told to"). Held here:

  * the answer that gives the same walk does not begin it again;
  * an answer with another end has the unit go on from where it is;
  * a refusal, or no answer, puts the unit back where it stands;
  * the walk waits at its end for an answer that is late;
  * a unit whose route the page does not know waits for the answer.

The functions are cut out of `web/assets/app.js` and `web/assets/app_camera.js`
as they ship and run in node on a stand-in for the map.
"""

from __future__ import annotations

import pathlib
import shutil
import subprocess
import unittest

ASSETS = pathlib.Path(__file__).resolve().parent.parent / "web" / "assets"


def source(script: str) -> str:
    return (ASSETS / script).read_text(encoding="utf-8").replace("\r\n", "\n")


def function(script: str, name: str) -> str:
    text = source(script)
    starts = [text.find(f"\n{kind}function {name}(") for kind in ("", "async ")]
    start = max(starts) + 1
    assert start > 0, f"{script} has no function {name}"
    return text[start:text.index("\n}\n", start) + 2]


def line(script: str, begins: str) -> str:
    text = source(script)
    start = text.index("\n" + begins) + 1
    return text[start:text.index("\n", start)]


PAGE = "\n".join(
    [line("app.js", "const walkIsOver = ")]
    + [function("app.js", name) for name in (
        "unitMoveDuration", "retireUnitMoves", "hexDistUI", "ledgerRouteBetween", "animateDiff",
        "send", "orderTravel",
    )]
    + [function("app_camera.js", name) for name in (
        "sampleUnitMove", "interruptedWalkOrigin", "walkAlong", "setOffAtOnce", "routeThisTurn",
        "turnBackEarly",
    )]
)

HARNESS = """
const assert = require("node:assert/strict");
let clock = 1000; const performance = {now: () => clock};
const key = pos => pos[0] + "," + pos[1], easeIO = e => e;
const unitMapPoint = pos => ({x: pos[0] * 10, y: pos[1] * 10, lift: 0}), movingResourceClearance = () => 1;
const anim = {moves: new Map(), slotMoves: new Map(), floats: [], sparks: [], deaths: [], claims: [], strike: null};
const cam = {x: 0, y: 0}, UNIT_STACK_SINGLE_SLOT = 0;
const unitHasHealth = () => false, queueSkyLaunches = () => {}, detonate = () => {};
const territoryChanges = () => [], claimPulse = () => {};
const strategicUnitStackSlots = units => new Map(units.map(unit => [unit.id, 0]));
const window = {}, unitOrders = new Map(), TMAP = new Map(), playSound = () => {}, sayAtPress = () => {};
const drawTurnLoop = () => {}, drawUbar = () => {}, cannotGoWords = () => "";
let SPEC = false, turnAdvancePending = false, pendingStrike = null, unitOrdered = null, mapLens = null;
let gpuNeedsSettledPaint = false, routePreview = null, state, answers = [], asked = [], stood = [];
const world = (...at) => ({units: at.map(([id, ...pos]) => ({id, owner: 0, pos})), cities: [], map: {}});
function render(next) { animateDiff(state, next); state = next; }
async function orderAnswer(url, body) {
  asked.push(body);
  stood.push(anim.moves.get(1) && {...anim.moves.get(1)});
  clock += 60;
  const answer = answers.shift();
  if (answer instanceof Error) throw answer;
  return answer;
}
async function walkTravellers(ids) { const answer = await orderAnswer("/travel", ids); render(answer); return answer; }
const aim = (...path) => { routePreview = {unit: 1, from: key(state.units[0].pos), path}; };
const at = () => { const walk = anim.moves.get(1); return walk ? +sampleUnitMove(walk, clock).x.toFixed(6) : state.units[0].pos[0] * 10; };
const go = to => send({type: "move_to", unit: 1, to});
""" + PAGE


@unittest.skipUnless(shutil.which("node"), "needs node to run the viewer's functions")
class EarlyWalk(unittest.TestCase):
    def check(self, body: str) -> None:
        ran = subprocess.run(
            ["node", "-"], text=True, encoding="utf-8", capture_output=True,
            input=HARNESS + "(async () => {" + body
            + "})().catch(error => { console.error(error); process.exit(1); });")
        self.assertEqual(ran.returncode, 0, ran.stderr[-3000:])

    def test_the_answer_finds_the_unit_on_its_way(self):
        self.check("""
state = world([1, 0, 0]); aim([1, 0, 0], [2, 0, 0]);
answers = [{...world([1, 2, 0]), movement_paths: {1: [[0, 0], [1, 0], [2, 0]]}}];
await go([2, 0]);
assert.equal(stood[0].early, true, "it set off before the engine answered");
const walk = anim.moves.get(1);
assert.equal(walk.t0, 1000, "and the answer did not begin the walk again");
assert.equal(walk.early, false);
assert.equal(walk.dur, unitMoveDuration(1, 2));
assert.ok(at() > 0 && at() < 20);
clock = 1000 + walk.dur; retireUnitMoves(clock);
assert.equal(anim.moves.size, 0); assert.equal(at(), 20);
""")

    def test_an_answer_that_is_late_finds_it_waiting_at_the_end(self):
        self.check("""
state = world([1, 0, 0]); aim([1, 0, 0]);
setOffAtOnce(1, [1, 0]);
clock += 5000; retireUnitMoves(clock);
assert.equal(at(), 10, "not back at the tile it left");
render(world([1, 1, 0])); retireUnitMoves(clock);
assert.equal(anim.moves.size, 0); assert.equal(at(), 10);
""")

    def test_it_goes_where_the_engine_says(self):
        self.check("""
state = world([1, 0, 0]); aim([1, 0, 0], [2, 0, 0], [3, 0, 0]);
answers = [{...world([1, 1, 0]), movement_paths: {1: [[0, 0], [1, 0]]}}];
await go([3, 0]);
const walk = anim.moves.get(1), was = at();
assert.equal(walk.t0, clock, "another walk, from where it had got to");
assert.ok(was > 0 && was < 30);
clock += walk.dur;
assert.equal(at(), 10);
""")

    def test_a_refusal_or_no_answer_puts_it_back(self):
        self.check("""
for (const answer of [world([1, 0, 0]), new Error("no answer")]) {
  state = world([1, 0, 0]); aim([1, 0, 0]); answers = [answer]; gpuNeedsSettledPaint = false;
  await go([1, 0]).catch(() => {});
  assert.equal(stood.pop().early, true);
  assert.equal(anim.moves.size, 0);
  assert.equal(gpuNeedsSettledPaint, true, "and the map is drawn once more");
}
""")

    def test_the_answer_to_another_order_leaves_it_walking(self):
        self.check("""
state = world([1, 0, 0], [2, 5, 5]); aim([1, 0, 0]);
setOffAtOnce(1, [1, 0]);
render({...world([1, 0, 0], [2, 6, 5]), movement_paths: {2: [[5, 5], [6, 5]]}});
assert.equal(anim.moves.get(1).early, true);
assert.equal(anim.moves.get(2).early, false);
""")

    def test_only_a_route_the_engine_gave_for_this_very_walk_is_walked(self):
        self.check("""
state = world([1, 0, 0]);
const early = to => { anim.moves.clear(); setOffAtOnce(1, to); return anim.moves.get(1)?.positions ?? null; };
assert.equal(early([1, 0]), null, "no line was drawn");
aim([1, 0, 0], [2, 0, 0]);
assert.equal(early([1, 0]), null, "the line led elsewhere");
routePreview.from = "4,4"; assert.equal(early([2, 0]), null, "the line began elsewhere");
routePreview.from = "0,0"; routePreview.unit = 9; assert.equal(early([2, 0]), null, "it was another unit's");
routePreview.unit = 1; assert.deepEqual(early([2, 0]), [[0, 0], [1, 0], [2, 0]]);
mapLens = "empire"; assert.equal(early([2, 0]), null, "the lens shows no units"); mapLens = null;
state.map.zones = []; assert.equal(early([2, 0]), null, "a gate is no walk"); delete state.map.zones;
aim([1, 0, 1]); assert.equal(early([1, 0]), null, "it gets nowhere this turn");
""")

    def test_a_longer_journey_sets_off_as_far_as_it_gets_this_turn(self):
        self.check("""
state = world([1, 0, 0]); aim([1, 0, 0], [2, 0, 0], [3, 0, 1], [4, 0, 1]);
answers = [{...world([1, 2, 0]), movement_paths: {1: [[0, 0], [1, 0], [2, 0]]}}];
await orderTravel(1, [4, 0]);
assert.deepEqual(stood[0].positions, [[0, 0], [1, 0], [2, 0]]);
assert.equal(anim.moves.get(1).t0, 1000);
""")

    def test_both_places_that_let_finished_walks_go_leave_an_early_one(self):
        for script in ("app.js", "app_setup.js"):
            self.assertNotIn("of anim.moves) if (now - move.t0", source(script))
            self.assertIn("of anim.moves) if (walkIsOver(move, now)) anim.moves.delete(id);", source(script))


if __name__ == "__main__":
    unittest.main()

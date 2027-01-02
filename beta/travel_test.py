"""Units under standing orders walk in one request, and the turn that opens is drawn once for them all.

The page's own functions run in Node against a stand-in for the engine's `/travel` (`travel`,
src/routes.rs, whose own tests hold it to the walk the page used to ask for a step at a time)."""
import json
import shutil
import subprocess
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
APP = (ROOT / "web/assets/app.js").read_text(encoding="utf-8")


def between(text, start, end):
    at = text.index(start)
    return text[at:text.index(end, at)]


PAGE = "\n".join([
    """
let state = null, SPEC = false, sel = null; const window = {civvisSeatHandsOff: false}, unitOrders = new Map(), did = [], asked = [];
const key = pos => pos.join(), whexDist = (a, b) => Math.abs(a[0] - b[0]) + Math.abs(a[1] - b[1]);
const besideKeys = pos => [1, -1].map(d => key([pos[0] + d, 0])), TMAP = {has: at => state.map.tiles.some(t => key(t.pos) === at)};
const setOffAtOnce = () => {}, turnBackEarly = () => {}; // early_walk_test.py
const drawUbar = () => did.push("bar"), drawTurnLoop = () => did.push("loop"), advanceToNextActionUnit = () => did.push("next unit");
// The turn's picture counts the units that still wait, so what it finds under orders is part of it.
const render = st => { state = st; did.push(`picture:${[...unitOrders].map(([id, held]) => id + held.order[0]).join(",")}`); };
// A unit walks east or west a tile per movement point; `blocked` ones are refused, `walled` ones have no route.
const engine = {blocked: new Set(), walled: new Set(), lost: new Set(), down: false, during: null, sees: 0};
const orderAnswer = async (url, order) => {
  asked.push({url, ...JSON.parse(JSON.stringify(order))}); did.push("asked");
  if (engine.down) throw new Error("no answer");
  const before = state; await null; engine.during?.();
  const units = before.units.filter(u => !engine.lost.has(u.id)).map(u => ({...u})), walks = [];
  for (const {unit, to} of order.orders) {
    const held = units.find(u => u.id === unit); let no_route = false;
    while (held && held.moves_left > 0 && key(held.pos) !== key(to)) {
      if (engine.walled.has(unit)) { no_route = true; break; }
      if (engine.blocked.has(unit)) break;
      held.pos = [held.pos[0] + Math.sign(to[0] - held.pos[0]), 0]; held.moves_left--;
    }
    walks.push({unit, no_route});
  }
  const far = Math.max(...before.map.tiles.map(t => t.pos[0]), ...units.filter(u => !u.rival).map(u => u.pos[0] + engine.sees));
  return {turn: before.turn, units, walks, error: engine.error || null, map: {tiles: Array.from({length: far + 1}, (_, x) => ({pos: [x, 0], terrain: "plains"}))}};
};
""",
    between(APP, "function unitTravelOrder(unit) {", "function nextAction() {"),
    between(APP, "function exploreFrontier(unit,", "// ---- screens."),
    """
const unit = (id, x, moves_left = 2) => ({id, pos: [x, 0], moves_left, hp: 100});
const world = (units, tiles = 30) => ({turn: 7, units, map: {tiles: Array.from({length: tiles}, (_, x) => ({pos: [x, 0], terrain: "plains"}))}});
const travel = (id, x, more = {}) => unitOrders.set(id, {order: "goto", to: [x, 0], turn: 6, ...more});
const turn = () => { state = {...state, turn: state.turn + 1, units: state.units.map(u => ({...u, moves_left: 2}))}; did.length = asked.length = 0; };
const orders = () => [...unitOrders].map(([id, held]) => [id, held.order]);
const places = () => Object.fromEntries(state.units.map(u => [u.id, u.pos[0]]));
const say = what => console.log(JSON.stringify(what));
TMAP.get = at => state.map.tiles.find(t => key(t.pos) === at);
// Tiles this unit cannot stand on; what the page says at the press.
const barred = new Set(), said = [], canGoOn = (unit, tile) => !barred.has(tile.pos[0]), cannotGoWords = unit => `no way for ${unit.id}`, sayAtPress = words => said.push(words);
"""])


def run(script):
    done = subprocess.run(["node", "-"], input=PAGE + "\n(async () => {\n" + script + "\n})().catch(e => { console.error(e); process.exit(1); });",
                          capture_output=True, text=True, encoding="utf-8", timeout=60)
    if done.returncode:
        raise AssertionError(done.stderr)
    return json.loads(done.stdout)


@unittest.skipUnless(shutil.which("node"), "needs Node")
class TravelTest(unittest.TestCase):
    def test_everybody_on_the_road_walks_in_one_request_and_one_picture(self):
        out = run("""state = world([unit(1, 0), unit(2, 5), unit(3, 9), unit(4, 20)]); travel(3, 29); travel(1, 12); travel(2, 6);
          await resumeAllTravel(); say([asked, did, places(), orders()]);""")
        asked, did, places, orders = out
        # In id order, whichever order they were given in, and only those under orders.
        self.assertEqual(asked, [{"url": "/travel", "orders": [{"unit": 1, "to": [12, 0]}, {"unit": 2, "to": [6, 0]}, {"unit": 3, "to": [29, 0]}]}])
        # Unit 2 arrived, and the picture is drawn knowing it.
        self.assertEqual(did, ["asked", "picture:3g,1g", "loop"])
        self.assertEqual(places, {"1": 2, "2": 6, "3": 11, "4": 20})
        self.assertEqual(orders, [[3, "goto"], [1, "goto"]])

    def test_nobody_on_the_road_asks_and_draws_nothing(self):
        out = run("""state = world([unit(1, 0), unit(2, 5)]); unitOrders.set(1, {order: "sleep"}); travel(9, 3); travel(2, 5);
          await resumeAllTravel(); say([asked, did, orders()]);""")
        # One traveller is dead and one is there already: neither has a journey left.
        self.assertEqual(out, [[], ["loop"], [[1, "sleep"]]])

    def test_a_journey_ends_without_a_unit_or_a_route_and_not_at_the_first_refusal(self):
        out = run("""state = world([unit(1, 0), unit(2, 5), unit(3, 9)]); travel(1, 12); travel(2, 25); travel(3, 29);
          engine.lost.add(1); engine.walled.add(2); engine.blocked.add(3); const left = [];
          await resumeAllTravel(); left.push(orders()); turn(); await resumeAllTravel(); left.push(orders()); turn(); await resumeAllTravel(); left.push(orders());
          travel(3, 29); turn(); await resumeAllTravel(); engine.blocked.clear(); turn(); await resumeAllTravel(); engine.blocked.add(3);
          for (let n = 0; n < 2; n++) { turn(); await resumeAllTravel(); left.push(orders()); }
          say(left);""")
        # Three turns on the spot end it; a step in between starts the count again.
        self.assertEqual(out, [[[3, "goto"]], [[3, "goto"]], [], [[3, "goto"]], [[3, "goto"]]])

    def test_an_engine_that_does_not_answer_costs_nobody_their_journey(self):
        out = run("""state = world([unit(1, 0), unit(2, 5)]); travel(1, 12); unitOrders.set(2, {order: "explore", turn: 6, hp: 100}); engine.down = true;
          await resumeAllTravel(); say([did, orders()]);""")
        self.assertEqual(out, [["asked", "asked", "loop"], [[1, "goto"], [2, "explore"]]])

    def test_an_order_given_while_they_walk_is_the_last_word(self):
        out = run("""state = world([unit(1, 0), unit(2, 5), unit(3, 9)]); travel(1, 2); unitOrders.set(3, {order: "explore", turn: 6, hp: 100});
          engine.during = () => { unitOrders.set(1, {order: "sleep"}); }; await resumeAllTravel(); const first = orders();
          state = world([unit(3, 9)]); unitOrders.clear(); unitOrders.set(3, {order: "explore", turn: 6, hp: 100});
          engine.during = () => { unitOrders.set(3, {order: "alert"}); }; await resumeAllTravel(); say([first, orders()]);""")
        self.assertEqual(out, [[[1, "sleep"], [3, "explore"]], [[3, "alert"]]])

    def test_explorers_aim_after_the_travellers_and_after_each_other(self):
        out = run("""state = world([unit(1, 8), unit(2, 4), unit(3, 6)], 10); travel(1, 15); engine.sees = 1;
          unitOrders.set(3, {order: "explore", turn: 6, hp: 100}); unitOrders.set(2, {order: "explore", turn: 6, hp: 100});
          state.units[1].hp = 70; await resumeAllTravel(); say([asked.map(a => a.orders), did, orders(), unitOrders.get(2)]);""")
        asked, did, orders, second = out
        # The traveller uncovered tile 11 before anybody looked for the edge, and 2 is nearer the other one.
        self.assertEqual(asked, [[{"unit": 1, "to": [15, 0]}], [{"unit": 2, "to": [0, 0]}], [{"unit": 3, "to": [11, 0]}]])
        self.assertEqual(did, ["asked", "picture:1g,3e,2e", "asked", "picture:1g,3e,2e", "asked", "picture:1g,3e,2e", "loop"])
        self.assertEqual(orders, [[1, "goto"], [3, "explore"], [2, "explore"]])
        self.assertEqual(second, {"order": "explore", "turn": 7, "hp": 70})

    def test_exploring_ends_where_no_ground_is_gained(self):
        out = run("""const explore = id => unitOrders.set(id, {order: "explore", turn: 6, hp: 100});
          state = world([unit(1, 4), unit(2, 4), unit(3, 1), unit(4, 5)], 10); for (const id of [1, 2, 3, 4, 8]) explore(id);
          engine.walled.add(1); engine.lost.add(2); engine.blocked.add(4); await resumeAllTravel(); say([orders(), places()]);""")
        # 1 has no way on, 2 fell, 8 was dead before; 3 reached the edge and 4 was only held up, and both go on.
        self.assertEqual(out, [[[3, "explore"], [4, "explore"]], {"1": 4, "3": 0, "4": 5}])

    def test_a_world_without_an_edge_and_a_seat_on_loan(self):
        out = run("""state = world([unit(1, 4)]); state.map.tiles.length = 0; unitOrders.set(1, {order: "explore", turn: 6, hp: 100}); await resumeAllTravel(); const none = [asked.length, orders()];
          state = world([unit(1, 4), unit(2, 5)]); travel(1, 9); unitOrders.set(2, {order: "explore", turn: 6, hp: 100}); window.civvisSeatHandsOff = true; await resumeAllTravel(); const lent = [asked.length, orders()];
          window.civvisSeatHandsOff = false; SPEC = true; did.length = 0; await resumeAllTravel(); await orderTravel(1, [12, 0]); say([none, lent, asked.length, did]);""")
        self.assertEqual(out, [[0, []], [0, [[1, "goto"], [2, "explore"]]], 0, ["bar", "loop"]])

    def test_a_click_beyond_reach_sends_one_unit_at_once(self):
        out = run("""state = world([unit(1, 0), unit(2, 5)]); travel(2, 20); await orderTravel(1, [12, 0]);
          say([asked, did, unitTravelOrder({id: 1}), places()]);""")
        self.assertEqual(out, [[{"url": "/travel", "orders": [{"unit": 1, "to": [12, 0]}]}], ["bar", "loop", "asked", "picture:2g,1g"],
                               {"order": "goto", "to": [12, 0], "turn": 7, "stalled": 0}, {"1": 2, "2": 5}])

    def test_a_journey_that_cannot_start_says_why(self):
        out = run("""state = world([unit(1, 0), unit(2, 5), unit(3, 9)]); engine.walled.add(1); engine.blocked.add(2);
          for (const id of [1, 2, 3]) await orderTravel(id, [25, 0]); say([said, orders()]);""")
        # 1 has no way there, 2 is short of Movement for the first step and waits, 3 walks and needs no word.
        self.assertEqual(out, [["no way for 1", "Too little Movement left: it goes next turn"], [[2, "goto"], [3, "goto"]]])

    def test_a_walk_that_runs_out_of_movement_is_not_shown_as_a_failure(self):
        out = run("""state = world([unit(1, 0), unit(2, 5)]); travel(1, 12); unitOrders.set(2, {order: "explore", turn: 6, hp: 100});
          engine.error = "unreachable"; await walkTravellers([1]); const walked = state.error; await resumeExplore(2); say([walked, state.error, places()]);""")
        self.assertEqual(out, [None, None, {"1": 2, "2": 3}])

    def test_explore_aims_at_the_nearest_edge_the_unit_can_reach(self):
        out = run("""state = world([unit(1, 3)], 10); unitOrders.set(1, {order: "explore", turn: 6, hp: 100}); barred.add(1);
          await resumeAllTravel(); say(asked.map(a => a.orders));""")
        # Tile 0 is nearer, and tile 1 on the way to it is a mountain.
        self.assertEqual(out, [[{"unit": 1, "to": [9, 0]}]])

    def test_no_step_is_asked_for_on_its_own(self):
        walks = between(APP, "function unitTravelOrder(unit) {", "function nextAction() {") + between(APP, "async function resumeExplore(", "function exploreHere() {")
        for asked in ('"/route"', '"/action"', "move_to\""):
            self.assertNotIn(asked, walks)
        self.assertEqual(walks.count('orderAnswer("/travel"'), 2)
        # The published page asks its own engine for it, not the network.
        self.assertIn('"/travel"', between((ROOT / "beta/shim.js").read_text(encoding="utf-8"), "ENGINE_ROUTES = new Set([", "]);"))


if __name__ == "__main__":
    unittest.main()

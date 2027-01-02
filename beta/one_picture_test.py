"""An order in a played game is answered with one picture, already on the next unit.

The page's own functions run in Node around counted stand-ins for what they draw: `send`, the
middle and the end of `render`, the action pass, the settler's lens and the camera's flight."""
import json
import re
import shutil
import subprocess
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
APP = (ROOT / "web/assets/app.js").read_text(encoding="utf-8")
SETUP = (ROOT / "web/assets/app_setup.js").read_text(encoding="utf-8")


def between(text, start, end):
    at = text.index(start)
    return text[at:text.index(end, at)]


def function(name, source=APP):
    return between(source, f"function {name}(", "\n}\n") + "\n}\n"


RENDER = function("render")
CHOOSES = between(RENDER, "  if (SPEC || debuggerView()) sel = null;\n", "  if (newWorld || viewChanged) {")
PAINTS = between(RENDER, "  drawSoloHud();\n  // The deck", "  // That was a complete paint")

PAGE = "\n".join([
    """
let state = null, sel = null, selCity = null, SPEC = false, loopTurn = 5, mapLens = null, tackMode = false;
let renderOwesMapPaint = false, mapPaintHold = null, turnAdvancePending = false, pendingStrike = null, autoplaying = false;
let cameraFlight = null, cameraZoom = null, sitePick = null, noticeSeenTurn = 0, answer = null, settlerView = false;
const cam = {x: 0, y: 0, scale: 1}, PLANET = {cells: new Map()}, REDUCED_MOTION_QUERY = {matches: false};
const window = {civvisSeatHandsOff: false}, did = [];
const said = name => (...given) => { did.push(name); };
const draw = () => { did.push(`map:${sel?.id ?? "none"}:${mapLens ?? "plain"}:${cameraFlight ? cameraFlight.x : "still"}`); };
const drawMini = said("chart"), drawSoloHud = said("hud"), drawSide = said("deck"), drawPlayerHud = said("standings");
const drawTurnLoop = () => { did.push("loop"); wakeSleepers(); };
const nothing = () => {}, no = () => false;
const drawQuickDeals = nothing, drawCaptureChoice = nothing, refreshTileTip = nothing, modeline = nothing, playSound = nothing;
const syncMapSearchCivilizations = nothing, syncMapSearchStatus = nothing, syncMapLensControls = nothing, refreshSaves = nothing;
const setOffAtOnce = nothing, turnBackEarly = nothing; // early_walk_test.py
const captureTurnNotices = nothing, announceMoments = nothing, freshEvents = nothing, tellLosses = () => [], restoreCityQueues = nothing, resumeAllTravel = nothing, resumeCityQueues = nothing, endSitePick = nothing;
const followStudyPlan = nothing, clearCameraInertia = nothing, stopCameraFollow = nothing, mobiusCameraCut = nothing, skyReturnHome = nothing;
const tetraNetCenterOn = no, planetMap = no, mobiusMainIsStrip = no, planetReady = no, debuggerView = () => settlerView;
const drawUbar = () => { syncSettlerLens(); did.push("unit bar"); };
const cameraTargetFor = pos => pos, clampCameraY = y => y, flatScaleClamp = scale => scale, gameFinished = st => st.winner !== undefined;
const hexDistUI = (a, b) => Math.abs(a[0] - b[0]), whexDist = hexDistUI;
const orderAnswer = async () => answer;
""",
    between(APP, "const unitOrders = new Map();", "let loopTurn = null;"),
    between(APP, "function myUnits() {", "function orderUnit(order) {"),
    between(APP, "const nextActionVisited = new Set();", "// Civ 6's explicit previous/next-unit controls"),
    between(APP, "let settlerLensUnit", ";\n") + ";",
    function("syncSettlerLens"), function("setMapLens"), function("repaintMap"),
    function("flyCameraTo"), function("centerWorld"), function("centerOn"), function("openTurnIfNew"),
    between(APP, "async function send(action) {", "// --- spectate is SERVER-DRIVEN"),
    "function render(st) {\n  const newWorld = !state || st.seed !== state.seed; state = st; renderOwesMapPaint = true; did.push('render');\n",
    CHOOSES, PAINTS,
    """
  if (newWorld) loopTurn = null;
  openTurnIfNew();
}
const unit = (id, x, more = {}) => ({id, owner: 0, type: "warrior", pos: [x, 0], hp: 100, moves_left: 2, ...more});
const world = (units, more = {}) => ({seed: 1, turn: 5, units, cities: [{id: 1, owner: 0}], players: [{}, {at_war_with_me: true}], legal_actions: [], ...more});
const play = async (before, after, action, prepare = () => {}) => {
  state = before; sel = before.units[0]; answer = after; prepare(); did.length = 0;
  await send(action);
  return {did: did.join(" "), maps: did.filter(d => d.startsWith("map")), decks: did.filter(d => d === "deck").length,
          sel: sel?.id ?? null, city: selCity?.id ?? null, lens: mapLens, flight: cameraFlight?.x ?? null};
};
"""])


def run(script):
    done = subprocess.run(["node", "-"], input=PAGE + "\n(async () => {\n" + script + "\n})().catch(e => { console.error(e); process.exit(1); });",
                          capture_output=True, text=True, encoding="utf-8", timeout=60)
    if done.returncode:
        raise AssertionError(done.stderr)
    return json.loads(done.stdout)


@unittest.skipUnless(shutil.which("node"), "needs Node")
class OnePictureTest(unittest.TestCase):
    MOVE = '{type: "move", unit: 1, to: [1, 0]}'

    def test_a_spent_unit_hands_the_turn_on_in_the_one_picture_of_its_answer(self):
        out = run(f"""console.log(JSON.stringify(await play(
          world([unit(1, 0), unit(2, 9), unit(3, 3)]), world([unit(1, 1, {{moves_left: 0}}), unit(2, 9), unit(3, 3)]), {self.MOVE})));""")
        # The nearest unit that waits is selected and the camera is on its way there.
        self.assertEqual(out["maps"], ["map:3:plain:3"])
        self.assertEqual((out["sel"], out["flight"], out["decks"]), (3, 3, 1))
        # The panels are laid before the camera is aimed between them, and all of it before the map.
        self.assertEqual(out["did"], "render hud deck standings map:3:plain:3 chart unit bar loop")

    def test_a_half_move_and_a_city_order_leave_the_selection_be(self):
        out = run(f"""const a = await play(world([unit(1, 0), unit(2, 9)]), world([unit(1, 1, {{moves_left: 1}}), unit(2, 9)]), {self.MOVE});
          const b = await play(world([unit(1, 0, {{moves_left: 0}}), unit(2, 9)]), world([unit(1, 0, {{moves_left: 0}}), unit(2, 9)]), {{type: "produce", city: 1}});
          const c = await play(world([unit(1, 0), unit(2, 9)]), world([unit(1, 0), unit(2, 9)]), {{type: "produce", city: 1}}, () => {{ sel = null; selCity = {{id: 1}}; }});
          console.log(JSON.stringify([a, b, c]));""")
        self.assertEqual([o["maps"] for o in out], [["map:1:plain:still"], ["map:1:plain:still"], ["map:none:plain:still"]])
        self.assertEqual([(o["sel"], o["city"], o["flight"]) for o in out], [(1, None, None), (1, None, None), (None, 1, None)])

    def test_the_last_unit_and_a_unit_that_died_put_the_selection_away(self):
        out = run(f"""const a = await play(world([unit(1, 0)]), world([unit(1, 1, {{moves_left: 0}})]), {self.MOVE});
          const b = await play(world([unit(1, 0), unit(4, 2)]), world([unit(4, 2)]), {{type: "attack", unit: 1, target: [1, 0]}});
          console.log(JSON.stringify([a, b]));""")
        self.assertEqual((out[0]["maps"], out[0]["sel"], out[0]["flight"], out[0]["decks"]), (["map:none:plain:still"], None, None, 1))
        self.assertEqual((out[1]["maps"], out[1]["sel"]), (["map:4:plain:2"], 4))

    def test_a_turn_opens_on_a_waiting_unit_in_one_picture(self):
        out = run("""const none = () => { sel = null; };
          const a = await play(world([unit(1, 0, {moves_left: 0}), unit(2, 9)]), world([unit(1, 0, {moves_left: 2}), unit(2, 9)], {turn: 6}), {type: "end_turn"}, none);
          const b = await play(world([unit(1, 0)]), world([unit(1, 0, {fortified: true})], {turn: 7}), {type: "end_turn"}, none);
          const c = await play(world([unit(1, 0), unit(2, 9)]), world([unit(1, 0), unit(2, 9)], {turn: 8}), {type: "end_turn"});
          console.log(JSON.stringify([a, b, c, loopTurn, turnAdvancePending]));""")
        a, b, c, turn, pending = out
        self.assertEqual((a["maps"], a["sel"], a["decks"]), (["map:1:plain:0"], 1, 1))
        self.assertEqual((b["maps"], b["sel"], b["decks"]), (["map:none:plain:0"], None, 1))     # nobody waits
        self.assertEqual((c["maps"], c["sel"], c["decks"]), (["map:1:plain:0"], 1, 1))          # one is still in hand
        self.assertEqual((turn, pending), (8, False))

    def test_the_settlers_lens_is_on_before_the_map_is_painted(self):
        out = run(f"""const a = await play(world([unit(1, 0), unit(2, 3, {{type: "settler"}})]), world([unit(1, 1, {{moves_left: 0}}), unit(2, 3, {{type: "settler"}})]), {self.MOVE});
          const b = await play(world([unit(2, 3, {{type: "settler"}}), unit(5, 4)]), world([unit(5, 4)]), {{type: "found_city", unit: 2}});
          console.log(JSON.stringify([a, b]));""")
        self.assertEqual((out[0]["maps"], out[0]["lens"]), (["map:2:settler:3"], "settler"))
        self.assertEqual((out[1]["maps"], out[1]["lens"]), (["map:5:plain:4"], None))

    def test_a_camera_that_cuts_instead_of_flying_still_makes_one_picture(self):
        out = run(f"""REDUCED_MOTION_QUERY.matches = true;
          const a = await play(world([unit(1, 0), unit(2, 9)]), world([unit(1, 1, {{moves_left: 0}}), unit(2, 9)]), {self.MOVE});
          did.length = 0; flyCameraTo([4, 0]); setMapLens("appeal");
          console.log(JSON.stringify([a, cam.x, did.join(" ")]));""")
        self.assertEqual((out[0]["maps"], out[0]["sel"]), (["map:2:plain:still"], 2))
        # Asked for on their own, both still paint the map and its chart at once.
        self.assertEqual(out[1:], [4, "map:2:plain:still chart map:2:appeal:still chart"])

    def test_a_sleeper_that_was_hurt_is_awake_when_the_next_unit_is_chosen(self):
        out = run(f"""const sleep = () => unitOrders.set(2, {{order: "sleep", hp: 100, turn: 4}});
          const a = await play(world([unit(1, 0), unit(2, 1), unit(3, 9)]), world([unit(1, 0, {{moves_left: 0}}), unit(2, 1, {{hp: 60}}), unit(3, 9)]), {self.MOVE}, sleep);
          nextActionVisited.clear();
          const b = await play(world([unit(1, 0), unit(2, 1), unit(3, 9)]), world([unit(1, 0, {{moves_left: 0}}), unit(2, 1), unit(3, 9)]), {self.MOVE}, sleep);
          console.log(JSON.stringify([a.sel, b.sel]));""")
        self.assertEqual(out, [2, 3])

    def test_a_new_world_does_not_inherit_the_last_ones_orders(self):
        out = run("""state = world([unit(1, 0)]); sel = null; unitOrders.set(1, {order: "sleep", hp: 100, turn: 5}); did.length = 0;
          render(world([unit(1, 4), unit(2, 8)], {seed: 2, turn: 1}));
          console.log(JSON.stringify([sel.id, unitOrders.size, did.filter(d => d.startsWith("map"))]));""")
        self.assertEqual(out, [1, 0, ["map:1:plain:4"]])

    def test_a_reload_gives_back_the_orders_of_the_turn_it_left(self):
        out = run("""const kept = new Map();
          globalThis.localStorage = {getItem: key => kept.get(key) ?? null, setItem: (key, text) => { kept.set(key, text); }};
          const units = () => [unit(1, 0), unit(2, 8), unit(3, 9)];
          const reload = (seed, turn) => { keepUnitOrders(); state = null; sel = null; unitOrders.clear(); did.length = 0;
            render(world(units(), {seed, turn})); return [sel.id, [...unitOrders].map(([id, held]) => id + held.order)]; };
          state = world(units()); sel = null;
          unitOrders.set(1, {order: "sleep", hp: 100, turn: 3}); unitOrders.set(2, {order: "skip", turn: 5});
          const fresh = reload(2, 1), back = reload(1, 5), picture = did.filter(d => d.startsWith("map"));
          const earlier = reload(1, 4);
          keepUnitOrders(); const none = reload(1, 5);
          console.log(JSON.stringify([fresh, back, picture, earlier, none]));""")
        fresh, back, picture, earlier, none = out
        self.assertEqual(fresh, [1, []])                        # the world a reload opens on
        self.assertEqual(back, [3, ["1sleep", "2skip"]])        # the game continued: only 3 waits
        self.assertEqual(picture, ["map:3:plain:9"])            # and that in one picture
        self.assertEqual(earlier, [1, []])                      # an earlier turn of it takes none
        self.assertEqual(none, [1, []])                         # nor do orders come back once dropped

    def test_a_save_of_an_earlier_turn_leaves_the_later_ones_orders_behind(self):
        out = run(between(SETUP, "async function loadSave(", "\n}\n") + "\n}\n" + """
          let saved; const fetchJSON = async () => saved, showNewSimulationError = error => { throw error; };
          const load = async turn => { state = world([unit(1, 0), unit(2, 8)]); unitOrders.set(1, {order: "goto", to: [9, 0], turn: 5});
            saved = world([unit(1, 0), unit(2, 8)], {turn}); await loadSave("a"); return unitOrders.size; };
          console.log(JSON.stringify([await load(3), await load(5)]));""")
        self.assertEqual(out, [0, 1])  # the turn on show, loaded again, keeps them

    def test_a_finished_game_a_watched_one_and_a_seat_on_loan_choose_nobody(self):
        out = run(f"""const over = await play(world([unit(1, 0), unit(2, 9)]), world([unit(1, 1, {{moves_left: 0}}), unit(2, 9)], {{winner: 0}}), {self.MOVE});
          sel = null; loopTurn = 1; SPEC = true; did.length = 0; const watched = handTurnOn(false); SPEC = false;
          sel = null; loopTurn = 1; window.civvisSeatHandsOff = true; const lent = [handTurnOn(false), sel]; window.civvisSeatHandsOff = false;
          console.log(JSON.stringify([over.sel, over.maps, watched, lent]));""")
        self.assertEqual(out, [1, ["map:1:plain:still"], False, [False, None]])

    def test_only_the_answer_to_an_order_hands_its_unit_on(self):
        out = run(f"""const spent = world([unit(1, 1, {{moves_left: 0}}), unit(2, 9)]);
          await play(world([unit(1, 0), unit(2, 9)]), null, {self.MOVE}).catch(() => {{}});
          const left = unitOrdered; state = spent; sel = spent.units[0]; loopTurn = 5; did.length = 0; render(spent);
          console.log(JSON.stringify([left, sel.id]));""")
        self.assertEqual(out, [None, 1])

    def test_the_next_action_button_still_paints_for_itself(self):
        out = run("""state = world([unit(1, 0), unit(2, 9)]); sel = state.units[0]; did.length = 0; advanceToNextActionUnit(true);
          const next = did.join(" "); state = world([unit(1, 0, {moves_left: 0})]); did.length = 0; advanceToNextActionUnit(true); const none = did.join(" ");
          did.length = 0; advanceToNextActionUnit(true, true); console.log(JSON.stringify([next, none, did.join(" ")]));""")
        self.assertEqual(out, ["map:2:plain:9 deck unit bar loop", "map:none:plain:9 deck unit bar loop", "loop"])

    def test_the_pass_is_chosen_after_the_world_is_taken_and_the_camera_sent_after_the_panels(self):
        order = [RENDER.index(piece) for piece in ("  state = st;\n", "if (sel) sel = st.units.find(", "handTurnOn(newWorld)", "syncMapLensControls();",
                                                   "drawPlayerHud();\n  if (handedOn) centerOn(sel.pos);", "renderOwesMapPaint = false;\n  draw();")]
        self.assertEqual(order, sorted(order))
        self.assertEqual(len(re.findall(r"\bhandTurnOn\(", APP)), 2)


if __name__ == "__main__":
    unittest.main()

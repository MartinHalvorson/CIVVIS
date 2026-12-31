#!/usr/bin/env python3
"""The turn buttons under New game and Pause: -era, -10, -1, +1, +10, +era.

The code between `TURN_SEEK` and `forgetLaterTurns` is cut out of
`web/assets/app_setup.js` as it ships and run in node, on a stand-in for the
engine that keeps a turn number and the turns its eras began on.
"""

from __future__ import annotations

import json
import pathlib
import re
import shutil
import subprocess
import unittest

ROOT = pathlib.Path(__file__).resolve().parent.parent
PAGE = (ROOT / "web" / "index.html").read_text(encoding="utf-8").replace("\r\n", "\n")
APP = (ROOT / "web" / "assets" / "app.js").read_text(encoding="utf-8").replace("\r\n", "\n")
SETUP = (ROOT / "web" / "assets" / "app_setup.js").read_text(encoding="utf-8").replace("\r\n", "\n")


def shipped() -> str:
    state = re.search(r"^const TURN_SEEK = \{.*?\};$", APP, re.M).group(0)
    start = SETUP.index("const SEEK_STRETCH_MS")
    end = SETUP.index("\n}\n", SETUP.index("function forgetLaterTurns(")) + 3
    return state + "\n" + SETUP[start:end]


# The engine: turn 1 to 60, eras begun on 1, 20 and 45, a round of play a turn.
STAGE = """
const engine = {turn: 30, seed: 7, over: 60, eras: [[1, 0], [20, 1], [45, 2], [55, 3]], asked: [], played: 0};
const drawn = [], loops = [], errors = [];
const performance = {now: () => 100 * engine.played}; // a tenth of a second a turn
let onSeek = null;
const stateNow = () => ({seed: engine.seed, turn: engine.turn, finished: engine.turn >= engine.over, map: {script: engine.script}, tactics: {fog: true},
  trail: {first: 1, eras: engine.eras.filter(([t]) => t <= engine.reached), last_era: engine.turn >= 55}});
engine.reached = 30;
const classes = () => { const held = new Set(); return {contains: c => held.has(c), toggle: (c, on = !held.has(c)) => { on ? held.add(c) : held.delete(c); }}; };
const make = dataset => ({dataset, disabled: false, classList: classes()});
const buttons = [{seekEra: "-1"}, {seek: "-10"}, {seek: "-1"}, {seek: "1"}, {seek: "10"}, {seekEra: "1"}].map(make);
const row = {hidden: false, children: buttons}, arrows = make({});
const document = {querySelectorAll: () => buttons, getElementById: () => row, querySelector: () => arrows};
let SPEC = true, newSimulationBusy = false, specFetchGeneration = 0, specFetchAbort = null, specFetching = true, specPending = {}, tileStore = {};
let state = stateNow(), labels = 0;
const isBattlefieldMapScript = id => id === "battlefield";
const worldTransitionPending = () => false, workerGroundBakeCancelPending = () => {}, paintedQuery = () => tileStore ? "?have=x" : "?painted=";
const updateSpecPauseButtons = () => { labels++; }, gameFinished = st => st.finished;
const showNewSimulationError = error => errors.push(String(error.message || error));
const specFetch = () => { if (!TURN_SEEK.step) loops.push(state.turn); };
const adoptTiles = st => { tileStore = {}; return st; };
const render = st => { drawn.push([st.turn, TURN_SEEK.drawing]); state = st; syncTurnSeek(st); };
async function fetchJSON(url, opts) {
  if (url.startsWith("/state")) { engine.reads = (engine.reads || []).concat(url); return stateNow(); }
  const body = JSON.parse(opts.body); engine.asked.push(body);
  if (onSeek) onSeek(body);
  const era = body.to_era === undefined ? null : engine.eras.find(([, e]) => e === body.to_era)[0];
  const to = era ?? body.to;
  if (to < engine.turn) engine.turn = Math.max(1, 5 * Math.floor(to / 5)); // the mark before it
  for (let n = 0; n < body.most && engine.turn < to && engine.turn < engine.over; n++) { engine.turn++; engine.played++; }
  engine.reached = Math.max(engine.reached, engine.turn);
  return {error: null, seed: engine.seed, turn: engine.turn, finished: engine.turn >= engine.over,
          done: engine.turn >= to || engine.turn >= engine.over, ...(era === null ? {to} : {to_era: body.to_era})};
}
const settled = async () => { for (let i = 0; i < 400; i++) await null; };
const press = label => buttons[["-era", "-10", "-1", "+1", "+10", "+era"].indexOf(label)].onclick();
const off = () => buttons.map(b => b.disabled ? 1 : 0).join("");
"""

# Run the board's key handler against the same turn buttons and engine.
KEYBOARD = """
let keydown, modal = false;
const window = {}, cities = [], cycleCity = by => cities.push(by);
const screenHoldsKeyboard = () => modal, debuggerView = () => false;
document.addEventListener = (type, listener) => { if (type === "keydown") keydown = listener; };
document.querySelector = selector => buttons.find(b => selector === `#seek-row button[data-seek="${b.dataset.seek}"]`);
for (const button of buttons) button.click = () => button.onclick();
function key(name, options = {}) {
  let handled = false;
  keydown({key: name, preventDefault() { handled = true; }, ...options});
  return handled;
}
""" + APP[APP.index("const CIVVIS_SHORTCUTS = ["):APP.index("function anyScreenOpen()")]


@unittest.skipUnless(shutil.which("node"), "no node on this host; CI runners have one")
class TheTurnButtonsMoveTheSimulation(unittest.TestCase):
    def play(self, steps: str, between: str = ""):
        script = STAGE + between + shipped() + f"\n(async () => {{ {steps} }})().catch(e => {{ console.error(e); process.exit(1); }});"
        done = subprocess.run(["node", "-e", script], capture_output=True, text=True, timeout=60)
        self.assertEqual(done.returncode, 0, done.stderr)
        return json.loads(done.stdout)

    def test_arrows_step_turns_while_watching_and_cities_while_playing(self):
        out = self.play("""
            const right = key("ArrowRight"); key("ArrowRight", {repeat: true}); await settled();
            const forward = state.turn, left = key("ArrowLeft"); await settled();
            SPEC = false; key("ArrowLeft"); key("ArrowRight");
            console.log(JSON.stringify([right, forward, left, state.turn, cities, errors]));
        """, KEYBOARD)
        self.assertEqual(out, [True, 31, True, 30, [-1, 1], []])

    def test_arrows_leave_controls_and_unavailable_turns_alone(self):
        out = self.play("""
            const right = options => key("ArrowRight", options);
            const handled = ["shiftKey", "ctrlKey", "metaKey", "altKey", "defaultPrevented", "isComposing"]
              .map(flag => right({[flag]: true}));
            for (const tagName of ["INPUT", "SELECT", "TEXTAREA"]) {
              document.activeElement = {tagName}; handled.push(right());
            }
            document.activeElement = {isContentEditable: true}; handled.push(right());
            document.activeElement = null; modal = true; handled.push(right()); modal = false;
            engine.turn = 1; state = stateNow(); syncTurnSeek(state); handled.push(key("ArrowLeft"));
            engine.turn = 60; state = stateNow(); syncTurnSeek(state); handled.push(right());
            state = {turn: 30}; syncTurnSeek(state); handled.push(key("ArrowLeft"));
            await settled(); console.log(JSON.stringify([handled.some(Boolean), engine.asked, cities]));
        """, KEYBOARD)
        self.assertEqual(out, [False, [], []])

    def test_each_button_goes_where_it_says(self):
        for label, to in (("-10", 20), ("-1", 29), ("+1", 31), ("+10", 40), ("-era", 20), ("+era", 45)):
            with self.subTest(label):
                out = self.play(f"press('{label}'); await settled();"
                                "console.log(JSON.stringify([state.turn, loops, errors, TURN_SEEK.step]));")
                # The page's own loop starts again from the turn arrived at, once.
                self.assertEqual(out, [to, [to], [], None])

    def test_from_the_first_turn_of_an_era_minus_era_goes_to_the_one_before(self):
        out = self.play("press('-era'); await settled(); const once = state.turn;"
                        "press('-era'); await settled(); console.log(JSON.stringify([once, state.turn]));")
        self.assertEqual(out, [20, 1])

    def test_the_way_on_is_drawn_and_the_way_back_only_where_it_ends(self):
        out = self.play("press('+10'); await settled(); const on = drawn.splice(0);"
                        "press('-10'); await settled(); console.log(JSON.stringify([on, drawn, engine.reads.at(-1), engine.reads[0]]));")
        on, back, whole, changes = out
        self.assertGreater(len(on), 1)
        self.assertEqual([turn for turn, _ in on], sorted({turn for turn, _ in on}))
        self.assertEqual(back, [[30, True]])
        # An earlier turn is read whole, a later one as what changed.
        self.assertEqual((whole, changes), ("/state?painted=&seek=1", "/state?have=x&seek=1"))

    def test_presses_add_up(self):
        out = self.play("press('+1'); press('+1'); press('+10'); press('-1'); await settled(); const a = state.turn;"
                        "press('+era'); press('-1'); press('-1'); press('+1'); await settled();"
                        "console.log(JSON.stringify([a, state.turn, errors]));")
        self.assertEqual(out, [41, 44, []])

    def test_two_presses_that_cancel_out_after_an_era_ask_for_nothing_more(self):
        out = self.play("press('+era'); press('+1'); press('-1'); await settled();"
                        "console.log(JSON.stringify([state.turn, engine.asked.every(a => a.to_era === 2)]));")
        self.assertEqual(out, [45, True])

    def test_pause_stops_it_where_it_has_got_to(self):
        out = self.play("let was; onSeek = () => { if (engine.asked.length === 3) was = stopTurnSeek(); };"
                        "press('+10'); press('+era'); await settled();"
                        "console.log(JSON.stringify([was, state.turn, engine.asked.length, stopTurnSeek(), loops]));")
        was, turn, asked, again, loops = out
        self.assertEqual((was, asked, again), (True, 3, False))
        self.assertLess(turn, 40)
        self.assertEqual(loops, [turn])

    def test_a_new_game_ends_it(self):
        out = self.play("onSeek = () => { if (engine.asked.length === 1) endTurnSeek(); }; press('+10'); await settled();"
                        "console.log(JSON.stringify([engine.asked.length, drawn.length, TURN_SEEK.step]));")
        self.assertEqual(out, [1, 0, None])

    def test_a_button_with_nowhere_to_go_is_off(self):
        out = self.play("syncTurnSeek(state); const mid = off(); engine.turn = 1; state = stateNow(); syncTurnSeek(state); const first = off();"
                        "engine.turn = 60; engine.reached = 60; state = stateNow(); syncTurnSeek(state); const last = off();"
                        "const gone = () => [row.hidden, arrows.classList.contains('no-turns')]; const here = gone();"
                        "syncTurnSeek({...state, trail: undefined}); const away = gone(); syncTurnSeek(state);"
                        "console.log(JSON.stringify([mid, first, last, here, away, gone()]));")
        # The list of shortcuts names the arrow keys while there are turns to go to.
        self.assertEqual(out, ["000000", "111000", "000111", [False, False], [True, True], [False, False]])
        page = (ROOT / "web" / "index.html").read_text(encoding="utf-8")
        self.assertIn("  body.watching-sim .shortcut-arrows.no-turns { display: none; }", page)

    def test_an_arena_has_no_era_to_go_on_to(self):
        """Every game sends `tactics`, an arena or not, so it is the map that says."""
        out = self.play("syncTurnSeek(state); const game = off(); engine.script = 'battlefield'; syncTurnSeek(stateNow());"
                        "console.log(JSON.stringify([game, off()]));")
        self.assertEqual(out, ["000000", "000001"])

    def test_a_refusal_is_said_and_the_loop_goes_on(self):
        out = self.play("onSeek = () => { throw new Error('no'); }; press('+1'); await settled();"
                        "console.log(JSON.stringify([errors, loops, TURN_SEEK.step]));")
        self.assertEqual(out, [["no"], [30], None])

    def test_the_logs_let_go_of_what_has_yet_to_happen(self):
        between = """
        let eventLogs = new Map([["7:spectator", [{turn: 25, text: "b"}, {turn: 20, text: "a"}, {turn: 3, text: "c"},
          {turn: 1, text: "A new world begins with seed 7."}]]]), chronicled = 0;
        let seenServerEvents = new Set(["7:spectator|25|War|b", "7:spectator|3|War|c"]), seenServerEventsPrev = new Set(["7:spectator|20|War|a"]);
        const reasoningLog = {thoughts: [{turn: 3}, {turn: 20}]}, chronicleServer = () => { chronicled++; };
        """
        out = self.play("forgetLaterTurns({turn: 20}); const at20 = eventLogs.get('7:spectator').map(e => e.turn);"
                        "forgetLaterTurns({turn: 1}); console.log(JSON.stringify([at20, eventLogs.get('7:spectator').map(e => e.turn),"
                        "[...seenServerEvents], [...seenServerEventsPrev], reasoningLog.thoughts, chronicled]));", between)
        self.assertEqual(out, [[3, 1], [1], [], [], [], 2])


class TheDeckHoldsTheControlsInTheOrderAskedFor(unittest.TestCase):
    """Operator, 2026-12-30: "move new game left of pause/unpause. below
    pause/unpause and new game, lest add -era, -10, -1, +1, +10, +era buttons",
    "move max speed: max out of the turn box and down above this new -era...
    +era line. change the max speed label to "Speed Ceiling:"", "have the line
    be thinner than say the new game / pause line"."""

    def test_the_order(self):
        deck = PAGE[PAGE.index('<div class="spec-controls">'):PAGE.index('id="humanfooter"')]
        labels = [">New game<", 'id="specpause"', ">Speed Ceiling:<", 'id="specspeed"',
                  ">−era<", ">−10<", ">−1<", ">+1<", ">+10<", ">+era<"]
        at = [deck.index(label) for label in labels]
        self.assertEqual(at, sorted(at))
        self.assertEqual(PAGE.count('id="specspeed"'), 1)

    def test_the_ceiling_is_the_thinner_line(self):
        def height(rule: str) -> int:
            body = re.search(re.escape(rule) + r" \{(.*?)\}", PAGE, re.S).group(1)
            return int(re.search(r"min-height: (\d+)px", body).group(1))
        self.assertLess(height("  .pace-row > select"), height("  .seek-row button"))
        self.assertLess(height("  .seek-row button"), height("  .spec-controls button"))

    def test_the_watching_loop_waits_for_the_turn_buttons(self):
        fetch = APP[APP.index("function specFetch() {"):]
        self.assertIn("|| TURN_SEEK.step ||", fetch[:200])


if __name__ == "__main__":
    unittest.main()

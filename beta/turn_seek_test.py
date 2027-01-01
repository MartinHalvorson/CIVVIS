#!/usr/bin/env python3
"""The watch controls from Start through +era and the playback button.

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
    start = SETUP.index("const SEEK_INTERVAL_MS")
    end = SETUP.index("\n}\n", SETUP.index("function forgetLaterTurns(")) + 3
    pause = APP[APP.index("function updateSpecPauseButtons("):APP.index("\n}\n", APP.index("function toggleSpecPause(")) + 3]
    split = re.search(r"^const TURN_FITS_TWO_MS = .*?;", APP, re.M).group(0)
    return state + "\n" + split + "\n" + pause + SETUP[start:end]


# The engine: turn 1 to 60, eras begun on 1, 20 and 45, a round of play a turn.
STAGE = """
const engine = {turn: 30, seed: 7, over: 60, eras: [[1, 0], [20, 1], [45, 2], [55, 3]], asked: [], played: 0};
const drawn = [], loops = [], errors = [];
let pace = 500;
const specPace = () => pace;
let clock = 0, serial = 0;
const performance = {now: () => clock}, timers = new Map(), frames = [];
function setTimeout(fn, ms) { timers.set(++serial, {fn, at: clock + ms}); return serial; }
function clearTimeout(id) { timers.delete(id); }
function requestAnimationFrame(fn) { setTimeout(() => { frames.push(clock); fn(clock); }, 10); }
async function advance(ms) {
  const until = clock + ms;
  for (;;) {
    for (let i = 0; i < 100; i++) await null;
    const next = [...timers.entries()].sort((a, b) => a[1].at - b[1].at)[0];
    if (!next || next[1].at > until) break;
    timers.delete(next[0]); clock = next[1].at; next[1].fn();
  }
  clock = until;
}
let onSeek = null;
const stateNow = () => ({seed: engine.seed, turn: engine.turn, current: 0, finished: engine.turn >= engine.over, map: {script: engine.script}, tactics: {fog: true},
  trail: {first: engine.first || 1, eras: engine.eras.filter(([t]) => t <= engine.reached), last_era: engine.turn >= 55}});
engine.reached = 30;
const classes = () => { const held = new Set(); return {contains: c => held.has(c), toggle: (c, on = !held.has(c)) => { on ? held.add(c) : held.delete(c); }}; };
const make = dataset => ({dataset, disabled: false, classList: classes()});
const buttons = [{seekStart: ""}, {seekEra: "-1"}, {seek: "-10"}, {seek: "-1"}, {seek: "1"}, {seek: "10"}, {seekEra: "1"}].map(make);
const row = {hidden: false, children: buttons}, arrows = make({});
const playback = () => ({labels: [], get textContent() { return this.labels.at(-1); },
  set textContent(v) { this.labels.push(v); }, setAttribute(k,v) { this[k] = v; }});
const controls = {"seek-row": row, specpause: playback(), collapsepause: playback()};
const document = {querySelectorAll: () => buttons, getElementById: id => controls[id], querySelector: () => arrows};
let SPEC = true, newSimulationBusy = false, specFetchGeneration = 0, specFetchAbort = null, specFetching = true, specPending = {}, tileStore = {};
const window = {__civvisBeta: true};
let state = stateNow(), specPaused = true, panelsOwed = null;
let turnCost = 0, mapFirst = false, panelsWithoutMap = false;
const syncLiveClockRun = () => {}, paintLiveClock = () => {}, reportSpecStatus = () => {}, setPace = () => {};
const isBattlefieldMapScript = id => id === "battlefield";
const worldTransitionPending = () => false, workerGroundBakeCancelPending = () => {}, paintedQuery = () => tileStore ? "?have=x" : "?painted=";
const gameFinished = st => st.finished;
const showNewSimulationError = error => errors.push(String(error.message || error));
const specFetch = () => { if (!TURN_SEEK.step) loops.push(state.turn); };
const adoptTiles = st => { tileStore = {}; return st; };
let render = st => { drawn.push([st.turn, TURN_SEEK.drawing]); state = st; updateSpecPauseButtons(); syncTurnSeek(st); };
async function fetchJSON(url, opts) {
  if (url.startsWith("/state")) { engine.reads = (engine.reads || []).concat(url); return stateNow(); }
  const body = JSON.parse(opts.body); engine.asked.push(body);
  if (onSeek) onSeek(body);
  const era = body.to_era === undefined ? null : engine.eras.find(([, e]) => e === body.to_era)[0];
  const to = era ?? body.to;
  if (to < engine.turn) {
    const stride = engine.stride || 5;
    engine.turn = Math.max(engine.first || 1, stride * Math.floor(to / stride)); // the mark before it
  }
  for (let n = 0; n < body.most && engine.turn < to && engine.turn < engine.over; n++) { engine.turn++; engine.played++; }
  engine.reached = Math.max(engine.reached, engine.turn);
  return {error: null, seed: engine.seed, turn: engine.turn, finished: engine.turn >= engine.over,
          done: engine.turn >= to || engine.turn >= engine.over, ...(era === null ? {to} : {to_era: body.to_era})};
}
const settled = () => advance(20000);
const press = label => buttons[["Start", "-era", "-10", "-1", "+1", "+10", "+era"].indexOf(label)].onclick();
const off = () => buttons.map(b => b.disabled ? 1 : 0).join("");
"""

# Run the board's key handler against the same turn buttons and engine.
KEYBOARD = """
let modal = false;
const listeners = {}, cities = [], cycleCity = by => cities.push(by);
window.addEventListener = (type, listener) => { listeners[type] = listener; };
const screenHoldsKeyboard = () => modal, debuggerView = () => false;
document.addEventListener = window.addEventListener;
document.querySelector = selector => buttons.find(b => selector === `#seek-row button[data-seek="${b.dataset.seek}"]`);
const up = key => listeners.keyup({key});
function key(name, options = {}) {
  let handled = false;
  listeners.keydown({key: name, preventDefault() { handled = true; }, ...options});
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
            const right = key("ArrowRight"); key("ArrowRight", {repeat: true}); await advance(200);
            up("ArrowRight"); await settled();
            const forward = state.turn, left = key("ArrowLeft"); up("ArrowLeft"); await settled();
            SPEC = false; key("ArrowLeft"); key("ArrowRight");
            console.log(JSON.stringify([right, forward, left, state.turn, cities, errors]));
        """, KEYBOARD)
        self.assertEqual(out, [True, 31, True, 30, [-1, 1], []])

    def test_holding_either_arrow_steps_until_release(self):
        out = self.play("""
            for (const dir of ["ArrowRight", "ArrowLeft"]) {
              key(dir); await advance(290);
              key(dir, {repeat:true}); await advance(220);
              up(dir); await settled();
            }
            console.log(JSON.stringify([drawn.map(d => d[0]), loops, timers.size, errors]));
        """, KEYBOARD)
        self.assertEqual(out, [[31, 32, 33, 34, 33, 32, 31, 30], [34, 30], 0, []])

    def test_a_slow_turn_never_queues_repeats(self):
        out = self.play("""
            const ask = fetchJSON;
            fetchJSON = async (...args) => {
              if (args[0] === "/seek") await new Promise(done => setTimeout(done, 400));
              return ask(...args);
            };
            key("ArrowRight"); await advance(490);
            const first = state.turn;
            await advance(100); up("ArrowRight"); await settled();
            console.log(JSON.stringify([first, frames, engine.asked.length, state.turn]));
        """, KEYBOARD)
        first, frames, requests, last = out
        self.assertEqual((first, requests, last), (31, 2, 32))
        self.assertGreater(frames[1] - frames[0], 410)  # some rest after the slow turn

    def test_two_quick_taps_count_twice_even_while_the_first_is_drawing(self):
        out = self.play("""
            key("ArrowRight"); up("ArrowRight"); await advance(5);
            key("ArrowRight"); up("ArrowRight"); await settled();
            console.log(JSON.stringify([drawn, loops, errors]));
        """, KEYBOARD)
        self.assertEqual(out, [[[31, True], [32, True]], [32], []])

    def test_a_hold_ends_on_lost_focus_pause_or_a_screen_taking_the_keys(self):
        out = self.play("""
            for (const cancel of [listeners.blur, listeners.visibilitychange, listeners.focusin,
                 listeners.pointerdown, stopTurnSeek, () => { modal = true; }]) {
              key("ArrowLeft"); await advance(100); cancel(); await settled(); modal = false;
            }
            console.log(JSON.stringify([state.turn, engine.asked.length, timers.size, errors]));
        """, KEYBOARD)
        self.assertEqual(out, [24, 6, 0, []])

    def test_holds_and_long_steps_stop_at_the_ends_of_the_game(self):
        out = self.play("""
            engine.turn = 3; engine.over = 6; state = stateNow();
            key("ArrowLeft"); await settled(); up("ArrowLeft");
            key("ArrowRight"); await settled(); up("ArrowRight");
            press("-10"); await settled(); press("+era"); await settled();
            console.log(JSON.stringify([loops, engine.asked.length, timers.size, errors]));
        """, KEYBOARD)
        self.assertEqual(out, [[1, 6, 1, 6], 17, 0, []])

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
        for label, to in (("Start", 1), ("-10", 20), ("-1", 29), ("+1", 31), ("+10", 40), ("-era", 20), ("+era", 45)):
            with self.subTest(label):
                out = self.play(f"press('{label}'); await settled();"
                                "console.log(JSON.stringify([state.turn, loops, errors, TURN_SEEK.step]));")
                # The page's own loop starts again from the turn arrived at, once.
                self.assertEqual(out, [to, [to], [], None])

    def test_start_jumps_to_the_first_saved_turn_and_replaces_pending_steps(self):
        out = self.play("""
            engine.first = 7; state = stateNow();
            press("+era"); press("+10"); press("Start"); await settled();
            console.log(JSON.stringify([engine.asked.map(a => a.to), drawn, buttons[0].disabled, loops, errors]));
        """)
        self.assertEqual(out, [[31, 7], [[31, True], [7, True]], True, [7], []])

    def test_arrows_never_flash_the_other_playback_label_even_on_turn_one(self):
        out = self.play("""
            engine.turn = 2; state = stateNow(); updateSpecPauseButtons();
            for (const running of [false, true]) {
              if (running) toggleSpecPause();
              press("-1"); await settled(); press("+1"); await settled();
              key("ArrowRight"); await advance(420); up("ArrowRight"); await settled();
              key("ArrowLeft"); await advance(420); up("ArrowLeft"); await settled();
              press("Start"); await settled(); press("+1"); await settled();
            }
            console.log(JSON.stringify([controls.specpause.labels, controls.collapsepause.labels, errors]));
        """, KEYBOARD)
        self.assertEqual(out, [["▶ Resume", "⏸\ufe0e Pause"], ["▶", "⏸\ufe0e"], []])

    def test_the_playback_button_resumes_during_an_arrow_step_and_stops_a_long_move(self):
        out = self.play("""
            press("-1"); toggleSpecPause(); await settled();
            const running = !specPaused;
            toggleSpecPause(); press("+10"); await advance(150);
            const label = controls.specpause.textContent;
            toggleSpecPause(); await settled();
            console.log(JSON.stringify([running, label, specPaused, state.turn, controls.specpause.textContent, errors]));
        """)
        self.assertEqual(out, [True, "⏸\ufe0e Pause", True, 31, "▶ Resume", []])

    def test_from_the_first_turn_of_an_era_minus_era_goes_to_the_one_before(self):
        out = self.play("press('-era'); await settled(); const once = state.turn;"
                        "press('-era'); await settled(); console.log(JSON.stringify([once, state.turn]));")
        self.assertEqual(out, [20, 1])

    def test_tens_and_eras_show_every_turn_in_its_own_frame(self):
        out = self.play("""
            engine.stride = 20;
            for (const button of ["+10", "-10", "+era", "-era", "+era"]) {
              press(button); await settled();
            }
            console.log(JSON.stringify([drawn, frames, engine.reads, errors]));
        """)
        drawn, frames, reads, errors = out
        self.assertEqual(errors, [])
        turns = [*range(31, 41), *range(39, 29, -1), *range(31, 46), *range(44, 19, -1), *range(21, 46)]
        self.assertEqual(drawn, [[turn, True] for turn in turns])
        self.assertEqual(len(frames), len(turns))
        self.assertTrue(all(b - a >= 100 for a, b in zip(frames, frames[1:])))
        self.assertEqual(reads, ["/state?have=x&seek=1"] * len(turns))

    def test_only_a_rewind_asks_for_a_long_return_on_a_roomy_device(self):
        out = self.play("""
            const strong = {deviceMemory: 8, hardwareConcurrency: 8};
            Object.defineProperty(globalThis, 'navigator', {value: strong, configurable: true});
            press("-1"); await settled(); press("+1"); await settled();
            console.log(JSON.stringify([engine.asked.map(a => a.retain), [
              undefined, {deviceMemory: 2}, {deviceMemory: 4}, {...strong, hardwareConcurrency: 2},
              {...strong, userAgentData: {mobile: true}}, strong].map(seekReturnTurns)]));
        """)
        self.assertEqual(out, [[100, 0], [30, 0, 30, 30, 30, 100]])

    def test_lightning_arrows_can_move_on_every_paint_in_both_directions(self):
        out = self.play("""
            pace = 0;
            press("-10"); await advance(100);
            press("+10"); await advance(100);
            console.log(JSON.stringify([drawn.map(d => d[0]), frames, loops, errors]));
        """)
        self.assertEqual(out, [[*range(29, 19, -1), *range(21, 31)], list(range(10, 201, 10)), [20, 30], []])

    def test_a_slow_arrow_can_seek_during_the_panels_but_reads_only_after_them(self):
        out = self.play("""
            pace = 0; turnCost = 40;
            const panels = [], paint = render;
            render = st => {
              if (panelsOwed || !mapFirst || !panelsWithoutMap || TURN_SEEK.paintDue) throw Error("wrong picture");
              paint(st); panelsOwed = st;
              setTimeout(() => {
                panels.push([st.turn, engine.reads.length, loops.length]);
                panelsOwed = null; turnCost += 40;
              }, 15);
            };
            press("-10"); await advance(5);
            const due = TURN_SEEK.paintDue;
            await advance(7);
            const first = [engine.asked.length, engine.reads.length, panelsOwed?.turn];
            press("+10"); await settled();
            console.log(JSON.stringify([due, first, panels, loops, mapFirst, TURN_SEEK.paintDue, errors]));
        """)
        self.assertEqual(out, [True, [2, 1, 29], [[29, 1, 0], [28, 2, 0], [29, 3, 0], [30, 4, 0]],
                               [30], False, False, []])

    def test_cancelling_a_queued_paint_gives_the_camera_its_refresh_back(self):
        out = self.play("""
            press("+1"); await advance(5);
            const due = TURN_SEEK.paintDue;
            endTurnSeek(); await settled();
            console.log(JSON.stringify([due, TURN_SEEK.paintDue, drawn, errors]));
        """)
        self.assertEqual(out, [True, False, [], []])

    def test_press_between_map_and_panels_finishes_the_picture_first(self):
        out = self.play("""
            pace = 0;
            panelsOwed = state;
            press("-1"); await advance(25);
            const before = [drawn.length, engine.reads?.length || 0];
            panelsOwed = null;
            await settled();
            console.log(JSON.stringify([before, drawn, loops, errors]));
        """)
        self.assertEqual(out, [[0, 0], [[29, True]], [29], []])

    def test_lightning_hold_releases_with_at_most_one_request_under_way(self):
        out = self.play("""
            pace = 0;
            key("ArrowLeft"); await advance(290);
            const first = state.turn;
            await advance(55); up("ArrowLeft"); await settled();
            console.log(JSON.stringify([first, state.turn, loops, timers.size, errors]));
        """, KEYBOARD)
        self.assertEqual(out, [29, 24, [24], 0, []])

    def test_presses_add_up(self):
        out = self.play("press('+1'); press('+1'); press('+10'); press('-1'); await settled(); const a = state.turn;"
                        "press('+era'); press('-1'); press('-1'); press('+1'); await settled();"
                        "console.log(JSON.stringify([a, state.turn, errors]));")
        self.assertEqual(out, [41, 44, []])

    def test_two_presses_that_cancel_out_after_an_era_ask_for_nothing_more(self):
        out = self.play("press('+era'); press('+1'); press('-1'); await settled();"
                        "console.log(JSON.stringify([state.turn, engine.asked.length]));")
        self.assertEqual(out, [45, 15])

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
        self.assertEqual(out, ["0000000", "1111000", "0000111", [False, False], [True, True], [False, False]])
        page = (ROOT / "web" / "index.html").read_text(encoding="utf-8")
        self.assertIn("  body.watching-sim .shortcut-arrows.no-turns { display: none; }", page)

    def test_an_arena_has_no_era_to_go_on_to(self):
        """Every game sends `tactics`, an arena or not, so it is the map that says."""
        out = self.play("syncTurnSeek(state); const game = off(); engine.script = 'battlefield'; syncTurnSeek(stateNow());"
                        "console.log(JSON.stringify([game, off()]));")
        self.assertEqual(out, ["0000000", "0000001"])

    def test_a_refusal_is_said_and_the_loop_goes_on(self):
        out = self.play("onSeek = () => { throw new Error('no'); }; press('+1'); await settled();"
                        "console.log(JSON.stringify([errors, loops, TURN_SEEK.step]));")
        self.assertEqual(out, [["no"], [30], None])

    def test_the_first_read_after_a_rewind_replaces_repeated_turns_only_once(self):
        between = """
        const eventLogs = new Map(), chronicleServer = () => {}, REASON_KEEP = 6000;
        let seenServerEvents = new Set(), seenServerEventsPrev = new Set(), reasoningAwaited = {};
        let reasoningLog = {cursor: 3, world: 7, viewer: null,
                            thoughts: [{id: 1, turn: 2}, {id: 2, turn: 3}, {id: 3, turn: 6}]};
        """ + APP[APP.index("function absorbReasoning(st)"):APP.index("// Nobody reads the reasoning")]
        out = self.play("""
            forgetLaterTurns({turn: 5});
            const read = (cursor, thoughts) => absorbReasoning({seed: 7, ai_reasoning: {cursor, thoughts}});
            read(3, []);
            read(5, [{id: 3, turn: 2}, {id: 4, turn: 3}, {id: 5, turn: 4}]);
            read(6, [{id: 6, turn: 4}]);
            console.log(JSON.stringify([reasoningLog.thoughts.map(t => t.id), reasoningAwaited]));
        """, between)
        self.assertEqual(out, [[1, 4, 5, 6], None])

    def test_the_logs_let_go_of_what_has_yet_to_happen(self):
        between = """
        let eventLogs = new Map([["7:spectator", [{turn: 25, text: "b"}, {turn: 20, text: "a"}, {turn: 3, text: "c"},
          {turn: 1, text: "A new world begins with seed 7."}]]]), chronicled = 0;
        let seenServerEvents = new Set(["7:spectator|25|War|b", "7:spectator|3|War|c"]), seenServerEventsPrev = new Set(["7:spectator|20|War|a"]);
        let reasoningAwaited = null;
        const reasoningLog = {thoughts: [{turn: 3}, {turn: 20}]}, chronicleServer = () => { chronicled++; };
        """
        out = self.play("forgetLaterTurns({turn: 20}); const at20 = eventLogs.get('7:spectator').map(e => e.turn);"
                        "forgetLaterTurns({turn: 1}); console.log(JSON.stringify([at20, eventLogs.get('7:spectator').map(e => e.turn),"
                        "[...seenServerEvents], [...seenServerEventsPrev], reasoningLog.thoughts, chronicled]));", between)
        self.assertEqual(out, [[3, 1], [1], [], [], [], 2])


class TheDeckHoldsTheControlsInTheOrderAskedFor(unittest.TestCase):
    def test_the_order(self):
        deck = PAGE[PAGE.index('<div class="side-scroll">'):PAGE.index('id="humanfooter"')]
        labels = ["What is this? · How to watch", 'id="seek-row"', "data-seek-start", ">Start</button>",
                  ">−era<", ">−10<", ">−1<", ">+1<", ">+10<", ">+era<",
                  'id="unittail"', 'id="unitfuture"', ">Speed Ceiling:<", 'id="specspeed"',
                  'id="restart-sim"', ">New game<", 'id="specpause"']
        at = [deck.index(label) for label in labels]
        self.assertEqual(at, sorted(at))
        self.assertEqual(PAGE.count('id="specspeed"'), 1)

    def test_each_one_turn_button_shows_its_key(self):
        for step, key, arrow in [("-1", "ArrowLeft", "←"), ("1", "ArrowRight", "→")]:
            self.assertRegex(PAGE, f'data-seek="{step}" aria-keyshortcuts="{key}"[^>]*>[^<]*<kbd aria-hidden="true">{arrow}</kbd>')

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

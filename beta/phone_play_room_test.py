#!/usr/bin/env python3
"""On a phone, whoever plays a seat by hand has the screen for the game.

    python3 beta/phone_play_room_test.py

The timeline and its tools took 313 of a phone's 844 points on the page where
people play, and with the yields, the launch bar and the unit panel a strip of
170 was left of the map. They are put away there now, and the turn number in
the yields bar opens and closes them. The page's own code runs in Node here.
"""

import json
import pathlib
import shutil
import subprocess
import unittest

WEB = pathlib.Path(__file__).resolve().parents[1] / "web"
APP, DEBUGGER, PAGE = ((WEB / name).read_text(encoding="utf-8") for name in ("assets/app.js", "assets/app_debugger.js", "index.html"))


def cut(source: str, start: str, end: str) -> str:
    at = source.index(start)
    return source[at:source.index(end, at) + len(end)]


SETUP = """
const window = {CIVVIS_PHONE_BOX: true, CIVVIS_PAGE_MODE: "play"}, classes = new Set(), bar = {hidden: false}, civtop = {innerHTML: ""};
const document = {getElementById: () => civtop, documentElement: {classList: {toggle: (name, on) => on ? classes.add(name) : classes.delete(name)}}};
const localStorage = {setItem() {}}, DEBUG_PANE = null, soundEnabled = true, state = {turn: 7, turn_limit: 250, players: [{id: 0}], me: {}};
let SOLO_UI = true, SPEC = false, debugSplit = null, debugAsk = null, debugPopOpen = "layers", debugHeld = false, debugPaneLocked = false, debugBar = bar, civTopHtml = "", timeline = {}, drawn = 0;
const civ6Frame = () => SOLO_UI, debugTimeline = () => timeline, debugDock = () => {}, escapeAttr = text => text, titleCase = text => text, soundButtonLabel = () => "";
const soloEraChip = () => "", soloResourceChips = () => "", yields = "", meters = "", empire = null, me = {};
const clearUnitIntel = () => {}, closeCityScreen = clearUnitIntel, closeEmpire = clearUnitIntel, closeDiplomacy = clearUnitIntel, closeTrade = clearUnitIntel, drawSoloHud = clearUnitIntel, drawLaunchBar = clearUnitIntel, drawTurnLoop = clearUnitIntel;
const drawPlayerHud = clearUnitIntel, draw = clearUnitIntel, drawSide = clearUnitIntel, drawUbar = clearUnitIntel, advanceToNextActionUnit = clearUnitIntel;
let sel = null, selCity = null;
"""


@unittest.skipUnless(shutil.which("node"), "needs node to run the page's code")
class RoomToPlay(unittest.TestCase):
    def run_page(self, steps: str):
        code = "\n".join((
            SETUP,
            cut(DEBUGGER, "let debugPhoneOpen = false;", "\nfunction debugTogglePop").removesuffix("\nfunction debugTogglePop"),
            cut(DEBUGGER, "function drawDebugBar(measure = true) {", "if (bar.hidden) { debugDock(bar); return; }") + "\n  drawn += 1;\n}",
            "function drawCivTop() {\n  const bar = civtop;",
            cut(APP, "  const cap = Number(state.turn_limit ?? state.max_turns) || 0;\n  const turnTitle", "  bar.innerHTML = html;\n}"),
            "Object.assign(window, {debugFoldable});",
            "const look = () => { drawDebugBar(); drawCivTop(); const turn = civtop.innerHTML.match(/<(span|button) class=\"civtop-turn[^>]*>/)[0];",
            "  return {bar: !bar.hidden, folded: classes.has('dbg-folded'), button: turn.startsWith('<button'), open: /aria-expanded=\"true\"/.test(turn)}; };",
            f"const out = [look()]; const then = act => {{ act(); out.push(look()); }};\n{steps}\nconsole.log(JSON.stringify(out));"))
        done = subprocess.run(["node", "-"], input=code, text=True, capture_output=True)
        self.assertEqual(done.returncode, 0, done.stderr[-3000:])
        return json.loads(done.stdout)

    AWAY = {"bar": False, "folded": True, "button": True, "open": False}
    OPEN = {"bar": True, "folded": False, "button": True, "open": True}
    PLAIN = {"bar": True, "folded": False, "button": False, "open": False}

    def test_the_turn_opens_the_timeline_and_puts_it_away(self):
        self.assertEqual(self.run_page("then(debugToggleFold); then(debugToggleFold);"), [self.AWAY, self.OPEN, self.AWAY])

    def test_the_debugger_view_keeps_it_and_single_player_puts_it_away_again(self):
        self.assertEqual(self.run_page("then(debugToggleFold); then(() => setSoloUi(false)); then(() => setSoloUi(true));"),
                         [self.AWAY, self.OPEN, self.PLAIN, self.AWAY])

    def test_a_question_it_asks_and_a_split_are_seen(self):
        asked, split, after = self.run_page("then(() => { debugAsk = {kind: 'branch'}; }); then(() => { debugAsk = null; debugSplit = {}; });")[0:3]
        self.assertEqual(asked, self.AWAY)
        self.assertTrue(split["bar"])
        self.assertEqual(after, self.PLAIN)

    def test_a_desktop_a_split_half_and_the_other_pages_are_as_they_were(self):
        for change in ("window.CIVVIS_PHONE_BOX = false", "window.CIVVIS_PAGE_MODE = 'strange'"):
            self.assertEqual(self.run_page(f"then(() => {{ {change}; }});")[1], self.PLAIN, change)

    def test_a_finger_can_hit_the_turn_and_no_second_auto_play_grows(self):
        self.assertIn(".civtop-timeline::after { content: \"\"; position: absolute; inset: -9px -3px; }", PAGE)
        self.assertIn("html.dbg-folded #humanfooter { display: none !important; }", DEBUGGER)

    def test_the_gold_leads_and_no_yield_is_cut_short(self):
        """On a phone and on a tablet alike."""
        self.assertRegex(PAGE, r"@container map-stage \(max-width: 760px\) \{\n    body\.civ6-frame \.civtop-gold \{ order: -1; \}")
        narrow = PAGE[PAGE.index("  @media (max-width: 1180px) {\n    body.civ6-frame .civtop-resources"):]
        self.assertRegex(narrow[:900], r"\.civtop-left \{ flex: 1; flex-wrap: wrap;[^}]* height: 23px;")

    def test_a_phone_on_its_side_has_room_for_a_screen(self):
        short = PAGE[PAGE.index("  @media (max-height: 480px) {"):]
        short = short[:short.index("\n  }\n")]
        self.assertRegex(short, r"\.empire-tabs \{[^}]*flex-wrap: nowrap; overflow-x: auto;")
        self.assertIn("body.civ6-frame.city-open #actionpanel { visibility: hidden; }", short)
        self.assertIn(".city-build { bottom: var(--panel-edge); }", short)

    def test_the_charts_of_a_finished_game_have_room(self):
        rules = PAGE[PAGE.index("  /* A phone has no room for the charts under all the rest."):]
        rules = rules[:rules.index("\n  }\n")]
        self.assertIn("@media (max-width: 640px), (max-height: 480px) {", rules)
        self.assertRegex(rules, r"#winner:has\(\.game-stats\) \{[^}]*overflow-y: auto;")
        self.assertIn("#winner .game-stats-plot { flex: none; height: 130px;", rules)
        self.assertIn("> .winner-playon:not(#finale-charts) { display: none; }", rules)

    def test_a_unit_that_waits_is_named_in_whole_words(self):
        # At 1280 wide the list read "Crossbo wman": "100 health · 2 moves left" could not give way.
        rule = lambda name: PAGE[(at := PAGE.index(f"\n  {name} {{") + 1):PAGE.index("\n  }", at)]
        self.assertIn("grid-template-columns: 22px minmax(min-content, 1fr) auto;", rule(".action-option"))
        self.assertIn("overflow-wrap: break-word;", rule(".action-option-name"))
        self.assertNotIn("nowrap", rule(".action-option-note"))
        self.assertIn("unitHasHealth(unit) && unit.hp < 100 ?", APP)

    def test_an_offer_out_of_reach_does_not_hold_the_turn(self):
        blockers = cut(APP, "function turnBlockers() {", '"Answer proposal"')
        self.assertIn('const replies = legal("accept_deal");\n  if (replies.length)', blockers)

    def test_a_hint_speaks_of_a_tap_and_is_the_way_out(self):
        done = subprocess.run(["node", "-"], input=cut(APP, "function wordsForATap(", "\n}\n") + """
            console.log(JSON.stringify(["MOVE TO — click where this unit should go (Esc to cancel)", "Scout — 3 tiles (Esc clears)",
              "MAP TACK — click a tile (Shift+A or Esc to stop)", "Clicks stay"].map(wordsForATap)));""",
            text=True, capture_output=True)
        self.assertEqual(json.loads(done.stdout), [
            "MOVE TO — tap where this unit should go (tap here to cancel)", "Scout — 3 tiles (tap here to clear)",
            "MAP TACK — tap a tile (tap here to stop)", "Clicks stay"])
        self.assertIn("clearInterfaceMode()", cut(APP, 'document.getElementById("modeline").onclick', "\n};"))


if __name__ == "__main__":
    unittest.main()

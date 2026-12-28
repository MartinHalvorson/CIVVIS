#!/usr/bin/env python3
"""On a touch screen the first tap on an enemy shows the blow, the second strikes it.

    python3 beta/tap_attack_test.py

The card that says what an attack would do came up under a mouse only. A finger
has no hover, so a tap on an enemy attacked at once, and whoever plays on a
phone never saw what it would cost. The map's own click code runs in Node here.
"""

import json
import pathlib
import shutil
import subprocess
import unittest

APP = (pathlib.Path(__file__).resolve().parents[1] / "web/assets/app.js").read_text(encoding="utf-8")


def cut(start: str, end: str) -> str:
    at = APP.index(start)
    return APP[at:APP.index(end, at) + len(end)]


# A Warrior at 0,0 with an enemy at 1,0, an Encampment at 2,0, a preacher's
# quarrel at 3,0 (no card) and open ground at 0,1. A tap is at a tile's x, y.
PAGE = """
const handlers = {}, sent = [], hints = [], asked = [], card = {hidden: true, innerHTML: "", classList: {toggle: () => {}},
  insertAdjacentHTML(at, text) { this.innerHTML += text; }, addEventListener: (type, run) => { card.press = run; }};
const cv = {addEventListener: (type, run) => { (handlers[type] ||= []).push(run); }, getBoundingClientRect: () => ({left: 0, top: 0})};
const window = {}, document = {getElementById: () => card}, SPEC = false, tackMode = null, interfaceMode = null, sitePick = null, tacks = [], TMAP = new Map();
let suppressControlClick = false, dragMoved = false, selCity = null, cameraFollowManual = false;
const unit = {id: 7, owner: 0, type: "warrior", pos: [0, 0], hp: 100, moves_left: 2, reachable: [[0, 1]]};
let sel = unit;
const state = {turn: 5, units: [unit], cities: [], map: {}, legal_actions: [
  {type: "attack", unit: 7, target: [1, 0]}, {type: "attack", unit: 7, target: [2, 0]}, {type: "theological_attack", unit: 7, target: [3, 0]}]};
const key = p => p[0] + "," + p[1], pixelToHex = (x, y) => [x, y], skyArrivalHit = () => null, cityPlateAt = () => null, debuggerView = () => false;
const applyInterfaceMode = () => false, clearUnitIntel = () => {}, readUnitIntel = () => {}, closeCityScreen = () => {}, draw = () => {}, drawSide = () => {}, drawUbar = () => {};
const send = action => sent.push(action.type), orderTravel = () => sent.push("travel"), showMapHint = (x, y, text) => hints.push(text), sayAtPress = () => {};
const escapeAttr = text => text, titleCase = text => text;
const fetchJSON = async (path, {body}) => { const ask = JSON.parse(body); asked.push(ask.target); return {forecast:
  {ranged: false, attacker_strength: 20, defender_strength: 20, defender_name: "warrior", defender_is_city: false, defender_is_fort: false, defender_hp: 100, defender_walls: 0,
   damage_dealt: 30, damage_taken: 30, dealt_low: 24, dealt_high: 35, taken_low: 24, taken_high: 35,
   ...(ask.target[0] === 2 ? {defender_name: "encampment", defender_is_fort: true, ...FORT} : {})}}; };
"""
TAPS = """
(async () => {
  const seen = [];
  for (const step of STEPS) {
    if (step.set) { Object.assign(unit, step.set); dropStaleForecast(); seen.push(card.hidden); continue; }
    if (step.press) { for (const run of handlers.mouseleave) run(); card.press({target: {closest: () => step.press === "button"}}); seen.push({sent: sent.splice(0), card: card.hidden ? "" : card.innerHTML}); continue; }
    for (const run of handlers.pointerdown) run({pointerType: step.by});
    for (const run of handlers.click) run({clientX: step.at[0], clientY: step.at[1], preventDefault() {}});
    await new Promise(done => setTimeout(done, 5));
    sel ||= unit;
    seen.push({sent: sent.splice(0), hints: hints.splice(0), card: card.hidden ? "" : card.innerHTML});
  }
  console.log(JSON.stringify(seen));
})();
"""


@unittest.skipUnless(shutil.which("node"), "needs node to run the page's code")
class ATapOnAnEnemy(unittest.TestCase):
    def tap(self, *steps, fort=None):
        code = "\n".join((
            f"const FORT = {json.dumps(fort or {})};",
            PAGE,
            cut("const forecastCache = new Map();", "\n// ------------------------------------------------------------ the route ahead"),
            cut("let mapPointerType = \"mouse\";", "\n"),
            cut("cv.addEventListener(\"pointerdown\", event => { mapPointerType", "\n"),
            cut("// The blow the selected unit can strike at a tile", "\nlet mapHintTimer = null;"),
            cut("function issueSelectedUnitOrder(pos) {", "\n}\n"),
            cut('cv.addEventListener("click", ev => {', "\n});\n"),
            "const hideTileTip = () => {}, hideRoute = () => {}, tileTipVisible = false;",
            cut('cv.addEventListener("mouseleave"', "\n});\n"),
            f"const STEPS = {json.dumps(steps)};", TAPS))
        done = subprocess.run(["node", "-"], input=code, text=True, capture_output=True)
        self.assertEqual(done.returncode, 0, done.stderr[-3000:])
        return json.loads(done.stdout)

    def test_the_first_tap_shows_the_blow_and_the_second_strikes(self):
        first, second = self.tap({"by": "touch", "at": [1, 0]}, {"by": "touch", "at": [1, 0]})
        self.assertEqual((first["sent"], first["hints"]), ([], []))
        self.assertIn(">Attack</button>", first["card"])
        self.assertEqual((second["sent"], second["card"]), (["attack"], ""))

    def test_a_blow_without_a_card_says_the_words_alone(self):
        first, second = self.tap({"by": "touch", "at": [3, 0]}, {"by": "touch", "at": [3, 0]})
        self.assertEqual((first["sent"], first["hints"], first["card"]), ([], ["Tap again to attack"], ""))
        self.assertEqual(second["sent"], ["theological_attack"])

    def test_an_encampment_has_a_card_with_its_own_words(self):
        walls = {"defender_walls": 100, "defender_walls_max": 100, "walls_lost": 5, "walls_low": 4, "walls_high": 5,
                 "damage_dealt": 1, "dealt_low": 1, "dealt_high": 1}
        for fort, words in (
                (walls, "The walls hold: break their 100 health first"),
                ({"defender_hp": 20}, "This breaks in and pillages it"),
                ({"defender_hp": 30}, "This could break in and pillage it"),
                ({"defender_hp": 0, "damage_dealt": 0, "dealt_low": 0, "dealt_high": 0, "damage_taken": 0, "taken_low": 0, "taken_high": 0},
                 "Nobody defends it: this pillages it"),
                ({"defender_hp": 0, "ranged": True, "damage_dealt": 0, "dealt_low": 0, "dealt_high": 0, "damage_taken": 0, "taken_low": 0,
                  "taken_high": 0}, "Nobody is left in it to shoot: send a melee unit in")):
            first, second = self.tap({"by": "touch", "at": [2, 0]}, {"by": "touch", "at": [2, 0]}, fort=fort)
            self.assertEqual((first["sent"], first["hints"]), ([], []), words)
            self.assertIn(words, first["card"])
            self.assertNotIn("city", first["card"])
            self.assertEqual(second["sent"], ["attack"])

    def test_another_tap_or_a_wound_between_asks_again(self):
        between = {"by": "touch", "at": [2, 0]}
        steps = self.tap({"by": "touch", "at": [1, 0]}, between, {"by": "touch", "at": [1, 0]}, {"set": {"hp": 60}}, {"by": "touch", "at": [1, 0]})
        self.assertTrue(steps.pop(3), "a wound puts the card away")
        self.assertEqual([step["sent"] for step in steps], [[], [], [], []])

    def test_the_card_has_the_order_as_a_button_and_takes_the_other_taps_on_it(self):
        first, beside, pressed = self.tap({"by": "touch", "at": [1, 0]}, {"press": "beside"}, {"press": "button"})
        self.assertEqual((beside["sent"], beside["card"]), ([], first["card"]))
        self.assertEqual((pressed["sent"], pressed["card"]), (["attack"], ""))
        page = (pathlib.Path(__file__).resolve().parents[1] / "web/index.html").read_text(encoding="utf-8")
        self.assertIn("#combat-forecast.by-finger { pointer-events: auto; }", page)

    def test_a_walk_is_still_one_tap_and_a_mouse_is_told_the_right_button(self):
        self.assertEqual(self.tap({"by": "touch", "at": [0, 1]})[0]["sent"], ["move_to"])
        clicked = self.tap({"by": "mouse", "at": [1, 0]})[0]
        self.assertEqual((clicked["sent"], clicked["hints"]), ([], ["Right-click to attack"]))


@unittest.skipUnless(shutil.which("node"), "needs node to run the page's code")
class TheTileBox(unittest.TestCase):
    def test_it_never_opens_over_the_attack_card_or_past_the_window(self):
        code = "\n".join(("""
const tip = {offsetWidth: 280, offsetHeight: 300, style: {}}, card = {hidden: false}, document = {getElementById: () => card};
let roof = 0;
const window = {innerWidth: 1280, innerHeight: 800}, cv = {getBoundingClientRect: () => ({top: roof})};""", cut("function placeTileTip(clientX, clientY) {", "\n}\n"), """
const at = (x, y, blow) => { card.hidden = !blow; card.getBoundingClientRect = () => blow; placeTileTip(x, y); return [parseInt(tip.style.left), parseInt(tip.style.top)]; };
const low = {left: 430, right: 850, top: 520, bottom: 680}, high = {left: 430, right: 850, top: 200, bottom: 700}, wide = {left: 600, right: 1270, top: 200, bottom: 700};
console.log(JSON.stringify([at(700, 100), at(700, 700), at(1270, 100), at(700, 100, low), at(700, 480, low), at(700, 480, high), at(700, 480, wide),
  (roof = 230, at(700, 480, low)), at(700, 780)]));"""))
        done = subprocess.run(["node", "-"], input=code, text=True, capture_output=True)
        self.assertEqual(done.returncode, 0, done.stderr[-3000:])
        self.assertEqual(json.loads(done.stdout), [
            [716, 116], [716, 492], [990, 116],  # no card: by the pointer, inside the window
            [716, 116],                          # a card it does not touch
            [716, 212], [858, 492], [312, 492],  # above the card, right of it, left of it
            [858, 492], [716, 492],              # a header over the map leaves no room above
        ])


STRIKES = """
const seen = [], line = {dataset: {}, textContent: ""}, document = {querySelectorAll: () => [line]};
const key = p => p[0] + "," + p[1], escapeAttr = text => text, titleCase = text => text, legalFor = () => [];
let forecast = null;
const fetchJSON = async (path, {body}) => { seen.push([path, JSON.parse(body)]); return {forecast}; };
const state = {seed: 1, turn: 5, units: [{id: 3, owner: 2, type: "warrior", pos: [1, 0], hp: 60}],
  legal_actions: [{type: "city_strike", city: 9, target: [1, 0]}, {type: "city_strike", city: 8, target: [1, 0]}]};
"""


@unittest.skipUnless(shutil.which("node"), "needs node to run the page's code")
class ACitysOwnStrike(unittest.TestCase):
    def test_its_button_says_what_it_would_do_and_asks_the_engine_once(self):
        code = "\n".join((STRIKES, cut("const strikeOdds = new Map();", "// Strikes the city itself can fire."),
                          cut("function cityStrikeButtons(cityId) {", "\n}\n"), """
(async () => {
  const words = [[24, 35], [50, 70], [60, 80], [30, 30]].map(([dealt_low, dealt_high]) => strikeOddsWords({defender_hp: 60, dealt_low, dealt_high}));
  forecast = {defender_hp: 60, dealt_low: 24, dealt_high: 35};
  const before = cityStrikeButtons(9);
  line.dataset.ask = before.match(/data-ask="(.*?)">/)[1];
  await new Promise(done => setTimeout(done, 5));
  const after = cityStrikeButtons(9);
  state.units[0].hp = 40; cityStrikeButtons(9);
  console.log(JSON.stringify({words, before, after, line: line.textContent, seen}));
})();"""))
        done = subprocess.run(["node", "-"], input=code, text=True, capture_output=True)
        self.assertEqual(done.returncode, 0, done.stderr[-3000:])
        out = json.loads(done.stdout)
        self.assertEqual(out["words"], ["health 60 → 25–36", "health 60 → 0–10, could kill it", "kills it", "health 60 → 30"])
        self.assertNotIn("health", out["before"])
        self.assertIn("health 60 → 25–36</small></button>", out["after"])
        self.assertEqual(out["line"], "health 60 → 25–36", "the button in view gets its words when the engine answers")
        strike = {"action": {"type": "city_strike", "city": 9, "target": [1, 0]}}
        self.assertEqual(out["seen"], [["/forecast", strike]] * 2, "asked again after a wound, and not before")


@unittest.skipUnless(shutil.which("node"), "needs node to run the page's code")
class AMovePressedForOneUnit(unittest.TestCase):
    """Move pressed for the Warrior, then the Settler picked: the next tap, on the
    Warrior to pick it, sent the Settler there and spent its turn."""

    def test_it_moves_that_unit_and_no_other(self):
        code = "\n".join((
            """const SPEC = false, sent = [], lines = [], key = p => p.join(), TMAP = new Map(), draw = () => {}, flightOrders = () => null;
            const warrior = {id: 2, pos: [0, 0], moves_left: 2, reachable: [[1, 0]]}, settler = {id: 1, pos: [5, 0], moves_left: 2, reachable: [[0, 0], [1, 0]]};
            const state = {turn: 1, legal_actions: []}, send = act => sent.push([act.unit, act.to]), orderTravel = (id, to) => sent.push([id, to]);
            let sel = null, interfaceMode = null, interfaceModeFor = ""; const modeline = () => lines.push(interfaceMode);""",
            cut("function setInterfaceMode(mode) {", "\n}\n"), cut("function dropStaleInterfaceMode() {", "\n}\n"),
            cut("function applyInterfaceMode(pos) {", "\n}\n"),
            """const seen = {}, press = (name, then) => { sel = warrior; state.turn = 1; interfaceMode = null; sent.length = 0; setInterfaceMode("move_to"); then();
              const banner = (dropStaleInterfaceMode(), interfaceMode); seen[name] = [banner, applyInterfaceMode([1, 0]), sent.slice()]; };
            press("the same unit", () => {}); press("another unit", () => { sel = settler; }); press("no unit", () => { sel = null; });
            press("the next turn", () => { state.turn = 2; }); console.log(JSON.stringify(seen));"""))
        done = subprocess.run(["node", "-"], input=code, text=True, capture_output=True)
        self.assertEqual(done.returncode, 0, done.stderr[-3000:])
        self.assertEqual(json.loads(done.stdout), {
            "the same unit": ["move_to", True, [[2, [1, 0]]]],
            "another unit": [None, False, []], "no unit": [None, False, []], "the next turn": [None, False, []]})
        self.assertIn("function drawUbar() {\n  syncSettlerLens();\n  dropStaleInterfaceMode();", APP)


if __name__ == "__main__":
    unittest.main()

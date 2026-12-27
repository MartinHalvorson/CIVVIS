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


# A Warrior at 0,0 with an enemy at 1,0, an Encampment at 2,0 (no card), a
# preacher's quarrel at 3,0 and open ground at 0,1. A tap is at a tile's x, y.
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
const fetchJSON = async (path, {body}) => { const ask = JSON.parse(body); asked.push(ask.target); return {forecast: ask.target[0] !== 1 ? null :
  {ranged: false, attacker_strength: 20, defender_strength: 20, defender_name: "warrior", defender_is_city: false, defender_hp: 100, defender_walls: 0,
   damage_dealt: 30, damage_taken: 30, dealt_low: 24, dealt_high: 35, taken_low: 24, taken_high: 35}}; };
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
    def tap(self, *steps):
        code = "\n".join((
            PAGE,
            cut("const forecastCache = new Map();", "\n// ------------------------------------------------------------ the route ahead"),
            cut("let mapPointerType = \"mouse\";", "\n"),
            cut("cv.addEventListener(\"pointerdown\", event => { mapPointerType", "\n"),
            cut("// The blow the selected unit can strike at a tile", "\nlet mapHintTimer = null;"),
            cut("function issueSelectedUnitOrder(pos) {", "\n}\n"),
            cut('cv.addEventListener("click", ev => {', "\n});\n"),
            "const hideTileTip = () => {}, hideRoute = () => {};",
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
        for x, kind in ((2, "attack"), (3, "theological_attack")):
            first, second = self.tap({"by": "touch", "at": [x, 0]}, {"by": "touch", "at": [x, 0]})
            self.assertEqual((first["sent"], first["hints"], first["card"]), ([], ["Tap again to attack"], ""), kind)
            self.assertEqual(second["sent"], [kind])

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


if __name__ == "__main__":
    unittest.main()

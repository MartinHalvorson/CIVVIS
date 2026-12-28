#!/usr/bin/env python3
"""On a phone, a vote, a dedication and a proposal are answered beside the big button.

    python3 beta/phone_choice_test.py

These three have no screen of their own. The button used to open the command
deck for them, which on a phone covered the game and the button itself, so the
turn could not go on. With the standings open, a unit's orders were covered too. The page's own code for the button runs in Node here.
"""

import json
import pathlib
import re
import shutil
import subprocess
import unittest

WEB = pathlib.Path(__file__).resolve().parents[1] / "web"
APP = (WEB / "assets/app.js").read_text(encoding="utf-8")
PAGE_CSS = (WEB / "index.html").read_text(encoding="utf-8")


def cut(start: str, end: str) -> str:
    at = APP.index(start)
    return APP[at:APP.index(end, at) + len(end)]


STAGE = """
const did = [], marks = {};
const box = id => ({id, innerHTML: "", classList: {
  add: name => did.push(`${id} +${name}`), remove: () => {}, toggle: (name, on) => { marks[name] = on; }}});
const boxes = {actionpanel: box("actionpanel"), actionhead: box("actionhead"), actionoptions: box("actionoptions"), "capture-choice": box("capture-choice")};
const document = {getElementById: id => boxes[id]}, matchMedia = () => ({matches: PHONE}), setTimeout = () => {};
const SPEC = false, turnAdvancePending = false, autoplaying = false, state = {players: [{alive: true}]};
let sel = null, actionHeadHtml = "", actionOptionsHtml = "", kind = null, order = null;
const myUnits = () => [{id: 7, type: "settler", owner: 0}, {id: 8, type: "warrior", owner: 0}];
const unitOrder = unit => unit.type === "warrior" ? "sleep" : order, actionOption = ({name, onclick}) => `${name}|${onclick}`;
const civ6Frame = () => true, gameFinished = () => false, escapeAttr = text => text, publishSoloHeight = () => {}, drawTurnLoop = () => {};
const actionOptionsFor = () => "<button>a choice</button>", send = action => did.push(action.type);
const closeScreens = () => did.push("screens close"), endSitePick = () => did.push("tile choice ends");
const turnBlockers = () => kind ? [{kind, icon: "", label: kind, act: () => did.push("opens")}, ...(kind === "capture" ? [{kind: "units", icon: "", label: "12 units need orders", act: () => did.push("opens")}] : [])] : [];
"""
RUN = """
const seen = {};
for (kind of ["congress", "dedication", "deal", "research", "units", "capture", null]) {
  did.length = 0; paintActionCorner(); advanceTurn();
  seen[kind] = {asks: marks.asks, did: [...did]}; if (kind === "capture") seen.title = actionHeadHtml.match(/action-title">([^<]*)/)[1].trim();
}
kind = null; seen.asleep = {};
for (const [name, held, cities] of [["no city", "sleep", []], ["a city", "sleep", [{owner: 0}]], ["a rival's", "alert", [{owner: 2}]], ["on its way", null, []]]) {
  order = held; state.cities = cities; did.length = 0; paintActionCorner(); advanceTurn();
  seen.asleep[name] = {title: actionHeadHtml.match(/action-title">([^<]*)/)[1], offer: actionOptionsHtml, asks: marks.asks, did: [...did]};
}
console.log(JSON.stringify(seen));
"""


def press(phone: bool) -> dict:
    code = "\n".join([
        f"const PHONE = {json.dumps(phone)};", STAGE, cut("function flashSection(", "\n}\n"),
        cut("const CORNER_CHOICES", "\n}\nfunction advanceTurn(").rsplit("function advanceTurn(", 1)[0],
        cut("function advanceTurn(", "\n}\n"), RUN])
    done = subprocess.run(["node", "-e", code], capture_output=True, text=True, check=False)
    if done.returncode:
        raise AssertionError(done.stderr[-1500:])
    return json.loads(done.stdout)


@unittest.skipUnless(shutil.which("node"), "Node runs the page's own code")
class BigButton(unittest.TestCase):
    def test_a_phone_keeps_the_choice_beside_the_button(self) -> None:
        seen = press(phone=True)
        for kind in ("congress", "dedication", "deal"):
            self.assertEqual(seen[kind], {"asks": True, "did": ["tile choice ends", "screens close", "actionoptions +section-flash"]}, kind)

    def test_a_phone_still_opens_the_screens_that_exist(self) -> None:
        seen = press(phone=True)
        for kind in ("research", "units"):
            self.assertEqual(seen[kind], {"asks": False, "did": ["tile choice ends", "screens close", "opens"]}, kind)

    def test_a_settler_asleep_with_no_city_is_not_a_settled_turn(self) -> None:
        # Seen in a real game: 80 turns of "Nothing is waiting" with no city founded.
        found = {"title": "🏛 Found a city", "offer": "Wake your Settler|wakeUnit(7)", "asks": True, "did": ["end_turn"]}
        settled = {"title": "Nothing is waiting", "offer": "", "asks": False, "did": ["end_turn"]}
        for phone in (True, False):
            self.assertEqual(press(phone)["asleep"], {"no city": found, "a city": settled, "a rival's": found, "on its way": settled})

    def test_a_captured_city_waits_and_a_settled_turn_ends(self) -> None:
        seen = press(phone=True)
        # The button was lit, read "End turn" and did nothing while the corner asked for units' orders.
        self.assertEqual(seen["capture"]["did"], ["screens close", "capture-choice +section-flash"])
        self.assertEqual(seen["title"], "capture")
        button = APP[APP.index("function drawTurnButton() {"):APP.index("// ---------------------------------------------------------- action corner")]
        self.assertIn("  const next = blockers[0];\n  button.classList.toggle(\"blocked\", !!next);\n  button.innerHTML = next", button)
        self.assertNotIn("endTurn", APP[APP.index("function drawCaptureChoice() {"):APP.index("// ---------------------------------------------------------------- renderer")])
        self.assertEqual(seen["null"]["did"], ["end_turn"])

    def test_a_desktop_opens_the_deck_as_before(self) -> None:
        seen = press(phone=False)
        for kind in ("congress", "dedication", "deal", "research"):
            self.assertEqual(seen[kind]["did"], ["tile choice ends", "screens close", "opens"], kind)


class PhoneCorner(unittest.TestCase):
    def test_the_page_shows_the_choices_clear_of_what_covered_them(self) -> None:
        rules = dict(re.findall(r"^    (body\.civ6-frame[^{\n]*asks[^{\n]*) \{ ([^}\n]*) \}$", PAGE_CSS, re.M))
        found = " | ".join(f"{name} => {rule}" for name, rule in rules.items())
        for name, rule in {
            "#actionpanel.asks #actionoptions": "display: grid",
            ".ballot select": "min-height: 44px",
            ":is(#map-controls-dock, #notify)": "display: none",
            "#moments": "top: 8px; z-index: 10",
        }.items():
            self.assertTrue(any(name in key and rule in value for key, value in rules.items()), f"{name}: {found}")

    def test_the_way_back_from_a_choice_of_tile_is_on_the_screen(self) -> None:
        # The words stood in one line, 842 points wide on a screen of 390.
        self.assertRegex(PAGE_CSS, r"\n    #site-pick \{ left: 8px; right: 8px;[^}]*white-space: normal; transform: none; \}")

    def test_a_units_orders_stand_over_the_shortcuts_and_under_the_choices(self) -> None:
        def layer(selector: str, phone: bool) -> int:
            blocks = re.findall(r"\n" + ("    " if phone else "  ") + r"(?:body\.civ6-frame )?" + selector + r" \{([^}]*)\}", PAGE_CSS)
            return next(int(at.group(1)) for at in (re.search(r"z-index: (\d+)", block) for block in blocks) if at)
        shortcuts = max(layer("#hooksbar", False), layer("#launchbar", False))
        self.assertLess(shortcuts, layer("#ubar", True))
        self.assertLess(layer("#ubar", True), layer("#actionpanel", True))


if __name__ == "__main__":
    unittest.main()

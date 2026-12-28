#!/usr/bin/env python3
"""An empty policy slot leads to the cards that fit it, or says there are none.

    python3 beta/policy_slots_test.py

Every empty slot said "Slot a card below", also when no unlocked card fits it.
The cards are under the slots, on a phone a screen further down, and touching
the slot did nothing.
"""

import json
import pathlib
import shutil
import subprocess
import unittest

APP = (pathlib.Path(__file__).resolve().parents[1] / "web" / "assets" / "app.js").read_text(encoding="utf-8")


def part(start: str, end: str) -> str:
    return APP[APP.index(start):APP.index(end, APP.index(start))]


PAGE = """
const out = [], seen = [];
const slots = {agoge: "military", conscription: "military", urban_planning: "economic", strategos: "wildcard"};
const policySlotOf = id => slots[id] || "wildcard";
const card = {scrollIntoView: how => seen.push(how.block), querySelector: () => ({focus: () => seen.push("focus")})};
let found = card;
const document = {querySelector: selector => { seen.push(selector); return found; }};
""" + part("function empireCard(", "function empireAct(") + part("const POLICY_KINDS", "function empireGovernment(")


@unittest.skipUnless(shutil.which("node"), "needs node to run the page's code")
class PolicySlots(unittest.TestCase):
    def play(self, script: str):
        ran = subprocess.run(["node", "-"], input=f"{PAGE}\n{script}\nconsole.log(JSON.stringify(out));",
                             capture_output=True, text=True, check=False)
        self.assertEqual(ran.returncode, 0, ran.stderr)
        return json.loads(ran.stdout)

    def test_a_slot_counts_the_cards_that_fit_it(self):
        words = self.play("""
            const hand = ["agoge", "conscription", "urban_planning", "strategos"];
            for (const kind of POLICY_KINDS) out.push(emptySlotCard(kind, hand, hand));
            out.push(emptySlotCard("military", [], hand));""")
        for said, expected in zip(words, ["2 cards fit ↓", "1 card fits ↓", "No card you have unlocked fits here.",
                                          "4 cards fit ↓", "No card can be changed right now."]):
            self.assertIn(expected, said)
            self.assertEqual("<button" in said, "fit" in expected and "↓" in expected)

    def test_a_press_goes_to_the_first_card_of_that_kind(self):
        self.assertEqual(self.play("""
            showCardsFor("military"); showCardsFor("wildcard"); found = null; showCardsFor("economic"); out.push(...seen);"""),
            ["#empire-body .in-hand.empire-slot-military", "start", "focus",
             "#empire-body .in-hand", "start", "focus", "#empire-body .in-hand.empire-slot-economic"])

    def test_the_government_screen_uses_them(self):
        screen = part("function empireGovernment(", "// `Game::pantheon_faith_cost`")
        self.assertIn("emptySlotCard(frame.kind", screen)
        self.assertIn("cls: `in-hand empire-slot-", screen)
        self.assertNotIn("Slot a card below", APP)


if __name__ == "__main__":
    unittest.main()

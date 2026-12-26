#!/usr/bin/env python3
"""The technology and civics trees say what a boost asks for and a node gives.

Until 2026-12-26 Buttress asked for "2 wonders of any era" and Conservation for
"4 Neighborhood districts": the ruleset's number there is an era, and an
Appeal, not a count (src/game/boosts.rs). Nodes also showed the engine's own
words ("Gdr Armor 10", "Unit Co2 Reduction +50%"). The page's own functions run
in Node here, over every boost of data/ and every effect the Civilopedia words.
"""

import json
import pathlib
import re
import shutil
import subprocess
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[1]
APP = (ROOT / "web" / "assets" / "app.js").read_text(encoding="utf-8")
NAMES = {"walls": "Ancient Walls"}


def cut(start: str, end: str = "\n}\n") -> str:
    at = APP.index(start)
    return APP[at:APP.index(end, at) + len(end)]


@unittest.skipUnless(shutil.which("node"), "needs node to run the page's code")
class TreeWords(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        boosts = {}
        for kind in ("techs", "civics"):
            specs = json.loads((ROOT / "data" / f"{kind}.json").read_text(encoding="utf-8"))
            boosts.update({key: {"boost": spec["boost"]} for key, spec in specs.items() if spec.get("boost")})
        pedia = (ROOT / "crates" / "civvis-rules" / "src" / "pedia" / "work.rs").read_text(encoding="utf-8")
        pedia = pedia[pedia.index('("harvest_farm_resources"'):]
        cls.effects = re.findall(r'\("([a-z_0-9]+)",\s*"((?:[^"\\]|\\.)*)"\)', pedia)
        page = "\n".join((
            f"const NAMES = {json.dumps(NAMES)}, boosts = {json.dumps(boosts)}, keys = {json.dumps([key for key, _ in cls.effects])};",
            'const titleCase = word => NAMES[word] || String(word).replaceAll("_", " ").replace(/\\b\\w/g, c => c.toUpperCase());',
            cut("const ERA_NAMES", "];\n"), cut("function boostPlural(", "\nconst BOOST_PHRASES").rsplit("\n", 1)[0],
            cut("const BOOST_PHRASES", "\n};\n"), cut("const BOOST_FAMILIES", "\n];\n"), cut("function boostRequirement("),
            cut("const TREE_ABILITY_TEXT", "\n};\n"), cut("const TREE_ABILITY_UNSAID", ";\n"),
            cut("const TREE_ABILITY_COUNTS", "\n};\n"), cut("function treeAbilityText("),
            "console.log(JSON.stringify({asks: Object.fromEntries(Object.entries(boosts).map(([key, spec]) => [key, boostRequirement(spec)])),"
            " gives: Object.fromEntries(keys.map(key => [key, TREE_ABILITY_UNSAID.has(key) ? '' : treeAbilityText(key, 2)]))}));"))
        done = subprocess.run(["node", "-e", page], capture_output=True, text=True, timeout=60)
        if done.returncode:
            raise AssertionError(done.stderr[-2000:])
        cls.said = json.loads(done.stdout)

    def test_a_number_that_is_no_count_is_not_read_as_one(self):
        asks = self.said["asks"]
        # The row's number counts eras from 1, Ancient (`Boosts.NumItems`).
        self.assertEqual(asks["buttress"], "Build a Classical era or later wonder")
        self.assertEqual(asks["flight"], "Build an Industrial era or later wonder")
        self.assertEqual(asks["conservation"], "Have a Neighborhood district with Breathtaking Appeal")
        self.assertEqual(asks["chemistry"], "Have a level 2 alliance")
        # A government's tier, never the slots the shipped text counts.
        self.assertEqual(asks["castles"], "Adopt Monarchy, Merchant Republic or Theocracy")
        self.assertEqual(asks["computers"], "Adopt Communism, Democracy or Fascism")

    def test_the_boosts_are_english(self):
        asks = self.said["asks"]
        for key, words in (("metal_casting", "Own 2 Crossbowmen"), ("replaceable_parts", "Own 3 Line Infantry"),
                           ("engineering", "Build Ancient Walls"), ("steel", "Own an Ironclad and improve Coal"),
                           ("corporate_libertarianism", "Improve a Uranium resource"), ("printing", "Build 2 Universities"),
                           ("celestial_navigation", "Build 2 Fishing Boats on resources"), ("stirrups", "Complete the Feudalism civic"),
                           ("mathematics", "Build 3 different specialty districts")):
            self.assertEqual(asks[key], words)
        for key, words in asks.items():
            self.assertNotRegex(words, r"mans\b|[a-z]_[a-z]|undefined|·|\ba [AEIO]|\ban [^AEIOaeiou]", key)

    def test_a_node_gives_no_engine_word(self):
        self.assertGreater(len(self.effects), 40)
        for key, words in self.said["gives"].items():
            self.assertNotRegex(words, r"\bGdr\b|Co2|Pct|Per Completion|Adjacency|undefined|\{\}", key)


if __name__ == "__main__":
    unittest.main()

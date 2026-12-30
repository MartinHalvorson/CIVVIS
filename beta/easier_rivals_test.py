#!/usr/bin/env python3
"""Create game says who the rivals are, and names the simple ones for a first game.

    python3 beta/easier_rivals_test.py

At Settler the page said "Forgiving", and our own agents, who play their best at
every level, had won 12 games of 12 against a simple player by turn 148. The page's
own code runs in Node here.
"""

import json
import pathlib
import shutil
import subprocess
import unittest

ROOT = pathlib.Path(__file__).resolve().parents[1]
DOOR = (ROOT / "web" / "assets" / "app_frontdoor.js").read_text(encoding="utf-8")
PAGE = (ROOT / "web" / "index.html").read_text(encoding="utf-8")
LEVELS = json.loads((ROOT / "data" / "difficulties.json").read_text(encoding="utf-8"))


def cut(start: str, end: str) -> str:
    at = DOOR.index(start)
    return DOOR[at:DOOR.index(end, at)]


@unittest.skipUnless(shutil.which("node"), "needs node to run the page's code")
class EasierRivals(unittest.TestCase):
    def say(self, *asks: str):
        script = f"""
const RULES = {{difficulties: {json.dumps(LEVELS)}, strategies: [
  {{name: "siege", username: "SiegeTheDay", blurb: "Comes for your capital."}},
  {{name: "wheels", username: "TrainingWheels", blurb: "A simple scripted opponent for a first game."}}]}};
const FD_ESCAPE = text => String(text);
{cut("function fdDifficultyNote", "function fdSelectOptions")}
console.log(JSON.stringify([{", ".join(asks)}]));"""
        ran = subprocess.run(["node", "-"], input=script, capture_output=True, text=True, check=False)
        self.assertEqual(ran.returncode, 0, ran.stderr)
        return json.loads(ran.stdout)

    def test_an_easy_level_does_not_promise_easy_rivals(self):
        settler, prince, deity = self.say('fdDifficultyNote("settler")', 'fdDifficultyNote("prince")', 'fdDifficultyNote("deity")')
        self.assertEqual(settler, "Your units fight at +3 strength. The rivals get no help, and play as well as at any other level.")
        self.assertIn("+10% unit XP", prince)
        self.assertIn("Rivals get +100% production & gold", deity)
        self.assertIn("+50% unit XP", deity)

    def test_the_agent_for_a_first_game_is_named_and_can_be_picked(self):
        easy, hard, picked, gone = self.say(
            'fdRivalsNote("", "settler")', 'fdRivalsNote("", "king")', 'fdRivalsNote("wheels", "settler")', '(RULES.strategies = [], fdRivalsNote("", "settler"))')
        self.assertIn('id="fd-first-rivals">TrainingWheels</button>', easy)
        self.assertEqual(hard, "Each rival goes for a victory of its own and plays as well as it can.")
        self.assertEqual(picked, "A simple scripted opponent for a first game.")
        self.assertEqual(gone, hard)

    def test_create_game_has_the_choice(self):
        self.assertIn('<select id="fd-rivals"></select>', PAGE)
        self.assertIn('["fd-rivals", "rivalstrategy"]', DOOR)
        self.assertIn('id: "wheels",', (ROOT / "src" / "strategies.rs").read_text(encoding="utf-8"))


if __name__ == "__main__":
    unittest.main()

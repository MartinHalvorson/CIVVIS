"""A game somebody plays is not ended by one click.

To watch a civilization puts a Civ AI in the player's seat for good. In the AI Debugger every figure
of the standings did that, with no word of it: ten seconds after a click on the Score the game stood
on turn 150 and its timeline was gone. The page's own functions run in Node."""
import json
import re
import shutil
import subprocess
import unittest
from pathlib import Path

ASSETS = Path(__file__).resolve().parent.parent / "web/assets"
APP, SETUP, STANDINGS, DEBUGGER = ((ASSETS / f"app{name}.js").read_text(encoding="utf-8") for name in ("", "_setup", "_standings", "_debugger"))


def function(text, name):
    at = text.index(f"function {name}(")
    return text[at:text.index("\n}\n", at) + 3]


def run(script):
    done = subprocess.run(["node", "-"], input=script, capture_output=True, text=True, encoding="utf-8", timeout=60)
    if done.returncode:
        raise AssertionError(done.stderr)
    return json.loads(done.stdout)


@unittest.skipUnless(shutil.which("node"), "needs Node")
class KeepYourGame(unittest.TestCase):
    def test_the_first_press_warns_and_the_second_hands_the_game_over(self):
        asks = SETUP[SETUP.index("const WATCH_ASKED_MS"):SETUP.index("async function spectatePlayer(")]
        out = run("let SPEC = false, now = 20; const performance = {now: () => now}, said = [], sayAtPress = words => said.push(words);\n" + asks + """
          const steps = [givesUpTheSeat()]; now += 5000; steps.push(givesUpTheSeat());
          now += 60000; steps.push(givesUpTheSeat()); SPEC = true; steps.push(givesUpTheSeat()); console.log(JSON.stringify([steps, said]));""")
        self.assertEqual(out, [[False, True, False, True], ["Watching ends your game: a Civ AI takes your place for good. Press again to do it"] * 2])
        self.assertIn("if (!givesUpTheSeat()) { syncViewPlayer(); return; }", function(SETUP, "spectatePlayer"))

    def test_a_figure_of_the_standings_opens_the_dossier_of_a_game_being_played(self):
        self.assertIn('const answers = SPEC ? "watch" : "dossier"', APP)
        self.assertIn('data-hud-action="${answers}"', APP)
        self.assertIn(': SPEC ? [`data-hud-action="watch"`', STANDINGS)

    def test_a_name_in_the_war_log_goes_to_a_capital_the_player_knows(self):
        link = """let SPEC = false; const state = {players: [{civ: "Rome"}, {civ: "Netherlands"}, {civ: "Kabul", is_minor: true}]}, empireCapital = id => id ? {pos: [1, 1]} : null;
          const civPossessive = civ => civ + (civ.endsWith("s") ? "'" : "'s"), warPartyName = id => `Player ${id}`;\n""" + function(APP, "warCapitalLink") + function(APP, "warEntityLink")
        unknown, known, watched, minor = run(link + "const out = [warEntityLink(0), warEntityLink(1)]; SPEC = true; console.log(JSON.stringify([...out, warEntityLink(1), warEntityLink(2)]));")
        self.assertEqual(unknown, "Rome")
        self.assertRegex(known, r'onclick="focusCapital\(1\)" title="Go to Netherlands\' capital"')
        self.assertIn('onclick="spectatePlayer(1)"', watched)
        # Nobody watches from a city-state.
        self.assertIn('class="war-entity-link city-state" onclick="focusCapital(2)" title="Go to Kabul\'s capital"', minor)

    def test_the_debugger_says_in_words_what_the_engine_turned_down(self):
        words = "const debugReadName = key => ({score: 'Score'})[key] || key;\n" + function(DEBUGGER, "debugRefusalWords") + function(DEBUGGER, "debugFailureWords")
        said = run(words + """console.log(JSON.stringify([...["score < needs a number to hold it to", "this game has no turn left to play",
          "the rivals are playing; go back to the top of the turn, or let the round finish", "no save point has that id"].map(debugRefusalWords),
          debugFailureWords({name: "AbortError", message: "signal is aborted without reason"}), debugFailureWords(new Error("no answer"))]));""")
        self.assertEqual(said, ['Type the number to compare "Score" with, then add it again', "This game is over: no turns are left to play",
                                "The other civilizations are still playing this turn. Let them finish, or go back to its start", "No save point has that id",
                                "The game took too long to answer. Try that again", "That did not work: no answer"])
        self.assertFalse(re.search(r"could not \$\{body\.op\}", DEBUGGER))


if __name__ == "__main__":
    unittest.main()

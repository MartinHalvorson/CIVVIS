"""Whoever plays a game sees it through their own civilization, and keeps it.

To watch a civilization puts a Civ AI in the player's seat for good. In the AI Debugger every figure
of the standings did that, with no word of it: ten seconds after a click on the Score the game stood
on turn 150 and its timeline was gone. Since 2027-01-01 nobody watches another civilization while they
play, here or beside a Civilization VI game (operator: "while I am playing civ i should not be able to
watch as the other civs"). The page's own functions run in Node."""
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
    def test_whoever_plays_is_offered_no_other_view(self):
        page = """let SPEC = false, state = null; const escapeAttr = String, said = [], asked = [];
          const syncViewPlayer = () => {}, sayAtPress = words => said.push(words), clearTimeout = () => {}; let viewChanging = false, specTimer = null;
          const fetchJSON = async (path, options) => { asked.push(options.body); return {turn: 1}; }, render = () => {}, scheduleSpec = () => {}, cityTextSprites = {};
          const empireCapital = () => ({pos: [1, 1]}), civPossessive = civ => `${civ}'s`, warPartyName = String;\n""" + \
            function(APP, "mayWatch") + function(APP, "playerHudColumnHead") + function(APP, "warCapitalLink") + function(APP, "warEntityLink") + \
            SETUP[SETUP.index("const WATCH_ASKED_MS"):SETUP.index('document.getElementById("viewplayer")')]
        out = run(page + """(async () => {
          const look = async (spec, own) => { SPEC = spec; asked.length = said.length = 0;
            state = {view_player: 0, players: [{civ: "Rome"}, {civ: "Maya"}], ...(own === undefined ? {} : {own_seat_only: own})};
            await spectatePlayer(1); await spectatePlayer(null);
            return [mayWatch(), playerHudColumnHead({key: "watch"}, 0, []).includes("data-hud-action"), warEntityLink(1).includes("spectatePlayer"), asked.length, said.length]; };
          console.log(JSON.stringify([await look(false, true), await look(true, true), await look(true), await look(false, false)])); })();""")
        nothing = [False, False, False, 0, 0]
        self.assertEqual(out[:2], [nothing, nothing], "a game played here, and one played in Civilization VI")
        self.assertEqual(out[2], [True, True, True, 2, 0], "a watched world watches anybody")
        # A game that is over: the first press warns, the second goes.
        self.assertEqual(out[3], [True, True, False, 1, 1])

    def test_the_standings_keep_their_war_mark(self):
        """The Watch-as button was the one mark of a war (operator, 2026-12-03: "always" visible)."""
        cell = APP[APP.index('case "watch":\n'):APP.index('case "player":\n')]
        out = run("let own = true; const mayWatch = () => !own, p = {id: 1, civ: 'Maya', alive: true}, relation = 'Neutral standing', watchTitle = 'w', escapeAttr = String;\n"
                  "const mark = atWar => { switch ('watch') {" + cell + "} };\n"
                  "const out = [mark(true), mark(false)]; own = false; console.log(JSON.stringify([...out, mark(true)]));")
        self.assertEqual(out[0], '<span class="watch-as-link war-mark" data-hud-col="watch">At war</span>')
        self.assertEqual(out[1], '<span class="war-mark" data-hud-col="watch" title="Neutral standing">–</span>')
        self.assertIn('data-hud-action="watch"', out[2])
        self.assertIn('setDisp("view-player-row", mayWatch() ? "" : "none");', APP)
        self.assertIn('(mayWatch() ? `<button class="dossier-btn" data-hud-action="watch"', APP)

    def test_after_the_game_the_first_press_warns_and_the_second_goes(self):
        asks = SETUP[SETUP.index("const WATCH_ASKED_MS"):SETUP.index("async function spectatePlayer(")]
        out = run("let SPEC = false, now = 20; const performance = {now: () => now}, said = [], sayAtPress = words => said.push(words);\n" + asks + """
          const steps = [givesUpTheSeat()]; now += 5000; steps.push(givesUpTheSeat());
          now += 60000; steps.push(givesUpTheSeat()); SPEC = true; steps.push(givesUpTheSeat()); console.log(JSON.stringify([steps, said]));""")
        self.assertEqual(out, [[False, True, False, True], ["Watching leaves your game for good. Press again to do it"] * 2])
        self.assertIn("if (!givesUpTheSeat()) { syncViewPlayer(); return; }", function(SETUP, "spectatePlayer"))

    def test_a_figure_of_the_standings_opens_the_dossier_of_a_game_being_played(self):
        self.assertIn('const watches = SPEC && mayWatch(), answers = watches ? "watch" : "dossier"', APP)
        self.assertIn('data-hud-action="${answers}"', APP)
        self.assertIn(': SPEC && mayWatch() ? [`data-hud-action="watch"`', STANDINGS)

    def test_a_name_in_the_war_log_goes_to_a_capital_the_player_knows(self):
        link = """let SPEC = false; const state = {players: [{civ: "Rome"}, {civ: "Netherlands"}, {civ: "Kabul", is_minor: true}]}, empireCapital = id => id ? {pos: [1, 1]} : null, mayWatch = () => true;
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

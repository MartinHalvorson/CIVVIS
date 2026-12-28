#!/usr/bin/env python3
"""What happens to a player, and what their own orders do, is announced once.

    python3 beta/news_of_the_turn_test.py

The page asked for events dated later than the last turn it had seen. A rival
moves in the turn the player has just ended and an order is answered in its own
turn, so none of those was news: a city founded or lost had a banner that never
came. A Rock Band's concert is one of them. The page's own code runs in Node.
"""

import json
import pathlib
import shutil
import subprocess
import unittest

ASSETS = pathlib.Path(__file__).resolve().parents[1] / "web" / "assets"
APP, MOMENTS = ((ASSETS / name).read_text(encoding="utf-8") for name in ("app.js", "app_moments.js"))


def cut(source: str, start: str, end: str) -> str:
    at = source.index(start)
    return source[at:source.index(end, at)]


PAGE = "\n".join((
    """
let noticeSeenTurn = 0, loopTurn = null, sitePick = null, sel = 1, selCity = null, noticeLog = [], SPEC = false;
let autoplaying = false, knownLaws = null;
const noticeDismissed = new Set(), NOTICE_LIFE = 3, NOTICE_ICONS = {}, NOTICE_TONES = {}, shown = [];
const nothing = () => {}, congressLaws = () => [], titleCase = text => text, debuggerView = () => false;
const refreshSaves = nothing, playSound = nothing, drawTurnLoop = nothing, restoreCityQueues = nothing;
const resumeAllTravel = nothing, resumeCityQueues = nothing, followStudyPlan = nothing;
const tellLosses = () => [], raceMoments = () => [], momentUnlocks = () => "", rivalMoments = () => [], boostMoments = () => [];
const dropOldNews = () => {}; const showNextMoment = () => { while (momentQueue.length) { const m = momentQueue.shift(); shown.push([m.kicker, m.name, m.note]); } };
const setTimeout = nothing;
""",
    cut(MOMENTS, "const MOMENT_PER_TURN", "const SOUND_PREFERENCE_KEY"),
    cut(MOMENTS, "const MOMENT_KINDS = [", "// What a technology or civic unlocks"),
    cut(MOMENTS, "function momentFrom(event) {", "// Who the player has met"),
    cut(MOMENTS, "let eventsHeard", "// What rivals, storms and unrest did"),
    cut(MOMENTS, "const momentQueue", "let momentsShowing"),
    cut(MOMENTS, "function announceMoments(events) {", "// The game in figures."),
    cut(APP, "function captureTurnNotices() {", "function focusSection(id) {"),
    cut(APP, "function openTurnIfNew() {", "function togglePanel("),
    """
const events = [];
let state = null;
const happens = (turn, category, text) => events.push({turn, category, text, player: 0, pos: [1, 1]});
// A picture of the world arrives: what is announced with it, and the notices it leaves.
const picture = turn => {
  state = {turn, seed: 7, events: events.slice(), players: [{civ: "Persia"}]};
  shown.length = 0; openTurnIfNew();
  return {banners: shown.slice(), notices: noticeLog.map(n => n.label)};
};
"""))


@unittest.skipUnless(shutil.which("node"), "needs node to run the page's code")
class NewsOfTheTurn(unittest.TestCase):
    def play(self, script: str):
        ran = subprocess.run(["node", "-"], input=f"{PAGE}\nconst out = [];\n{script}\nconsole.log(JSON.stringify(out));",
                             capture_output=True, text=True, check=False)
        self.assertEqual(ran.returncode, 0, ran.stderr)
        return json.loads(ran.stdout)

    def test_an_order_is_announced_as_it_is_given_and_only_then(self):
        opened, founded, again, later = self.play("""
            out.push(picture(5));
            happens(5, "Cities", "Persia founded Susa"); out.push(picture(5));
            out.push(picture(5)); out.push(picture(6));""")
        self.assertEqual(opened["banners"], [])
        self.assertEqual(founded["banners"], [["City founded", "Susa", ""]])
        self.assertEqual(again["banners"] + later["banners"], [])
        # A player's own deed is no notice at the opening of the next turn.
        self.assertEqual(later["notices"], [])

    def test_what_a_rival_did_after_the_turn_was_ended_is_news(self):
        opened, after, later = self.play("""
            out.push(picture(5));
            happens(5, "War", "Rome captured Susa from Persia"); happens(6, "Science", "Persia researched Mining");
            out.push(picture(6)); out.push(picture(7));""")
        self.assertEqual([kicker for kicker, *_ in after["banners"]], ["City lost", "Technology researched"])
        self.assertEqual(after["notices"], ["Rome captured Susa from Persia", "Persia researched Mining"])
        self.assertEqual(later["banners"], [])

    def test_a_loaded_game_does_not_retell_its_past(self):
        (opened,) = self.play("""
            happens(3, "Cities", "Persia founded Susa"); happens(9, "Science", "Persia researched Mining");
            out.push(picture(9));""")
        self.assertEqual(opened["banners"], [["Technology researched", "Mining", ""]])

    def test_a_concert_reads_right_to_the_band_and_to_its_host(self):
        ours, theirs = self.play("""
            picture(5);
            happens(5, "Culture", "Persia played a concert in Rome: 3000 Tourism, 2 more tourists from Rome. 100 albums sold");
            out.push(picture(5));
            happens(5, "Culture", "Spain played a concert in Susa: 1500 Tourism, 1 more tourist from Persia. The band broke up");
            out.push(picture(6));""")
        self.assertEqual(ours["banners"], [["Your concert", "Rome", "3000 Tourism, 2 more tourists from Rome. 100 albums sold"]])
        self.assertEqual(theirs["banners"], [["A rival's concert", "Spain in Susa",
                                              "1500 Tourism, 1 more tourist from Persia. The band broke up"]])

    def test_the_engine_says_what_the_banner_reads(self):
        actions = (ASSETS.parents[1] / "src" / "game" / "actions.rs").read_text(encoding="utf-8")
        self.assertIn('"{player_civ} played a concert in {city}: {tourism} Tourism, {tourists}. {band}"', actions)


if __name__ == "__main__":
    unittest.main()

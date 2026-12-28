#!/usr/bin/env python3
"""A player is warned when a rival comes close to winning.

    python3 beta/rival_near_victory_test.py

Ten of twelve games played to the end were won by a rival's religion, and the
page had not said a word before the result. Its own code runs in Node here.
"""

import json
import pathlib
import shutil
import subprocess
import unittest

ASSETS = pathlib.Path(__file__).resolve().parents[1] / "web" / "assets"
MOMENTS = (ASSETS / "app_moments.js").read_text(encoding="utf-8")
APP = (ASSETS / "app.js").read_text(encoding="utf-8")


def cut(start: str, end: str) -> str:
    at = MOMENTS.index(start)
    return MOMENTS[at:MOMENTS.index(end, at)]


PAGE = """
let state = null, battlefield = false, done = false;
const SPEC = false, log = [], out = [];
const watchingBattlefield = () => battlefield, gameFinished = () => done, drawEvents = () => {};
const addEvent = (icon, text) => log.push(text), escapeAttr = text => text;
""" + cut("function foreignFaith", "// A boost lands") + cut("function onTeam", "function teamOf") + """
const far = () => ({religious: {converted: 1, target: 6}, science: {projects: 0, project_target: 4, distance: 0, distance_target: 25, speed: 0},
  culture: {tourists: 3, target: 60}, diplomatic: {points: 2, target: 20}, domination: {capitals: 1, target: 6}, score: {points: 300}});
const player = (id, civ, more = {}, about = {}) => {
  const victories = far();
  for (const [lane, change] of Object.entries(more)) Object.assign(victories[lane], change);
  return {id, civ, met: true, alive: true, team: null, victories, ...about};
};
const world = (rivals, about = {}) => (state = {seed: 7, turn: 120, turn_limit: 250, required_victory_types: 1,
  players: [player(0, "China"), ...rivals, player(9, "Kabul", {}, {is_minor: true})], ...about});
const names = () => raceMoments().map(moment => moment.name);
"""


@unittest.skipUnless(shutil.which("node"), "needs node to run the page's code")
class RivalNearVictory(unittest.TestCase):
    def test_the_end_says_how_it_was_won_and_what_stops_it(self):
        ends = {
            "religious": ("religious: {converted: 6}", "Its religion, Islam, leads in every civilization, and in 2 of your 3 cities. What stops it: Missionaries"),
            "science": ("science: {projects: 4, distance: 25}", "It finished the space projects, and the expedition reached another star. What stops it: a Spy"),
            "culture": ("culture: {tourists: 61}", "It drew 61 visiting tourists and needed 60. What stops it: more Culture"),
            "diplomatic": ("diplomatic: {points: 20}", "It reached 20 Diplomatic Victory points. What stops it: votes in the World Congress"),
            "domination": ("domination: {capitals: 6}", "It holds all 6 original Capitals. What stops it: one original Capital"),
            "score": ("score: {points: 900}", "The turns ran out, and its score was the highest: 900 to your 300."),
        }
        told = self.play("".join(
            f"world([player(1, 'Aztec', {{{race}}})], {{victory_type: '{lane}', me: {{religion: 'Taoism'}}, cities: ['Islam', 'Islam', 'Taoism'].map(religion => ({{owner: 0, religion}}))}});"
            "out.push(howItWasWon(state, [1]));" for lane, (race, _) in ends.items()))
        for text, (_, wanted) in zip(told, ends.values()):
            self.assertIn(f'<span class="winner-how">{wanted}', text)

    def test_the_end_says_how_near_the_player_came(self):
        told = self.play("""
            const end = (more, about) => { world([player(1, "Aztec", {religious: {converted: 6}})], {victory_type: "religious", ...about});
              Object.entries(more).forEach(([lane, change]) => Object.assign(state.players[0].victories[lane], change)); return howItWasWon(state, [1]); };
            out.push(end({}), end({culture: {tourists: 30}, science: {projects: 1}}), end({culture: {tourists: 30}}, {victory_conditions: {culture: false}}));
            state.victory_type = "culture"; state.players[0].victories.culture = {tourists: 70, target: 66}; out.push(howItWasWon(state, [0]));
            state.victory_type = "mercy"; out.push(howItWasWon(state, [1]));""")
        self.assertNotIn("nearest", told[0])
        self.assertIn("You were nearest to a Culture Victory: 30 of the 60 tourists it takes.", told[1])
        self.assertNotIn("nearest", told[2])
        flying = self.play("""world([player(1, "Aztec", {science: {projects: 4}})], {victory_type: "science"});
            Object.assign(state.players[0].victories.science, {projects: 4, distance: 1.5}); out.push(howItWasWon(state, [1]));""")
        self.assertIn("nearest to a Science Victory: your expedition had flown 1 of the 25 light-years.", flying[0])
        self.assertEqual(told[3:], ['<span class="winner-how">You drew 70 visiting tourists and needed 66.</span>', ""])
        self.assertIn("${verdict}</span>${howItWasWon(st, winnerIds)}`", APP)

    def play(self, script: str):
        ran = subprocess.run(["node", "-"], input=f"{PAGE}\n{script}\nconsole.log(JSON.stringify(out));",
                             capture_output=True, text=True, check=False)
        self.assertEqual(ran.returncode, 0, ran.stderr)
        return json.loads(ran.stdout)

    def test_each_race_is_told_near_the_end_and_at_the_last_step(self):
        races = {
            "religious: {converted: 3}": [],
            "religious: {converted: 4}": ["Aztec nears a Religious Victory"],
            "religious: {converted: 5}": ["Aztec needs one more civilization"],
            "science: {projects: 1}": [],
            "science: {projects: 2}": ["Aztec nears a Science Victory"],
            "science: {projects: 3}": ["Aztec is one launch from its Science Victory"],
            "science: {projects: 4, distance: 4, speed: 5}": ["Aztec has sent its expedition to another star"],
            "culture: {tourists: 29}": [],
            "culture: {tourists: 30}": ["Aztec is half way to a Culture Victory"],
            "culture: {tourists: 45}": ["Aztec nears a Culture Victory"],
            "diplomatic: {points: 15}": [],
            "diplomatic: {points: 16}": ["Aztec nears a Diplomatic Victory"],
            "diplomatic: {points: 19}": ["Aztec is 1 point from a Diplomatic Victory"],
            "domination: {capitals: 3}": [],
            "domination: {capitals: 4}": ["Aztec nears a Domination Victory"],
        }
        told = self.play("\n".join(f'racesWorld = null; world([player(4, "Aztec", {{{race}}})]); out.push(names());' for race in races))
        self.assertEqual(dict(zip(races, told)), races)

    def test_the_words_say_how_far_and_what_can_stop_it(self):
        (note, log) = self.play("""world([player(4, "Aztec", {religious: {converted: 5}})]); out.push(raceMoments()[0].note, log);""")
        self.assertEqual(note, "Its religion leads in 5 of 6 civilizations and wins the game when it leads in all of them. "
                               "Missionaries of another religion, Inquisitors or a war can stop it.")
        self.assertEqual(log, [f"Aztec needs one more civilization: {note}"])

    def test_a_religion_that_takes_the_players_own_cities_is_told(self):
        # The Aztecs are the only founder among the rivals: the faith is theirs.
        self.assertEqual(self.play("""
            const cities = (theirs, own, none) => [...Array(theirs).fill("Buddhism"), ...Array(own).fill("Hinduism"), ...Array(none).fill(null)].map((religion, id) => ({id, owner: 0, religion}));
            const at = (theirs, own, none, religion = "Hinduism", about = {}) => { world([player(4, "Aztec", {}, {founded_religion_exists: true})], {cities: cities(theirs, own, none), me: {religion}, ...about});
              out.push(raceMoments().map(moment => `${moment.name}. ${moment.note}`)); };
            at(1, 5, 2); at(4, 2, 2); at(5, 1, 2); at(5, 1, 2);
            racesWorld = null; at(4, 0, 0, null); at(4, 0, 0, null, {victory_conditions: {religious: false}});"""),
            [[], ["Buddhism is one city from leading in your civilization. 4 of your 8 cities follow it. With 5 you count toward Aztec's Religious Victory. "
                  "Missionaries from a city that still follows Hinduism can win cities back. One with a Shrine sells them for Faith."],
             ["Buddhism leads in your civilization. 5 of your 8 cities follow it. You now count toward Aztec's Religious Victory. "
              "Missionaries from a city that still follows Hinduism can win cities back. One with a Shrine sells them for Faith."], [],
             ["Buddhism leads in your civilization. 4 of your 4 cities follow it. You now count toward Aztec's Religious Victory. "
              "Missionaries of another religion can win cities back, and in a war your soldiers can condemn its own."], []])

    def test_where_a_missionary_is_sold(self):
        self.assertEqual(self.play("""
            const at = buildings => { state = {me: {religion: "Hinduism"}, cities: [{owner: 0, religion: "Buddhism", buildings: ["shrine"]}, {owner: 0, religion: "Hinduism", buildings}]};
              out.push(foreignFaith.help().split(". ")[1]); };
            at(["monument"]); at(["monument", "shrine"]);"""), ["One with a Shrine sells them for Faith.", "Buy them there with Faith."])

    def test_the_last_civilization_standing_is_told_it_is(self):
        self.assertEqual(self.play("""
            const at = (theirs, all, more = {}) => { racesWorld = null; world([player(4, "Aztec", {religious: {converted: 5}}, {founded_religion_exists: true}), player(5, "Japan", {}, more)],
              {cities: Array.from({length: all}, (_, id) => ({id, owner: 0, religion: id < theirs ? "Buddhism" : null})), me: {religion: null}});
              out.push(raceMoments().map(moment => `${moment.name}. ${moment.note.split(". ").slice(0, 2).join(". ")}`)); };
            at(3, 8); at(0, 8); at(3, 8, {founded_religion_exists: true});"""),
            [["Only your cities stand in Aztec's way. Its religion leads in every other civilization. 3 of your 8 cities follow it, and with 5 it wins the game"],
             ["Only your cities stand in Aztec's way. Its religion leads in every other civilization. When it leads in yours too, it wins the game"],
             ["Only your cities stand in Aztec's way. Its religion leads in every other civilization. When it leads in yours too, it wins the game"]])

    def test_a_warning_is_said_once_and_again_at_the_last_step(self):
        self.assertEqual(self.play("""
            const at = points => { world([player(4, "Aztec", {diplomatic: {points}})]); out.push(names().length); };
            at(16); at(17); at(18); at(19); at(16); racesWorld = null; at(19);"""), [1, 0, 1, 0, 0, 1])

    def test_the_nearer_of_two_rivals_is_named(self):
        self.assertEqual(self.play("""world([player(3, "Japan", {culture: {tourists: 31}}), player(4, "Aztec", {culture: {tourists: 44}})]); out.push(names());"""),
                         [["Aztec is half way to a Culture Victory"]])

    def test_who_is_not_named(self):
        self.assertEqual(self.play("""
            const near = {religious: {converted: 5}, science: {projects: 3}};
            world([player(4, "Aztec", near, {met: false, victories: null})]); out.push(names().length);      // not met: not known
            world([player(4, "Aztec", near, {alive: false})]); out.push(names().length);
            world([player(4, "Aztec", near)], {victory_conditions: {religious: false, science: false}}); out.push(names().length);
            world([player(4, "Aztec", near)], {turn_limit: null}); out.push(names().length);                 // played on after the end
            world([player(4, "Aztec", near, {team: 1})]); state.players[0].team = 1; out.push(names().length); // on the player's own team
            done = true; world([player(4, "Aztec", near)]); out.push(names().length); done = false;
            battlefield = true; out.push(names().length); battlefield = false;
            out.push(names().length);"""), [0, 0, 0, 0, 0, 0, 0, 2])

    def test_a_side_is_not_counted_as_its_own_conquest(self):
        # In a duel each side starts with half of the Capitals and its own
        # religion; a team of four in a game of six holds four Capitals.
        self.assertEqual(self.play("""
            world([player(1, "Japan", {religious: {converted: 1, target: 2}, domination: {capitals: 1, target: 2}})]); out.push(names().length);
            world([1, 2, 3, 4].map(id => player(id, `Side ${id}`, {religious: {converted: 0, target: 2}, domination: {capitals: 4}}, {team: 1}))); out.push(names().length);
            world([1, 2, 3, 4].map(id => player(id, `Side ${id}`, {religious: {converted: 1, target: 2}, domination: {capitals: 5}}, {team: 1}))); out.push(names().length);"""),
                         [0, 0, 1])

    def test_a_missionary_for_sale_says_whose_religion_it_spreads(self):
        # It takes the religion of the city that sells it. In a city that has
        # turned to a rival's, the answer to the warning above helps the rival.
        note = APP[APP.index("function soldFaithNote"):APP.index("function itemNote")]
        self.assertEqual(self.play("""
            const titleCase = text => text[0].toUpperCase() + text.slice(1);
            const RULES = {units: {missionary: {class: "religious", religious_spread: 200}, inquisitor: {class: "religious", religious_spread: 0}, warrior: {class: "melee"}}};
            """ + note + """
            const said = (unit, religion, own) => { state = {me: {religion: own}}; out.push(soldFaithNote(unit, {religion}).replace(/<[^>]*>/g, "")); };
            said("missionary", "buddhism", "christianity"); said("missionary", "christianity", "christianity"); said("missionary", "buddhism", null);
            said("inquisitor", "buddhism", "christianity"); said("warrior", "buddhism", "christianity"); said(undefined, "buddhism", null); said("missionary", null, "christianity");"""),
                         ["⚠ spreads Buddhism, not your Christianity", "spreads Christianity", "spreads Buddhism",
                          "⚠ follows Buddhism, not your Christianity", "", "", ""])

    def test_the_last_turns_name_the_leader_on_score(self):
        self.assertEqual(self.play("""
            const at = (turn, points) => { world([player(4, "Aztec", {score: {points}})], {turn}); out.push(names()); };
            at(229, 500); at(230, 200); at(230, 500); at(240, 500); at(246, 500);"""),
                         [[], [], ["The game ends in 20 turns, and Aztec leads"], [], ["The game ends in 4 turns, and Aztec leads"]])


if __name__ == "__main__":
    unittest.main()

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

MOMENTS = (pathlib.Path(__file__).resolve().parents[1] / "web" / "assets" / "app_moments.js").read_text(encoding="utf-8")


def cut(start: str, end: str) -> str:
    at = MOMENTS.index(start)
    return MOMENTS[at:MOMENTS.index(end, at)]


PAGE = """
let state = null, battlefield = false, done = false;
const SPEC = false, log = [], out = [];
const watchingBattlefield = () => battlefield, gameFinished = () => done, drawEvents = () => {};
const addEvent = (icon, text) => log.push(text);
""" + cut("const RACE_WORDS", "// A boost lands") + cut("function onTeam", "function teamOf") + """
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

    def test_the_last_turns_name_the_leader_on_score(self):
        self.assertEqual(self.play("""
            const at = (turn, points) => { world([player(4, "Aztec", {score: {points}})], {turn}); out.push(names()); };
            at(229, 500); at(230, 200); at(230, 500); at(240, 500); at(246, 500);"""),
                         [[], [], ["The game ends in 20 turns, and Aztec leads"], [], ["The game ends in 4 turns, and Aztec leads"]])


if __name__ == "__main__":
    unittest.main()

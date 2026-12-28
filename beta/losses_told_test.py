#!/usr/bin/env python3
"""A player's turn opens with what the others did to them.

    python3 beta/losses_told_test.py

The engine writes down wars and captured cities and nothing smaller. In five
games to about turn 90, none of 9 dead soldiers, 8 lost Settlers, 19 pillaged
tiles, 21 struck cities and 7 cities turned to another faith was told to the
player they happened to. The page compares the board the player left with the
one their next turn opens on. Its own code runs in Node here.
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
let state = null, turnAdvancePending = false, autoplaying = false, watching = false;
let TMAP = new Map();
const key = pos => pos.join(","), titleCase = text => String(text).split("_").map(w => w[0].toUpperCase() + w.slice(1)).join(" ");
const whexDist = (a, b) => Math.abs(a[0] - b[0]) + Math.abs(a[1] - b[1]), debuggerView = () => watching;
const log = [], addEvent = (icon, text, turn, st, important, value, tone, category) => log.push([category, text]), drawEvents = () => {};
const showNextMoment = () => {}; let leaveNews = null;
""" + cut("const LOSS_KINDS", "const momentQueue") + cut("function dropOldNews", "function showNextMoment") + """
const momentQueue = [], out = [];
const base = () => ({seed: 7, turn: 40, me: {religion: "Zoroastrianism", routes: [{origin: 1, dest: 9, ends: 60}, {origin: 1, dest: 2, ends: 41}]},
  cities: [{id: 1, owner: 0, name: "Susa", pos: [5, 5], pop: 6, hp: 200, religion: "Zoroastrianism", loyalty: 60, loyalty_per_turn: -4.5, wall_hp: 100, wall_max: 100,
            food_surplus: 1, queue: [{wonder: "petra"}], wonders: {}, owned_tiles: [[5, 6], [6, 5], [4, 5]]},
           {id: 2, owner: 0, name: "Pasargadae", pos: [30, 5], pop: 3, hp: 200, religion: null, loyalty: 100, loyalty_per_turn: 5, wall_hp: 0, wall_max: 0,
            food_surplus: 1, queue: [{unit: "settler"}], wonders: {}, owned_tiles: []},
           {id: 9, owner: 1, name: "Rome", pos: [9, 9]}],
  units: [{id: 10, owner: 0, type: "man_at_arms", pos: [7, 5]}, {id: 11, owner: 0, type: "archer", pos: [5, 5], levied_until: 41},
          {id: 12, owner: 0, type: "trader", pos: [6, 6]}, {id: 13, owner: 1, type: "legion", pos: [8, 5]}],
  players: [{id: 0, civ: "Persia", alive: true}, {id: 1, civ: "Rome", alive: true, met: true, friend: true, at_war_with_me: false},
            {id: 2, civ: "Kabul", alive: true, met: true, is_minor: true, suzerain: 0, at_war_with_me: false}],
  tiles: [[[5, 6], "farm"], [[6, 5], "mine"], [[4, 5], null, "campus"]].map(([pos, improvement, district = null]) => ({pos, owner: 0, improvement, district, pillaged: false, wonder: null}))});
const draw = (st, opens) => { state = st; TMAP = new Map(st.tiles.map(tile => [key(tile.pos), tile])); return tellLosses(opens); };
const endTurn = change => {
  draw(base(), false);
  const next = base(); next.turn = 41; change(next);
  turnAdvancePending = true; momentQueue.length = log.length = 0;
  const chips = draw(next, true); turnAdvancePending = false;
  return {told: chips.map(chip => chip.detail ? `${chip.label}: ${chip.detail}` : chip.label), banner: momentQueue.map(m => [m.kicker, m.name, m.note]), log: log.slice()};
};
"""


@unittest.skipUnless(shutil.which("node"), "needs node to run the page's code")
class LossesAreTold(unittest.TestCase):
    def play(self, script: str):
        ran = subprocess.run(["node", "-"], input=f"{PAGE}\n{script}\nconsole.log(JSON.stringify(out));",
                             capture_output=True, text=True, check=False)
        self.assertEqual(ran.returncode, 0, ran.stderr)
        return json.loads(ran.stdout)

    def test_each_kind_of_loss_has_its_words(self):
        turns = {
            "Man At Arms lost near Susa": "s => s.units = s.units.filter(u => u.id !== 10)",
            "Susa was attacked: 120 of 200 health": "s => { s.cities[0].hp = 120; s.cities[0].wall_hp = 0; }",
            "The walls of Susa were hit: 35 of 100 left": "s => { s.cities[0].wall_hp = 35; }",
            "Susa may break away: Loyalty 48 of 100, -4.5 a turn": "s => { s.cities[0].loyalty = 48; }",
            "Farm and Campus pillaged at Susa": "s => { s.tiles[0].pillaged = s.tiles[2].pillaged = true; }",
            "Mine destroyed at Susa": "s => { s.tiles[1].improvement = null; }",
            "2 tiles pillaged at Susa: Farm, Farm": 's => { s.tiles[0].pillaged = s.tiles[1].pillaged = true; s.tiles[1].improvement = "farm"; seatLeft.land.get("6,5").what = "farm"; }',
            "Trade Route from Susa to Rome lost: Plundered, or closed by a war": "s => s.me.routes = []",
            "Another civilization finished Petra: Susa was building it": "s => { s.cities[0].queue = []; }",
            "You are no longer Suzerain of Kabul: Rome is now": "s => { s.players[2].suzerain = 1; }",
            "Kabul is at war with you": "s => { s.players[2].at_war_with_me = true; }",
            "Your friendship with Rome has ended": "s => { s.players[1].friend = false; }",
            "Susa now follows Buddhism": 's => { s.cities[0].religion = "Buddhism"; }',
            "Susa no longer follows Zoroastrianism": "s => { s.cities[0].religion = null; }",
            "Susa lost a citizen: It is starving": "s => { s.cities[0].pop = 5; s.cities[0].food_surplus = -2; }",
        }
        played = self.play("\n".join(f"out.push(endTurn({change}));" for change in turns.values()))
        self.assertEqual([turn["told"] for turn in played], [[words] for words in turns])

    def test_a_turn_with_no_loss_says_nothing(self):
        # A levied soldier goes home, a Trade Route runs out, a Settler leaves
        # with a citizen, a rival's soldier is not the player's and Petra is finished.
        (quiet,) = self.play("""out.push(endTurn(s => { s.units = s.units.filter(u => ![11, 13].includes(u.id));
            s.me.routes = s.me.routes.slice(0, 1); s.cities[1].pop = 2; s.cities[1].queue = [];
            s.cities[0].queue = []; s.cities[0].wonders = {petra: [6, 5]}; }));""")
        self.assertEqual(quiet, {"told": [], "banner": [], "log": []})

    def test_one_banner_leads_with_the_worst_and_the_log_has_them_all(self):
        (turn,) = self.play("""out.push(endTurn(s => { s.units = s.units.filter(u => u.id !== 10); s.cities[0].hp = 90; s.cities[0].loyalty = 20;
            s.tiles[0].pillaged = true; s.players[2].suzerain = null; }));""")
        self.assertEqual(turn["banner"], [["Since your last turn", "Man At Arms lost near Susa",
                                           "Susa was attacked · Susa may break away · Farm pillaged at Susa · and 1 more"]])
        self.assertEqual(turn["log"][-1], ["War", "Man At Arms lost near Susa"])
        self.assertEqual(len(turn["log"]), 5)

    def test_gold_running_out_is_told_before_it_costs_units_and_then_as_the_cause(self):
        # A late start's army costs more than its first city earns: 275 Gold at -27 a turn was
        # gone by turn 11, and a unit a turn was then "lost" with no enemy near it.
        turns = self.play("""
            const me = (gold, gold_per_turn) => ({routes: [], gold, gold_per_turn});
            const run = (...purses) => purses.map((purse, i) => { const st = {...base(), turn: 40 + i, me: me(...purse), units: base().units.slice(purse[2] || 0)};
              turnAdvancePending = i > 0; const told = draw(st, i > 0).map(one => `${one.label}: ${one.detail}`); turnAdvancePending = false; return told; }).slice(1);
            out.push(run([180, -27], [153, -27], [126, -27], [99, -27], [72, -27]));   // once, five turns ahead
            out.push(run([20, -27], [0, -27], [0, -27, 1], [0, -4, 1]));
            out.push(run([20, 5], [25, 5]), run([0, 6], [6, 6]));
            draw({...base(), me: me(0, -12)}, false); turnAdvancePending = true; const two = base(); two.turn = 41; two.me = me(0, -12);
            two.units = []; base().units; seatLeft.units.push({id: 14, type: "ranger", pos: [30, 5]}); out.push(draw(two, true).map(one => one.label));""")
        self.assertEqual(turns[0], [[], ["Gold runs out in 5 turns: You lose 27 a turn. With none, units disband"], [], []])
        self.assertEqual(turns[1], [["Out of Gold: Your cities lose Amenities, and at 10 Gold short a unit disbands each turn"],
                                    ["Man At Arms disbanded: no Gold: You were 27 Gold short"], []])
        self.assertEqual(turns[2:4], [[[]], [[]]])
        self.assertEqual(turns[4], ["Man At Arms lost near Susa", "Ranger lost near Pasargadae", "One of them was disbanded: no Gold"])

    def test_the_last_turns_news_leaves_when_the_next_turn_opens(self):
        # Turns ended quickly: "Gold runs out in 5 turns" still stood there two turns after it had.
        (left, waiting) = self.play("""draw(base(), false); let gone = 0;
            leaveNews = () => { gone++; }; momentQueue.push({since: true, name: "Archer lost"}, {name: "City founded"});
            draw({...base(), turn: 41}, false); const kept = gone;     // an order given in the turn takes nothing down
            draw({...base(), turn: 41}, true); out.push([kept, gone], momentQueue.map(moment => moment.name));""")
        self.assertEqual((left, waiting), ([0, 1], ["City founded"]))

    def test_only_the_players_own_end_turn_is_answered(self):
        self.assertEqual(self.play("""
            const lost = st => { st.units = []; return st; }, at = turn => ({...base(), turn});
            draw(at(40), false); out.push(draw(lost(at(41)), true).length);                              // an agent, or the timeline
            turnAdvancePending = true;
            draw(at(40), false); out.push(draw(lost(at(45)), true).length);                              // turns were jumped
            draw(at(40), false); out.push(draw(lost({...at(41), seed: 8}), true).length);                // another world
            draw(at(40), false); draw(lost(at(40)), false); out.push(draw(lost(at(41)), true).length);   // lost in the player's own turn
            draw(at(40), false); out.push(draw(lost(at(41)), true).length);"""), [0, 0, 0, 0, 1])


if __name__ == "__main__":
    unittest.main()

"""The turns and prices the played game shows are the engine's.

A city says when it will grow by the Food its Citizens leave, and not by all it makes.
The map's plate, the Reports list and the city screen each divided what growth needs by the whole harvest: a
city of 9 that makes 32 Food and eats 18 read as growing more than twice as fast as it did, and a starving city
read as growing. The page's own function runs in Node."""
import json
import re
import shutil
import subprocess
import unittest
from pathlib import Path

ASSETS = Path(__file__).resolve().parent.parent / "web/assets"
APP = (ASSETS / "app.js").read_text(encoding="utf-8")
DEBUGGER = (ASSETS / "app_debugger.js").read_text(encoding="utf-8")
MOMENTS = (ASSETS / "app_moments.js").read_text(encoding="utf-8")


def function(name, text=APP):
    at = text.index(f"function {name}(")
    return text[at:text.index("\n}\n", at) + 3]


def run(script):
    done = subprocess.run(["node", "-"], input=script, capture_output=True, text=True, encoding="utf-8", timeout=60)
    if done.returncode:
        raise AssertionError(done.stderr)
    return json.loads(done.stdout)


@unittest.skipUnless(shutil.which("node"), "needs Node")
class Growth(unittest.TestCase):
    def words(self, **city):
        return run(f"{function('cityGrowth')}console.log(JSON.stringify(cityGrowth({json.dumps(city)})))")["words"]

    def test_only_the_food_left_over_grows_a_city(self):
        self.assertEqual(self.words(pop=3, food=2, growth_need=16, yields={"food": 8}, food_surplus=2), "grows in 7 turns")
        self.assertEqual(self.words(pop=9, food=49.6, growth_need=50, yields={"food": 32}, food_surplus=14), "grows in 1 turn")

    def test_a_city_with_nothing_left_does_not_grow_and_a_hungry_one_starves(self):
        self.assertEqual(self.words(pop=2, food=1, growth_need=12, yields={"food": 4}, food_surplus=0), "not growing")
        self.assertEqual(self.words(pop=4, food=5, growth_need=22, yields={"food": 6}, food_surplus=-2), "starving, loses a Citizen in 3 turns")
        self.assertEqual(self.words(pop=1, food=0, growth_need=8, yields={"food": 1}, food_surplus=-1), "not growing")

    def test_an_engine_that_does_not_say_what_is_left_is_counted_by_hand(self):
        self.assertEqual(self.words(pop=3, food=0, growth_need=16, yields={"food": 10}), "grows in 4 turns")

    def test_every_place_that_says_it_asks_the_one_function(self):
        self.assertEqual(APP.count("cityGrowth(c"), 5)
        self.assertNotIn("growth_need - c.food", APP)
        self.assertNotIn("growth_need - city.food", APP)

    def test_a_build_says_what_it_does_what_it_takes_and_what_it_costs_to_keep(self):
        said = run("""const RULES = {units: {knight: {strength: 50, moves: 4, requires_resource: "iron", maintenance: 4},
              tank: {strength: 85, requires_resource: "oil", resource_maintenance: 1}},
            wonders: {kotoku_in: {yields: {}}}, build_words: {kotoku_in: ["4 free Warrior Monks", "+20% Faith in this city"]}};
          const titleCase = word => word[0].toUpperCase() + word.slice(1), escapeAttr = word => word, yieldWords = () => [];
          """ + function("itemNote") + """
          console.log(JSON.stringify([itemNote({unit: "knight"}, 10), itemNote({unit: "tank"}), itemNote({wonder: "kotoku_in"})]));""")
        self.assertEqual(said, ["50 strength · 4 movement · needs 10 Iron · 4 Gold upkeep",
                                "85 strength · needs Oil · burns 1 Oil a turn", "4 free Warrior Monks · +20% Faith in this city"])

    def test_every_order_of_a_unit_says_what_it_does(self):
        bar = APP[APP.index("function drawUbar() {"):]
        bar = bar[:bar.index("\n}\n")]
        for kind in re.findall(r'a\.type === "(\w+)"', bar):
            button = bar[bar.index(f'a.type === "{kind}"'):]
            button = button[button.index("<button"):].split("onclick")[0]
            self.assertIn("title=", button, kind)
            if "orderTip(" in button and kind not in ("improve", "improve_beside", "evangelize_belief"):
                self.assertRegex(MOMENTS, rf"\n  {kind}: \"[A-Z]")

    def test_a_builders_job_says_what_the_tile_and_the_city_gain(self):
        said = run("""const RULES = {improvements: {plantation: {housing: .5, resources: ["wine"]}, camp: {housing: .5}},
            resources: {wine: {class: "luxury"}, deer: {class: "bonus"}}};
          const TMAP = new Map([["1,1", {resource: "wine"}], ["2,2", {resource: "deer"}]]), key = pos => pos.join(), titleCase = word => word[0].toUpperCase() + word.slice(1);
          """ + function("jobTip", MOMENTS) + """
          const builder = {pos: [1, 1], type: "builder", charges: 3};
          console.log(JSON.stringify([jobTip({improvement: "plantation", gain: {gold: 2, food: 0}}, builder),
            jobTip({improvement: "chop_woods", gain: {production: -1}, once: {production: 43}}, {...builder, pos: [2, 2], charges: 1})]));""")
        self.assertEqual(said, ["Each turn a Citizen works this tile: +2 Gold. The city: +0.5 Housing. You get its Wine. Uses 1 of 3 charges",
                                "At once: +43 Production. Each turn a Citizen works this tile: −1 Production. Uses the Builder's last charge"])

    def test_a_great_person_says_the_points_a_turn_and_the_turns_left(self):
        said = run("""const state = {me: {gpp: {writer: 87, musician: 331, admiral: 0}, gpp_per_turn: {writer: 32, musician: 11}}};
          """ + function("greatPersonPace") + """
          console.log(JSON.stringify([["writer", 425], ["musician", 270], ["admiral", 120]].map(([kind, points]) => greatPersonPace(kind, {points}))));""")
        self.assertEqual(said, [", <b>+32</b> a turn (11 turns, if no one is faster)", ", <b>+11</b> a turn", ""])

    def test_a_build_and_a_study_take_the_turns_the_engine_takes(self):
        said = run("""const RULES = {techs: {a: {cost: 465, era: 1}, b: {cost: 465, era: 2}, c: {cost: 465, era: 3}}};
          const state = {me: {study_price_change: {techs: [-20, -20, 0, 20]}}}, gameSpeedPercent = () => 50, itemCost = () => 99;
          const orderCost = action => action.cost;
          """ + "".join(map(function, ("studyChange", "studyCost", "turnsFor", "buildTurns", "orderTurns", "orderWords"))) + """
          const settler = {queue_cost: 130, queue: [{unit: "settler"}], yields: {production: 12}, production: 56};
          console.log(JSON.stringify([["a", "b", "c"].map(name => studyCost("techs", name)), buildTurns(settler), buildTurns({...settler, queue_speed: 1.5}),
            orderTurns({cost: 130}, 12), orderTurns({cost: 130, speed: 1.5, done: 56}, 12), orderTurns({cost: 130, speed: 0}, 12) === Infinity,
            orderWords({cost: 130}), orderWords({speed: 1.5, done: 56.4}), orderWords({speed: .7})]));""")
        self.assertEqual(said, [[186, 232, 279], 7, 5, 11, 5, True, "",
                                ". +50% Production toward it here. 56 Production already in it", ". −30% Production toward it here"])

    def test_moneyball_says_who_wins_and_not_only_how(self):
        ends = [[{"kind": "era", "text": "The Atomic Era"}, {"kind": "over", "text": "Macedon wins the game"}],
                [{"kind": "won", "text": "Rome wins the game"}], [{"kind": "over", "text": "Rome is out of the game"}],
                [{"kind": "over", "text": "The game ends"}], [], None]
        said = run(f"""const state = {{players: [{{civ: "Rome"}}, {{civ: "Gaul"}}]}};
          {function("moneyballWinner", DEBUGGER)}{function("moneyballEnding", DEBUGGER)}
          console.log(JSON.stringify([{json.dumps(ends)}.map(moneyballEnding), [0, 1, null].map(moneyballWinner)]))""")
        self.assertEqual(said, [["Macedon wins", "You win", "You are out", "Nobody wins", None, None],
                                ["You win", "Gaul wins", "Nobody wins"]])


if __name__ == "__main__":
    unittest.main()

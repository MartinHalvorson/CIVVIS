"""What the page says when an order comes to nothing, and how far apart two tiles of a globe are.

A globe's tile has six neighbours whose rows and columns can be far from its own. The Settler lens
measured by row and column: on turn 41 of one game it offered 16 sites, of 67, where no city can be
founded, and forbade 12 that were free. The page's own functions run in Node."""
import json
import shutil
import subprocess
import unittest
from pathlib import Path

ASSETS = Path(__file__).resolve().parent.parent / "web/assets"
APP, SETUP, MOMENTS = ((ASSETS / name).read_text(encoding="utf-8") for name in ("app.js", "app_setup.js", "app_moments.js"))


def function(text, name):
    at = text.index(f"function {name}(")
    return text[at:text.index("\n}\n", at) + 3]


def between(text, start, end):
    at = text.index(start)
    return text[at:text.index(end, at)]


def run(script):
    done = subprocess.run(["node", "-"], input=script, capture_output=True, text=True, encoding="utf-8", timeout=60)
    if done.returncode:
        raise AssertionError(done.stderr)
    return json.loads(done.stdout)


# A ring of twelve tiles round a globe, each numbered nowhere near the next, and a flat strip.
GLOBE = """
const key = pos => pos.join(), DIRS = [[1, 0], [-1, 0]], hexDist = (a, b) => Math.abs(a[0] - b[0]) + Math.abs(a[1] - b[1]);
const names = Array.from({length: 12}, (_, i) => [i * 7 % 12, i * 5 % 12]), at = i => names[(i + 12) % 12];
const PLANET = {cells: new Map(names.map((pos, i) => [key(pos), {pos, nbrs: [key(at(i - 1)), key(at(i + 1))],
  center: [Math.cos(i * Math.PI / 6), Math.sin(i * Math.PI / 6), 0]}]))};
let globe = true; const planetMap = () => globe, mapWrapsX = () => false, mapWrapsY = () => false;
const TMAP = new Map(names.map((pos, i) => [key(pos), {pos, terrain: i === 1 ? "coast" : "plains"}]));
const nbrTile = (pos, d) => TMAP.get(key([pos[0] + d[0], pos[1] + d[1]])), SETTLE_DISK = [[0, 0], [1, 0], [2, 0]];
let state = {seed: 1, map: {width: 12, height: 12}, cities: [{pos: at(0)}]};
""" + between(SETUP, "// How many steps each tile within `reach`", "// The cell a city stands on, out of the frame's own") + \
    function(APP, "whexDist") + function(APP, "settleWaterAccess") + function(APP, "loyaltyLensDistance")

WORDS = """
const key = pos => pos.join(), titleCase = s => s.replace(/(^|_)(.)/g, (_, gap, letter) => (gap && " ") + letter.toUpperCase());
const isWater = tile => ["coast", "ocean"].includes(tile.terrain), civPossessive = civ => civ + (civ.endsWith("s") ? "'" : "'s");
const whexDist = (a, b) => Math.abs(a[0] - b[0]), settleDistance = whexDist;
const RULES = {units: {warrior: {class: "military", strength: 20}, archer: {class: "military", ranged_strength: 25, range: 2}, settler: {class: "civilian"},
    builder: {class: "civilian"}, missionary: {class: "religious", religious_strength: 0}, galley: {class: "military", domain: "sea", strength: 30}, fighter: {domain: "air"}},
  techs: {cartography: {effects: {ocean_navigation: 1}}, sailing: {effects: {builder_embark: 1}}, shipbuilding: {effects: {builder_embark: 1, land_unit_embark: 1}}},
  features: {ice: {impassable: true}, uluru: {impassable: true, natural_wonder: true}}};
const ruleSpec = (kind, name) => RULES[kind]?.[name] || null;
const tileImpassable = tile => tile.terrain === "mountain" || !!RULES.features[tile.feature]?.impassable;
const TMAP = {get: at => tiles.find(tile => key(tile.pos) === at)}; let tiles = [];
let state = {player: 0, me: {techs: []}, players: [{civ: "Rome"}, {civ: "Greece", open_borders_to_me: false}, {civ: "Persia", at_war_with_me: true, open_borders_to_me: false}],
  units: [], cities: [], legal_actions: []};
const unit = (type, x = 0) => ({id: 1, type, owner: 0, pos: [x, 0], moves_left: 2}), tile = (x, more = {}) => ({pos: [x, 0], terrain: "plains", owner: null, ...more});
""" + between(MOMENTS, "// ------------------------------------------------ why an order came to nothing", "\nconst REFUSALS") + \
    MOMENTS[MOMENTS.index("\nconst REFUSALS"):]


@unittest.skipUnless(shutil.which("node"), "needs Node")
class StepsOnAGlobe(unittest.TestCase):
    def test_a_city_rules_out_the_tiles_within_three_steps_and_no_other(self):
        near = run(GLOBE + "console.log(JSON.stringify(names.map(pos => settleTooNearCity(pos))));")
        self.assertEqual([i for i, close in enumerate(near) if close], [0, 1, 2, 3, 9, 10, 11])

    def test_the_sea_beside_a_tile_is_the_sea_across_its_own_edge(self):
        water = run(GLOBE + "console.log(JSON.stringify(names.map(pos => settleWaterAccess(TMAP.get(key(pos))))));")
        self.assertEqual([i for i, access in enumerate(water) if access == "coast"], [0, 2])

    def test_steps_are_walked_and_the_angle_agrees(self):
        walked, angled, loyal, flat = run(GLOBE + """const walked = [1, 2, 3, 4, 5, 6].map(i => tilesWithin(at(0), 9).get(key(at(i))));
          const out = [walked, [1, 2, 3, 4, 5, 6].map(i => whexDist(at(0), at(i))), loyaltyLensDistance(at(0), at(8))]; globe = false;
          console.log(JSON.stringify([...out, whexDist([0, 0], [3, 0])]));""")
        self.assertEqual([walked, angled, loyal, flat], [[1, 2, 3, 4, 5, 6], [1, 2, 3, 4, 5, 6], 4, 3])


@unittest.skipUnless(shutil.which("node"), "needs Node")
class WhyAnOrderFails(unittest.TestCase):
    def said(self, script):
        return run(WORDS + f"console.log(JSON.stringify({script}));")

    def test_the_ground(self):
        self.assertEqual(self.said("""[cannotGoWords(unit("warrior"), tile(1, {terrain: "mountain"})), cannotGoWords(unit("warrior"), tile(1, {feature: "uluru"})),
          cannotGoWords(unit("galley"), tile(1)), cannotGoWords(unit("fighter"), tile(1)), cannotGoWords(unit("warrior"), tile(1, {unknown: true})), cannotGoWords(unit("warrior"), tile(1))]"""),
          ["This tile is impassable (Mountain)", "This tile is impassable (Uluru)", "Ships cannot go on land", "Aircraft change base with Rebase",
           "You have not explored that tile yet", "There is no way there for this unit"])

    def test_the_water_names_the_technology_that_opens_it_to_this_unit(self):
        self.assertEqual(self.said("""[cannotGoWords(unit("warrior"), tile(1, {terrain: "coast"})), cannotGoWords(unit("builder"), tile(1, {terrain: "coast"})),
          cannotGoWords(unit("galley"), tile(1, {terrain: "ocean"})), (state.me.techs.push("shipbuilding"), cannotGoWords(unit("warrior"), tile(1, {terrain: "coast"})))]"""),
          ["You need Shipbuilding to cross water", "You need Sailing to cross water", "You need Cartography to cross Ocean", "There is no way there for this unit"])

    def test_somebody_elses_land_city_and_units(self):
        self.assertEqual(self.said("""(() => { state.cities = [{name: "Athens", owner: 1, pos: [2, 0]}, {name: "Susa", owner: 2, pos: [5, 0]}]; state.units = [{id: 9, owner: 1, pos: [3, 0]}];
          return [cannotGoWords(unit("warrior"), tile(1, {owner: 1})), cannotGoWords(unit("missionary"), tile(1, {owner: 1})), cannotGoWords(unit("warrior"), tile(2, {owner: 1})),
            cannotGoWords(unit("warrior"), tile(3)), cannotGoWords(unit("warrior"), tile(5, {owner: 2})), cannotGoWords(unit("archer"), tile(5, {owner: 2})),
            cannotStrikeWords(unit("archer", 4), tile(5)), cannotStrikeWords(unit("builder"), tile(5)), cannotStrikeWords(unit("warrior"), tile(3)), cannotStrikeWords(unit("warrior"), tile(4))]; })()"""),
          ["Greece's borders are closed to you", "There is no way there for this unit", "Units cannot enter another player's city in peace", "Greece's unit is there",
           "It must be beside its target to attack", "It must be within 2 tiles of its target to attack", "It cannot attack that from here", "This unit cannot attack",
           "You are not at war with Greece", "Nothing to attack there"])

    def test_a_settler_is_told_why_no_city_can_go_here(self):
        self.assertEqual(self.said("""(() => { state.cities = [{name: "Rome", owner: 0, pos: [0, 0]}]; tiles = [tile(2), tile(6), tile(7, {owner: 1}), tile(8, {feature: "oasis"}), tile(9, {terrain: "coast"})];
          const on = (x, more = {}) => noCityHereWords({...unit("settler", x), ...more}), out = [on(2), on(6), on(6, {moves_left: 0}), on(7), on(8), on(9)];
          state.legal_actions = [{type: "found_city", unit: 1}]; return [...out, on(6), noCityHereWords(unit("warrior", 6))]; })()"""),
          ["No city can be founded here: Rome is too close. Two cities need 3 tiles between them.",
           "No city can be founded here: another city is too close, one you have not seen. Two cities need 3 tiles between them.",
           "No city can be founded here: no Movement left this turn.", "No city can be founded here: this is Greece's land.",
           "No city can be founded here: not on Oasis.", "No city can be founded here: a city needs land.", "", ""])

    def test_a_refusal_is_a_sentence(self):
        self.assertEqual(self.said("""["no moves left", "siege units cannot move and attack in the same turn", "Already said."].map(refusalWords)"""),
          ["No Movement left this turn.", "Siege units cannot move and attack in the same turn.", "Already said."])
        # Each of them is one the engine still gives, so none of these words waits for an error nobody sends.
        engine = "\n".join(path.read_text(encoding="utf-8") for path in (ASSETS.parent.parent / "src/game").rglob("*.rs")) + \
            (ASSETS.parent.parent / "src/game.rs").read_text(encoding="utf-8")
        for error in run(WORDS + "console.log(JSON.stringify(Object.keys(REFUSALS)));"):
            self.assertIn(f'"{error}"', engine)


if __name__ == "__main__":
    unittest.main()

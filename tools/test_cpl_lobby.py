"""Start the league preset and check the request actually sent to the simulator."""
import json
from pathlib import Path
import re
import shutil
import subprocess
import sys
import unittest


sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control.cpl_draft import MAPS  # noqa: E402

WEB = Path(__file__).resolve().parents[1] / "web"


@unittest.skipUnless(shutil.which("node"), "needs Node.js")
class LeagueLobby(unittest.TestCase):
    def test_league_start_and_readback(self):
        page = (WEB / "index.html").read_text(encoding="utf-8")
        setup = (WEB / "assets/app_setup.js").read_text(encoding="utf-8")
        self.assertEqual(json.loads(re.search(r'const LEAGUE_MAPS = (\[.*?\]);', setup)[1]), list(MAPS))
        options = {key: re.findall(r'<option value="([^"]*)"', body)
                   for key, body in re.findall(r'<select id="([^"]+)"[^>]*>(.*?)</select>', page, re.S)}
        # The engine adds its available rulesets when /rules arrives.
        options["baseruleset"].extend(["bbg", "cpl_practice"])
        app = (WEB / "assets/app.js").read_text(encoding="utf-8")
        options["difficulty"] = ["prince", "deity"]
        if '<option value="fair4">' in app:
            options["difficulty"].append("fair4")
        program = "const choices = " + json.dumps(options) + ";\n"
        for name in ("setupDifficulty", "applyQueuedDifficulty", "syncChallengeOption", "readSetting", "readOptionalWholeSetting", "readVictorySetting",
                     "worldSetupInputError", "selectedSimulationSettings", "newSimulationPayload",
                     "startPresetGame"):
            start = setup.index(f"function {name}(")
            program += setup[start:setup.index("\n}", start) + 2] + "\n"
        program += setup[setup.index("function teamRules()"):setup.index("function syncEarthShape()")]
        program += setup[setup.index("const LEAGUE_MAPS"):setup.index('document.getElementById("league-game").onclick')]
        result = subprocess.run(["node"], input=program + CHECK, text=True, capture_output=True, timeout=15)
        self.assertEqual(result.returncode, 0, result.stderr)


CHECK = r"""
const assert = require("node:assert/strict");
const fields = new Map();
const document = {getElementById(id) {
  if (!fields.has(id)) fields.set(id, {
    value: "", options: (choices[id] || []).map(value => ({value})),
    get selectedOptions() { return this.options.filter(x => x.value === this.value); },
    validity: {valid: true}, valueAsNumber: 999, dispatchEvent() {},
  });
  return fields.get(id);
}};
const field = id => document.getElementById(id);
const newSimulationBusy = false;
const VICTORY_TRACKS = ["science", "culture", "diplomatic", "domination", "religion", "score"].map(id => ({id}));
const battlefieldSize = () => null, tacticsMode = () => field("gamemode").value === "tactics";
const tacticsEraPool = () => [];
function syncModSummary() {}
function syncSetupMode() {}
function syncLeaderPool() {}
function syncCustomLeaderSelection() {}
function syncRequiredVictoriesCap() {}
let started, error;
function showNewSimulationError(reason) { error = reason; }
function startNewSimulation() { started = newSimulationPayload(); }
Math.random = () => 0.075;
for (const [id, value] of Object.entries({
  humanplayers:"ai_sim", difficulty:"deity", gamemode:"civ", np:"6", teams:"pairs", mapseed:"999",
  futureera:"modified", leaderpool:"historical", mappoles:"randomized",
  requiredvictories:"3", startposition:"standard", mapshape:"planet"
})) field(id).value = value;
startLeagueGame();
const seats = [0,1,1,0,1,0,0,1];
assert.deepEqual(started.teams, seats);
assert.equal(started.num_players, 8);
assert.equal(started.difficulty, "prince");
assert.equal(started.cheat_levels, 0);
assert.equal(started.seed, 75000000);
assert.equal(started.map_topology, "flat");
assert.equal(started.future_era, "classic");
assert.equal(started.leader_pool, "civ6");
assert.equal(started.map_poles, "poles");
assert.equal(started.base_ruleset, "cpl_practice");
assert.equal(started.spectate, true);
assert.deepEqual(started.civs, []);
assert.equal(started.leader_selection, "automatic");
assert.ok(!("turn_structure" in started));
assert.equal(started.map_script, "lakes");
assert.equal(started.game_speed, "online");
assert.equal(started.start_position, "balanced");
assert.equal(started.world_age, "new");
assert.equal(started.disasters, 0);
assert.equal(started.barbarians, false);
assert.equal(started.required_victory_types, 1);
assert.equal(Object.values(started.victory_conditions).filter(Boolean).length, 6);
const rule = teamRuleFromArray([...seats]);
assert.deepEqual(teamAssignment(8, rule), seats);
assert.ok(field("teams").options.some(option => option.value === rule && !option.disabled));
assert.deepEqual(teamAssignment(8, "2"), [0,0,0,0,1,1,1,1]);
assert.equal(teamRuleFromArray([0,1,1,0,1,0,1,0]), "2");
assert.deepEqual(teamAssignment(6, rule), []);
field("np").value = "6";
syncTeams();
assert.equal(field("teams").value, "ffa");
assert.equal(field("teams").options.find(o => o.value === rule).disabled, true);
field("gamemode").value = "tactics";
Math.random = () => 0.92;
startLeagueGame();
assert.equal(field("gamemode").value, "civ");
assert.equal(started.seed, 920000000);
assert.equal(started.map_script, "tilted_axis");
for (const [index, expected] of LEAGUE_MAPS.entries()) {
  Math.random = () => (index + 0.25) / LEAGUE_MAPS.length;
  startLeagueGame();
  assert.equal(started.map_script, expected);
  assert.deepEqual(started.teams, seats);
}
Math.random = () => 0.92;
assert.deepEqual(started.teams, seats);
field("humanplayers").value = "single";
field("leader").value = "LEADER_GORGO";
field("difficulty").value = "deity";
startLeagueGame();
assert.equal(started.spectate, false);
assert.deepEqual(started.civs, ["LEADER_GORGO"]);
assert.equal(started.base_ruleset, "cpl_practice");
assert.equal(started.difficulty, "prince");
assert.equal(started.cheat_levels, 0);
field("np").value = "2";
field("teams").value = "ffa";
assert.equal(newSimulationPayload().cheat_levels, 0);
for (let rung of ["deity", "prince"]) {
  field("difficulty").value = rung;
  assert.equal(newSimulationPayload().difficulty, rung);
  assert.ok(!("cheat_levels" in newSimulationPayload()));
}
assert.equal(setupDifficulty("prince", {1: 0}, 2, false), "fair4");
assert.equal(setupDifficulty("prince", {1: 0}, 2, true), "prince");
assert.equal(setupDifficulty("prince", [0,0,0,0,0,0,0,0], 8, true), "fair4");
assert.equal(setupDifficulty("prince", [null,0,0,0,0,0,0,0], 8, false), "fair4");
assert.equal(setupDifficulty("prince", [null,0,0,0,0,0,0,1], 8, false), "prince");
assert.equal(setupDifficulty("prince", [2,0], 2, false), "prince");
assert.equal(setupDifficulty("settler", [0,0], 2, false), "settler");
field("difficulty").value = "fair4";
applyQueuedDifficulty({players: 2}, false);
assert.equal(field("difficulty").value, "fair4");
applyQueuedDifficulty({players: 2, difficulty: "prince", seat_cheat_levels: [null, 1]}, false);
assert.equal(field("difficulty").value, "prince");
applyQueuedDifficulty({players: 2, difficulty: "prince", seat_cheat_levels: [0, 0]}, true);
assert.equal(field("difficulty").value, "fair4");
syncChallengeOption(true);
assert.equal(field("difficulty").value, "prince");
const fair = field("difficulty").options.find(o => o.value === "fair4");
assert.ok(fair.hidden && fair.disabled);
syncChallengeOption(false);
assert.ok(!fair.hidden && !fair.disabled);
started = null;
field("baseruleset").options.find(o => o.value === "cpl_practice").disabled = true;
startLeagueGame();
assert.equal(started, null);
assert.match(error.message, /League practice/);
"""

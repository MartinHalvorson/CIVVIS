"""Start the league preset and check the request actually sent to the simulator."""
import json
from pathlib import Path
import re
import shutil
import subprocess
import unittest


WEB = Path(__file__).resolve().parents[1] / "web"


@unittest.skipUnless(shutil.which("node"), "needs Node.js")
class LeagueLobby(unittest.TestCase):
    def test_league_start_and_readback(self):
        page = (WEB / "index.html").read_text(encoding="utf-8")
        setup = (WEB / "assets/app_setup.js").read_text(encoding="utf-8")
        options = {key: re.findall(r'<option value="([^"]*)"', body)
                   for key, body in re.findall(r'<select id="([^"]+)"[^>]*>(.*?)</select>', page, re.S)}
        # The engine adds its available rulesets when /rules arrives.
        options["baseruleset"].append("bbg")
        program = "const choices = " + json.dumps(options) + ";\n"
        for name in ("readSetting", "readOptionalWholeSetting", "readVictorySetting",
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
let started;
function startNewSimulation() { started = newSimulationPayload(); }
Math.random = () => 0.075;
for (const [id, value] of Object.entries({
  humanplayers:"ai_sim", gamemode:"civ", np:"6", teams:"pairs", mapseed:"999",
  futureera:"modified", leaderpool:"historical", mappoles:"randomized",
  requiredvictories:"3", startposition:"standard", mapshape:"planet"
})) field(id).value = value;
startLeagueGame();
const seats = [0,1,1,0,1,0,0,1];
assert.deepEqual(started.teams, seats);
assert.equal(started.num_players, 8);
assert.equal(started.seed, 75000000);
assert.equal(started.map_topology, "flat");
assert.equal(started.future_era, "classic");
assert.equal(started.leader_pool, "civ6");
assert.equal(started.map_poles, "poles");
assert.equal(started.base_ruleset, "bbg");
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
assert.equal(started.map_script, "highlands");
assert.deepEqual(started.teams, seats);
"""

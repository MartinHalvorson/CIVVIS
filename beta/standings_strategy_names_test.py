"""Each visible CIVVIS controller appears once, in Player or under CIV."""

import pathlib
import shutil
import subprocess
import unittest


ASSETS = pathlib.Path(__file__).resolve().parents[1] / "web" / "assets"


def function(source, name):
    start = source.index(f"function {name}(")
    return source[start:source.index("\n}\n", start) + 3]


@unittest.skipUnless(shutil.which("node"), "needs node to run the standings")
class CompactStrategyNames(unittest.TestCase):
    def test_strategy_and_width_follow_the_visible_columns(self):
        app = (ASSETS / "app.js").read_text(encoding="utf-8")
        standings = (ASSETS / "app_standings.js").read_text(encoding="utf-8")
        draw = app[app.index("function drawPlayerHud() {"):]
        names = draw[draw.index("const playerName = seatPlayerName(p);"):draw.index("const age = ")]
        cell = draw[draw.index('case "civ":'):draw.index('case "leader":')]
        script = (
            function(standings, "seatPlayerName") + function(standings, "compactStrategyName")
            + function(app, "metPlayer") + function(app, "playerHudContentFloor")
            + function(app, "playerHudColumnMinExpr") + function(app, "playerHudColumnFloor")
            + """
const assert = require("node:assert/strict");
const playerHudHiddenColumns = new Set(), playerHudShedColumns = new Set(), playerHudColumnMinPx = new Map();
const civ = {key:"civ", min:"--hud-ident-min"};
const style = {getPropertyValue: () => "68px"};
const agent = {id:1, civ:"Maya", ai_agent:"moonshot", ai_username:"MoonshotFactory",
  ai_player:"Lv 4 (Prince) CIVVIS MoonshotFactory 20261228", ai_strategy:"culture"};
const state = {players:[agent]};
function render(p) {
  const acting = 0, highlightActing = true, capital = true, escapeAttr = s => s.replaceAll("<", "&lt;");
  const empireTitle = p.civ, teamWord = "", shownStance = "", agendaGlyph = "★";
""" + names + 'switch ("civ") {\n' + cell + """
  }
}
// A wide layout already shows the roster handle in Player.
assert.doesNotMatch(render(agent), /MoonshotFactory/);
assert.equal(playerHudColumnFloor(civ, style), 68);
playerHudShedColumns.add("player");
const row = render(agent);
assert.match(row, /class="civ-strategy-name">MoonshotFactory</);
assert.ok(row.includes(agent.ai_player));
assert.ok(row.includes("★") && row.includes("Maya") && !row.includes("culture"));
assert.match(render({ai_username:"CIVVIS LeapOfFaith"}), /class="civ-strategy-name">LeapOfFaith</);
assert.match(render({...agent, ai_username:"<test>"}), /&lt;test>/);
for (const p of [{...agent, player_username:"You"}, {...agent, met:false}, {ai_username:"Firaxis"},
                 {ai_username:"CIVVIS AI fix"}, {ai_username:"CIVVIS Advanced AI"},
                 {ai_username:"RHAI v5"}, {ai_name:"Generated"}, {ai_strategy:"science"}]) {
  assert.doesNotMatch(render(p), /civ-strategy-name/);
  state.players = [p];
  assert.equal(playerHudColumnFloor(civ, style), 68);
}
state.players = [agent];
const floor = playerHudColumnFloor(civ, style);
assert.ok(floor > 68 && playerHudColumnMinExpr(civ).includes(floor + "px"));
assert.equal(playerHudColumnMinPx.size, 0);
playerHudColumnMinPx.set("civ", 110);
assert.equal(playerHudColumnFloor(civ, style), 110);
playerHudShedColumns.clear();
assert.equal(playerHudColumnFloor(civ, style), 110);
assert.doesNotMatch(render(agent), /MoonshotFactory/);

// Keep the nickname in the tooltip. The displayed name identifies the AI.
const house = {id:2, civ:"Rome", ai_name:"HorizonBuilder", ai_controller:"CIVVIS default",
  ai_player:"Lv 4 (Prince) CIVVIS default 20261229"};
const takeover = {...house, ai_controller:"SiegeTheDay", ai_player:"Lv 4 (Prince) CIVVIS SiegeTheDay 20261229"};
playerHudColumnMinPx.clear();
state.players = [house];
for (const p of [house, takeover]) assert.doesNotMatch(render(p), /civ-strategy-name/);
playerHudShedColumns.add("player");
assert.match(render(house), /class="civ-strategy-name">CIVVIS default</);
assert.ok(render(house).includes(house.ai_player) && render(house).includes(house.ai_name));
assert.match(render(takeover), /class="civ-strategy-name">SiegeTheDay</);
assert.match(render(takeover), /aria-label="[^"]*SiegeTheDay/);
assert.ok(playerHudColumnFloor(civ, style) > 68);
assert.doesNotMatch(render({...house, met:false}), /civ-strategy-name/);
assert.doesNotMatch(render({...takeover, player_username:"Player"}), /civ-strategy-name/);
playerHudHiddenColumns.add("player");
for (const p of [house, takeover, agent]) assert.doesNotMatch(render(p), /civ-strategy-name/);
assert.equal(playerHudColumnFloor(civ, style), 68);
playerHudHiddenColumns.clear();
const custom = {...house, ai_controller:"JackOfAllTrades*", ai_player:"Lv 4 (Prince) CIVVIS JackOfAllTrades*",
  ai_strat_label:"JackOfAllTrades@science+no-city-limit"};
const altered = render(custom);
assert.match(altered, /class="civ-strategy-name">JackOfAllTrades[*]</);
assert.ok(altered.includes("JackOfAllTrades@science+no-city-limit"));
state.players = [house, custom];
assert.ok(playerHudColumnFloor(civ, style) > floor);
custom.met = false;
assert.equal(playerHudColumnFloor(civ, style), floor);
""")
        subprocess.run(["node", "-"], input=script, text=True, check=True)


if __name__ == "__main__":
    unittest.main()

"""The CIV cell keeps a strategy name only when Player gave way for space."""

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
const playerHudShedColumns = new Set(), playerHudColumnMinPx = new Map();
const civ = {key:"civ", min:"--hud-ident-min"};
const style = {getPropertyValue: () => "68px"};
const agent = {id:1, civ:"Maya", ai_agent:"moonshot", ai_username:"MoonshotMaven",
  ai_player:"Lv 4 (Prince) CIVVIS MoonshotMaven 20261228", ai_strategy:"culture"};
const state = {players:[agent]};
function render(p) {
  const acting = 0, highlightActing = true, capital = true, escapeAttr = s => s.replaceAll("<", "&lt;");
  const empireTitle = p.civ, teamWord = "", shownStance = "", agendaGlyph = "★";
""" + names + 'switch ("civ") {\n' + cell + """
  }
}
// A wide layout and a deliberately hidden Player column both leave CIV alone.
assert.doesNotMatch(render(agent), /MoonshotMaven/);
assert.equal(playerHudColumnFloor(civ, style), 68);
playerHudShedColumns.add("player");
const row = render(agent);
assert.match(row, /class="civ-strategy-name">MoonshotMaven</);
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
assert.doesNotMatch(render(agent), /MoonshotMaven/);
""")
        subprocess.run(["node", "-"], input=script, text=True, check=True)


if __name__ == "__main__":
    unittest.main()

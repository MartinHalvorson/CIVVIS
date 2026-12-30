#!/usr/bin/env python3
"""Exercise the shipped Game ELO est column."""
from pathlib import Path
import shutil
import subprocess
import unittest


ASSETS = Path(__file__).resolve().parents[1] / "web" / "assets"
APP = (ASSETS / "app.js").read_text(encoding="utf-8")
STANDINGS = (ASSETS / "app_standings.js").read_text(encoding="utf-8")


def function(name):
    start = APP.index(f"function {name}(")
    return APP[start:APP.index("\n}\n", start) + 3]


@unittest.skipUnless(shutil.which("node"), "requires Node")
class GameElo(unittest.TestCase):
    def check(self, test):
        reading = STANDINGS[STANDINGS.index("// Game Elo comes from the server"):STANDINGS.index("// What each figure means")]
        js = reading + function("reportedTurn") + """
const assert = require("node:assert/strict");
let finished = false;
const gameFinished = () => finished;
const player = {id:0, alive:true};
let state;
function read(turn, p = player, world = {}) {
  state = {turn, game_speed:"online", map:{}, players:[p], ...world};
  return gameEloRow(p);
}
""" + test
        result = subprocess.run(["node", "-"], input=js, capture_output=True, text=True, timeout=15)
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_the_servers_reading_is_shown_and_explained(self):
        self.check("""
const seat = (elo, own, more = {}) => ({...player,
  game_elo:{elo, own, rated:true, if_won:1748, if_lost:1467, ...more}});
let row = read(3, seat(1562, 1500));
assert.equal(row[2], 1562);
assert.equal(row[3], "Game ELO est · 1562 · 62 above its own 1500 · a win makes it 1748, a loss from here 1467");
assert.match(read(80, seat(1480, 1500))[3], /20 below its own 1500/);
assert.match(read(80, seat(1500, 1500))[3], /level with its own 1500/);
assert.match(read(80, seat(1410, 1380, {rated:false}))[3], /30 above the 1380 its play suggests/);
assert.ok(read(80, {...seat(1467, 1500), alive:false})[3].endsWith("out of the game"));
finished = true;
assert.ok(read(150, seat(1748, 1500))[3].endsWith("248 above its own 1500 · final"));
""")

    def test_civ_vis_own_ai_is_told_by_its_level(self):
        self.check("""
const rival = level => ({...player, game_elo:{elo:1990, own:1944, rated:true, level, if_won:2264, if_lost:1880}});
assert.match(read(80, rival("Deity"))[3], /46 above the 1944 of a Deity AI · a win makes it 2264/);
assert.match(read(80, rival("Emperor"))[3], /of an Emperor AI/);
assert.match(read(80, rival("Immortal"))[3], /of an Immortal AI/);
assert.ok(read(80, {...player, met:false})[3].endsWith("Not met yet"));
""")

    def test_an_unrated_player_is_told_when_the_first_reading_comes(self):
        self.check("""
for (const [game_speed, first] of Object.entries({online:10, quick:14, standard:20, epic:30, marathon:60,
                                                  ultramarathon:250, super_ultramarathon:500})) {
  const before = read(first - 1, player, {game_speed});
  assert.equal(before[2], null);
  assert.ok(before[3].endsWith("First estimate on turn " + first));
  assert.ok(read(first, player, {game_speed})[3].endsWith("No current reading"));
}
assert.ok(read(100, player, {start_era:"classical"})[3].endsWith("Available for Ancient starts"));
""")

    def test_layout_and_numeric_sort(self):
        columns = APP[APP.index("const PLAYER_HUD_COLUMNS = ["):APP.index("function savePlayerHudColumnLayout(")]
        sort = "".join(function(f) for f in ["playerHudSortValue", "comparePlayerHudSortValues",
                                             "sortedPlayerHudPlayers"])
        self.check("""
function layout(saved) {
  const HUD_COLUMN_STORAGE_KEY = "widths", worldStandingsInPlay = () => true;
  const ratedTableInPlay = () => true, playerHudColumnExists = () => true;
  const localStorage = {getItem:key => key === HUD_COLUMN_LAYOUT_STORAGE_KEY ? JSON.stringify(saved) : null};
""" + columns + """
  return [playerHudColumnOrder, playerHudHiddenColumns.has("game_elo")];
}
for (const saved of [{}, {order:["score","win","player","civ"], hidden:["age"]}]) {
  const [order, hidden] = layout(saved);
  assert.equal(order[order.indexOf("win") + 1], "game_elo");
  assert.equal(hidden, false);
}
const [order, hidden] = layout({order:["lock","game_elo","civ","win"], hidden:["game_elo"]});
assert.equal(order[1], "game_elo");
assert.equal(hidden, true);
""" + sort + """
const playerHudSort = {key:"game_elo", direction:"desc"};
const stats = new Map([null, 990, 1020].map((v, i) => [i, [["game_elo", "", v]]]));
const ids = () => sortedPlayerHudPlayers([{id:0},{id:1},{id:2}],stats).map(p => p.id);
assert.deepEqual(ids(), [2,1,0]);
playerHudSort.direction = "asc";
assert.deepEqual(ids(), [1,2,0]);
""")


if __name__ == "__main__":
    unittest.main()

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
        js = reading + function("reportedTurn") + function("metPlayer") + """
const assert = require("node:assert/strict");
let finished = false;
const gameFinished = () => finished;
const isBattlefieldMapScript = script => script === "battlefield";
const player = {id:0, alive:true, score:349, military:393, odds_handicap_elo:0,
                yields:{science:67, culture:40, faith:22, production:90}};
let state;
function read(turn, p = player, world = {}) {
  state = {turn, game_speed:"online", map:{}, players:[p], ...world};
  return gameEloRow(p);
}
function pace(turn, p = player, world = {}, reset = true) {
  state = {turn, game_speed:"online", map:{}, players:[p], ...world};
  updatePerformanceElo(state, reset);
  return gameEloRow(p, true);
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

    def test_first_reading_and_missing_data(self):
        self.check("""
for (const [game_speed, first] of Object.entries({online:10, quick:14, standard:20, epic:30, marathon:60,
                                                  ultramarathon:250, super_ultramarathon:500})) {
  const before = pace(first - 1, player, {game_speed});
  assert.equal(before[2], null);
  assert.ok(before[3].endsWith("turn " + first));
  assert.ok(Number.isFinite(pace(first, player, {game_speed})[2]));
}
assert.equal(pace(100)[2], pace(200, player, {game_speed:"standard"})[2]);
assert.equal(pace(101, player, {victory_turn:100})[2], pace(100)[2]);
assert.equal(pace(100, player, {start_era:"classical"})[2], null);
assert.equal(pace(100, player, {map:{script:"battlefield"}})[2], null);
assert.match(pace(210)[3], /Projected/);
for (const change of [{score:null}, {military:NaN}, {yields:{}}, {odds_handicap_elo:null},
                      {alive:false}, {is_minor:true}, {met:false}]) {
  pace(100);
  assert.equal(pace(101, {...player, ...change}, {}, false)[2], null);
}
assert.ok(pace(100, {...player, met:false, mirror_standing:true})[2]);
""")

    def test_only_current_performance_and_seat_handicap(self):
        self.check("""
const observed = pace(100)[2];
const disguised = {...player, player_elo:3000, ai_elo:250, odds_prior_elo:4000,
  odds_standing_elo:1000, odds_start:.9, odds_now:.01, civ:"Rome", id:1, ai_username:"SwingVote",
  game_elo:{elo:2555, rated:true, own:2400, if_won:2600, if_lost:2200}};
assert.equal(read(100, disguised)[2], 2555);
assert.match(pace(100, disguised)[3], /Performance only/);
assert.equal(pace(9, disguised)[2], null);
assert.equal(read(100, disguised)[2], 2555);
assert.equal(observed, pace(100, disguised, {difficulty:"deity"})[2]);
const bonuses = [-20, 0, 63, 266, 470, 673, 876, 1079, 1282];
const ratings = bonuses.map(odds_handicap_elo => pace(100, {...player, odds_handicap_elo})[2]);
for (let i = 1; i < ratings.length; i++) assert.ok(ratings[i] < ratings[i-1], ratings);
assert.ok(pace(100, {...player, score:500})[2] > observed);
for (const key of ["production", "science", "culture", "faith"]) {
  assert.ok(pace(100, {...player, yields:{...player.yields, [key]:200}})[2] > observed);
}
""")

    def test_turn_sampling_trend_and_reset(self):
        self.check("""
const first = pace(100)[2];
const jump = {...player, score:5000};
for (let i = 0; i < 50; i++) assert.equal(pace(100, jump, {}, false)[2], first);
assert.ok(pace(101, jump, {}, false)[2] < pace(101, jump)[2]);
assert.equal(pace(100, player, {}, false)[2], first); // rewind
for (const [age, cap] of [[10,40], [60,20], [160,10]]) {
  const old = gameEloStep(null, age, 1000);
  assert.ok(gameEloStep(old, age+1, 2500).value - old.value <= cap);
  assert.ok(old.value - gameEloStep(old, age+1, 400).value <= cap);
}
let rising, falling;
for (let age=20; age<=90; age++) {
  rising = gameEloStep(rising, age, 1000 + 3*(age-20));
  falling = gameEloStep(falling, age, 1000 - 3*(age-20));
}
assert.ok(rising.value > rising.fast && rising.fast > rising.slow);
assert.ok(falling.value < falling.fast && falling.fast < falling.slow);
""")

    def check_view(self, test):
        start = APP.index("const newWorld = !state || st.seed !== state.seed || st.turn < state.turn;")
        render = APP[start:APP.index("if (newWorld || viewChanged)", start)]
        self.check("""
const adoptWorldRules = () => {};
let playerHudPerformanceOnly = true;
function show(st, viewChanging = false) {
""" + render + """
  state = st;
  return gameEloRow(st.players[0], playerHudPerformanceOnly)[2];
}
""" + test)

    def test_forecast_only_skips_sampling_and_comparing_keeps_the_same_history(self):
        self.check_view("""
const frame = {turn:100, seed:42, game_speed:"online", map:{}, spectate:true,
               view_player:null, players:[player]};
playerHudPerformanceOnly = false;
show(frame);
assert.equal(gameEloSeats.size, 0);
playerHudPerformanceOnly = true;
show(frame);
const next = {...frame, turn:101, players:[{...player, score:2500}]};
const before = show(next);
playerHudPerformanceOnly = false;
show(next);
playerHudPerformanceOnly = true;
assert.equal(show(next), before);
playerHudPerformanceOnly = false;
show({...frame, seed:12});
assert.equal(gameEloSeats.size, 0);
""")

    def test_spectator_follows_the_acting_seat_without_resetting_the_estimate(self):
        self.check_view("""
function frame(turn, acting, score, view_player = null) {
  return show({turn, seed:42, game_speed:"online", map:{}, spectate:true,
               view_player, player:acting, players:[{...player, score}]});
}
const first = frame(100, 0, 300);
assert.equal(frame(100, 1, 2500), first);
assert.ok(Math.abs(frame(101, 2, 2500) - first) <= 20);
assert.ok(frame(101, 1, 2500, 1) > first + 100); // actual viewpoint change
""")

    def test_watch_preserves_visible_estimates_and_respects_fog(self):
        self.check_view("""
const playing = {turn:100, seed:42, game_speed:"online", map:{}, spectate:false,
                 player:0, view_player:0, players:[player]};
const high = {...player, score:2500};
const rival = {...high, id:1};
const current = {...playing, turn:101, players:[high, {...rival, met:false}]};
const watching = {...current, spectate:true, view_player:null,
                  players:[{...high, ai_controller:"SiegeTheDay", ai_elo:2200}, rival]};
function buildHistory() {
  show(playing);
  const value = show(current);
  assert.ok(!gameEloSeats.has(1));
  return value;
}
for (const view_player of [null, 0]) {
  const previous = buildHistory();
  const averages = {...gameEloSeats.get(0)};
  const next = view_player === null ? watching : {...watching, view_player, players:[high]};
  assert.equal(show(next, true), previous);
  assert.deepEqual(gameEloSeats.get(0), averages);
  assert.equal(show(watching, true), previous);
  const fresh = gameEloTarget(rival, current.turn, gameEloReference(current.turn));
  assert.equal(gameEloSeats.get(1).value, fresh);
  assert.ok(Math.abs(show({...watching, turn:102}) - previous) <= 20);
  assert.ok(show({...watching, turn:102, view_player:1}, true) > previous + 100);
}
// Loading the same seed isn't a Watch action. Nor can history cross worlds,
// rewinds, speed changes or a move to another player's restricted view.
for (const [changes, switching] of [[{}, false], [{seed:43}, true], [{turn:100}, true],
                                    [{game_speed:"quick"}, true], [{view_player:1}, true]]) {
  const previous = buildHistory();
  assert.ok(show({...watching, ...changes}, switching) > previous + 100);
}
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
  return [playerHudColumnOrder, playerHudHiddenColumns.has("game_elo"), playerHudPerformanceOnly];
}
for (const saved of [{}, {order:["score","win","player","civ"], hidden:["age"]}]) {
  const [order, hidden, mode] = layout(saved);
  assert.equal(mode, false);
  assert.equal(order[order.indexOf("win") + 1], "game_elo");
  assert.equal(hidden, false);
}
assert.equal(layout({performanceOnly:true})[2], true);
assert.equal(layout({performanceOnly:"false"})[2], false);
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

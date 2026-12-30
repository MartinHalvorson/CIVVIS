#!/usr/bin/env python3
"""A nuclear strike is played whole, however fast the world runs.

At Max a war fires a dozen or more missiles a second. The page kept four on the
map and cut the oldest short for each new one, so in 25 seconds of a real war 403
strikes were fired, none was seen to its end and most went before they landed
(2026-12-23). A strike is paced as a rocket's launch is (`skyLaunchRate`), nothing
cuts it short, and the ground it fouls is clean until it comes down.
"""
import json
import shutil
import subprocess
import unittest
from pathlib import Path

ASSETS = Path(__file__).resolve().parents[1] / "web" / "assets"
LAUNCHES = (ASSETS / "app_launches.js").read_text(encoding="utf-8")


def between(start, end):
    begin = LAUNCHES.index(start)
    return LAUNCHES[begin:LAUNCHES.index(end, begin)]


def line(start):
    return between(start, "\n") + "\n"


SOURCE = """
const assert = require("node:assert/strict");
const key = pos => pos.join(",");
let clock = 1000, SHOW_ROCKET_ANIMATIONS = true, state = null;
const performance = {now: () => clock}, REDUCED_MOTION_QUERY = {matches: false};
const seenBlasts = new Set(), anim = {blasts: []}, livePause = {available: false};
""" + between("const SKY_LAUNCH_TOP_RATE", "// All launch views use one silhouette vocabulary.") + "".join(
    line(f"const {name} ") for name in ("BLAST_MS", "MISSILE_FLIGHT_MS", "BLASTS_AT_ONCE")
) + between("function detonate(", "// ------------------------------------------------------- nuclear detonation") + between(
    "function falloutStrength(", "// What contaminated ground looks like") + """
let ids = 0, turn = 100, now = null;
const tile = (q, fallout_until = 0) => ({pos: [q, 0], fallout_until});
const world = (pace, strikes, tiles = [], spectate = true) => ({turn, pace, spectate, nuclear_strikes: strikes, map: {tiles}});
const missile = (more = {}) => ({id: ++ids, turn, target: [1, 0], launched_from: [9, 0], blast_radius: 1, ...more});
// The next board of a watched world, with `strikes` new on it.
const play = (pace, strikes, tiles, spectate) => {
  const before = now || world(pace, []); turn++;
  for (const strike of strikes) strike.turn = turn;
  state = now = world(pace, [...before.nuclear_strikes, ...strikes].slice(-96), tiles, spectate);
  detonate(before, now);
};
"""


@unittest.skipUnless(shutil.which("node"), "needs node to run the viewer")
class NuclearStrikes(unittest.TestCase):
    def check_js(self, body):
        done = subprocess.run(["node", "-"], input=SOURCE + body, text=True, capture_output=True, timeout=30)
        self.assertEqual(done.returncode, 0, done.stderr[-3000:])
        return done.stdout

    def test_a_strike_keeps_the_pace_of_a_rocket(self):
        out = json.loads(self.check_js("""
const film = (pace, spectate) => { anim.blasts.length = 0; now = null; play(pace, [missile()], [], spectate);
  const [b] = anim.blasts; return [b.flight, b.dur, b.t0 - clock]; };
console.log(JSON.stringify({slow: film(1000), ten: film(100), max: film(0), played: film(0, false)}));
"""))
        self.assertEqual(out["slow"], [824, 3000, 824])
        self.assertEqual(out["max"], [412, 1500, 412])
        self.assertEqual(out["played"], out["slow"])
        self.assertTrue(out["max"][1] < out["ten"][1] < out["slow"][1])

    def test_no_strike_is_cut_short_by_the_ones_after_it(self):
        self.check_js("""
// Ten turns a second for five seconds, three missiles on each of them.
const flown = new Map();
for (let frame = 0; frame < 300; frame++) {
  if (frame % 6 === 0) play(0, [missile(), missile(), missile()]);
  settleBlasts();
  for (const b of anim.blasts) flown.set(b, clock);
  clock += 1000 / 60;
}
let ended = 0;
for (const [b, last] of flown) if (!anim.blasts.includes(b)) { ended++; assert.ok(last >= b.t0 + b.dur - 17, "a strike went at " + (last - b.t0)); }
assert.equal(flown.size, 150, "a strike was never shown"); assert.ok(ended > 80);
""")

    def test_a_full_map_leaves_out_the_new_strike_and_never_a_running_one(self):
        self.check_js("""
play(0, Array.from({length: BLASTS_AT_ONCE}, () => missile()));
const running = anim.blasts.slice(); assert.equal(running.length, BLASTS_AT_ONCE);
play(0, [missile()]); assert.deepEqual(anim.blasts, running);
clock += 412 + 1500; play(0, [missile()]); assert.equal(anim.blasts.length, 1, "strikes that have ended still take up room");
""")

    def test_the_ground_is_clean_until_the_missile_lands(self):
        self.check_js("""
const old = tile(5, 130), hit = tile(1, 130);
now = world(0, [], [old, tile(1)]);
play(0, [missile()], [old, hit]);
assert.equal(falloutStrength(hit), 0, "it glows before the missile is down"); assert.ok(falloutStrength(old) > 0, "land fouled long ago went clean");
clock += 411; const inTheAir = falloutHeld; settleBlasts(); assert.equal(falloutHeld, inTheAir, "a new set for nothing repaints the ground");
clock += 1; settleBlasts(); assert.notEqual(falloutHeld, inTheAir); assert.ok(falloutStrength(hit) > 0, "the missile landed and left nothing");
""")

    def test_a_strike_without_a_missile_fouls_its_ground_at_once(self):
        self.check_js("""
for (const off of [() => { SHOW_ROCKET_ANIMATIONS = false; }, () => { SHOW_ROCKET_ANIMATIONS = true; REDUCED_MOTION_QUERY.matches = true; }]) {
  off(); anim.blasts.length = 0; now = world(0, [], [tile(1)]); const hit = tile(1, 130);
  play(0, [missile()], [hit]); assert.equal(anim.blasts[0].from, null); assert.ok(falloutStrength(hit) > 0);
}
""")

    def test_a_flight_through_portals_is_drawn_leg_by_leg(self):
        flight = "".join(between(start, "\n}\n") + "\n}\n" for start in ("function missileWeight(", "function drawMissileStrikes(", "function drawMissileLegs("))
        self.check_js("""
const YS = 1, cam = {scale: 1}, easeIO = t => t, drawn = [];
const unitMapPoint = ([x, y]) => ({x, y}), mapPointToView = ({x, y}) => [x, y];
const drawMissileArc = (start, end, progress, thermo, squash, px, leg = {}) => drawn.push({x: [start.x, end.x], progress, ...leg});
""" + flight + """
const at = (progress, legs) => {
  drawn.length = 0; anim.blasts = [{pos: [330, 0], from: [0, 0], legs, flight: 1000, t0: 1000}];
  drawMissileStrikes(1000 * progress); return drawn;
};
const legs = [[[0, 0], [100, 0]], [[300, 0], [330, 0]]];
let [first, second] = at(.5, legs);
assert.equal(first.progress, .65); assert.ok(!first.gone && !second, "it is in two places at once");
[first, second] = at(.9, legs);
assert.ok(first.gone && first.progress === 1 && first.glow < 1 && first.glow > 0, "its exhaust goes out with it");
assert.deepEqual(second.x, [300, 330]); assert.ok(!second.gone && Math.abs(second.progress - 17 / 30) < 1e-9);
assert.notEqual(second.ring, first.ring);
assert.deepEqual(at(.5, null).map(arc => arc.x), [[0, 330]], "any other map draws the one arc");
""")

    def test_the_radiation_sign_waits_with_the_ground(self):
        sign = between("function drawFalloutSign(", "\n}\n")
        self.assertIn("if (!falloutStrength(t)) return;", sign)
        app = (ASSETS / "app.js").read_text(encoding="utf-8")
        self.assertIn("const fallout = tile.fallout_until > turn && !falloutHeld.has(tileKey);", app)


if __name__ == "__main__":
    unittest.main()

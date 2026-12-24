#!/usr/bin/env python3
"""An order in a played game is answered with the tiles that changed.

The page names the list of tiles it holds by the number the engine gave it, and
draws the same map as if it had been sent every tile."""
from pathlib import Path
import shutil
import subprocess
import unittest

ROOT = Path(__file__).resolve().parents[1]
ASSETS = ROOT / "web" / "assets"
APP = (ASSETS / "app.js").read_text(encoding="utf-8")
DEBUGGER = (ASSETS / "app_debugger.js").read_text(encoding="utf-8")
PALETTE = (ASSETS / "app_palette.js").read_text(encoding="utf-8")
WASM = (ROOT / "src" / "wasm.rs").read_text(encoding="utf-8")
ROUTES = (ROOT / "src" / "routes.rs").read_text(encoding="utf-8")
PANES = (ROOT / "src" / "server" / "panes.rs").read_text(encoding="utf-8")


def between(source, start, end):
    i = source.index(start)
    return source[i:source.index(end, i)]


PAGE = (
    between(PALETTE, "function sameTilePosition(", "// Mountain ground")
    + between(APP, "let tileStore = null;", "// Operator-requested simulation")
    + between(APP, "async function orderAnswer(", "async function send(action)")
)

# The engine's half (`state_for_page` and `deliver_browser_tiles`, src/wasm.rs):
# every list it sends has a number of its own, and the last one is what a patch is
# made of.
HARNESS = """
const assert = require("node:assert/strict");
const key = pos => pos.join(","), paintedFrame = null, gameFinished = () => false, mobiusSync = () => {};
let state = null, TMAP = new Map(), indexedTiles = null;
const world = {seed: 5, turn: 9, tiles: []}, engine = {sent: 0, last: null}, asked = [];
const at = (q, owner = null) => ({pos: [q, 0], owner});
const copy = tiles => tiles.map(tile => ({pos: [...tile.pos], owner: tile.owner}));
function deliver(held) {
  const now = copy(world.tiles), last = engine.last, map = {};
  const known = last && last.seed === world.seed && held === engine.sent ? last.tiles : null;
  if (known) {
    const had = new Map(known.map(tile => [key(tile.pos), JSON.stringify(tile)]));
    const added = now.flatMap((tile, i) => had.has(key(tile.pos)) ? [] : [i]);
    if (added.length) { map.tiles_known = known.length; map.tiles_added = added; }
    map.tiles_changed = now.flatMap((tile, i) => had.get(key(tile.pos)) === JSON.stringify(tile) ? [] : [[i, tile]]);
    map.tiles_onto = engine.sent;
  } else map.tiles = now;
  engine.last = {seed: world.seed, tiles: copy(now)};
  map.tiles_delivered = ++engine.sent;
  return map;
}
let numbered = true, late = null;
async function fetchJSON(url, opts, timeoutMs) {
  const body = opts ? JSON.parse(opts.body) : {};
  asked.push({url, body, timeoutMs});
  let map = deliver(numbered && opts ? body.tiles_held : undefined);
  if (!opts) delete map.tiles_delivered;
  if (!numbered) map = {tiles: copy(world.tiles)};
  const answer = {seed: world.seed, turn: world.turn, map, error: null, said: url};
  if (late) await late(answer);
  return JSON.parse(JSON.stringify(answer));
}
const plain = tiles => copy(tiles);
const kind = answer => answer.map.tiles_added ? "grown" : answer.map.tiles_changed ? "changed" : "whole";
""" + PAGE


@unittest.skipUnless(shutil.which("node"), "needs node to exercise viewer scripts")
class OrderAnswer(unittest.TestCase):
    def check_js(self, body):
        subprocess.run(["node", "-"], input=HARNESS + "(async () => {" + body
                       + "})().catch(error => { console.error(error); process.exit(1); });",
                       text=True, encoding="utf-8", check=True)

    def test_only_the_first_order_is_sent_every_tile(self):
        self.check_js("""
world.tiles = [at(1), at(2), at(3)];
const first = await orderAnswer("/action", {action: {type: "move"}});
assert.equal(kind(first), "whole");
assert.deepEqual(asked[0], {url: "/action", body: {action: {type: "move"}}, timeoutMs: undefined});
world.tiles[1].owner = 4;
const second = await orderAnswer("/action", {action: {type: "found"}});
assert.equal(asked[1].body.tiles_held, 1);
assert.equal(kind(second), "changed");
assert.deepEqual(plain(second.map.tiles), world.tiles);
assert.equal(second.map.tiles[0], first.map.tiles[0], "a tile that did not change is the same object");
assert.notEqual(second.map.tiles[1], first.map.tiles[1]);
world.tiles = [at(0), at(1, 4), world.tiles[1], at(2.5), world.tiles[2], at(9)];
const third = await orderAnswer("/autoplay", {turns: 1}, 90000);
assert.equal(asked[2].timeoutMs, 90000);
assert.equal(kind(third), "grown");
assert.deepEqual(plain(third.map.tiles), world.tiles);
assert.equal(third.map.tiles[4], first.map.tiles[2]);
assert.equal(first.map.tiles.length, 3, "the state drawn before keeps its own list");
""")

    def test_an_order_that_changes_no_tile_keeps_every_one(self):
        self.check_js("""
world.tiles = [at(1), at(2)];
const first = await orderAnswer("/action", {action: 1});
const second = await orderAnswer("/action", {action: 2});
assert.equal(kind(second), "changed");
assert.ok(second.map.tiles.every((tile, i) => tile === first.map.tiles[i]));
assert.equal(tilesBefore(first.map.tiles, second.map.tiles), first.map.tiles);
""")

    def test_orders_sent_together_and_answers_never_adopted_end_on_the_same_map(self):
        self.check_js("""
world.tiles = [at(1), at(2), at(3)];
await orderAnswer("/action", {action: 1});
world.tiles[0].owner = 1;
const one = orderAnswer("/action", {action: 2});
world.tiles[2].owner = 2;
const two = orderAnswer("/action", {action: 3});
assert.equal(kind(await one), "changed");
const both = await two;
assert.equal(kind(both), "whole", "it named a list that was no longer the last one sent");
assert.deepEqual(plain(both.map.tiles), world.tiles);
// Another request took a list the page never kept: the next order is sent whole.
await fetchJSON("/state");
world.tiles[1].owner = 7;
const after = await orderAnswer("/action", {action: 4});
assert.equal(kind(after), "whole");
assert.deepEqual(plain(after.map.tiles), world.tiles);
assert.equal(kind(await orderAnswer("/action", {action: 5})), "changed");
""")

    def test_tiles_that_belong_to_another_list_are_asked_for_whole(self):
        self.check_js("""
world.tiles = [at(1), at(2)];
await orderAnswer("/action", {action: 1});
for (const lose of [() => { tileStore = {...tileStore, delivered: 77}; }, () => { tileStore = null; }]) {
  asked.length = 0;
  late = () => { late = null; lose(); };
  world.tiles[0].owner = (world.tiles[0].owner || 0) + 1;
  const answer = await orderAnswer("/action", {action: 2});
  assert.deepEqual(asked.map(ask => ask.url), ["/action", "/state"]);
  assert.equal(answer.said, "/action", "what the order was answered is kept");
  assert.deepEqual(plain(answer.map.tiles), world.tiles);
  await orderAnswer("/action", {action: 3});
  assert.equal(kind(await orderAnswer("/action", {action: 4})), "changed");
}
""")

    def test_another_world_starts_from_every_tile(self):
        self.check_js("""
world.tiles = [at(1), at(2)];
await orderAnswer("/action", {action: 1});
world.seed = 6; world.tiles = [at(1, 3), at(5)];
const fresh = await orderAnswer("/action", {action: 2});
assert.equal(kind(fresh), "whole");
assert.deepEqual(plain(fresh.map.tiles), world.tiles);
""")

    def test_an_engine_that_gives_no_number_is_named_none(self):
        self.check_js("""
numbered = false;
world.tiles = [at(1)];
for (let n = 0; n < 3; n++) {
  const answer = await orderAnswer("/action", {action: n});
  assert.equal(kind(answer), "whole");
  assert.deepEqual(asked[n].body, {action: n});
}
""")

    def test_a_list_holds_the_one_before_it_and_not_the_whole_game(self):
        self.check_js("""
world.tiles = [at(1), at(2), at(3)];
const lists = [(await orderAnswer("/debug", {op: "step"})).map.tiles];
for (let n = 0; n < 6; n++) {
  world.tiles[n % 3].owner = n;
  if (n % 2) world.tiles.push(at(10 + n));
  lists.push((await orderAnswer("/debug", {op: "step"})).map.tiles);
  const now = lists.at(-1), before = lists.at(-2);
  assert.ok(tilesBefore(before, now), "it can still be compared with the last");
  assert.deepEqual(plain(now), world.tiles);
}
let held = 0;
for (let list = lists.at(-1); list; list = list._prevTiles) held++;
assert.ok(held <= 3, `${held} lists are held by the last`);
assert.equal(tilesBefore(undefined, lists[2]), null, "a list let go of is compared with nothing");
""")

    def test_a_step_of_the_debugger_is_asked_this_way_too(self):
        step = between(DEBUGGER, "async function debugOp(", "\nasync function debugRefresh(")
        self.assertIn('orderAnswer("/debug"', step)
        self.assertNotIn("fetchJSON(", step)
        # A run names the list it was just answered with: the answer before is in the page's own by then.
        self.assertLess(step.index("await (ahead || ask())"), step.index("run.ahead = ask()"))
        self.assertIn('adoptTiles(await fetchJSON("/state"', between(DEBUGGER, "async function debugRefresh(", "\n}\n"))
        # What is asked past it says it wants no world back, or closes a split.
        for at in DEBUGGER.split('fetchJSON("/debug"')[1:]:
            self.assertRegex(at[:400], r'lean: true|op: "adopt"|op: "room"')

    def test_a_world_of_a_split_is_read_the_same_way(self):
        self.assertIn("state: &|session| state_for_page(session, &parsed)", WASM)
        self.assertIn("|session| state_for_page(session, &parsed)", between(WASM, '("POST", "/debug")', '("POST", "/autoplay")'))
        answer = between(PANES, "pub(super) fn answer(", "\n}\n")
        for route in ('action(session, parsed, state)', 'travel(session, parsed, state)', 'debug(session, parsed, state)',
                      'autoplay(session, parsed, server_instance, state)'):
            self.assertIn("crate::routes::" + route, answer)

    def test_every_order_the_page_gives_is_asked_this_way(self):
        for path in sorted(ASSETS.glob("*.js")):
            text = path.read_text(encoding="utf-8")
            self.assertNotIn('fetchJSON("/action"', text, path.name)
            self.assertNotIn('fetchJSON("/autoplay"', text, path.name)
        self.assertEqual(APP.count('orderAnswer("/action", {action'), 2)
        self.assertEqual(APP.count('orderAnswer("/autoplay", order'), 1)

    def test_the_engine_marks_the_answer_and_not_what_a_rival_saw(self):
        """The marks are taken by the first look at the world: it must be the last thing an order does."""
        for route, reads in (('("POST", "/action")', "crate::routes::action(session, &parsed"),
                             ('("POST", "/autoplay")', "crate::routes::autoplay(session, &parsed")):
            arm = between(WASM, route, "decorate_browser(&mut out)")
            self.assertIn(reads, arm)
            self.assertIn("state_for_page(session, &parsed)", arm)
        action = between(ROUTES, "pub fn action(", "\n}\n")
        self.assertLess(action.index("session.act("), action.index("state(session)"))
        autoplay = between(ROUTES, "pub fn autoplay(", "\n}\n")
        self.assertLess(autoplay.index("session.autoplay(turns)"), autoplay.rindex("state(session)"))
        for body in (action, autoplay):
            self.assertNotIn("session.state()", body)


if __name__ == "__main__":
    unittest.main()

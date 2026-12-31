"""Where a series film points when an order falls in a camera interruption."""
import shutil
import subprocess
import unittest
from pathlib import Path


@unittest.skipUnless(shutil.which("node"), "needs Node for the recorded board")
class OrderMap(unittest.TestCase):
    def check(self, script):
        html = (Path(__file__).parent / "recording" / "series_board.html").read_text()
        board = html.split("<script>", 1)[1].split("</script>", 1)[0]
        result = subprocess.run(["node", "-"], input=board + """
const assert = require('node:assert/strict');
const view = (from, to) => orderView({from, to}, 1280, 464);
""" + script, text=True, capture_output=True, timeout=15)
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_neighbours_and_seam_match_the_world_map(self):
        self.check("""
W = 84;
for (const x of [0, 35, 83]) for (const y of [12, 13]) {
  for (const [a, b] of [[-1, 0], [1, 0], ...[-1, 1].flatMap(b => [[(y & 1) - 1, b], [y & 1, b]])]) {
    const {start, end, moves, radius} = view([x, y], [(x + a + W) % W, y + b]);
    const dx = end[0] - start[0], dy = end[1] - start[1];
    assert.ok(moves);
    assert.equal(Math.sign(dx), Math.sign(a || (y & 1 ? -1 : 1)));
    assert.equal(Math.sign(dy) + 0, -b + 0);
    assert.ok(Math.abs(Math.hypot(dx, dy) - Math.sqrt(3) * radius) < .001);
  }
}
""")

    def test_both_points_fit_even_on_distant_orders(self):
        self.check("""
for (const [a, b] of [[[2, 3], [27, 44]], [[72, 2], [25, 3]], [[63, 48], [62, 2]]]) {
  const {start, end, at} = view(a, b);
  assert.deepEqual(start, at(...a));
  assert.deepEqual(end, at(...b));
  for (const [x, y] of [start, end]) assert.ok(x > 15 && x < 1265 && y > 15 && y < 449);
}
assert.equal(view([12, 35], [12, 35]).moves, false);
""")

    def test_invalid_coordinates_are_never_inferred(self):
        self.check("""
for (const tile of [null, undefined, '12,7', [-1, 6], [4, 8.9], [W, 2], [2], [0, 0, 0]]) {
  assert.equal(view(tile, [0, 0]), null);
  assert.equal(view([0, 0], tile), null);
}
""")

    def test_only_the_latest_order_is_mapped_during_a_hold(self):
        self.check("""
const calls = [];
const ctx = new Proxy({}, {get: (g, k) => (...args) => calls.push([k, ...args])});
const nodes = {local: {getContext: () => ctx, width: 1280, height: 464}};
const document = {getElementById: k => nodes[k] ||= {}};
const move = {from: [8, 3], to: [8, 4], text: 'Scout moves', pid: 5, turn: 18};
const found = {...move, to: move.from, text: 'Settler founds a city'};
const show = orders => showOrders({orders, colors: {}, rows: [{id: 5, name: 'Hidden', met: false}]});
show(null);
assert.equal(nodes.camera.hidden, true);
show([move]);
assert.equal(nodes.last.hidden, false);
plots.set('8,3', {x: 8, y: 3, t: 'TERRAIN_GRASS'});
show([]);
assert.equal(nodes.orderMap.hidden, true);
show([move]);
assert.equal(nodes.camera.hidden, false);
assert.equal(nodes.last.hidden, true);
assert.equal(nodes.orderMap.hidden, false);
assert.equal(nodes.actor.textContent, 'Player 5 · Turn 18');
assert.ok(nodes.places.innerHTML.includes('Requested 8, 4'));
assert.equal(calls.filter(a => a[0] === 'rotate').length, 1);
assert.equal(plots.size, 1);
show([move, found]);
assert.ok(nodes.places.innerHTML.includes('Order at 8, 3'));
assert.equal(calls.filter(a => a[0] === 'rotate').length, 1);
const apostle = {...move, to: [-1, -1], text: 'Apostle evangelize belief:belief missionary zeal'};
show([move, apostle]);
assert.equal(nodes.orderMap.hidden, false);
assert.equal(view(apostle.from, apostle.to).end, null);
assert.ok(nodes.places.innerHTML.includes('Unit at 8, 3'));
assert.ok(nodes.places.innerHTML.includes('No target tile recorded'));
assert.ok(!nodes.places.innerHTML.includes('Requested'));
assert.ok(!nodes.moves.innerHTML.includes('-1'));
assert.ok(nodes.moves.innerHTML.includes('Apostle selects Missionary Zeal'));
assert.equal(calls.filter(a => a[0] === 'rotate').length, 1);
assert.ok(news({notices: [apostle], rows: []}).includes('Apostle selects Missionary Zeal'));
assert.equal(apostle.text, 'Apostle evangelize belief:belief missionary zeal');
show([move, {...move, to: null}]);
assert.equal(nodes.orderMap.hidden, true);
assert.equal(nodes.last.hidden, false);
show(null);
assert.equal(nodes.camera.hidden, true);
""")


if __name__ == "__main__":
    unittest.main()

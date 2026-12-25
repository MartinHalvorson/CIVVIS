#!/usr/bin/env python3
"""A flat map seen from afar stamps its landmarks, and never a stale one.

A kind of tile is painted once on a sheet and stamped wherever that kind stands
(`flatMarkStamper`, web/assets/app_setup.js). What may go wrong is a picture kept
after its tile has changed, or a square given to another kind while a tile still
points at it, so that is what is asked here.
"""
from __future__ import annotations

import json
import pathlib
import shutil
import subprocess
import unittest

ASSETS = pathlib.Path(__file__).resolve().parent.parent / "web" / "assets"
NODE = shutil.which("node")


def text(name: str) -> str:
    return (ASSETS / name).read_text(encoding="utf-8").replace("\r\n", "\n")


def function(name: str) -> str:
    source = text("app.js")
    start = source.index(f"function {name}(")
    return source[start:source.index("\n}\n", start) + 3]


def stamps() -> str:
    source = text("app_setup.js")
    start = source.index("// ---- A flat map seen from afar stamps its landmarks")
    return source[start:source.index("// ---- end of the flat map's stamps", start)]


# The page as the stamps know it. A tile's kind is its `what`; a painter writes it into the square it paints.
PAGE = """
const S = 36, sheets = [], log = [];
const canvas = name => {
  const squares = new Map(), at = [];
  const made = {name, width: 0, height: 0, squares}, ink = {name, canvas: made, save() {}, restore() {}, beginPath() {}, clip() {}, clearRect() {},
    rect(x, y) { at[0] = x + "," + y; }, setTransform() {}, write(what) { squares.set(at[0], what); },
    drawImage(from, x, y) { log.push(["stamp", from.squares.get(x + "," + y)]); }};
  made.getContext = () => ink; return made;
};
const document = {createElement: () => { const c = canvas("sheet"); sheets.push(c); return c; }};
const page = canvas("page").getContext(); let cx = page;
let DPR = 1, SHOW_RESOURCES = true, RESOURCE_DISPLAY = "symbol", SHOW_ARTIFACT_SITES = true, state = {seed: 7, active_disasters: []};
const cam = {scale: .2, rot: 0}, key = pos => pos.join(","), shouldDrawResourceBadges = () => SHOW_RESOURCES;
const resourceMarkerVisible = t => Boolean(SHOW_RESOURCES && t.resource), hillSeatsLow = (t, k, cities) => Boolean(t.hills && cities.has(k));
const planetGpuMapMarkFields = t => t.what;
const drawFlatTileMarks = (t, k, x, y, cities, camps, buildings) => {
  const what = [t.what, camps.has(k) ? "camp" : "", hillSeatsLow(t, k, cities) ? "low" : "", resourceMarkerVisible(t) ? "badge" : "", (buildings.get(k) || []).join("+")].filter(Boolean).join(" ");
  if (cx === page) log.push(["ink", what]); else { cx.write(what); log.push(["paint", what]); }
};
const tile = (n, what, more) => ({pos: [n, 0], what, hills: true, ...more});
let cities = new Set(), camps = new Set(), buildings = new Map();
// One drawing of the ground, told as [stamped, inked, painted on the sheet].
const ground = tiles => {
  log.length = 0; const marks = flatMarkStamper(cities, camps, buildings);
  for (const t of tiles) { const k = key(t.pos); if (!marks?.stamp(t, k, 0, 0)) drawFlatTileMarks(t, k, 0, 0, cities, camps, buildings); }
  marks?.made();
  return ["stamp", "ink", "paint"].map(how => log.filter(l => l[0] === how).map(l => l[1]));
};
const out = {};
"""


@unittest.skipUnless(NODE, "needs node to run the page's code")
class AFarFlatMapStampsItsLandmarks(unittest.TestCase):
    def page(self, script: str):
        done = subprocess.run([NODE, "-"], input=PAGE + stamps() + script + "\nconsole.log(JSON.stringify(out));",
                              check=True, capture_output=True, text=True, encoding="utf-8")
        return json.loads(done.stdout)

    def test_a_kind_is_inked_once_and_stamped_from_then_on(self):
        out = self.page("""
const world = [tile(1, "mine"), tile(2, "mine"), tile(3, "farm"), {pos: [4, 0], what: "sea"}];
out.first = ground(world); out.second = ground(world); out.newTile = ground([...world, tile(5, "mine")]);
out.back = cx === page; out.sheets = sheets.length;
""")
        # The first time all are inked on the page, and each kind is then painted once, the commonest first.
        self.assertEqual(out["first"], [[], ["mine", "mine", "farm"], ["mine", "farm"]])
        self.assertEqual(out["second"], [["mine", "mine", "farm"], [], []])
        self.assertEqual(out["newTile"], [["mine", "mine", "farm", "mine"], [], []])
        self.assertEqual((out["back"], out["sheets"]), (True, 1))

    def test_a_tile_whose_look_has_changed_is_never_shown_its_old_picture(self):
        out = self.page("""
const plain = tile(1, "mine"), field = tile(2, "iron", {resource: "iron"}), town = tile(3, "campus", {district: "campus"});
const world = [plain, field, town], say = name => { out[name] = ground(world); ground(world); out[name + "Then"] = ground(world)[0]; };
say("start"); cities.add("1,0"); say("city"); camps.add("1,0"); say("camp"); buildings.set("3,0", ["library"]); say("library");
SHOW_RESOURCES = false; say("noBadges"); state = {seed: 8, active_disasters: []}; say("otherWorld");
state.active_disasters = [{kind: "tornado", tiles: [[1, 0]]}]; out.storm = ground(world);
// A deposit on bare ground has no look of its own until its badge is shown.
const lone = [{pos: [9, 0], what: "fish", resource: "fish"}];
out.hidden = ground(lone); SHOW_RESOURCES = true; out.seen = ground(lone);
""")
        self.assertEqual(out["startThen"], ["mine", "iron badge", "campus"])
        self.assertEqual((out["city"][1], out["cityThen"][0]), (["mine low"], "mine low"))
        self.assertEqual((out["camp"][1], out["campThen"][0]), (["mine camp low"], "mine camp low"))
        self.assertEqual((out["library"][1], out["libraryThen"][2]), (["campus library"], "campus library"))
        self.assertEqual((out["noBadges"][0], out["noBadgesThen"][1]), ([], "iron"))
        self.assertEqual(out["otherWorld"][0], [])
        # Weather that moves is inked with its tile, and goes on no sheet.
        self.assertEqual(out["storm"], [["iron", "campus library"], ["mine camp low"], []])
        self.assertEqual((out["hidden"], out["seen"][1]), ([[], [], []], ["fish badge"]))

    def test_a_square_given_away_is_not_stamped_for_its_old_kind(self):
        out = self.page("""
const wave = (name, n) => Array.from({length: n}, (_, i) => tile(name * 1000 + i, "kind " + name + "/" + i));
out.wrong = 0; const see = tiles => { const said = ground(tiles), told = new Set(said[0]); for (const t of tiles) told.delete(t.what); out.wrong += told.size; return said; };
const first = wave(1, 300), second = wave(2, 400);
out.each = see(first)[2].length; for (let i = 0; i < 14; i++) see(first); out.held = see(first)[0].length;
// More kinds than there are squares: those the drawing had no use for make room.
// A kind that is in use keeps its picture meanwhile.
let before = 0; out.lost = 0;
for (let i = 0; i < 30; i++) { const n = see(second)[0].length; if (n < before) out.lost++; before = n; }
out.after = see(second)[0].length; out.gone = see(first)[0].length; out.room = flatMarks.across ** 2;
// And of more than the sheet holds at once, the rest are inked.
const crowd = wave(3, 700); for (let i = 0; i < 40; i++) see(crowd); const packed = see(crowd); out.crowd = [packed[0].length, packed[1].length];
out.squares = new Set([...flatMarks.places.values()].map(p => p.x + "," + p.y)).size === flatMarks.places.size;
""")
        self.assertEqual((out["each"], out["held"], out["room"]), (24, 300, 576))
        self.assertEqual((out["after"], out["lost"], out["wrong"]), (400, 0, 0))
        self.assertEqual(out["crowd"], [576, 124])
        self.assertLess(out["gone"], 300)
        self.assertTrue(out["squares"])

    def test_the_pictures_are_made_for_the_zoom_and_only_far_off_and_unturned(self):
        out = self.page("""
const world = [tile(1, "mine")], at = (scale, dpr = 1, rot = 0) => { cam.scale = scale; DPR = dpr; cam.rot = rot; ground(world); return ground(world)[0].length; };
out.far = at(.2); const fine = flatMarks.fine; out.fine = +fine.toFixed(3);
out.near = [at(.24), flatMarks.fine === fine]; cam.scale = .3; out.remade = ground(world); out.nearer = [at(.3), flatMarks.fine === fine];
out.close = at(.5); out.sharp = at(.45, 2); out.turned = at(.2, 1, .3); out.phone = [at(.39, 2), flatMarks.side * flatMarks.across];
dropFlatMarks(); out.dropped = [flatMarks.canvas, sheets.at(-1).width]; out.again = at(.39, 2);
""")
        self.assertEqual((out["far"], out["fine"]), (1, .35))
        self.assertEqual((out["near"], out["nearer"]), ([1, True], [1, False]))
        # A new grid has none of the old pictures: the tile is inked until its own is there.
        self.assertEqual(out["remade"], [[], ["mine"], ["mine"]])
        self.assertEqual((out["close"], out["sharp"], out["turned"]), (0, 0, 0))
        self.assertEqual(out["phone"][0], 1)
        self.assertLessEqual(out["phone"][1], 2048)
        self.assertEqual((out["dropped"], out["again"]), ([None, 0], 1))

    def test_the_ground_asks_the_stamps_before_it_inks_a_tile(self):
        ground = function("drawFlatGround")
        self.assertIn("if (!marks?.stamp(t, k, x, y)) drawFlatTileMarks(t, k, x, y, cityTiles, campSet, districtBuildings);", ground)
        self.assertLess(ground.index("marks?.stamp("), ground.index("marks?.made();"))
        # Fallout breathes, so its sign is on no sheet.
        self.assertNotIn("drawFalloutSign", function("drawFlatTileMarks"))
        self.assertLess(ground.index("marks?.made();"), ground.index("drawFalloutSign(t, x, yy - elev(t))"))


if __name__ == "__main__":
    unittest.main()

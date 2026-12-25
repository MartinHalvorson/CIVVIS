#!/usr/bin/env python3
"""The kept ground of a flat world is the ground as it would be painted anew.

With a whole world in view its ground is one picture, and a turn paints boxes of
it round what changed (`flatChart`, web/assets/app_setup.js). What may go wrong
is ground of an earlier turn left standing, so here a small world is played on
canvases of real pixels and each picture is compared with one painted whole.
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


def cut(start: str, end: str) -> str:
    source = text("app_setup.js")
    at = source.index(start)
    return source[at:source.index(end, at)]


def function(name: str, file: str = "app.js") -> str:
    source = text(file)
    at = source.index(f"\nfunction {name}(") + 1
    return source[at:source.index("\n}\n", at) + 3]


# A world of 14 by 9 tiles, a hex side 10 pixels long. A painter writes a number
# into every pixel it inks: a tile's ground, a dot on each side that faces other
# land, a dot on a neighbour that a road or ice joins, and a mark that reaches
# furthest. That is what the page's painters read of a tile and as far as they reach.
PAGE = """
const S = 10, SQ3 = Math.sqrt(3), YS = .92, COSR = 1, SINR = 0;
let DPR = 1, MAPW = 200, MAPH = 150, mapLens = "", wraps = true, wrapsDown = false, tilt = 1, veiled = false, open = false, pane = false;
let gpuNeedsSettledPaint = false, cameraZoom = null, cameraFlight = null, touchGesture = null, clock = 0, falloutHeld = new Set(), glowing = [], sites = new Map(), paintings = [], shows = [], clips = [], failing = false, seesAll = true;
const canvasOf = (width, height) => {
  let px = null, w = width, h = height;
  const fresh = () => { px = new Int32Array(w * h); };
  const c = {get width() { return w; }, set width(v) { w = v; fresh(); }, get height() { return h; }, set height(v) { h = v; fresh(); }, get px() { return px; }};
  const each = (x, y, across, down, go) => { for (let j = Math.max(0, y); j < Math.min(h, y + down); j++) for (let i = Math.max(0, x); i < Math.min(w, x + across); i++) go(j * w + i); };
  const ink = {canvas: c, setTransform() {}, save() {}, restore() {}, beginPath() { ink.path = []; }, lineTo(x, y) { ink.path.push([x, y]); }, closePath() {},
    clip() { clips.push(ink.path); }, fillRect() {}, clearRect(...box) { each(...box, i => { px[i] = 0; }); },
    drawImage(from, ...at) { if (at.length <= 4) shows.push(at); else each(...at.slice(4), i => { if (from.px[i]) px[i] = from.px[i]; }); },
    disc(x, y, r, value) { each(Math.floor(x - r), Math.floor(y - r), 2 * r + 3, 2 * r + 3, i => { if (Math.hypot(i % w + .5 - x, Math.floor(i / w) + .5 - y) <= r) px[i] = value; }); }};
  c.getContext = () => ink; fresh(); return c;
};
const document = {createElement: () => canvasOf(1, 1), documentElement: {classList: {contains: name => name === "strange-pane" && pane}}};
const cv = canvasOf(200, 150); let cx = cv.getContext("2d");
const cam = {x: 40, y: 50, scale: 1, rot: 0}, cameraTiltProjection = () => tilt, key = pos => pos[0] + "," + pos[1];
const W = 14, H = 9, WW = () => S * SQ3 * W, WH = () => S * 1.5 * H, mapWrapsX = () => wraps, mapWrapsY = () => wrapsDown;
const wrapX = x => wraps ? x + Math.round((cam.x - x) / WW()) * WW() : x, chartIsOpen = () => open, mapEdgeVeiled = () => veiled;
const hexXY = (q, r) => [wrapX(S * SQ3 * (q + r / 2)) - cam.x, (S * 1.5 * r - cam.y) * YS];
const isNaturalWonder = feature => feature === "peak", districtBuildingsByTile = () => sites, falloutTiles = () => glowing;
const flatGround = {moving: null, shown: false}, flatWorldTransform = () => {}, dropFlatPictures = () => {};
let TMAP = new Map(), state = null;
const tileSight = () => ({visible: seesAll ? TMAP : new Map(), turnVisible: seesAll ? TMAP : new Map()});
const collectFlatOnscreenTiles = (across, top, bottom) => state.map.tiles.map(t => { const [x, y] = hexXY(...t.pos); return [y, x, t]; })
  .filter(([y, x]) => Math.abs(x) <= across && y >= top && y <= bottom);
const code = value => { let h = 7; for (const c of JSON.stringify(value)) h = (h * 31 + c.charCodeAt(0)) | 0; return h || 1; };
const SIDES = [[1, 0], [1, -1], [0, -1], [-1, 0], [-1, 1], [0, 1]];
const canon = ([q, r]) => { const col = q + (r - (r & 1)) / 2; return [((col % W) + W) % W - (r - (r & 1)) / 2, r]; };
function drawFlatGround() {
  if (failing) throw Error("a painter that fails");
  cx.clearRect(0, 0, cx.canvas.width, cx.canvas.height);
  const scale = DPR * cam.scale, all = collectFlatOnscreenTiles(1e9, -1e9, 1e9), drawn = all.filter(flatChart.near).sort((a, b) => a[0] - b[0] || a[1] - b[1]);
  const at = (x, y) => [x * scale + cx.canvas.width / 2, y * scale + cx.canvas.height / 2];
  paintings.push({drawn: drawn.length, of: all.length, wonders: drawn.filter(e => isNaturalWonder(e[2].feature)).length});
  for (const [y, x, t] of drawn) cx.disc(...at(x, y), .9 * S * scale, code([t.pos, t.terrain, t.feature]));
  for (const [y, x, t] of drawn) for (const [dq, dr] of SIDES) {
    const n = TMAP.get(key(canon([t.pos[0] + dq, t.pos[1] + dr]))); if (!n) continue;
    const mx = S * SQ3 * (dq + dr / 2), my = S * 1.5 * dr * YS;
    if (t.owner !== null && n.owner !== t.owner) cx.disc(...at(x + mx * .42, y + my * .42), .35 * S * scale, code(["side", t.owner]));
    if (t.road && n.road) cx.disc(...at(x + mx * .1, y + my * .1), .3 * S * scale, code(["road", dq, dr]));
    if (t.feature === "ice" && n.feature === "ice") cx.disc(...at(x - mx * .1, y - my * .1), .3 * S * scale, code(["ice joins", dq, dr]));
  }
  const camps = new Set(state.camps.map(key)), cities = new Set(state.cities.map(c => key(c.pos)));
  for (const [y, x, t] of drawn) {
    const k = key(t.pos), storm = state.active_disasters.some(e => e.tiles.some(p => key(p) === k));
    const mark = [t.improvement, t.resource, t.district, t.pillaged, t.storm, camps.has(k), cities.has(k), sites.get(k) || null, glowing.some(g => key(g.pos) === k) && state.turn, storm && state.turn].map(v => v || null);
    if (mark.some(Boolean)) cx.disc(...at(x, y), 1.55 * S * scale, code(mark));
  }
}
let seed = 5; const roll = n => { seed = (seed * 1103515245 + 12345) & 0x7fffffff; return (seed >> 8) % n; };
const begin = () => {
  const tiles = []; for (let r = 0; r < H; r++) for (let c = 0; c < W; c++) tiles.push({pos: canon([c - (r - (r & 1)) / 2, r]), terrain: "t" + roll(4), feature: null, owner: null, appeal: 0, yields: {food: 1}, cliff_edges: [false, true]});
  TMAP = new Map(tiles.map(t => [key(t.pos), t]));
  state = {turn: 1, seed: 7, view_player: null, map: {width: W, height: H, tiles}, camps: [], cities: [], active_disasters: []};
};
// The next turn: the tiles that `changes` names by their number, each a new object as the page gets them.
const turn = (changes = {}, more = {}) => {
  const tiles = state.map.tiles.slice(); for (const [at, change] of Object.entries(changes)) tiles[at] = {...tiles[at], ...change};
  TMAP = new Map(tiles.map(t => [key(t.pos), t])); state = {...state, turn: state.turn + 1, map: {...state.map, tiles}, ...more};
};
const show = (moving = null) => { flatGround.moving = moving; try { return chartedFlatGround(clock); } finally { flatGround.moving = null; } };
// Pixels of the kept picture that a whole painting has otherwise.
const wrong = () => { const kept = flatChart.canvas.px.slice(), was = [flatChart.tiles, flatChart.beside, flatChart.turns, flatChart.lasts, {...flatChart.stats}, paintings.slice()];
  paintFlatChart(0, true); const now = flatChart.canvas.px; let n = 0; for (let i = 0; i < now.length; i++) if (now[i] !== kept[i]) n++;
  now.set(kept); [flatChart.tiles, flatChart.beside, flatChart.turns, flatChart.lasts, flatChart.stats, paintings] = was; return n; };
const stats = () => [flatChart.stats.whole, flatChart.stats.patched, flatChart.stats.shown];
const out = {};
begin();
"""


@unittest.skipUnless(NODE, "needs node to run the page's code")
class KeptGround(unittest.TestCase):
    def page(self, script: str):
        source = PAGE + cut("// --- The ground of a whole world, kept from turn to turn",
                            "// --- end of the kept ground of a whole world")
        done = subprocess.run([NODE, "-"], input=source + script + "\nconsole.log(JSON.stringify(out));",
                              capture_output=True, text=True, encoding="utf-8")
        self.assertEqual(done.returncode, 0, done.stderr[-1500:])
        return json.loads(done.stdout)

    def test_every_turn_leaves_the_ground_a_whole_painting_would(self):
        out = self.page("""
const FIELDS = [() => ({owner: [null, 0, 1, 2][roll(4)]}), () => ({improvement: [null, "farm", "mine"][roll(3)]}), () => ({feature: [null, "ice", "woods"][roll(3)]}),
  () => ({road: [0, 1][roll(2)]}), () => ({pillaged: Boolean(roll(2))}), () => ({resource: [null, "iron"][roll(2)]}), () => ({storm: roll(3)}),
  () => ({terrain: "t" + roll(4)}), () => ({appeal: roll(9), yields: {food: roll(5)}})];
out.runs = [];
for (const round of [true, false]) for (const scale of [1, .83]) for (const dpr of [1, 1.5]) {
  wraps = round; cam.scale = scale; DPR = dpr; MAPW = 200 / dpr; MAPH = 150 / dpr; begin(); sites = new Map(); glowing = [];
  show(); show(); let off = 0, before = stats();
  for (let i = 0; i < 45; i++) {
    const changes = {}; for (let n = roll(4); n >= 0; n--) changes[roll(W * H)] = FIELDS[roll(FIELDS.length)]();
    const somewhere = () => canon([roll(W), roll(H)]), more = {};
    if (!roll(4)) more.camps = [somewhere()]; if (!roll(5)) more.cities = [{pos: somewhere()}, {pos: somewhere()}];
    if (!roll(5)) more.active_disasters = roll(2) ? [{kind: "storm", tiles: [somewhere()]}] : [];
    if (!roll(5)) sites = new Map(roll(2) ? [[key(somewhere()), [{id: "library", pillaged: Boolean(roll(2))}]]] : []);
    if (!roll(6)) glowing = roll(2) ? [state.map.tiles[roll(W * H)]] : [];
    cam.x += 1.3; turn(changes, more); show(); off += wrong(); show(true);
  }
  const after = stats(); out.runs.push([off, after[1] - before[1], after[0] - before[0]]);
}
""")
        self.assertEqual(len(out["runs"]), 8)
        for off, patched, whole in out["runs"]:
            self.assertEqual(off, 0)
            self.assertGreater(patched, 30)
            self.assertLess(whole, 10)

    def test_a_patch_paints_little_and_a_turn_nobody_sees_paints_nothing(self):
        out = self.page("""
show(); show(); flatChart.lasts = 32; paintings.length = 0;
turn({60: {improvement: "farm"}}); show(); out.farm = paintings.splice(0);
turn({60: {appeal: 4, yields: {food: 9}, owner_city: 3, tourism: 2}}); show(); out.unread = paintings.splice(0);
turn({60: {cliff_edges: [false, true]}, 61: {resource: undefined}}); show(); out.sameAgain = paintings.splice(0);
turn({61: {owner: 0}}); show(); out.firstEmpire = paintings.splice(0).length; out.wrong = wrong();
const every = {}; for (let i = 0; i < W * H; i += 2) every[i] = {terrain: "new"};
const wholes = flatChart.stats.whole; turn(every); show(); out.everywhere = flatChart.stats.whole - wholes;
""")
        self.assertEqual(len(out["farm"]), 1)
        self.assertLess(out["farm"][0]["drawn"], out["farm"][0]["of"] / 4)
        self.assertEqual((out["unread"], out["sameAgain"]), ([], []))
        self.assertEqual((out["firstEmpire"], out["wrong"]), (1, 0))
        self.assertEqual(out["everywhere"], 1)

    def test_what_no_tile_shows_paints_it_all(self):
        out = self.page("""
out.first = [show() === null, show() !== null, stats()];
show(); out.askedAgain = stats(); show(true); show(false); out.frames = stats();
turn(); show(true); show(); out.settles = stats();
// It is not trusted for long at first.
begin(); flatChart.view = ""; flatChart.lasts = 32; show(); show(); out.wholeAt = []; for (let i = 1; i <= 100; i++) { const n = flatChart.stats.whole; turn({[i]: {owner: 1}}); show(); if (flatChart.stats.whole > n) out.wholeAt.push(i); }
flatChart.tiles = null; turn(); const n = flatChart.stats.whole; show(); out.owed = flatChart.stats.whole - n;
failing = true; turn({5: {owner: 2}}); try { show(); } catch (e) { out.failed = [cx === cv.getContext("2d"), MAPW, MAPH, cam.y, flatChart.near === null]; } failing = false; show(); out.afterwards = wrong();
turn({50: {feature: "peak"}}); show(); const k = flatChart.stats.whole; paintings.length = 0; turn({50: {storm: 1}, 0: {owner: 1}}); show(); out.stormOnAPeak = [flatChart.stats.whole - k, paintings.map(p => p.wonders)];
turn({0: {owner: 2}}); show(); out.farFromThePeak = paintings.at(-1).wonders; turn({50: {feature: null}}); show(); out.peakGone = flatChart.stats.whole - k;
""")
        self.assertEqual(out["first"], [True, True, [1, 0, 1]])
        self.assertEqual(out["askedAgain"], [2, 0, 2])
        self.assertEqual(out["frames"], [2, 0, 4])
        self.assertEqual(out["settles"], [3, 0, 6])
        self.assertEqual(out["wholeAt"], [2, 6, 14, 30, 62, 94])
        self.assertEqual(out["owed"], 1)
        self.assertEqual(out["failed"], [True, 200, 150, 50, True])
        self.assertEqual(out["afterwards"], 0)
        self.assertEqual(out["stormOnAPeak"], [0, [1]])
        self.assertEqual((out["farFromThePeak"], out["peakGone"]), (1, 1))

    def test_a_view_it_is_not_good_for_is_painted_as_it_was(self):
        out = self.page("""
const tried = (name, set, back) => { show(); show(); const had = Boolean(flatChart.canvas); set(); const drawn = [show(), show()]; out[name] = [had, drawn.every(d => d === null), flatChart.canvas]; back(); };
tried("lens", () => { mapLens = "settler"; }, () => { mapLens = ""; });
tried("turned", () => { cam.rot = 1; }, () => { cam.rot = 0; });
tried("tilted", () => { tilt = .8; }, () => { tilt = 1; });
tried("roundBothWays", () => { wrapsDown = true; }, () => { wrapsDown = false; });
tried("falloutOnItsWay", () => { falloutHeld = new Set(["1,1"]); }, () => { falloutHeld = new Set(); });
tried("anEmpiresOwnView", () => { state.view_player = 0; }, () => { state.view_player = null; });
tried("fog", () => { seesAll = false; }, () => { seesAll = true; });
tried("notAllFound", () => { TMAP.delete("0,0"); }, () => { begin(); });
tried("paper", () => { veiled = true; }, () => { veiled = false; });
tried("openChart", () => { open = true; }, () => { open = false; });
tried("strange", () => { pane = true; }, () => { pane = false; });
tried("otherCanvas", () => { cx = canvasOf(400, 300).getContext(); }, () => { cx = cv.getContext(); });
tried("near", () => { cam.scale = 3; }, () => { cam.scale = 1; });
""")
        self.assertEqual(len(out), 13)
        for name, seen in out.items():
            self.assertEqual(seen, [True, True, None], name)

    def test_the_picture_covers_the_view_on_whole_pixels(self):
        out = self.page("""
out.gaps = 0; out.soft = 0; out.copies = new Set(); show(); show();
for (let i = 0; i < 700; i++) {
  cam.x += .77; shows.length = clips.length = 0; show(true);
  const inked = flatChart.canvas.width - 2 * Math.ceil(3 * S) - 1, spans = shows.map(([x]) => [x + (flatChart.canvas.width - inked) / 2, x + (flatChart.canvas.width + inked) / 2]).sort((a, b) => a[0] - b[0]);
  if (shows.some(at => at.some(v => !Number.isInteger(v)))) out.soft++;
  let reach = 0; for (const [a, z] of spans) if (a <= reach + 1) reach = Math.max(reach, z); if (reach < 199) out.gaps++;
  out.copies.add(shows.length); out.clipped = (out.clipped || 0) + clips.length;
}
out.copies = [...out.copies];
// A view wider than the world: one of each tile, where it is nearest to the camera.
MAPW = 340; cv.width = 340; cx = cv.getContext("2d"); show(); show(); out.missing = out.twice = 0;
const inside = (path, x, y) => { let odd = false; for (let i = 0, j = path.length - 1; i < path.length; j = i++) { const [ax, ay] = path[i], [bx, by] = path[j]; if (ay > y !== by > y && x < (bx - ax) * (y - ay) / (by - ay) + ax) odd = !odd; } return odd; };
for (let i = 0; i < 300; i++) {
  cam.x += .77; clips.length = 0; show(true); const [path] = clips;
  for (const t of state.map.tiles) { const [x, y] = hexXY(...t.pos), px = x + 170, py = y + 75, half = S * SQ3 / 2;
    for (const side of [-half + 2.2, 0, half - 2.2]) if (!inside(path, px + side, py)) out.missing++;
    for (const past of [-WW(), WW()]) if (inside(path, px + past, py)) out.twice++; }
}
wraps = false; show(); show(); shows.length = clips.length = 0; show(true); out.bounded = [shows.length, clips.length];
""")
        self.assertEqual((out["gaps"], out["soft"], out["clipped"]), (0, 0, 0))
        self.assertLessEqual(max(out["copies"]), 3)
        self.assertEqual((out["missing"], out["twice"]), (0, 0))
        self.assertEqual(out["bounded"], [1, 0])

    def test_a_zoom_is_shown_the_picture_there_is_and_a_rest_a_sharp_one(self):
        out = self.page("""
show(); show(); const {canvas} = flatChart, told = () => { const s = gpuNeedsSettledPaint; gpuNeedsSettledPaint = false; return s; };
paintings.length = 0; out.frames = [];
for (const scale of [1.2, 1.7, 2, 1.4, .8, .5]) { cam.scale = scale; shows.length = 0; const over = show(true); const [at] = shows;
  out.frames.push([over !== null, at.length === 4 && Math.abs(at[2] / canvas.width - scale) < 1e-9 && Math.abs(at[3] / canvas.height - scale) < 1e-9, told()]);
  // The world's middle of the picture is where the camera has it.
  const mid = shows.map(([x, y, w, h]) => [x + w / 2 - 100 - scale * (wrapX(flatChart.x) - cam.x), y + h / 2 - 75 - scale * YS * (flatChart.y - cam.y)]);
  out.placed = Math.max(out.placed || 0, Math.min(...mid.map(([x, y]) => Math.hypot(x, y)))); }
out.unpainted = [paintings.length, flatChart.scale, flatChart.canvas === canvas];
// A turn in mid-zoom is a patch at the picture's own scale.
turn({60: {improvement: "farm"}}); cam.scale = .7; show(true); out.turn = [paintings.length, paintings[0].drawn < paintings[0].of / 4, flatChart.scale, cam.scale, wrong()];
failing = true; turn({61: {improvement: "farm"}}); cam.scale = .71; try { show(true); } catch (e) { out.failed = [cam.scale, cam.x, MAPW]; } failing = false;
// The camera rests: the page asks once more, and then it is as sharp as ever.
told(); shows.length = 0; const settled = show(); out.rest = [settled !== null, flatChart.scale, shows.at(-1).length, told(), wrong()];
// Past twice as near or as far another is painted, for the scale of that frame.
const zoomTo = scale => { const n = flatChart.stats.whole; cam.scale = scale; show(true); return [flatChart.stats.whole - n, flatChart.scale]; };
out.far = [zoomTo(.4), zoomTo(.34), zoomTo(.3)]; out.near = [zoomTo(.5), zoomTo(.7)];
// So near that a picture would be too large it still serves up to twice, and is then dropped.
out.over = [zoomTo(1.4), zoomTo(1.5), zoomTo(2.9)]; cam.scale = 3.1; out.dropped = [show(true) === null, flatChart.canvas];
// A camera that only moves is shown nothing stretched, and one that jumps while nobody zooms is painted.
cam.scale = 1; show(); show(); cam.scale = 1.1; show(true); shows.length = 0; cam.x += 2; show(true); out.moved = [shows.at(-1).length, flatChart.scale, told()];
""")
        self.assertEqual(out["frames"], [[True, True, True]] * 6)
        self.assertLess(out["placed"], 1e-9)
        self.assertEqual(out["unpainted"], [0, 1, True])
        self.assertEqual(out["turn"], [1, True, 1, .7, 0])
        self.assertEqual(out["failed"], [.71, 40, 200])
        self.assertEqual(out["rest"], [True, .71, 2, False, 0])
        self.assertEqual(out["far"], [[0, .71], [1, .34], [0, .34]])
        self.assertEqual(out["near"], [[0, .34], [1, .7]])
        self.assertEqual(out["over"], [[0, .7], [1, 1.5], [0, 1.5]])
        self.assertEqual(out["dropped"], [True, None])
        self.assertEqual(out["moved"], [2, 1.1, True])

    def test_a_turn_in_mid_zoom_is_no_rest(self):
        # A turn draws for itself, between two frames of a zoom and at the scale of the first.
        out = self.page("""
const wholes = () => flatChart.stats.whole; let n = 0; const since = go => { n = wholes(); go(); return wholes() - n; };
const begun = () => { cameraZoom = cameraFlight = touchGesture = null; cam.scale = 1; clock += 1000; show(); show(); flatChart.lasts = 32; flatChart.turns = 0; gpuNeedsSettledPaint = false; };
const zoom = () => { for (let i = 1; i <= 8; i++) { clock += 40; cam.scale = 1 + i / 20; show(true); clock += 9; turn({[i]: {owner: 1}}); if (!show()) out.gone = true; } };
out.wholes = {}; out.wrong = {};
for (const [name, start] of [["wheel", () => { cameraZoom = {scale: 1.4}; }], ["flight", () => { cameraFlight = {scale: 1.4}; }], ["pinch", () => { touchGesture = {}; }]]) {
  begun(); start(); out.wholes[name] = [since(zoom), flatChart.scale]; out.wrong[name] = wrong();
  // At its end it is painted once, sharp: a wheel's lets go, and fingers only have to rest.
  if (name !== "pinch") cameraZoom = cameraFlight = null; else { out.held = since(() => { clock += 60; show(); }); clock += 100; }
  out.wholes[name].push(since(() => show()), flatChart.scale, since(() => { turn({40: {owner: 2}}); show(); }));
}
// What is asked again in mid-zoom, as when badges are switched off, is owed until the end of it.
begun(); cameraFlight = {scale: 1}; show(true); gpuNeedsSettledPaint = false; out.asked = [since(() => show()), gpuNeedsSettledPaint];
gpuNeedsSettledPaint = false; show(true); turn({}); show(); out.unasked = gpuNeedsSettledPaint;
// A zoom past twice paints another in a turn's drawing as in a frame. A page that jumps so far without a zoom does not.
begun(); cameraZoom = {}; show(true); cam.scale = .45; out.glides = [since(() => { turn({}); show(); }), flatChart.scale]; begun(); cam.scale = .45; out.jumps = [since(() => { if (show() === null) out.jumped = true; }), flatChart.canvas];
// Nor is one begun by the first frame of a view.
begun(); flatChart.asked = flatChart.view = ""; out.firstFrame = [show(true) === null, show(true) !== null];
""")
        self.assertEqual(out["wholes"], {name: [0, 1, 1, 1.4, 0] for name in ("wheel", "flight", "pinch")})
        self.assertEqual(out["wrong"], {"wheel": 0, "flight": 0, "pinch": 0})
        self.assertNotIn("gone", out)
        self.assertEqual((out["held"], out["asked"], out["unasked"]), (0, [0, True], False))
        self.assertEqual((out["glides"], out["jumps"], out["jumped"]), ([1, .45], [0, None], True))
        self.assertEqual(out["firstFrame"], [True, True])

    def test_a_change_shows_on_the_neighbours_and_past_the_seam(self):
        out = self.page("""
cam.x = WW() / 2; const all = {}; for (let i = 0; i < W * H; i++) all[i] = {owner: 2, road: 1, feature: "ice"};
turn(all); show(); show(); out.wrong = {}; out.patches = 0;
for (const [name, there, gone] of [["owner", 0, 2], ["road", 0, 1], ["feature", null, "ice"]])
  for (const at of [W * 4, W * 5 - 1, W * 3, W * 6 - 1, W * 4 + 5, W * 3 + 6, W * 5 + 7, W * 2 + 8]) for (const now of [there, gone]) {
    flatChart.lasts = 32; flatChart.turns = 0; const n = flatChart.stats.patched; turn({[at]: {[name]: now, improvement: now ? "mine" : null}}); show(); out.patches += flatChart.stats.patched - n; out.wrong[name] = (out.wrong[name] || 0) + wrong();
  }
""")
        self.assertEqual((out["patches"], out["wrong"]), (48, {"owner": 0, "road": 0, "feature": 0}))

    def test_what_lies_over_it_is_told_once_a_turn(self):
        out = self.page(function("drawFlatTileYieldOverlay") + """
state.cities = [{pos: [0, 0], citizens: {worked_tiles: [[1, 1], [2, 1]]}}, {pos: [3, 3]}];
show(); const first = show(), again = show(), frame = show(true); turn({}, {cities: []}); const next = show();
out.same = [first === again, first === frame, first === next]; out.worked = [[...first.workedSet], [...next.workedSet]];
out.tiles = [first.tiles.length === W * H, next.tiles === state.map.tiles, first.hiddenMap.cells.length];
// The yields of a world are drawn where they are in view.
var SHOW_YIELDS = true, signs = []; const elev = () => 0, drawTileYields = (t, x) => { signs.push(x); };
MAPW = 100; drawFlatTileYieldOverlay(state.map.tiles, new Set(), TMAP); out.signs = [signs.length, Math.max(...signs.map(Math.abs)) <= 70 + 1e-9];
out.inView = state.map.tiles.filter(t => Math.abs(hexXY(...t.pos)[0]) <= 50 + S).length;
""")
        self.assertEqual(out["same"], [True, True, False])
        self.assertEqual(out["worked"], [["1,1", "2,1"], []])
        self.assertEqual(out["tiles"], [True, True, 0])
        self.assertTrue(out["signs"][1])
        self.assertGreaterEqual(out["signs"][0], out["inView"])
        self.assertLess(out["signs"][0], 126)

    def test_the_page_paints_and_asks_as_the_picture_needs(self):
        ground = function("drawFlatGround")
        self.assertIn("if (kept) cx.clearRect(0, 0, cx.canvas.width, cx.canvas.height);", ground)
        self.assertIn("const onscreen = kept ? inView.filter(kept) :", ground)
        self.assertIn("const held = chartedFlatGround(now0) || heldFlatGround(now0);", function("flatGroundFor", "app_setup.js"))
        # A repaint that is left to the turn's own would else be a turn's boxes.
        self.assertRegex(function("repaintMap"), r"else if \(typeof flatChart !== \"undefined\"\) flatChart\.tiles = null;")
        self.assertIn("dropFlatChart();", function("dropFlatSheets", "app_setup.js"))
        # Fields left out are read by lenses and tooltips and by nothing that paints ground.
        unread = cut("const FLAT_TILE_UNREAD = new Set([", "]);")
        painters = "".join(function(name) for name in ("drawFlatGround", "drawFlatTileMarks", "drawFlatStrategicRoads", "drawDistrict", "drawImprovement"))
        for field in json.loads("[" + unread[unread.index("[") + 1:] + "]"):
            if field != "pos":
                self.assertNotRegex(painters, rf"\.{field}\b", field)


@unittest.skipUnless(NODE, "needs node to run the page's code")
class StampedTowns(unittest.TestCase):
    def test_a_town_is_painted_once_for_what_it_looks_like(self):
        script = """
const S = 36, sheets = [], log = [];
const canvas = name => { const squares = new Map(); let at = ""; const made = {width: 0, height: 0};
  const ink = {save() {}, restore() {}, beginPath() {}, clip() {}, clearRect() {}, setTransform() {}, rect(x, y) { at = x + "," + y; }, write(what) { squares.set(at, what); },
    drawImage(from, x, y) { log.push(["stamp", from.squares.get(x + "," + y)]); }}; made.squares = squares; made.getContext = () => ink; return made; };
const document = {createElement: () => { const c = canvas(); sheets.push(c); return c; }};
const page = canvas().getContext(); let cx = page, DPR = 1, LITF = 1, colour = "red"; const cam = {scale: .2, rot: 0}, cityBannerColor = owner => colour + owner;
const drawSettlement = c => { const what = [c.name, c.pop, cityBannerColor(c.owner), c.is_capital, LITF].join(); if (cx === page) log.push(["ink", what]); else { cx.write(what); log.push(["paint", what]); } };
const city = (n, more) => ({name: "c" + n, pos: [n, 0], pop: 3, owner: 0, is_capital: false, ...more});
const frame = cities => { log.length = 0; const towns = flatTownStamper(); for (const c of cities) if (!towns?.stamp(c, 0, 0)) drawSettlement(c, 0, 0); towns?.made();
  return ["stamp", "ink", "paint"].map(kind => log.filter(e => e[0] === kind).length); };
const right = cities => log.filter(e => e[0] !== "paint").map(e => e[1]).join("|") === cities.map(c => [c.name, c.pop, cityBannerColor(c.owner), c.is_capital, LITF].join()).join("|");
""" + cut("// ---- A flat map seen from afar stamps its landmarks", "// ---- end of the flat map's stamps") + """
const out = {}, two = [city(1), city(2)]; const told = (name, cities) => { out[name] = [...frame(cities), right(cities)]; };
told("first", two); told("again", two); told("grown", [city(1, {pop: 4}), city(2)]); told("taken", [city(1, {pop: 4, owner: 1}), city(2)]);
told("seat", [city(1, {pop: 4, owner: 1, is_capital: true}), city(2)]); LITF = -1; told("light", two); told("lightAgain", two); LITF = 1;
let off = 0; for (let i = 0; i < 40; i++) { const many = Array.from({length: 60}, (_, n) => city(n, {pop: n % 2 ? 9 : 1 + (i * 7 + n) % 20})); frame(many); if (!right(many)) off++; if (frame(many)[1] || !right(many)) off++; }
out.many = [off, sheets.length]; cam.scale = .3; told("nearer", two); cam.scale = .6; told("near", two); cam.scale = .2; DPR = 5; told("sharp", two); DPR = 1;
dropFlatMarks(); out.dropped = [flatTowns.canvas, sheets[0].width]; console.log(JSON.stringify(out));
"""
        done = subprocess.run([NODE, "-"], input=script, capture_output=True, text=True, encoding="utf-8")
        self.assertEqual(done.returncode, 0, done.stderr[-1500:])
        out = json.loads(done.stdout)
        self.assertEqual(out["first"], [0, 2, 2, True])
        self.assertEqual((out["again"], out["lightAgain"]), ([2, 0, 0, True], [2, 0, 0, True]))
        for change in ("grown", "taken", "seat"):
            self.assertEqual(out[change], [1, 1, 1, True], change)
        self.assertEqual((out["light"], out["nearer"]), ([0, 2, 2, True], [0, 2, 2, True]))
        self.assertEqual((out["near"], out["sharp"]), ([0, 2, 0, True], [0, 2, 0, True]))
        self.assertEqual(out["many"], [0, 1])
        self.assertEqual(out["dropped"], [None, 0])
        cities = function("drawFlatOverGround")
        self.assertIn("if (!towns?.stamp(c, x, y)) drawSettlement(c, x, y);", cities)
        self.assertLess(cities.index("towns?.stamp("), cities.index("towns?.made();"))


if __name__ == "__main__":
    unittest.main()

#!/usr/bin/env python3
"""The browser client's first automated check.

civvis.ai is one of two shipped products and its 30,738-line renderer had no
verification of any kind — no lint, no syntax check, no test. That absence is
why nobody splits `app.js`: the roadmap has listed it as a conflict hotspot for
weeks while the two Rust hotspots were dealt with, because a careless carve
breaks a live site and nothing would catch it.

The failure is not hypothetical and the supervisor's own header records it: "one
bad top-level lookup blanks the whole map — the sidebar, buttons and title still
paint, so it reads as 'CIVVIS is up but the game is not showing'. Cost most of
an afternoon on 2026-08-10."

## The invariant a split actually trips

A script the page loads has to be named in FOUR places, and missing any one of
them serves a page that 404s a script and paints half a client:

1. `<script src="/assets/NAME.js">` in `web/index.html`
2. `include_str!("../web/assets/NAME.js")` in `src/server.rs`, so the binary
   carries it
3. a row for `"/assets/NAME.js"` in the table `FILES` of `src/server/files.rs`,
   so the binary hands it over
4. the file itself on disk

These check all four agree, in both directions, so adding a script and
forgetting to serve it fails here instead of in a browser.

## And the hazard the split itself creates

Every one of these scripts is a classic script sharing one global scope. Two
`const` declarations of the same name across two files is a `SyntaxError` that
kills the whole page — not a shadowed variable, not a warning. Splitting a file
by moving declarations is exactly the operation that can produce one.
"""

from __future__ import annotations

import json
import re
import shutil
import subprocess
import unittest
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
INDEX = REPO / "web" / "index.html"
ASSETS = REPO / "web" / "assets"
SERVER = REPO / "src" / "server.rs"
FILES = REPO / "src" / "server" / "files.rs"

# A top-level declaration: `const X`, `let X`, `var X`, `function X`, `class X`
# written at column zero. Anything indented is inside a scope and cannot collide.
TOP_LEVEL = re.compile(r"^(?:const|let|var|function|class)\s+([A-Za-z_$][\w$]*)")
# `const` and `let` collide across scripts; `var` and `function` redeclare
# harmlessly, which is why the old inline controls could ever have worked.
FATAL_KINDS = re.compile(r"^(?:const|let|class)\s+([A-Za-z_$][\w$]*)")


def page_scripts() -> list[str]:
    """`/assets/*.js` sources the page loads (eager or lazy), in load order."""
    html = INDEX.read_text(encoding="utf-8")
    return re.findall(r'<script (?:src|data-lazy-script)="/assets/([A-Za-z0-9_.-]+\.js)"', html)


def worker_scripts() -> list[str]:
    """`/assets/*_worker.js` scripts spawned via `new Worker(...)` by client scripts,
    and the `*_shared.js` one a page fetches when it is asked to use the worker."""
    found: set[str] = set()
    for name in page_scripts():
        path = ASSETS / name
        if path.is_file():
            found.update(re.findall(r'"/assets/([A-Za-z0-9_.-]+_(?:worker|shared)\.js)"',
                                    path.read_text(encoding="utf-8")))
    return sorted(found)


def all_client_scripts() -> list[str]:
    return [*page_scripts(), *(name for name in worker_scripts() if name not in set(page_scripts()))]


def embedded_scripts() -> set[str]:
    text = SERVER.read_text(encoding="utf-8")
    return set(re.findall(r'include_str!\("\.\./web/assets/([A-Za-z0-9_.-]+\.js)"\)', text))


def served_scripts() -> set[str]:
    text = FILES.read_text(encoding="utf-8")
    # Only text! rows inside FILES register scripts, in either build mode.
    rows = text.partition("const FILES:")[2].partition("\n];")[0]
    return set(re.findall(r'^ +text!\("/assets/([A-Za-z0-9_.-]+\.js)",', rows, re.M))


def declarations(path: Path, pattern: re.Pattern) -> dict[str, int]:
    names: dict[str, int] = {}
    for number, line in enumerate(path.read_text(encoding="utf-8").split("\n"), 1):
        match = pattern.match(line)
        if match:
            names.setdefault(match.group(1), number)
    return names


class TheScriptChainAgrees(unittest.TestCase):
    def test_the_page_loads_at_least_the_renderer(self):
        scripts = page_scripts()
        self.assertIn("app.js", scripts, "the page stopped loading the renderer")

    def test_every_script_the_page_loads_exists_on_disk(self):
        for name in all_client_scripts():
            self.assertTrue(
                (ASSETS / name).is_file(),
                f"client references /assets/{name}, which is not in web/assets/",
            )

    def test_every_script_the_page_loads_is_embedded_in_the_binary(self):
        missing = [n for n in all_client_scripts() if n not in embedded_scripts()]
        self.assertEqual(
            missing,
            [],
            f"client references {missing} but server.rs does not include_str! them, "
            f"so a published build ships a page that cannot find its own script.",
        )

    def test_every_script_the_page_loads_has_a_route(self):
        routes = served_scripts()
        missing = [n for n in all_client_scripts() if n not in routes]
        self.assertEqual(
            missing,
            [],
            f"client references {missing} but FILES in src/server/files.rs has no "
            f"row for them, so the browser gets a 404 and the page paints without "
            f"them.",
        )

    def test_the_debugger_bundle_is_lazy_loaded_on_the_front_door(self):
        html = INDEX.read_text(encoding="utf-8")
        self.assertIn('data-lazy-script="/assets/app_debugger.js"', html)
        self.assertNotIn('<script src="/assets/app_debugger.js"', html)

    def test_nothing_is_embedded_that_the_page_never_loads(self):
        # Dead weight in the binary, and a sign a script was removed from the
        # page without being removed from the server.
        orphans = sorted(embedded_scripts() - set(all_client_scripts()))
        self.assertEqual(
            orphans,
            [],
            f"server.rs embeds {orphans}, which neither index.html nor any client script loads",
        )


class OneGlobalScope(unittest.TestCase):
    """Every served script shares one scope, so a repeated name is fatal."""

    def test_no_const_or_class_name_is_declared_in_two_scripts(self):
        seen: dict[str, tuple[str, int]] = {}
        clashes = []
        for name in page_scripts():
            for symbol, line in declarations(ASSETS / name, FATAL_KINDS).items():
                if symbol in seen:
                    first_file, first_line = seen[symbol]
                    clashes.append(
                        f"{symbol}: {first_file}:{first_line} and {name}:{line}"
                    )
                else:
                    seen[symbol] = (name, line)
        self.assertEqual(
            clashes,
            [],
            "these names are declared at the top level of two scripts that share "
            "one global scope. `const`/`let`/`class` redeclaration is a "
            "SyntaxError that kills the whole page, not a shadowed variable:\n  "
            + "\n  ".join(clashes),
        )

    def test_no_script_declares_the_same_name_twice_itself(self):
        """Redeclaration inside one file is the same SyntaxError.

        Missed by the cross-file check on the first attempt, and found by
        reintroducing the bug: a name moved OUT of app.js and then re-added to
        the file it moved to is a duplicate within one script, which the
        cross-file comparison cannot see.
        """
        for name in page_scripts():
            counts: dict[str, list[int]] = {}
            path = ASSETS / name
            for number, line in enumerate(path.read_text().split("\n"), 1):
                match = FATAL_KINDS.match(line)
                if match:
                    counts.setdefault(match.group(1), []).append(number)
            repeats = {k: v for k, v in counts.items() if len(v) > 1}
            self.assertEqual(
                repeats,
                {},
                f"{name} declares these names twice at the top level, which is a "
                f"SyntaxError that kills the page: {repeats}",
            )

    def test_the_split_is_measured_so_it_can_be_continued(self):
        # Not a threshold to satisfy — a number in the record, so the next carve
        # can see whether it moved.
        sizes = {n: len((ASSETS / n).read_text().split("\n")) for n in page_scripts()}
        biggest = max(sizes.values())
        self.assertGreater(
            len(sizes), 1, "the client is a single script again; the carve was reverted"
        )
        self.assertLess(
            biggest,
            40_000,
            f"a client script reached {biggest} lines: {sizes}",
        )


class TextHasNoWeightBetweenTwoFaces(unittest.TestCase):
    """650, 750 and 850 look like the next weight up in a font that has a file
    for each weight, and cost a Mac one more copy of its font for every size
    they are used at (docs/VIEWER_SMOOTHNESS.md, 2027-01-01)."""

    WEIGHT = re.compile(r"""font-weight: ?[1-9]50\b|\bfont: ?(?:italic )?[1-9]50 |["'`][1-9]50 [^"'`]*px """
                        r"""|\? [5-8]50 : [4-9]00\b|\? [4-9]00 : [5-8]50\b""")

    def test_the_page_and_its_scripts_name_none(self):
        found = [f"{path.name}:{number}: {match.group(0)}"
                 for path in [INDEX, *sorted(ASSETS.glob("*.js"))]
                 for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1)
                 for match in self.WEIGHT.finditer(line)]
        self.assertEqual(found, [], "use the next weight up: 700, 800 or 900")

    def test_the_rule_knows_one_when_it_sees_one(self):
        for text in ("a { font-weight: 650; }", "a { font: 850 1.04em/1 var(--font-ui); }", 'cx.font = "650 10px system-ui"',
                     "cx.font = `750 ${step}px system-ui`", "drawn(x, cityState ? 650 : 800, size)"):
            self.assertTrue(self.WEIGHT.search(text), text)
        for text in ("a { font-weight: 800; }", "bottom:750", "const MAPH = 850;"):
            self.assertFalse(self.WEIGHT.search(text), text)


class ThePublishPipelineVisitsEveryScript(unittest.TestCase):
    """A carve must not strand a root-absolute asset reference in a lane.

    `web/index.html` and the scripts ask for assets from the site root, which
    is where a desktop build serves them. Published, they sit beside the page
    instead, so `beta/publish.sh` rewrites `"/assets/` to `"assets/`.

    That rewrite named ONE script. The day the renderer was carved further,
    `app_palette.js` carried `"/assets/feature-atlas.png"` and two more like
    it, and a script the rewrite never visited would have kept them
    root-absolute: published at /test they resolve against the site root, 404,
    and the terrain atlases silently do not load. `beta/verify.py` would not
    have caught it either — it checks `index.html` for surviving `"/assets/`
    and nothing else.

    Found before it shipped, and gated here so the next carve cannot repeat it.
    """

    PUBLISH = REPO / "beta" / "publish.sh"
    CACHE_BUST = REPO / "beta" / "cache_bust.py"

    def test_the_rewrite_reads_every_script_not_a_named_one(self):
        source = self.PUBLISH.read_text(encoding="utf-8")
        self.assertIn(
            'assets.glob("*.js")',
            source,
            "beta/publish.sh rewrites a hardcoded script instead of every one "
            "the lane ships; a carved-out script keeps its root-absolute asset "
            "references and 404s in a published lane",
        )
        self.assertNotIn(
            'app_js = assets / "app.js"',
            source,
            "beta/publish.sh is back to naming one script",
        )

    def test_cache_busting_versions_every_script(self):
        source = self.CACHE_BUST.read_text(encoding="utf-8")
        self.assertIn(
            'glob("*.js")',
            source,
            "beta/cache_bust.py versions the atlas references of one named "
            "script, so a carved-out script's atlases keep a stale cache",
        )

    def test_a_script_with_root_absolute_assets_is_actually_rewritten(self):
        # The reason the two checks above matter: these files really do carry
        # root-absolute references, so a pipeline that skips one ships a 404.
        carrying = [
            name
            for name in page_scripts()
            if '"/assets/' in (ASSETS / name).read_text(encoding="utf-8")
        ]
        self.assertTrue(
            carrying,
            "no served script references /assets/ any more; if that is real, "
            "the two checks above are guarding something that no longer exists",
        )


NODE = shutil.which("node")


@unittest.skipUnless(NODE, "no node on this host; CI runners have one")
class EveryScriptParses(unittest.TestCase):
    """`node --check` is the cheapest real check this client has ever had."""

    def test_each_script_the_page_loads_parses(self):
        for name in all_client_scripts():
            done = subprocess.run(
                [NODE, "--check", str(ASSETS / name)],
                capture_output=True,
                text=True,
                timeout=120,
            )
            self.assertEqual(
                done.returncode,
                0,
                f"web/assets/{name} does not parse:\n{done.stderr.strip()}",
            )


@unittest.skipUnless(NODE, "no node on this host")
class HorseTileYields(unittest.TestCase):
    def test_map_pips_and_hover_agree_on_horses_and_pastures(self):
        app = (ASSETS / "app.js").read_text(encoding="utf-8")

        def between(first, following):
            start = app.index(first)
            return app[start:app.index(following, start)]

        catalog = {}
        for table, keys in (("terrains", ["grassland", "plains"]),
                            ("resources", ["horses"]), ("improvements", ["pasture"])):
            rows = json.loads((REPO / "data" / (table + ".json")).read_text(encoding="utf-8"))
            catalog[table] = {key: rows[key] for key in keys}
        code = (
            'const assert = require("node:assert/strict");\n'
            'const S = 40, state = {turn: 181}, RULES = ' + json.dumps(catalog) + ';\n'
            + between("const YIELD_PLATE_PAD =", "function strategicYieldCenterY(")
            + between("function fmtYield(", "function yieldStr(")
            + between("function titleCase(", "\n") + "\n"
            + between("function engineTileYields(", "const SOFT_FEATURES")
            + between("function ruleSpec(", "function tileImpassable(")
            + between("function tileImprovementYields(", "function civPossessive(")
            + between("function emptyTileYields(", "function tileBuiltTipLines(")
            + r"""
function check(tile, food, production) {
  const total = {...emptyTileYields(), food, production};
  assert.deepEqual(tileTotalYields(tile), total);
  const signs = yieldPipLayout(tileYieldFull(tile), 4.4).flatMap(row => row.clusters);
  assert.deepEqual(signs.map(c => [c.kind, Number(c.signs[0].label) || c.signs.length]),
                   [["food", food], ["production", production]].filter(([,n]) => n));
}
const grass = {terrain: "grassland", resource: "horses"};
check({...grass, resource: null}, 2, 0);
check(grass, 3, 1);
const inactive = {...grass, owner: 0, resource_inactive: true,
  yields: {...emptyTileYields(), food: 2}};
check(inactive, 2, 0);
assert.match(tileBaseYieldLines(inactive).join(" "), /Resource yields: none until the owner discovers it/);
assert.doesNotMatch(tileBaseYieldLines(inactive).join(" "), /Other tile yields/);
check({...inactive, yields: null}, 2, 0);
check({...inactive, resource_inactive: false, yields: null}, 3, 1);
check({...grass, terrain: "plains"}, 2, 2);
const pasture = {...grass, improvement: "pasture"};
check(pasture, 3, 2);
check({...pasture, pillaged: true}, 3, 1);
const upgraded = {...pasture,
  yields: {...emptyTileYields(), food: 5, production: 3},
  improvement_yields: {food: 2, production: 2}};
check(upgraded, 5, 3);
assert.match(improvementTipLines(upgraded).join(" "), /Improvement yields: 2 food 2 production/);
assert.doesNotMatch(tileBaseYieldLines(upgraded).join(" "), /Other tile yields/);
const pillaged = {...upgraded, pillaged: true, yields: {...emptyTileYields(), food: 3, production: 1}};
check(pillaged, 3, 1);
assert.match(improvementTipLines(pillaged).join(" "), /Pasture \(pillaged\).*Improvement yields: none/);
assert.doesNotMatch(tileBaseYieldLines(pillaged).join(" "), /Other tile yields/);
const corrected = {...upgraded, yields: {...upgraded.yields, food: 6}};
check(corrected, 6, 3);
assert.match(tileBaseYieldLines(corrected).join(" "), /Other tile yields: 1 food/);
check({...pasture, flooded: true}, 0, 0);
assert.match(improvementTipLines({...pasture, flooded: true}).join(" "), /Improvement yields: none/);
""")
        result = subprocess.run([NODE, "-e", code], text=True, capture_output=True, timeout=30)
        self.assertEqual(result.returncode, 0, result.stderr)


@unittest.skipUnless(NODE, "no node on this host")
class UnitsBetweenTurns(unittest.TestCase):
    def test_other_empires_keep_the_same_ink_as_movement_resets(self):
        app = (ASSETS / "app.js").read_text(encoding="utf-8")
        # Run the actual opacity assignment on the flat command map.
        start = app.index("    cx.globalAlpha = unitAlpha *", app.index("function drawPlanetMap("))
        paint = app[start:app.index("    const style = civ6UnitFlagStyle(u);", start)]
        seat = app[app.index("function arrangementSeat()"):].split("\n}", 1)[0] + "\n}"
        code = seat + """
const assert = require("node:assert/strict");
let SPEC = false, state = {player:0, current:1};
function alpha(owner, moves_left, unitAlpha = 1) {
  const u = {owner, moves_left}, cx = {};
""" + paint + """
  return cx.globalAlpha;
}
for (const current of [1, 2, 0]) {
  state.current = current;
  assert.deepEqual([0, 2, 1, 0].map(m => alpha(1, m)), [1, 1, 1, 1]);
  assert.equal(alpha(1, 0, .45), .45);
  assert.equal(alpha(0, 0), .62);
  assert.equal(alpha(0, 1), 1);
}
SPEC = true;
state.view_player = null;
assert.equal(alpha(0, 0), 1);
state.view_player = 2;
assert.equal(alpha(0, 0), 1);
assert.equal(alpha(2, 0), .62);
"""
        result = subprocess.run([NODE, "-e", code], text=True, capture_output=True, timeout=30)
        self.assertEqual(result.returncode, 0, result.stderr)

    @staticmethod
    def movement_script(app):
        code = """
const assert = require("node:assert/strict");
let clock = 50, SHOW_RESOURCES = true;
const performance = {now:() => clock}, TMAP = new Map(), mapLens = null;
const SHOW_ARTIFACT_SITES = false, ARTIFACT_RESOURCES = new Set(), districtLensDistrict = () => null;
const anim = {moves:new Map(), slotMoves:new Map(), floats:[], sparks:[], deaths:[]};
const key = p => p.join(","), worldXY = p => p;
const queueSkyLaunches = () => {}, detonate = () => {}, territoryChanges = () => [];
const unitMapPoint = ([x, y]) => ({x,y,lift:0}), cam = {x:0,y:0,scale:1};
let pendingStrike = null;
"""
        code += app[app.index("const CAPTURE_ONLY_CIVILIAN_UNITS"):app.index("// The command map uses")]
        code += app[app.index("function shouldDrawResourceBadges("):app.index("// Flat-map wrapping")]
        camera = (ASSETS / "app_camera.js").read_text(encoding="utf-8")
        code += camera[camera.index("function sampleUnitMove("):camera.index("function animatedUnitMapPoint(")]
        code += app[app.index("function unitMoveDuration("):app.index("// Everything in flight:")]
        code += app[app.index("function ledgerRouteBetween("):app.index("\nconst cam = { x:")]
        code += app[app.index("const STRATEGIC_UNIT_ZOOM_OUT"):app.index("// The command counter is")]
        return code

    def test_moves_ease_into_resource_clearance_on_both_maps(self):
        app = (ASSETS / "app.js").read_text(encoding="utf-8")
        code = self.movement_script(app)
        code += app[app.index("function planetUnitWalk("):app.index("function planetStrikeLunge(")]
        code += """
const cells = new Map();
for (const x of [1, 2, 3]) {
  const tile = {resource:x === 2 ? null : "horses"};
  cells.set(x + ",1", {tile, center:{x,y:1,z:1}});
  TMAP.set(x + ",1", tile);
}
const frame = x => ({units:[{id:3,pos:[x,1],owner:1,type:"scout",hp:100}],map:{tiles:[]}});
const standing = {x:0,y:0,r:10};
function offset(x, at) {
  const u = frame(x).units[0], move = anim.moves.get(u.id);
  const tile = TMAP.get(key(u.pos));
  const sample = move && sampleUnitMove(move, at);
  const flat = strategicResourceUnitPlacement(tile, standing, 20, sample);
  const walk = planetUnitWalk(u, cells, null, at);
  assert.deepEqual(strategicResourceUnitPlacement(tile, standing, 20, walk), flat);
  return [flat.y, flat.r].map(n => +n.toFixed(4));
}
assert.deepEqual(offset(1, clock), [-7,7.8]);
animateDiff(frame(1), frame(2));
const duration = anim.moves.get(3).dur;
assert.deepEqual(offset(2, clock), [-7,7.8]);
clock += duration/2;
assert.deepEqual(offset(2, clock), [-3.5,8.9]);
animateDiff(frame(2), frame(3));
assert.deepEqual(offset(3, clock), [-3.5,8.9], "new move continues from the drawn size");
assert.deepEqual(offset(3, clock + duration), [-7,7.8]);
clock += duration;
animateDiff(frame(3), frame(2));
assert.deepEqual(offset(2, clock + duration), [0,10]);
clock += duration;
anim.moves.clear();
animateDiff(frame(1), {...frame(3), movement_paths:{3:[[1,1],[2,1],[3,1]]}});
clock += anim.moves.get(3).dur/2;
assert.deepEqual(offset(3, clock), [-7,7.8], "no pulse over a bare intermediate tile");
SHOW_RESOURCES = false;
assert.deepEqual(offset(3, clock), [0,10], "hiding the overlay applies mid-step");
anim.moves.clear();
animateDiff(frame(2), frame(1));
assert.deepEqual(offset(1, clock + duration/2), [0,10]);
SHOW_RESOURCES = true;
assert.deepEqual(offset(1, clock + duration/2), [-3.5,8.9]);
"""
        result = subprocess.run([NODE, "-e", code], text=True, capture_output=True, timeout=30)
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_stacked_flags_share_the_arrival_and_departure(self):
        app = (ASSETS / "app.js").read_text(encoding="utf-8")
        code = self.movement_script(app)
        retire = app.index("function retirePlanetEffects(")
        code += app[retire:app.index("\n}", retire)+2]
        flat = app[app.index("  const strategicUnitStacks = "):].split(";", 1)[0]
        globe = app[app.index("  const planetUnitStacks = "):].split(";", 1)[0]
        code += """
const SQ3 = Math.sqrt(3);
const board = x => ({units:[{id:19,pos:[8,21]}, {id:1178,pos:[8,x]}],map:{tiles:[]}});
const split = board(20), pair = board(21);
function flags(drawnUnits, showEffects = true, cameraFollowManual = null) {
  const now = clock, visibleUnits = drawnUnits;
""" + flat + ";\n" + globe + """;
  if (showEffects) assert.deepEqual(strategicUnitStacks, planetUnitStacks);
  return drawnUnits.map(u => {
    const p = strategicUnitStackPlacement(planetUnitStacks, u, 20, 1.2);
    return [p.x,p.y,p.r].map(v => +v.toFixed(5));
  });
}
const alone = flags(split.units), together = flags(pair.units);
assert(together[0][0] < 0 && together[1][0] > 0 && together[1][2] < alone[1][2]);
animateDiff(split, pair);
const duration = anim.moves.get(1178).dur;
assert.deepEqual(flags(pair.units), alone);
assert.deepEqual(flags(pair.units, false), together);
assert.deepEqual(flags(pair.units, false, pair.units[1]), alone);
clock += duration/2;
const halfway = flags(pair.units);
assert.deepEqual(flags(pair.units, false, pair.units[1]), halfway);
halfway.forEach((p, i) => p.forEach((v, j) =>
  assert(Math.abs(2*v - alone[i][j] - together[i][j]) < .00003)));
animateDiff(pair, split);
assert.deepEqual(flags(split.units), halfway, "a second order preserves both offsets");
clock += duration;
assert.deepEqual(flags(split.units), alone);
animateDiff(split, pair);
clock += duration;
assert.deepEqual(flags(pair.units), together);
animateDiff(pair, split);
assert.deepEqual(flags(split.units), together);
clock += duration;
assert.deepEqual(flags(split.units), alone);

// A partner can drop out of sight in the middle of a step. Its marker
// goes immediately. The visible unit must finish settling without a jump.
const single = {...pair, units:pair.units.slice(0,1)};
animateDiff(split, pair);
clock += duration/2;
assert.deepEqual(flags(pair.units), halfway);
animateDiff(pair, single);
assert.equal(anim.moves.size, 0);
assert.equal(anim.slotMoves.has(1178), false);
assert.deepEqual(flags(single.units)[0], halfway[0]);
clock += duration;
assert.deepEqual(flags(single.units)[0], alone[0]);
assert.equal(anim.slotMoves.size, 0);
animateDiff(single, pair);
assert.deepEqual(flags(pair.units)[0], alone[0]);
clock += duration;
assert.deepEqual(flags(pair.units), together);
animateDiff(pair, single);
assert.deepEqual(flags(single.units)[0], together[0]);
clock += duration/2;
assert.deepEqual(flags(single.units)[0], halfway[0]);
clock += duration/2;
assert.deepEqual(flags(single.units)[0], alone[0]);
// The globe can suppress effects for an entire move. Unpainted offsets
// still expire so the map can go idle.
animateDiff(single, pair);
anim.claims = [];
assert.equal(anim.moves.size, 0);
assert.equal(anim.slotMoves.size, 1);
retirePlanetEffects(clock + duration);
assert.equal(anim.slotMoves.size, 0);
"""
        result = subprocess.run([NODE, "-e", code], text=True, capture_output=True, timeout=30)
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_an_interrupted_walk_starts_where_the_flag_was_drawn(self):
        app = (ASSETS / "app.js").read_text(encoding="utf-8")
        code = self.movement_script(app)
        code += app[app.index("function planetUnitWalk("):app.index("function planetStrikeLunge(")]
        code += """
const cells = new Map();
const points = [[0,0], [1,0], [1,1], [2,1]];
const board = pos => ({units:[{id:80,pos,owner:1,type:"scout",hp:100}],map:{tiles:[]}});
for (const [x,y] of points) {
  cells.set(key([x,y]), {center:{x:30*x, y:30*y, z:1}});
  TMAP.set(key([x,y]), {});
}
const at = () => {
  const unit = {id:80}, flat = sampleUnitMove(anim.moves.get(80), clock);
  const walk = planetUnitWalk(unit, cells, null, clock);
  return [walk.x,walk.y,flat.x,flat.y].map(v=>+v.toFixed(6));
};
const [a,b,c,d] = points.map(board);
animateDiff(a,b);
const duration = anim.moves.get(80).dur;
clock += duration/2;
const first = at();
assert.deepEqual(first, [15,-2.4,.5,0]);
animateDiff(b,c);
assert.deepEqual(at(), first, "turning preserves the flag centre and hop");
clock += duration/2;
const second = at();
assert(second[0] > first[0] && second[0] < 30 && second[1] > 0);
animateDiff(c,d);
assert.deepEqual(at(), second);
for (const {center} of cells.values()) { center.x += 11; center.y -= 5; }
const shifted = at();
assert.equal(shifted[0], second[0]+11);
assert(Math.abs(shifted[1]-second[1]+5)<.00001, "a camera pan moves the whole path");
clock += duration;
assert.equal(planetUnitWalk(d.units[0], cells, null, clock), null);
retireUnitMoves(clock);
assert.equal(anim.moves.size, 0, "a walk hidden under a lens can finish offscreen");
"""
        result = subprocess.run([NODE, "-e", code], text=True, capture_output=True, timeout=30)
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_fog_ends_a_move_without_a_false_casualty(self):
        code = self.movement_script((ASSETS / "app.js").read_text(encoding="utf-8"))
        code += """
const unit = {id:41, pos:[1, 1], owner:1, hp:24, type:"scout"};
const turn = units => ({units, view_player:0, player:0, current:1, map:{tiles:[]}});
const a = turn([unit]), b = turn([{...unit, pos:[2,1]}]), fog = turn([]);
animateDiff(a, b);
assert(anim.moves.has(41));
animateDiff(b, fog);
assert.equal(anim.moves.size, 0);
assert.equal(anim.slotMoves.size, 0);
assert.equal(anim.deaths.length, 0);
assert.equal(anim.floats.length, 0);
animateDiff(fog, a);
assert.equal(anim.moves.size, 0);
const own = frame => ({...frame, view_player:1, player:1});
animateDiff(own(a), own(fog));
assert.equal(anim.deaths.length, 1, "the player's own losses remain visible");
const watch = (frame, view_player) => ({...frame, view_player, spectate:true});
animateDiff(watch(a, 2), watch(fog, 2));
assert.equal(anim.deaths.length, 1, "watching a seat respects its fog");
animateDiff(watch(a, null), watch(fog, null));
assert.equal(anim.deaths.length, 2, "a full spectator sees casualties");
const attacker = {id:9, owner:0, type:"warrior", pos:[0,1], hp:60};
pendingStrike = {id:9, to:unit.pos};
animateDiff(turn([unit, attacker]), turn([attacker]));
assert.equal(anim.deaths.length, 3, "a direct strike still shows the result");
"""
        result = subprocess.run([NODE, "-e", code], text=True, capture_output=True, timeout=30)
        self.assertEqual(result.returncode, 0, result.stderr)


@unittest.skipUnless(NODE, "no node on this host")
class StandingsUpdates(unittest.TestCase):
    """Run the page's own standings code on a table whose boxes count reads."""

    def setUp(self):
        self.standings = (ASSETS / "app_standings.js").read_text(encoding="utf-8")
        self.app = (ASSETS / "app.js").read_text(encoding="utf-8")

    def run_node(self, script):
        done = subprocess.run([NODE, "-e", 'const assert = require("node:assert/strict");\n' + script],
                              capture_output=True, text=True, timeout=30)
        self.assertEqual(done.returncode, 0, done.stderr[-2000:])

    def test_scores_keep_the_heading_and_observation_until_their_inputs_change(self):
        start = self.standings.index("const playerHudHeadingHtml =")
        end = self.standings.index("\n}\n", self.standings.index("function observePlayerRibbon(")) + 3
        self.run_node(self.standings[start:end] + r"""
let ribbon = {}, heading = {};
const hud = {querySelector: selector => selector === ".diplomacy-ribbon" ? ribbon : heading};
const document = {getElementById: () => hud};
let watched = [], patches = [], resets = 0;
const playerRibbonSizeObserver = {
  observe(box) { watched.push(box); },
  disconnect() { watched = []; resets++; },
};
function patchHudMarkup(node, html) { patches.push([node, html]); }
function paint(html) { syncPlayerHudHeading(hud, html); observePlayerRibbon(); }
const original = heading;
for (let turn = 0; turn < 150; turn++) paint("score");
assert.deepEqual(patches, [[original, "score"]]);
assert.equal(resets, 1);
paint("score descending");
assert.equal(patches.length, 2);
assert.equal(resets, 1);
heading = {replacement: true};
paint("score descending");
assert.deepEqual(patches[2], [heading, "score descending"]);
assert.deepEqual(watched, [ribbon, heading]);
assert.equal(resets, 2);
ribbon = {newList: true};
paint("score descending");
assert.equal(patches.length, 3);
assert.deepEqual(watched, [ribbon, heading]);
assert.equal(resets, 3);
ribbon = heading = null;
paint("hidden");
assert.deepEqual(watched, []);
""")

    def test_autofit_places_bars_even_if_both_columns_are_at_their_floors(self):
        start = self.app.index("function autofitPlayerHudColumn(")
        end = self.app.index("\n}\n", start) + 3
        self.run_node(self.app[start:end] + r"""
const document = {getElementById: () => ({})}, playerHudColumnMinPx = new Map();
const getComputedStyle = () => ({getPropertyValue: () => "35px"});
const playerHudColumnContentWidth = () => 84;
const savePlayerHudColumns = () => {}, savePlayerHudColumnLayout = () => {};
let flexible = false, placements = 0;
function syncPlayerHudColumnGrips() { placements++; }
function syncPlayerHudColumns(place = true) { if (place) syncPlayerHudColumnGrips(); }
function aimPlayerHudSeam() {
  if (flexible) syncPlayerHudColumnGrips();
  return flexible;
}
const seam = {left: {key: "player", min: "--hud-player-min"}};
autofitPlayerHudColumn(seam);
assert.equal(playerHudColumnMinPx.get("player"), 84);
assert.equal(placements, 1);
flexible = true;
autofitPlayerHudColumn(seam);
assert.equal(placements, 2);
""")

    def test_shared_columns_are_measured_once_and_measured_again_after_resize(self):
        seams = self.standings.index("function playerHudColumnSeams(")
        start = self.app.index("function playerHudHeadingCell(")
        end = self.app.index("\n}\n", self.app.index("function syncPlayerHudColumnGrips(")) + 3
        self.run_node(self.standings[seams:self.standings.index("\n}\n", seams) + 3]
                      + self.app[start:end] + r"""
const visiblePlayerHudColumns = () => columns;
const col = (key, fixed=false) => ({key, fixed});
const columns = [col("lock", true), col("a"), col("watch", true), col("b"), col("c")];
assert.deepEqual(playerHudColumnSeams().map(s => [s.left.key, s.right.key, s.index]),
                 [["a", "b", 0], ["b", "c", 1]]);
const bars = [0, 1].map(i => ({dataset: {hudColumnSeam: String(i)}, style: {},
                               setAttribute(name, value) { this[name] = value; }}));
let reads = 0, middle = 30;
const box = (width, right) => ({getBoundingClientRect() { reads++; return {width, right}; }});
const heading = {
  getBoundingClientRect: () => ({left: 20}),
  querySelector: selector => ({
    ".hud-col-grips": {children: bars},
    '[data-hud-col="a"]': box(20, 40),
    '[data-hud-col="b"]': box(middle, 50 + middle),
    '[data-hud-col="c"]': box(70, 120 + middle)
  })[selector]
};
const document = {getElementById: () => ({querySelector: () => heading})};
const positions = () => bars.map(b => [b.style.left, b["aria-valuenow"]]);
syncPlayerHudColumnGrips();
assert.equal(reads, 3);
assert.deepEqual(positions(), [["20px", "40"], ["60px", "30"]]);
middle = 70;
syncPlayerHudColumnGrips();
assert.equal(reads, 6);
assert.deepEqual(positions(), [["20px", "22"], ["100px", "50"]]);
middle = 0;
syncPlayerHudColumnGrips();
assert.deepEqual(positions(), [["20px", "22"], ["100px", "50"]]);
columns.splice(1);
assert.deepEqual(playerHudColumnSeams(), []);
""")


@unittest.skipUnless(NODE, "no node on this host; CI runners have one")
class StandingsRowsWearTheirCivilization(unittest.TestCase):
    """A standings row is its civilization's colour from edge to edge.

    The row carries a dozen figures that each keep the colour of what they
    count, so the colour under them is the jersey's deep wash, and the jersey
    itself stands at full strength only under the names. Three sentences in the
    page rest on arithmetic nobody can see by reading it: every figure reads on
    every wash, every name reads on its jersey, and no figure ever stands on the
    jersey. These run the page's own functions over every colour a civilization
    can wear and every colour the stylesheet gives a figure, so a brighter
    jersey, a darker figure or a nudged constant fails here rather than on a
    viewer's screen.
    """

    FLOOR = 4.5

    def setUp(self):
        # The colour arithmetic lives in the palette script and the row that
        # uses it in app.js; the page runs them as one program, and so do these.
        self.source = "".join((ASSETS / name).read_text(encoding="utf-8")
                              for name in ("app_palette.js", "app.js"))
        self.page = INDEX.read_text(encoding="utf-8")

    def cut(self, start, end):
        begin = self.source.index(start)
        return self.source[begin:self.source.index(end, begin)]

    def fn(self, name):
        return self.cut(f"function {name}(", "\n}\n") + "\n}\n"

    def run_node(self, code):
        done = subprocess.run([NODE, "-e", code], capture_output=True, text=True, timeout=60)
        self.assertEqual(done.returncode, 0, done.stderr[-3000:])
        return done.stdout

    def colour_code(self):
        return (self.fn("rgbOf")
                + self.cut("const HUD_ROW_WASH_FLOOR =", "function contrastRatio(")
                + self.fn("contrastRatio")
                + self.cut("const HUD_JERSEY_INK_LIGHT =", "\n") + "\n"
                + self.fn("hudJerseyInk")
                + "function expect(condition, message) { if (!condition) throw Error(message); }\n")

    def jerseys(self):
        """Every (primary, partner) a major civilization can be dealt."""
        region = self.cut("// >>> generated by tools/civ6_player_colors.py",
                          "// <<< generated by tools/civ6_player_colors.py")
        pairs = set(re.findall(r'\["(#[0-9a-f]{6})","(#[0-9a-f]{6})"\]', region))
        generic = [re.findall(r"#[0-9a-f]{6}", self.cut(f"const {name} = [", "];"))
                   for name in ("PCOLORS", "PCOLORS2")]
        self.assertEqual(len(generic[0]), len(generic[1]))
        pairs.update(zip(*generic))
        self.assertGreater(len(pairs), 100, "the jersey table was not found")
        return sorted(pairs)

    def custom_properties(self):
        """Every value the page gives a custom property, as it restyles a few."""
        found = {}
        for name, value in re.findall(r"(--[\w-]+):\s*(#[0-9a-fA-F]{6})\s*;", self.page):
            found.setdefault(name, set()).add(value.lower())
        return found

    def figure_colours(self):
        """Every colour the stylesheet sets a row's figures and labels in.

        Read out of the rules rather than listed, with a `var()` expanded to
        every value the page ever gives it: a figure added in a new colour, or
        an old one dimmed, is in the set the next time this runs.
        """
        properties = self.custom_properties()
        found = {}

        def take(label, value):
            value = value.strip()
            named = re.fullmatch(r"var\((--[\w-]+)\)", value)
            for colour in (sorted(properties.get(named.group(1), ())) if named else [value]):
                if re.fullmatch(r"#[0-9a-fA-F]{6}", colour):
                    found[f"{label} {colour}"] = colour.lower()

        for kind, value in re.findall(r"\.ribbon-stat\.(\w+) \{ --stat-color: ([^;]+); \}", self.page):
            take(f"figure {kind}", value)
        self.assertGreaterEqual(len(found), 14, "the figures' colours were not found")
        figures = len(found)
        for rule, value in re.findall(
                r"^\s*((?:#playerhud )?\.(?:diplomacy-(?:elo|elo-delta|expected|player)"
                r"|diplomacy-age \.civ-age(?:\.\w+)?|diplomacy-expected \.odds-move\.\w+"
                r"|ai-plan\.\w+)) \{[^}]*?\bcolor: ([^;]+);", self.page, re.M):
            take(rule, value)
        self.assertGreaterEqual(len(found) - figures, 14, "the labels' colours were not found")
        return found

    def test_every_figure_reads_on_every_civilizations_wash(self):
        primaries = sorted({primary for primary, _ in self.jerseys()})
        scenarios = (
            f"const primaries = {json.dumps(primaries)}, figures = {json.dumps(self.figure_colours())};\n"
            f"const FLOOR = {self.FLOOR};\n" + r'''
for (const primary of primaries) {
  const wash = hudRowWash(primary);
  expect(/^#[0-9a-f]{6}$/.test(wash), `${primary} washed to ${wash}`);
  expect(hudRowWash(primary) === wash, "the wash of one colour changed between two askings");
  for (const [name, ink] of Object.entries(figures)) {
    const ratio = contrastRatio(wash, ink);
    expect(ratio >= FLOOR, `${name} on the wash of ${primary} (${wash}) is ${ratio.toFixed(2)}:1`);
  }
}
// The wash is the jersey's own hue, not a grey with a name.
const [red, green, blue] = ["#ca1415", "#156c30", "#004fce"].map(colour => rgbOf(hudRowWash(colour)));
expect(red[0] > 2 * red[1] && red[0] > 2 * red[2], `red washed to ${red}`);
expect(green[1] > 2 * green[0] && green[1] > 2 * green[2], `green washed to ${green}`);
expect(blue[2] > 2 * blue[0] && blue[2] > 2 * blue[1], `blue washed to ${blue}`);
const white = rgbOf(hudRowWash("#f9f9f9"));
expect(Math.max(...white) - Math.min(...white) <= 1, `white washed to a colour: ${white}`);
// One hue in three weights is still three rows: Majapahit, England and Poland
// can share a table.
for (const family of [["#e57574", "#ca1415", "#780001"], ["#74a3f3", "#004fce", "#012a6c"],
                      ["#79e077", "#61bf22", "#156c30"], ["#f9f9f9", "#aeaeae", "#181818"]])
  expect(new Set(family.map(hudRowWash)).size === 3, `${family} washed to ${family.map(hudRowWash)}`);
''')
        self.run_node(self.colour_code() + scenarios)

    def test_every_name_reads_on_its_own_jersey(self):
        scenarios = (
            f"const jerseys = {json.dumps(self.jerseys())}, FLOOR = {self.FLOOR};\n" + r'''
let worn = null;
function pcol() { return worn[0]; }
function pcol2() { return worn[1]; }
for (const jersey of jerseys) {
  worn = jersey;
  const ink = hudJerseyInk(0), ratio = contrastRatio(jersey[0], ink);
  expect(ratio >= FLOOR, `${ink} on ${jersey[0]} (partner ${jersey[1]}) is ${ratio.toFixed(2)}:1`);
}
// The partner is the ink wherever it reads as type: Rome is yellow on purple.
worn = ["#6d00cd", "#f7d801"];
expect(hudJerseyInk(0) === "#f7d801", "Rome lost its yellow");
// Korea's blue on red parts in lightness, which is all a unit token asks, and
// is 2.2:1 as type.
worn = ["#ca1415", "#74a3f3"];
expect(contrastRatio(...worn) < 3 && hudJerseyInk(0) !== "#74a3f3", "Korea's name is set in its partner");
''')
        self.run_node(self.colour_code() + scenarios)

    def test_no_figure_ever_stands_on_the_jersey(self):
        block = self.cut("const PLAYER_HUD_JERSEY_COLUMNS =", "\n") + "\n" + self.fn("playerHudJerseySpan")
        scenarios = r'''
function expect(condition, message) { if (!condition) throw Error(message); }
const span = keys => playerHudJerseySpan(keys.map(key => ({key})));
const same = (keys, wanted) => expect(JSON.stringify(span(keys)) === JSON.stringify(wanted),
  `${keys} → ${JSON.stringify(span(keys))}, wanted ${JSON.stringify(wanted)}`);
// As shipped: the plate opens the row and runs through the player.
same(["lock", "rank", "civ", "watch", "player", "elo", "science", "score"], {first:0, last:4, flush:true});
same(["lock", "rank", "civ", "leader", "watch", "player", "elo"], {first:0, last:5, flush:true});
// A narrow table sheds the rank and the plate still opens the row.
same(["lock", "civ", "watch", "player", "elo"], {first:0, last:3, flush:true});
// A figure dragged in front of the names stays on the wash, and so does the lock beside it.
same(["lock", "score", "rank", "civ", "watch", "player", "elo"], {first:2, last:5, flush:false});
// A figure dragged in among the names ends the plate; the player beyond it stands on the wash.
same(["lock", "rank", "civ", "watch", "science", "player", "elo"], {first:0, last:3, flush:true});
same(["lock", "rank", "elo", "civ", "science", "player"], {first:3, last:3, flush:false});
// With the name hidden the plate forms round the rank, then round the player.
same(["lock", "rank", "watch", "elo", "player"], {first:0, last:2, flush:true});
same(["lock", "elo", "watch", "player", "score"], {first:2, last:3, flush:false});
expect(span(["lock", "elo", "score"]) === null, "a row with no name on it grew a plate");
// Whatever the order, nothing but a name is under the plate.
const names = new Set(["lock", "rank", "civ", "leader", "watch", "player"]);
const keys = ["lock", "rank", "civ", "leader", "watch", "player", "elo", "win", "age", "science", "score"];
const noise = seed => { const value = Math.sin(seed) * 43758.5453; return value - Math.floor(value); };
for (let turn = 0; turn < 400; turn++) {
  const order = keys.map((key, index) => [noise(turn * 12.9898 + index * 78.233), key])
    .sort((a, b) => a[0] - b[0]).map(pair => pair[1]).slice(0, 4 + turn % 8);
  const plate = span(order);
  if (!plate) {
    expect(!order.some(key => ["civ", "rank", "player"].includes(key)), `${order} has no plate`);
    continue;
  }
  for (let index = plate.first; index <= plate.last; index++)
    expect(names.has(order[index]), `${order[index]} is under the plate in ${order}`);
  expect(plate.flush === (plate.first === 0), `${order} is flush without reaching the edge`);
}
'''
        self.run_node(block + scenarios)

    def test_a_column_of_names_is_set_in_one_size_and_none_of_them_is_cut(self):
        block = self.fn("responsiveFitWithColumns") + self.fn("responsiveFit")
        scenarios = r'''
function expect(condition, message) { if (!condition) throw Error(message); }
const responsiveTypeFits = new Map();
let measured = null;
const responsiveTextRange = {
  selectNodeContents(element) { measured = element; },
  getBoundingClientRect() { return {width:measured.run(parseFloat(measured.style.fontSize))}; },
};
function getComputedStyle() { return {paddingLeft:"0", paddingRight:"0"}; }
// A one-line cell `width` wide, whose words stand `advance(size)` wide a letter.
function cell(text, width, advance) {
  return {textContent:text, className:"", style:{}, dataset:{}, isConnected:true,
          clientWidth:width, clientHeight:20, scrollHeight:14, scrollWidth:width,
          parentElement:{clientWidth:width, clientHeight:20},
          run:size => text.length * advance(size),
          getBoundingClientRect() { return {width}; }};
}
const size = element => parseFloat(element.style.fontSize);
const fit = (cells, rule) => {
  const targets = new Map(cells.map(element => [element, rule]));
  responsiveFit(cells, targets);
  return targets;
};
const scaled = size => size * .56;
const handles = () => ["JackOfAllTrades", "CultureShock", "SwingVote"].map(name => cell(name, 86, scaled));

// Fitted one by one, a column of handles comes out in as many sizes as it has lengths.
let column = handles();
fit(column, {min:9, max:13, exact:true});
expect(size(column[0]) < 11 && size(column[2]) === 13, `apart: ${column.map(size)}`);

// Together, every handle takes the size the longest one needs.
column = handles();
const together = {min:9, max:13, exact:true, together:true};
const targets = fit(column, together);
expect(new Set(column.map(size)).size === 1, `together: ${column.map(size)}`);
expect(size(column[0]) >= 10 && column[0].run(size(column[0])) <= 86, `the longest is cut: ${column.map(size)}`);
expect(!column.some(element => element.dataset.fitClipped), "a handle that fits is marked clipped");

// One handle going stale puts its whole column back on the bench, and nobody else's.
const other = cell("Rome", 60, scaled);
targets.set(other, {min:9, max:13, exact:true});
expect(responsiveFitWithColumns([column[1]], targets).length === 3, "a column was fitted in part");
expect(responsiveFitWithColumns([other], targets).length === 1, "a lone cell took a column with it");

// The interface face tracks looser as it gets smaller: a run measured at the
// ceiling stands wider at the fitted size than the ratio promised. The fit is
// measured again where it landed, so the name still ends inside its cell.
const loosening = size => size * (.56 + (13 - size) * .008);
column = ["JackOfAllTrades", "CultureShock"].map(name => cell(name, 86, loosening));
fit(column, together);
expect(column[0].run(size(column[0])) <= 86,
  `a ${column[0].run(size(column[0])).toFixed(1)}px name in an 86px cell at ${size(column[0])}px`);
expect(size(column[0]) === size(column[1]) && size(column[0]) >= 9.5, `after the second look: ${column.map(size)}`);

// A name too long for the floor stays at the floor, says so, and holds the column there.
column = [cell("A name nobody could fit in a cell this narrow", 86, scaled), cell("Rome", 86, scaled)];
fit(column, together);
expect(size(column[0]) === 9 && size(column[1]) === 9, `at the floor: ${column.map(size)}`);
expect(column[0].dataset.fitClipped === "true" && !column[1].dataset.fitClipped, "the wrong cell is marked clipped");
'''
        self.run_node(block + scenarios)

    def test_the_row_is_drawn_with_both_grounds(self):
        # The row hands the stylesheet its two grounds and its ink, computed
        # from the one jersey colour, and the stylesheet paints them.
        self.assertIn("--civ-ink:${hudJerseyInk(p.id)};--civ-wash:${hudRowWash(color)}", self.source)
        self.assertIn('class="diplomacy-card jersey-row ', self.source)
        row = self.page[self.page.index("#playerhud .diplomacy-card.jersey-row {"):]
        row = row[:row.index("}")]
        self.assertIn("var(--civ-wash)", row)
        self.assertIn("var(--civ)", row, "the row lost the cap of its jersey at the score end")
        plate = self.page[self.page.index("#playerhud .diplomacy-card.jersey-plate::before {"):]
        plate = plate[:plate.index("}")]
        self.assertIn("grid-column: var(--hud-jersey-start) / var(--hud-jersey-end);", plate)
        self.assertIn("background: var(--civ);", plate)
        # The three name columns are the ones fitted as columns.
        for column in ("#playerhud .diplomacy-civ-link .diplomacy-civ",
                       "#playerhud .diplomacy-leader-name", "#playerhud .diplomacy-player"):
            self.assertRegex(self.source,
                             r'\{selector:"' + re.escape(column) + r'",[^}]*\btogether:true\}')



MOBIUS_SCENARIOS = r"""
const S = 36, SQ3 = Math.sqrt(3);
const localStorage = {getItem() { return null; }, setItem() {}};
const REDUCED_MOTION_QUERY = {matches: true};
const MAPW = 960, MAPH = 720, key = p => p.join(",");
let state = null, cameraFlight = null, cameraZoom = null, drawn = 0;
const draw = () => { drawn++; }, drawMini = () => {}, takeCameraControl = () => {};
const cam = {x: 0, y: 0, scale: 1};
__SOURCE__
function expect(condition, message) { if (!condition) throw Error(message); }
const close = (a, b) => Math.abs(a - b) < 1e-6;
const near = (a, b) => a.every((value, index) => close(value, b[index]));
const axial = (col, row) => [col - Math.floor(row / 2), row];
mobiusSync({map: {shape: "mobius", width: 90, height: 25}});
expect(MOBIUS_H === 25 && MOBIUS_W === 90, "a strip is taken up");
expect(mobiusMainIsStrip(), "fresh strip opens in 3D");
expect(close(mobiusLap(), 45 * S * SQ3), "a lap is half the sheet: one side");
// The 3D band stands upright across the front, north at the top and east to
// the right, nearer the viewer than anything else.
const point = [0, 0, 0], other = [0, 0, 0];
mobiusStripModel(0, 1, 0, point);
expect(Math.abs(point[0]) < 1e-9 && point[1] < -0.99 && point[2] > 0.5, "north edge on top of the front");
mobiusStripModel(0, -1, 0, point);
expect(point[2] < -0.5 && Math.abs(point[1] + 1) < 1e-9, "south edge below it, straight down");
mobiusStripModel(0.3, 0, 0, point);
expect(point[0] > 0, "east is to the right");
for (let step = -20; step <= 20; step++) {
  const round = step / 20 * Math.PI / 2;
  const lean = Math.abs(mobiusStripTwist(round, 0) - Math.PI / 2);
  expect(lean < 0.1, "upright round the front and sides, " + round);
  if (Math.abs(round) <= MOBIUS_STRIP_UPRIGHT * Math.PI) expect(lean < 1e-12, "exactly upright, " + round);
}
// The whole half twist is behind: at the back the band lies flat.
mobiusStripModel(Math.PI - 1e-9, 1, 0, point);
expect(Math.abs(point[2]) < 1e-6 && point[1] > 0, "flat at the very back");
// A lap on with across reversed is the same place on the band, which is the
// tile behind; and flipped, every point has gone to the other side of the
// middle line.
for (const round of [-2.5, -1, 0, 0.7, 3]) for (const across of [-1, -0.3, 0.8]) {
  mobiusStripModel(round, across, 0, point);
  mobiusStripModel(round + 2 * Math.PI, -across, 0, other);
  expect(near(point, other), "a lap on is behind, " + round + " " + across);
  mobiusStripModel(round, across, Math.PI, point);
  mobiusStripModel(round, -across, 0, other);
  expect(near(point, other), "flipped, " + round + " " + across);
}
// The band is opaque. Of the two tiles at a place exactly one faces the
// viewer, whichever way the band is turned, and they are half the sheet apart.
const tiles = [];
for (let row = 0; row < 25; row++) for (let col = 0; col < 90; col++) tiles.push({pos: axial(col, row)});
const cells = mobiusStripCells(tiles), at = new Map(cells.map((cell, index) => [cell.k, index]));
expect(cells.length === 90 * 25 && mobiusStripCells(tiles) === cells, "one cell to a tile, kept");
const entries = cells.map(() => ({points: []}));
for (const roll of [0, .64, Math.PI / 2, -2.2]) for (const phase of [0, .31, Math.PI, 7.5]) {
  mobiusStripRoll = roll;
  const frame = mobiusStripFrame(MAPW, MAPH, 1, mobiusStripPitch);
  mobiusProjectColumns(frame, phase);
  cells.forEach((cell, index) => mobiusProjectCell(cell, entries[index], frame.scale));
  for (let row = 0; row < 25; row++) for (let col = 0; col < 45; col++) {
    const one = entries[at.get(key(axial(col, row)))], two = entries[at.get(key(axial(col + 45, 24 - row)))];
    expect(close(one.x, two.x) && close(one.y, two.y), "two tiles to a place");
    expect(one.facing > 0 !== two.facing > 0, "and one of them is seen: " + [col, row, roll, phase]);
  }
  // The sheet's ends are joined the right way up.
  for (let row = 0; row < 25; row++) {
    const east = entries[at.get(key(axial(89, row)))].points, west = entries[at.get(key(axial(0, row)))].points;
    for (const [i, j] of [[0, 8], [2, 6]])
      expect(close(east[i], west[j]) && close(east[i + 1], west[j + 1]), "the seam at row " + row);
  }
}
mobiusStripRoll = 0;
// Ground nobody has seen is blank band, not a hole to see the back through.
const known = mobiusStripCells(tiles.slice(0, 100));
expect(known.length === 90 * 25, "every place has a cell");
expect(known.filter(cell => !cell.tile).length === 90 * 25 - 100, "blank where there is no tile");
expect(new Set(known.map(cell => cell.k)).size === 90 * 25, "each once");
// Flip takes the camera to the other side: half the world on, upside down
// from where it was, and the picture it left is the picture it arrives from.
cam.x = 10 * S * SQ3; cam.y = S * 1.5 * 4;
const place = () => { const f = mobiusStripFrame(MAPW, MAPH, 3, mobiusStripPitch);
  return mobiusStripPoint(f, mobiusStripPhase(), 12 * S * SQ3, S * 1.5 * 6, []); };
const before = place();
mobiusCameraLaps(1);
expect(close(cam.x, 55 * S * SQ3) && close(cam.y, S * 1.5 * 20), "behind it");
expect(near(place(), before), "the same picture");
mobiusCameraLaps(-1);
mobiusFlip();
expect(mobiusSettleCamera() === true, "the other side");
expect(close(cam.x, 55 * S * SQ3) && close(cam.y, S * 1.5 * 20) && close(mobiusStripRoll, 0), "flipped over");
mobiusFlip(); mobiusSettleCamera();
expect(close(cam.x, 10 * S * SQ3) && close(cam.y, S * 1.5 * 4) && close(mobiusStripRoll, 0), "and back");
expect(mobiusSettleCamera() === false, "at rest it stays");
// Going somewhere takes the short way: along the band, over the sheet's
// ends, or through it to the other side.
for (const [col, side] of [[20, 0], [85, 0], [50, 1], [60, 1], [44, 1]]) {
  cam.x = 10 * S * SQ3; cam.y = S * 18; mobiusStripRoll = mobiusRollTarget = 0;
  const x = mobiusFace(col * S * SQ3);
  expect(Math.abs(x - cam.x) <= mobiusLap() / 2 + 3 * S, "a short way to " + col);
  expect(close(cam.x, (side ? (x > 55 * S * SQ3 || cam.x > 0 ? 55 : -35) : 10) * S * SQ3), "column " + col + " on side " + side);
  expect(close(mobiusStripRoll, 0), "upright on arrival");
}
// A drag carried over the ends of the sheet goes on from the same place.
cam.x = 91 * S * SQ3; const drag = {cx: cam.x + 10, cy: cam.y + 20};
mobiusSettleCamera(drag);
expect(close(cam.x, S * SQ3) && close(drag.cx - cam.x, 10) && close(drag.cy - cam.y, 20), "drag carried");
// A new world starts the right way up, and any other world is left alone.
mobiusStripRoll = 1;
mobiusSync({seed: 9, map: {shape: "mobius", width: 90, height: 25}});
expect(mobiusStripRoll === 0, "a new strip is not flipped");
mobiusSync({map: {shape: "flat", width: 8, height: 11}});
expect(MOBIUS_H === 0 && !mobiusMainIsStrip() && !mobiusFlip(), "a flat world has no other side");
console.log("mobius checks passed");
"""


@unittest.skipUnless(NODE, "no node on this host; CI runners have one")
class AMobiusStripHasTwoSides(unittest.TestCase):
    """Operator, 2026-12-23: "the mobius strip map right now appears
    transparent. same map front and back. this should not be the case. should
    be 2 sided." The world is both sides of the band end to end, on a sheet
    that wraps like any flat map, and the 3D band shows the side that faces
    the viewer. 2026-12-06: it stands upright at the front with its twist
    behind, and flips over."""

    def test_the_band_its_two_sides_and_the_flip(self):
        source = (ASSETS / "app_mobius.js").read_text(encoding="utf-8")
        done = subprocess.run(
            [NODE, "-e", MOBIUS_SCENARIOS.replace("__SOURCE__", source)],
            capture_output=True, text=True, timeout=60,
        )
        self.assertEqual(done.returncode, 0, done.stderr.strip()[-3000:])
        self.assertIn("mobius checks passed", done.stdout)

    def test_spin_zoom_and_pick_go_round_both_sides(self):
        app = (ASSETS / "app.js").read_text(encoding="utf-8")
        camera = (ASSETS / "app_camera.js").read_text(encoding="utf-8")
        follow = camera[camera.index("function unitMapPoint("):camera.index("function mapPointToView(")]
        start = camera.index("function frameFollowedUnit(")
        follow += camera[start:camera.index("\n}", start) + 2]
        strip = (ASSETS / "app_mobius.js").read_text(encoding="utf-8")
        spin = app[app.index("function spinAvailable()"):app.index("function updateSpinButton()")]
        advance = app[app.index("function advanceWorldSpin(dt)"):app.index("const WORLD_SPIN_MAX_STEP_MS")]
        zoom = app[app.index("function zoomAt("):app.index("function advanceUserCameraMotion(")]
        check = r"""
const assert = require("assert/strict"), S = 36, SQ3 = Math.sqrt(3);
const cam = {x:0, y:0, scale:.2}, key = pos => pos.join(",");
const window = {};
const REDUCED_MOTION_QUERY = {matches:false}, tetraNetIsOpen = () => false;
const mapWrapsX = () => wraps, draw = () => {}, drawMini = () => {};
let wraps = false, SPEC = true, WORLD_SPIN = true, cameraFollowManual = false, cameraFlight = null;
let dragState = null, touchGesture = null, cameraZoom = null, worldSpinPeriodMs = 36000;
const state = {seed:42, map:{shape:"mobius", width:90, height:25}};
mobiusSync(state);
const close = (a, b) => assert.ok(Math.abs(a-b) < 1e-7, a + " differs from " + b);
if (saved === "0") {
  // The flat sheet turns when it wraps, as any flat map does.
  assert.ok(!mobiusMainIsStrip() && !spinAvailable());
  wraps = true;
  assert.ok(spinAvailable());
  process.exit(0);
}
assert.ok(mobiusMainIsStrip() && spinRunning());
cam.y = S * 3;
const frame = () => mobiusStripFrame(960, 720, mobiusZoom, mobiusStripPitch);
const project = (x, y) => mobiusStripPoint(frame(), mobiusStripPhase(), x, y, []);
const lap = mobiusLap(), start = project(0, cam.y);
for (let side = 1; side <= 2; ++side) {
  for (let step = 0; step < 90; ++step) {
    // Every half-column of both sides passes through the upright front.
    close(project(cam.x, cam.y)[0], 480);
    assert.ok(advanceWorldSpin(worldSpinPeriodMs / 90));
  }
  // Once round is the other side, the same way up, and twice is home.
  close(cam.x, side === 1 ? lap : 0);
  close(cam.y, S * 3);
  project(cam.x, S * 3).forEach((v,i) => close(v, start[i]));
}
for (const hold of [() => dragState = {}, () => cameraFlight = {}, () => state.view_player = 1,
                    () => REDUCED_MOTION_QUERY.matches = true, () => SPEC = false]) {
  hold();
  assert.ok(!advanceWorldSpin(20));
  dragState = cameraFlight = state.view_player = null;
  REDUCED_MOTION_QUERY.matches = false; SPEC = true;
}
REDUCED_MOTION_QUERY.matches = true;
zoomAt(1.35);
close(mobiusZoom, 1.35);
zoomAt(10);
close(mobiusZoom, 8);
zoomAt(.01);
close(mobiusZoom, 1);
// A press reads the tile that is seen, and never the one behind it.
const cell = (col,row) => ({pos:[col - Math.floor(row/2), row]});
const pair = mobiusStripCells([cell(3, 2), cell(48, 22)]).slice(0, 2);
for (const [from, seen, hidden] of [[3, pair[0], pair[1]], [48, pair[1], pair[0]]]) {
  cam.x = from * S * SQ3;
  mobiusProjectColumns(frame(), mobiusStripPhase());
  const entry = {points:[]}, behind = {points:[]};
  mobiusProjectCell(seen, entry, frame().scale);
  mobiusProjectCell(hidden, behind, frame().scale);
  assert.ok(entry.facing > .5 && behind.facing < -.5);
  close(entry.x, behind.x); close(entry.y, behind.y);
  mobiusStripHits.main = {drawn:[entry]};
  assert.deepEqual(mobiusStripHit("main", entry.x, entry.y), seen.tile.pos);
  // Blank band stops a press too, and answers nothing.
  mobiusStripHits.main = {drawn:[{...entry, cell:{...seen, tile:null}}]};
  assert.equal(mobiusStripHit("main", entry.x, entry.y), null);
}
// A unit leaving for the other side must face the viewer and stay in the
// middle of the map. The two cells occupy the same place on the band.
const TMAP = new Map(), wrapX = x => x, wrapY = y => y;
mobiusZoom = 2;
for (const target of pair) {
  frameFollowedUnit(target.tile, 0);
  mobiusProjectColumns(frame(), mobiusStripPhase());
  const entry = {points:[]};
  mobiusProjectCell(target, entry, frame().scale);
  assert.ok(entry.facing > .5);
  close(entry.x, 480); close(entry.y, 360);
}
"""
        for preference in (None, "0"):
            storage = "const saved = " + json.dumps(preference) + ", localStorage = {getItem:() => saved};"
            done = subprocess.run(
                [NODE, "-"], input=storage + strip + spin + advance + zoom + follow + check,
                capture_output=True, text=True, timeout=60,
            )
            self.assertEqual(done.returncode, 0, done.stderr[-2000:])

    def test_the_flip_button_is_in_the_minimap(self):
        page = (REPO / "web" / "index.html").read_text(encoding="utf-8")
        self.assertRegex(page, r'<button id="mobiusflip" class="minimap-hint minimap-swap minimap-flip"')
        self.assertIn("turn the Möbius strip over to the other side of the world", page)

    def test_the_renderer_asks_the_strip(self):
        app = (ASSETS / "app.js").read_text(encoding="utf-8")
        for call in ("if (mobiusDrawMain()) return;", "mobiusDrawMini()", "mobiusSwap() ||",
                     "stopWorldSpin(); mobiusFace(S * SQ3 * (pos[0] + pos[1] / 2));",
                     "mobiusStripDragEnd(released);", "mobiusStripDrag(dragState, dx, dy)"):
            self.assertIn(call, app)


if __name__ == "__main__":
    unittest.main()


@unittest.skipUnless(NODE, "no node on this host; CI runners have one")
class EachColumnFromEloRightMarksItsLeader(unittest.TestCase):
    """The highest value of each standings column stands out.

    Operator 2026-11-26: "for each from elo right or so in player hud, lets
    highlight the highest value in the col. to give a quick sense of the rough
    eladers in each col nonzero ties can all highlight. zero ties can have no
    highlight." The figures from Elo to Win odds now join the stat columns,
    which always carried `.category-leader` but never showed it: the HUD's
    bare-cell rule wiped its wash.
    """

    def setUp(self):
        self.palette = (ASSETS / "app_palette.js").read_text(encoding="utf-8")
        self.app = (ASSETS / "app.js").read_text(encoding="utf-8")
        self.page = INDEX.read_text(encoding="utf-8")

    def test_a_column_s_highest_ties_included_and_none_at_zero(self):
        start = self.palette.index("const PLAYER_HUD_LEADER_FACTS =")
        code = self.palette[start:self.palette.index("\n}\n", start) + 3]
        rows = [
            {"elo": 1200, "elo_delta": 0, "win_delta": -3, "win": None, "nukes": 0, "score": 300},
            {"elo": 1374, "elo_delta": 0, "win_delta": -8, "win": None, "nukes": 2, "score": 500},
            {"elo": 1374, "elo_delta": 0, "win_delta": None, "win": None, "nukes": 0, "score": 420},
        ]
        done = subprocess.run(
            [NODE, "-e", code + f"const rows = {json.dumps(rows)};\n"
             "console.log(JSON.stringify(Object.fromEntries(playerHudColumnHighs(rows, row => Object.entries(row)))));"],
            capture_output=True, text=True, timeout=60)
        self.assertEqual(done.returncode, 0, done.stderr[-2000:])
        # Two seats tied on top both lead; a column all at nought, or with no
        # value in it, leads with nobody; the highest of a column below zero
        # is still its highest.
        self.assertEqual(json.loads(done.stdout), {"elo": 1374, "win_delta": -3, "nukes": 2, "score": 500})

    def test_the_figures_from_elo_to_win_odds_take_part(self):
        keys = re.findall(r'\{key:"(\w+)"', self.app[self.app.index("const PLAYER_HUD_COLUMNS = ["):
                                                     self.app.index("const PLAYER_HUD_COLUMN_BY_KEY")])
        facts = re.search(r"const PLAYER_HUD_LEADER_FACTS = \[([^\]]*)\];", self.palette).group(1)
        self.assertEqual(re.findall(r'"(\w+)"', facts), keys[keys.index("elo"):keys.index("win") + 1])
        # Each column's highest is worked out once a paint, over the stat
        # columns and those figures together, and a cell is marked when its
        # value is its column's highest.
        self.assertIn("const highestByStat = playerHudColumnHighs(scoreRankedMajors, p => [", self.app)
        self.assertIn("...PLAYER_HUD_LEADER_FACTS.map(key => [key, playerHudSortValue(p, key, statsByPlayer.get(p.id), rankById)])]);", self.app)
        self.assertIn('const leads = key => playerHudSortValue(p, key, stats, rankById) === highestByStat.get(key) ? " category-leader" : "";', self.app)
        for key in re.findall(r'"(\w+)"', facts):
            self.assertIn(f'`<button class="diplomacy-identity${{leads("{key}")}}" data-hud-col="{key}" ${{dossierAttrs}}>`', self.app)
        self.assertIn('class="ribbon-stat ${kind}${isLeader ? " category-leader" : ""}"', self.app)

    def test_a_leader_is_a_dark_tile_the_bare_cell_rule_does_not_wipe(self):
        rule = ("  #playerhud .ribbon-stat.category-leader,\n"
                "  #playerhud .diplomacy-identity.category-leader .diplomacy-identity-field {\n"
                "    border-radius: 4px; background: #000000a6;\n"
                "    box-shadow: inset 0 0 0 1.5px var(--stat-color, currentColor);\n"
                "  }\n")
        self.assertIn(rule, self.page)
        # It comes after the rule that strips the HUD's cells bare, and after
        # their hover, at the same weight, so it is the one that holds.
        self.assertLess(self.page.index("  #playerhud .ribbon-stat {\n"), self.page.index(rule))
        self.assertLess(self.page.index("  #playerhud .ribbon-stat:hover,"), self.page.index(rule))


class CivsAreNamedInFull(unittest.TestCase):
    """The standings, the victory tracker, the war log and the result graphs
    name each civilization in full again.

    Operator 2026-11-26: "lets change the civ names back to the full names fo
    the civs, not the 3 letter abbreviations" (the codes came in with #5910).
    """

    def test_no_script_shortens_a_civ(self):
        app = (ASSETS / "app.js").read_text(encoding="utf-8")
        for name in ("app.js", "app_standings.js", "app_moments.js"):
            self.assertNotIn("civShort", (ASSETS / name).read_text(encoding="utf-8"), name)
        self.assertIn('${p.id === acting && highlightActing ? "◉ " : ""}${p.civ}</span>', app)
        self.assertIn("`${player.civ}</button><span class=\"victory-value", app)
        self.assertIn("const label = `${player.civ}${suffix}`;", app)
        # The CIV column gets its full-name share and floor back.
        self.assertIn('{key:"civ", label:"Civilization", block:"identity", min:"--hud-ident-min", width:2.035}', app)
        self.assertIn("minmax(var(--hud-rank-min), .7fr) minmax(var(--hud-ident-min), 2.035fr)",
                      INDEX.read_text(encoding="utf-8"))


class QuickDealsEndsTheLaunchBar(unittest.TestCase):
    """Quick Deals is the last button of the launch bar, not one of the hooks.

    Operator 2026-11-26: "quickdeals should technically be on the right end of
    the left menu". The mod that adds Quick Deals to Civilization VI puts its
    button at the right end of the launch bar (upper left); it stood among the
    partial-screen hooks (upper right) here.
    """

    def setUp(self):
        self.page = INDEX.read_text(encoding="utf-8")

    def test_the_button_follows_the_launch_tabs_and_left_the_hooks(self):
        bar = self.page[self.page.index('<div id="launchbar"'):self.page.index('<div id="livepause"')]
        hooks = self.page[self.page.index('<div id="hooksbar"'):self.page.index('<div id="leaderribbon"')]
        self.assertLess(bar.index('<div id="launchtabs"></div>'), bar.index('id="tradebtn"'))
        self.assertEqual(self.page.count('id="tradebtn"'), 1)
        self.assertNotIn("tradebtn", hooks)
        self.assertIn('id="diplomacybtn"', hooks)
        # Only the Civilization VI screen shows it, as only that screen shows
        # the hooks: a watched world's launch bar keeps its two trees alone.
        self.assertIn("  #launchbar > #tradebtn { display: none; }\n"
                      "  body.civ6-frame #launchbar > #tradebtn { display: grid; }\n", self.page)


def final_standings_block() -> str:
    """The watched result's functions and the table's list of figures, as
    `app_standings.js` has them."""
    standings = (ASSETS / "app_standings.js").read_text(encoding="utf-8")
    block = standings[standings.index("function watchedResultHeadline(st, winnerIds, verdict) {"):]
    return block[:block.index("// --------------------------------------------- a live game shows its standings")]


def seat_player_name() -> str:
    """The functions that write a seat's player in full (`seatPlayerName`),
    and on two lines (`playerNameLines`)."""
    standings = (ASSETS / "app_standings.js").read_text(encoding="utf-8")
    block = standings[standings.index("function seatPlayerName(player) {"):]
    return block[:block.index("function seatPlayerLines(name) {")]


FINAL_STANDINGS_SCENARIOS = r"""
const escapeAttr = text => String(text ?? "").replaceAll("&", "&amp;").replaceAll('"', "&quot;")
  .replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const titleCase = n => (n || "").replace(/\b\w/g, c => c.toUpperCase());
const reportedTurn = st => st.turn;
let took = "9.86s";
const liveClockResult = () => took;
const finaleCountdownChoiceMarkup = () => "[between games]";
let battlefield = false;
const worldStandingsInPlay = () => !battlefield;
const metPlayer = player => player.met !== false;
const playerHudEloValue = player => player.ai_elo ?? null;
const playerEloLabel = player => player.ai_elo === undefined ? "—" : String(player.ai_elo);
const playerEloTitle = player => `Elo ${player.ai_elo}`;
const gameEloNote = player => String(player.game_elo?.elo ?? "no reading");
const playerClosestVictory = player => player.closest || null;
const closestVictoryTurnsLabel = turns => String(turns);
const closestVictoryTitle = () => "the planner's estimate";
const CLOSEST_VICTORY_PLAN_CLASS = {science:"science", religious:"religion"};
const foundedReligionMarker = player => player.founded_religion_exists ? "*" : "";
const ribbonStat = value => String(Math.round(Number(value) || 0));
const ribbonScore = ribbonStat;
const pcol = id => `#00000${id}`, hudJerseyInk = () => "#ffffff";
const PLAYER_HUD_HEAD_EXPLAIN = {cities:"How many cities this civ holds.", faith:"Faith per turn. * means it founded a religion."};
const playerHudStats = player => [
  ["cities", "CITY", player.cities, `Cities controlled: ${player.cities}`],
  ["population", "POP", 99, "not a column of this table"],
  ["production", "PROD", player.production, "Production"], ["science", "SCI", player.science, "Science"],
  ["culture", "CUL", player.culture, "Culture"], ["tourism", "TOUR", player.tourism, "Tourism"],
  ["faith", "FPT", player.faith, "Faith", foundedReligionMarker(player)], ["gold", "GPT", player.gold, "Gold"],
  ["military", "MIL", player.military, "Military"], ["suzerain", "SUZ", player.suzerain, "Suzerain"],
  ["wonders", "WNDR", player.wonders, "Wonders"], ["score", "SCORE", player.score, "Score"],
];
__BLOCK__
const check = (ok, note) => { if (!ok) throw new Error(note); };
const seat = (id, civ, score, more = {}) => ({id, civ, score, alive:true, ai_username:`Agent${id}`, ai_elo:1000 + id,
  cities:3, production:10, science:10, culture:10, tourism:0, faith:0, gold:5, military:20, suzerain:0, wonders:0, ...more});
const capital = (owner, founder) => ({is_capital:true, owner, original_owner:founder});
// Rome won on Science from third on score; Korea leads the score and the
// science; Egypt founded a religion, lost its capital to Rome and holds
// Nubia's; Nubia is out of the game; a city-state and the barbarians are no
// rows of it.
const st = {turn:187, players:[
  seat(0, "Rome", 700, {closest:{victory:"science", turns:0}, cities:6}),
  seat(1, "Korea", 900, {science:44, closest:{victory:"science", turns:12}}),
  seat(2, "Egypt", 800, {founded_religion_exists:true, faith:31, cities:2}),
  seat(3, "Nubia", 100, {alive:false, cities:0}),
  {id:4, civ:"Geneva", score:999, is_minor:true}, {id:5, civ:"Barbarians", score:999, is_barbarian:true},
], cities:[capital(0, 0), capital(1, 1), capital(0, 2), capital(2, 3), {is_capital:false, owner:2, original_owner:2}]};

// Three lines: the turn, bar, time; then which civilization, how, "won by"; then the player.
const line = watchedResultHeadline(st, [0], "Science victory");
const said = line.replace(/<[^>]+>/g, "");
check(said === "Turn 187 | 9.86s Rome - Science won by Agent0", `the headline reads ${said}`);
check(line.startsWith('<strong class="winner-title"><span class="winner-turn"><span>Turn 187</span> <span class="winner-bar" aria-hidden="true">|</span> <span>9.86s</span></span> '),
  "the turn, the bar and the time are the first line, each its own part");
check(line.endsWith('<span class="winner-who">Rome -</span> <span class="winner-kind">Science</span> <small class="winner-by">won by</small> <span class="winner-names" style="--name-length:6"><span class="winner-name">Agent0</span></span></strong>'),
  "who won it and how are the line under it, ending in won by, and the player is the next");
check(!line.includes("✦"), "with a dash and no star");
took = null;
check(watchedResultHeadline(st, [0], "Science victory").includes('<span class="winner-turn">Turn 187</span> <span class="winner-who">'),
  "a game this page did not time says its turn, with no bar after it");
check(watchedResultHeadline(st, [0, 1], "Science victory").replace(/<[^>]+>/g, "") === "Turn 187 Rome + Korea - Science won by Agent0 + Agent1", "a team is its civs, how, and its players in the same order");
const unnamed = {turn:9, players:[{id:0, civ:"<Rome>"}]};
check(watchedResultHeadline(unnamed, [0], "Mercy Rule - Science").replace(/<[^>]+>/g, "") === "Turn 9 &lt;Rome&gt; - Mercy Rule - Science",
  "a table that names nobody says the civ, escaped, and a notation is kept whole");

// The line under the title is the count, then Pause and the wait to its right;
// the menu under the table is where to go from here, in the operator's order.
const inOrder = (markup, parts) => parts.map(part => markup.indexOf(part)).every((at, i, all) => at > (i ? all[i - 1] : -1));
const count = watchedResultCount();
check(inOrder(count, ['<span class="winner-countdown" id="respawn" role="timer"></span>', 'class="primary winner-again" id="finale-pause" onclick="toggleSpecPause()"', ">Pause</button>", "[between games]"]),
  `the line reads count, pause, wait: ${count}`);
const won = {winner:0, last_civ_standing:null};
const menu = watchedResultMenu(won, "[charts]" + oneMoreTurnMarkup(won));
check(inOrder(menu, ['id="finale-map" onclick="viewResultMap(true)"', ">View Map</button>", "[charts]", 'id="play-on-one-more-turn"', 'id="always-one-more-turn"',
  'id="finale-new-game" onclick="startNewSimulation()"', ">Next Game</button></span>", 'id="finale-back" onclick="viewResultMap(false)"']),
  `the menu reads view map, charts, play on, next game: ${menu}`);
check(!menu.includes("finale-pause") && !menu.includes("[between games]"), "with no pause and no wait of its own");
// Always on is in Play On's box, and in no button.
check(/<span class="winner-playon-box[^>]*>\s*<button [^>]*>Play On:<small>Last Civ Standing<\/small><\/button><label class="winner-always"[^>]*><input [^>]*><span>Always on<\/span><\/label><\/span>/.test(menu), menu);
// Gold: what happens next. Pause, over the table, is gold whichever that is.
const golden = markup => [...markup.matchAll(/<(?:button|span) class="([^"]*)" id="([^"]*)"/g)].filter(([, names]) => names.split(" ").includes("primary")).map(([, , id]) => id).join();
check(golden(menu) === "finale-new-game" && golden(count) === "finale-pause", `the next game is next: ${golden(menu)}`);
alwaysPlayOn = true;
check(golden(watchedResultMenu(won, oneMoreTurnMarkup(won))) === "play-on-box", "left Always on, playing on is next");
for (const end of [{winner:0, last_civ_standing:0}, {winner:null}])
  check(golden(watchedResultMenu(end)) === "finale-new-game", "a last civilization and a draw have no further turn, so the next game is next");
alwaysPlayOn = false;

// The table.
const table = finalStandingsMarkup(st, [0]);
const rows = table.split("<tr").slice(2).map(row => row.replace(/<[^>]+>/g, "|"));
// A name in full stands on two lines, in its column and under its civ on a
// phone: on one the live card cut "Lv 4 (Prince) CIVVIS SwingVote 20261224"
// off after "SwingV" (2026-12-24), before the AI and its version.
const twoLines = playerNameLines("Lv 4 (Prince) CIVVIS SwingVote 20261224");
check(twoLines === '<span class="player-line player-level">Lv 4 (Prince) CIVVIS </span><span class="player-line">SwingVote 20261224</span>', `two lines: ${twoLines}`);
check(playerNameLines("Lv 6 (Emperor) Firaxis").endsWith('<span class="player-line">Firaxis</span>') && playerNameLines("Ada <b>") === "Ada &lt;b&gt;", "a level's own AI, and a name with no level");
check(rows.length === 4, `four majors, got ${rows.length}`);
check(["Korea", "Egypt", "Rome", "Nubia"].every((civ, at) => rows[at].includes(`|${civ}|`)), "rows stand in the order of the final score");
const heads = table.slice(table.indexOf("<thead>"), table.indexOf("</thead>")).replace(/<[^>]+>/g, "|").split("|").filter(Boolean);
check(heads.join(",") === "Civ,Level-Player-Version,Elo,Closest victory,Cities,Prod,Sci,Cul,Tour,FPT,GPT,Mil,Suz,Wonders,Score", `heads: ${heads}`);
// The winner's row is the one boxed, wherever its score puts it.
const tagged = table.split("<tr").slice(2).map(row => row.slice(0, row.indexOf(">")));
check(tagged[2].includes('class="final-winner"') && tagged.filter(tag => tag.includes("final-winner")).length === 1, "only the winner's row is boxed");
check(tagged[3].includes("final-dead") && !tagged[0].includes("final-dead"), "a defeated civilization's row is marked");
// The highest figure of a column stands in the tile, ties included, and no
// tile where the highest is nothing.
const cell = (row, kind) => { const from = row.indexOf(`<td class="final-stat ${kind}"`); return row.slice(from, row.indexOf("</td>", from)); };
const byCiv = Object.fromEntries(table.split("<tr").slice(2).map(row => [row.match(/>([A-Z][a-z]+)<\/span>/)[1], row]));
check(cell(byCiv.Korea, "science").includes('<b class="category-leader">44</b>'), "the highest science is tiled");
check(!cell(byCiv.Rome, "science").includes("category-leader"), "and no other");
check(cell(byCiv.Korea, "score").includes('<b class="category-leader">900</b>'), "the highest score is tiled");
check(["Korea", "Egypt", "Rome", "Nubia"].every(civ => cell(byCiv[civ], "production").includes('<b class="category-leader">10</b>')),
  "a tie tiles every seat that shares it");
check(!table.includes('<b class="category-leader">0</b>'), "a column nobody scores in has no leader");
check(cell(byCiv.Nubia, "elo").includes('<b class="category-leader">1003</b>'), "the highest rating is tiled");
// The star and the cross, and their unseen slots on the other rows.
check(cell(byCiv.Egypt, "faith").includes('<span class="founded-religion-marker" title="Founded a religion"'), "a founder's faith carries the star");
check(cell(byCiv.Korea, "faith").includes('<span class="founded-religion-marker absent" aria-hidden="true">'), "the other rows keep its slot, unseen");
check(cell(byCiv.Egypt, "cities").includes('<span class="lost-capital-marker" title="Lost its capital"') &&
  cell(byCiv.Nubia, "cities").includes('<span class="lost-capital-marker" title="Lost its capital"'),
  "a capital under somebody else is the cross, whatever capital its founder holds instead");
check(cell(byCiv.Rome, "cities").includes('lost-capital-marker absent') && cell(byCiv.Korea, "cities").includes('lost-capital-marker absent'),
  "a civilization that holds its own capital has none, whatever else it took");
check(cell(byCiv.Egypt, "cities").indexOf("<b>2</b>") < cell(byCiv.Egypt, "cities").indexOf("lost-capital-marker"), "the cross follows the count");
check(byCiv.Korea.includes('<span class="ai-plan science">Science -12</span>') && byCiv.Egypt.includes('<td class="final-closest"') && byCiv.Egypt.includes(">—</td>"),
  "the closest victory and its turns, or a dash");
check(!table.includes("|99|") && !table.includes(">99<"), "a figure the table has no column for is not in it");

// Nobody founded and nobody lost: neither mark, and no slot for one.
const quiet = {turn:5, players:[seat(0, "Rome", 10), seat(1, "Korea", 20)], cities:[capital(0, 0), capital(1, 1)]};
const plain = finalStandingsMarkup(quiet, [1]);
check(!plain.includes("founded-religion-marker") && !plain.includes("lost-capital-marker"), "no marks, no slots");
// An unrated table has no rating column.
const unrated = {turn:5, players:[{...seat(0, "Rome", 10), ai_elo:undefined}, {...seat(1, "Korea", 20), ai_elo:undefined}], cities:[]};
check(!finalStandingsMarkup(unrated, [1]).includes(">Elo<") && !finalStandingsMarkup(unrated, [1]).includes("final-stat elo"), "no Elo column without ratings");
// Game Elo has its column where the game was read, beside the rating it moved from.
check(!table.includes("game-elo"), "no Game Elo column without a reading");
const read = {turn:5, players:[{...seat(0, "Rome", 10), game_elo:{elo:1240}}, {...seat(1, "Korea", 20), game_elo:{elo:950}}, seat(2, "Egypt", 5)], cities:[]};
const readTable = finalStandingsMarkup(read, [0]);
check(readTable.includes(">Elo</th>") && readTable.indexOf(">Game Elo</th>") > readTable.indexOf(">Elo</th>"), "Game Elo follows Elo");
check(readTable.includes('<b class="category-leader">1240</b>') && readTable.includes("<b>950</b>") && /game-elo" title="[^"]*"><b>—<\/b>/.test(readTable), "the highest is tiled, and a seat with none reads a dash");
// A seat nobody has met is no row, and an arena has no table.
const fogged = {turn:5, players:[seat(0, "Rome", 10), {...seat(1, "Korea", 20), met:false}], cities:[]};
check(!finalStandingsMarkup(fogged, [0]).includes("Korea"), "an unmet seat is not listed");
battlefield = true;
check(finalStandingsMarkup(st, [0]) === "", "a Tactics arena gets no table");
console.log("final standings checks passed");
"""


class AWatchedResultReadsThreeLinesThenTheFinalStandings(unittest.TestCase):
    """A watched game's result card: three lines, the count and its Pause, the standings.

    Operator 2026-11-26: "on the final civvis game screen, at top is turn.
    remove the word "victory". lets just go civ <star symbol> "Science" or
    whatever the win is. then the player line". Operator 2026-12-20: "lets
    refine the between game screen. Turn N (symbol) Player (Civ) (symbol)
    Victory type. game paused can be moved to be above this. below the line,
    lets list the players in the final score order. we can place a box around
    the winner so they stand out. cols can be Civ, Player, Start ELO, now ELO
    (if we are using these games to update ELO), closest victory-turns,
    cities, prod, sci, cul, tour, fpt, gpt, mil, suz, wonders, score. we can
    box the leading cols like we do in the player hud". Operator 2026-12-23:
    "lets split [it] into 2 lines. top line is player (civ) - victory type.
    second line is Turn N (dot symbol) 9.86s", then "lets use | instead of
    dot on the turn and time line and have the | centered", then "maybe have
    turn|time on top. then player (civ) victory type". Operator 2026-12-24:
    "reorder the end game menu to: one more turn, charts, new game, pause,
    between game countdown dropdown", "we should have the "next action" be
    gold", "pause can always be gold", "move always on cleanly inside the one
    more turn box", "make the table text a tad larger and more readable", and
    of the second line "victory type - Civ (small text: played by) Player".
    Operator 2026-12-26: "swap win screen order to civ - victory type (rather
    than the reverse)". Operator 2026-12-30: "move the end game pause button up
    to the right of the time countdown", the time select "to the right" of it,
    "change new game to next game", "change last civ standing to: Play On: /n
    Last Civ Standing", "shorten the width of the always on check box", "have
    the bottom button be: View Map, Charts, Play On, Next Game", "have the
    player name all on one line too. "played by" will be the last words of the
    previous line", "can change wording to "won by" actually". A played game's
    card keeps its Victory or Defeat, its "wins" and its verdict.
    """

    def setUp(self):
        self.app = (ASSETS / "app.js").read_text(encoding="utf-8")
        self.page = INDEX.read_text(encoding="utf-8")

    def test_the_card_is_the_lines_the_count_and_the_standings(self):
        headline = self.app[self.app.index("      const headline = SPEC ? "):self.app.index("      w.innerHTML = `<div class=\"winner-content\">\n        ${headline}")]
        watched, played = headline.split("\n        : `", 1)
        # The count, which is where Game paused is said, stands under the lines.
        self.assertTrue(watched.endswith("watchedResultHeadline(st, winnerIds, verdict) + watchedResultCount()"), watched)
        self.assertNotIn("winner-kicker", watched)
        self.assertNotIn("winner-verdict", watched)
        for kept in ('<span class="winner-kicker">${kicker}</span>', '" wins"', '<span class="winner-verdict">${verdict}</span>'):
            self.assertIn(kept, played)
        card = self.app[self.app.index("        ${headline}"):self.app.index("        ${reignSummary(st)}", self.app.index("        ${headline}"))]
        # Under the line the standings, where a played card says its turn.
        self.assertIn('${SPEC ? finalStandingsMarkup(st, winnerIds) : `<span class="winner-meta">Turn ${reportedTurn(st)}${playedGameElo(st)}</span>`}', card)
        # One count on the card, and no line of its own for who played it.
        result = self.app[self.app.index("      const headline = SPEC ? "):self.app.index("      recordSimulationResult(st, signature, winnerIds);")]
        self.assertNotIn('id="respawn"', result)
        self.assertEqual(final_standings_block().count('id="respawn"'), 1)
        # Under the table the menu: Charts and Play On between what every
        # watched result has (watchedResultMenu, checked in node above).
        self.assertIn("? watchedResultMenu(st, `${gameStatsButton(st)}${oneMoreTurn}`)\n", self.app)
        # The wait between games is beside the watched card's count, so only a
        # played card has it at the foot.
        self.assertIn('        ${SPEC ? "" : finaleCountdownChoiceMarkup()}\n', result)
        self.assertIn("        ${winnerActions}\n", result)
        # A watched draw has the same count and menu, and its Pause is labelled at once.
        draw = self.app[self.app.index('<span class="winner-kicker">Battle drawn</span>'):self.app.index("recordSimulationResult(st, signature, []);")]
        self.assertIn("${SPEC ? watchedResultCount() + watchedResultMenu(st) : `<button", draw)
        self.assertIn("      updateSpecPauseButtons();\n", draw)
        self.assertNotIn("Played by", self.app)
        self.assertNotIn("winner-player", self.app)

    def test_always_on_is_in_one_more_turns_box_and_starts_off(self):
        """Operator, 2026-12-24: "lets add a "Always on" checkbox to the right
        of one more turn", "default off but can be turned on", "move always on
        cleanly inside the one more turn box". 2026-12-25: "change the one
        more turn wording to last civ standing"."""
        standings = (ASSETS / "app_standings.js").read_text(encoding="utf-8")
        block = standings[standings.index("function markNextAction() {"):standings.index("// The figures of the standings the table carries")]
        script = r"""
const kept = new Map(), sent = [];
const localStorage = {getItem: key => kept.get(key) ?? null, setItem: (key, value) => kept.set(key, value), removeItem: key => kept.delete(key)};
let box = null, painted = 0, answer = async () => ({});
// The two that wear the gold in turn.
const gold = {"play-on-box": false, "finale-new-game": true};
const golden = id => ({classList: {toggle: (name, on) => { if (name === "primary") gold[id] = on; }}});
const document = {getElementById: id => id === "always-one-more-turn" ? box : id in gold ? golden(id) : null};
const next = () => Object.keys(gold).filter(id => gold[id]).join();
const paintExhibitionCountdown = () => { painted++; };
const fetchJSON = (path, options) => { sent.push([path, JSON.parse(options.body)]); return answer(); };
const check = (ok, note) => { if (!ok) throw new Error(note); };
let hudDrawn = 0;
const held = new Set(["watch"]);
const page = () => new Function("localStorage", "document", "paintExhibitionCountdown", "fetchJSON", "state",
  "SPEC", "PLAYER_HUD_ALWAYS_SHOWN_COLUMNS", "renderHudColumnList", "drawPlayerHud",
  __BLOCK__ + "; return {playsOnByItself, alwaysPlayOnMarkup, chooseAlwaysPlayOn, syncAlwaysPlayOn, on: () => alwaysPlayOn};")(
  localStorage, document, paintExhibitionCountdown, fetchJSON, won, true, held, () => {}, () => { hudDrawn++; });
const won = {winner: 1, last_civ_standing: null}, says = (on, server = 1) => ({always_play_on: on, server_instance: server});
(async () => {
  let p = page();
  check(!p.on() && !p.playsOnByItself(won), "it starts off");
  check(p.alwaysPlayOnMarkup().includes("><span>Always on</span></label>") && !p.alwaysPlayOnMarkup().includes(" checked"), "and its box is empty");
  p.syncAlwaysPlayOn(says(false));
  check(sent.length === 0, "a visitor who never ticked it says nothing");
  // Ticked: kept in this browser, told to the server, and the count's words change at once.
  let told; answer = () => new Promise(done => { told = done; });
  const telling = p.chooseAlwaysPlayOn(true);
  check(p.playsOnByItself(won) && painted === 1 && kept.get("civvis-always-one-more-turn") === "1", "ticked");
  check(next() === "play-on-box", "the gold is on Play On at once");
  check(held.has("nukes") && hudDrawn === 1, "and NUK is on the standings at once");
  check(JSON.stringify(sent) === '[["/pace",{"always_play_on":true}]]', JSON.stringify(sent));
  p.syncAlwaysPlayOn(says(false));
  check(p.on(), "an answer that left before the server heard does not untick it");
  told({}); await telling; answer = async () => ({});
  check(!p.playsOnByItself({winner: null, last_civ_standing: null}), "a world still in play is not a result");
  check(!p.playsOnByItself({winner: 1, last_civ_standing: 1}), "the last civilization has no further turn");
  // The next visit opens with it on, and tells a server that has not heard, once.
  p = page(); sent.length = 0;
  check(p.on() && p.alwaysPlayOnMarkup().includes(" checked"), "it is kept");
  p.syncAlwaysPlayOn(says(false)); await null; await null;
  check(sent.length === 1 && p.on(), "a fresh server is told");
  // After that the server is what is shown: somebody else watching it turned it off.
  box = {checked: true}; await new Promise(done => setTimeout(done));
  p.syncAlwaysPlayOn(says(false));
  check(!p.on() && box.checked === false && sent.length === 1, "the server's setting is the one shown");
  check(next() === "finale-new-game", "and the gold goes back to Next Game");
  check(!held.has("nukes") && hudDrawn === 2, "and NUK gives way for room again");
  p.syncAlwaysPlayOn({server_instance: 1});
  check(!p.on(), "a state that does not say changes nothing");
  await p.chooseAlwaysPlayOn(false);
  check(!kept.has("civvis-always-one-more-turn") && !page().on(), "unticked, it is off for the next visit too");
})().catch(error => { console.error(error); process.exit(1); });
""".replace("__BLOCK__", json.dumps(block))
        run = subprocess.run(["node", "-e", script], capture_output=True, text=True, timeout=30)
        self.assertEqual(run.returncode, 0, run.stderr)
        # The count says what it ends in.
        self.assertIn('words = playsOn ? "Last civ standing in" : "Next game in";', self.app)

    def test_last_civ_standing_keeps_the_nukes_column(self):
        """Operator, 2026-12-25: "if last civ standing is selected (manually or
        by default) we should have nukes showing as a col in the player hud".
        The page's own functions seat a table too narrow for every column."""
        standings = (ASSETS / "app_standings.js").read_text(encoding="utf-8")

        def function(text, name):
            start = text.index(f"function {name}(")
            return text[start:text.index("\n}\n", start) + 3]

        script = r"""
const PLAYER_HUD_TABLE_CHROME = 20, PLAYER_HUD_READABLE_GAP = 4, PLAYER_HUD_READABLE_STAT_WIDTH = 30;
const PLAYER_HUD_READABLE_WIDTH = {};
const PLAYER_HUD_ALWAYS_SHOWN_COLUMNS = new Set(["watch"]);
const PLAYER_HUD_COLUMN_BY_KEY = new Map(["watch", "age", "military", "nukes", "wonders"].map(key => [key, {key, min: "--min"}]));
const playerHudColumnOrder = [...PLAYER_HUD_COLUMN_BY_KEY.keys()];
const playerHudColumnExists = Boolean, playerHudShedOrder = () => ["age", "nukes", "wonders"];
let playerHudHiddenColumns = new Set(), playerHudShedColumns = new Set();
let state = {decided: null}, SPEC = true, alwaysPlayOn = false, width = 0, lists = 0;
const renderHudColumnList = () => { lists++; };
const document = {getElementById: () => ({querySelector: () => ({clientWidth: width})})};
const getComputedStyle = () => ({getPropertyValue: () => ""});
__FUNCTIONS__
const seen = () => { holdNukesColumn(); syncPlayerHudShedColumns(); return visiblePlayerHudColumns().map(column => column.key).join(); };
const out = {};
width = 122; out.ordinary = seen();                       // room for three of the five
state.decided = {mode: "last_civ_standing"}; out.pressed = seen();
playerHudHiddenColumns.add("nukes"); out.pressedUnticked = seen();
state.decided = {mode: "until_next_victory"}; out.anotherWay = seen();
state.decided = null; alwaysPlayOn = true; out.byDefault = seen();
SPEC = false; out.played = seen();                        // Always on is for watched worlds
SPEC = true; alwaysPlayOn = false; playerHudHiddenColumns.clear(); out.after = seen();
const before = lists; seen(); out.quiet = lists === before;
console.log(JSON.stringify(out));
"""
        script = script.replace("__FUNCTIONS__", "".join(
            [function(standings, name) for name in ("lastCivStandingChosen", "holdNukesColumn")] +
            [function(self.app, name) for name in ("wantedPlayerHudColumns", "visiblePlayerHudColumns",
                                                   "playerHudSeatWidth", "syncPlayerHudShedColumns")]))
        run = subprocess.run(["node", "-e", script], capture_output=True, text=True, timeout=30)
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertEqual(json.loads(run.stdout), {
            "ordinary": "watch,military,wonders", "pressed": "watch,military,nukes",
            "pressedUnticked": "watch,military,nukes", "anotherWay": "watch,military,wonders",
            "byDefault": "watch,military,nukes", "played": "watch,military,wonders",
            "after": "watch,military,wonders", "quiet": True})
        # Each repaint asks before it settles which columns have room.
        draw = function(self.app, "drawPlayerHud")
        self.assertLess(draw.index("holdNukesColumn();"), draw.index("syncPlayerHudShedColumns();"))

    def test_the_line_and_the_band(self):
        # The turn and the time are a line of their own over the winner.
        self.assertIn("  .winner-title .winner-turn { display: block;", self.page)
        # The bar between them is on the card's centre line: equal columns on
        # its two sides, the turn against it and the time against it. In the
        # band, which reads from its left, the three follow one another.
        centred = ("  .winner-title .winner-turn:has(.winner-bar) { display: grid; "
                   "grid-template-columns: minmax(0, 1fr) auto minmax(0, 1fr); column-gap: .5em; }\n"
                   "  .winner-turn > :first-child { text-align: right; }\n"
                   "  .winner-turn > :last-child { text-align: left; }\n")
        band = "  #winner:has(.game-stats) .winner-turn:has(.winner-bar) { grid-template-columns: auto auto minmax(0, 1fr); }\n"
        for rule in (centred, band):
            self.assertEqual(self.page.count(rule), 1, rule)
        self.assertIn("  .winner-title .winner-by { color: #cbd3ce; font-size: .58em; white-space: nowrap; }\n", self.page)
        # The player's name is a line of its own and never broken: a long one
        # is set smaller, on the arena's card by that card's own width.
        names = self.page[self.page.index("  .winner-title .winner-names {"):]
        self.assertIn("display: block;", names[:names.index("}")])
        self.assertIn("/ var(--name-length, 1) /", names[:names.index("}")])
        self.assertIn("  .winner-name { white-space: nowrap; }\n", self.page)
        self.assertIn("    --name-room: calc(var(--card-width) - 54px);\n    width: var(--card-width);\n", self.page)
        # The count keeps its height when it reads Game paused, Pause its width
        # when it reads Unpause, and its place whatever the count reads (the
        # two sides share the rest evenly), so nothing moves under the pointer.
        # Gold is a colour alone: the words are one size with it or without.
        for rule in ("  .winner-next > .winner-countdown { min-height: 30px; }\n",
                     "  .winner-next > :is(.winner-countdown, .winner-countdown-choice) { flex: 1 0 0; min-width: max-content; }\n",
                     "  .winner-next > .winner-again { min-width: 112px; min-height: 38px; padding-block: 5px; }\n",
                     # A word to a line, so the tick box's end is narrow.
                     "  .winner-always span { width: min-content; }\n",
                     "    font-size: var(--type-control); font-weight: 800; letter-spacing: .03em; text-transform: none;\n"):
            self.assertEqual(self.page.count(rule), 1, rule)
        # With the charts open the verdict folds into a band: the title and
        # the count, the menu on a line of its own until there is room for it
        # under the count; and the standings give way to the charts.
        two = '      "title   count"\n      "actions actions"\n      "stats   stats";\n'
        one = '        "title count"\n        "title actions"\n        "stats stats";\n'
        self.assertLess(self.page.index(two), self.page.index(one))
        self.assertIn("  @container winner-stats (min-width: 1300px) {\n", self.page)
        self.assertIn("  #winner:has(.game-stats) .winner-content > .final-standings { display: none; }\n", self.page)
        self.assertNotIn('"kicker mark   title  verdict count actions"', self.page)

    def test_view_map_puts_the_card_away_and_holds_the_result(self):
        """Operator, 2026-12-30: "have the bottom button be: View Map, ...". The
        count is held while the map is looked over, as it is for the charts, and
        only a hold View Map made is let go on the way back."""
        standings = (ASSETS / "app_standings.js").read_text(encoding="utf-8")
        block = standings[standings.index("let resultMapHeld = false;"):standings.index("// Play On, with its Always on inside the same box.")]
        script = r"""
const names = new Set(), focused = [];
let content = {classList: {contains: name => names.has(name), toggle: (name, on) => { on ? names.add(name) : names.delete(name); }}};
const document = {querySelector: () => content, getElementById: id => ({focus: () => focused.push(id)})};
let SPEC = true, specPaused = false, presses = 0;
const toggleSpecPause = () => { specPaused = !specPaused; presses++; };
""" + block + r"""
const at = () => [names.has("viewing-map"), specPaused, presses];
const out = [];
viewResultMap(true); out.push(at()); viewResultMap(true); out.push(at());
viewResultMap(false); out.push(at()); viewResultMap(false); out.push(at());
specPaused = true; viewResultMap(true); viewResultMap(false); out.push(at());   // paused by hand
content = null; viewResultMap(true); out.push(at());
console.log(JSON.stringify([out, focused]));
"""
        run = subprocess.run(["node", "-e", script], capture_output=True, text=True, timeout=30)
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertEqual(json.loads(run.stdout), [
            [[True, True, 1], [True, True, 1], [False, False, 2], [False, False, 2], [False, True, 2], [False, True, 2]],
            ["finale-back", "finale-map", "finale-back", "finale-map"]])
        # All of the card gives way to the one button that brings it back.
        self.assertIn("  #winner .viewing-map > :not(#finale-back) { display: none; }\n", self.page)
        self.assertIn("  #finale-back { display: none; }\n", self.page)

    def test_the_card_is_as_wide_as_the_standings_need(self):
        wide = self.page.index("  #winner:has(.winner-content > .final-standings):not(:has(.game-stats)) {\n")
        # Sixteen columns of a long game's figures ask for 1,148 px at their
        # widest (the steps below), and the card's own sides for 50.
        self.assertIn("width: min(1211px, calc(var(--result-width) - 2 * var(--panel-edge)));", self.page[wide:wide + 200])

    def test_a_result_stands_on_the_map_clear_of_the_standings_and_the_tracker(self):
        # Operator, 2026-12-29: "have the end game screen cover just part of
        # the map area, but not the victory tracker or player stats area".
        room = self.app[self.app.index("const RESULT_ROOM_MIN = 320;"):self.app.index("// Put the canvas where the map area says")]
        script = """
let from = {left:0, top:0}, view = {width:1181, height:900}; const windowSize = () => view;
const MAP_AREA = {auto:true}, area = {getBoundingClientRect:() => from}, said = {};
const card = {style:said}, document = {getElementById:id => id === "winner" ? card : null};
const setCssProp = (style, name, value) => { style[name] = value; };
let open = null; const uncoveredMapBox = () => open;
""" + room + """
const at = (insets, width, height) => { syncResultRoom(insets, width, height); return ["x", "y", "left", "top", "width", "height"].map(k => parseFloat(said["--result-" + k])); };
const out = [at({left:0, top:216, right:225, bottom:0}, 1181, 900)];
// Set by hand, the map may run under both; the card still may not.
MAP_AREA.auto = false; open = {left:0, top:216, right:956, bottom:900};
out.push(at({left:0, top:0, right:0, bottom:0}, 1181, 900));
// A narrower map set by hand is all the card gets.
out.push(at({left:100, top:300, right:400, bottom:50}, 1181, 900));
// What a short window leaves is no room to read a result in.
MAP_AREA.auto = true; view = {width:800, height:600}; out.push(at({left:0, top:350, right:0, bottom:0}, 800, 600));
view = {width:300, height:600}; out.push(at({left:0, top:0, right:0, bottom:0}, 300, 600));
// Beside an open side panel the window's middle is that much nearer the map's left edge.
from = {left:259, top:0}; view = {width:1440, height:900}; out.push(at({left:0, top:216, right:225, bottom:0}, 1181, 900));
console.log(JSON.stringify(out));
"""
        run = subprocess.run(["node", "-e", script], capture_output=True, text=True, timeout=30)
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertEqual(json.loads(run.stdout), [[591, 450, 0, 216, 956, 684], [591, 450, 0, 216, 956, 684],
                                                  [591, 450, 100, 300, 681, 550], [400, 300, 0, 0, 800, 600],
                                                  [150, 300, 0, 0, 300, 600], [461, 450, 0, 216, 956, 684]])
        # Operator, 2026-12-30: "more centered on the overall screen, not just
        # centered vertically on the map area. still only covering the map
        # area though". The middle asked for is the window's, and each way the
        # card stops a panel's edge inside the ground it was given.
        for side, start, size in (("x", "left", "width"), ("y", "top", "height")):
            self.assertEqual(self.page.count(
                f"clamp(var(--result-{start}) + var(--panel-edge), var(--result-{side}) - 50%, "
                f"var(--result-{start}) + var(--result-{size}) - var(--panel-edge) - 100%)"), 1, side)
        # No rule sizes or places a result by the whole area again.
        rules = [block for block in re.findall(r"#winner[^{}]*\{[^{}]*\}", self.page) if "winner-content" not in block.split("{")[0].split("#winner", 1)[1].replace(":has(.winner-content > .final-standings)", "")]
        self.assertGreater(len(rules), 8)
        for block in rules:
            self.assertNotRegex(block, r"(?:top: \d+%|(?:width|height): [^;]*100% -)", block)

    def test_the_tables_type_and_gaps_are_set_by_the_room_the_card_has(self):
        # Measured in Chrome, 2026-12-29, at the longest figures: 998 px at 13
        # px type, then 1050, 1092 and 1148 px in the three steps up. A 1280 px
        # window has 937 with its panel open, which is enough without the
        # rating a player came with. Each step comes after the rule it widens,
        # and they leave the star's slot in the FPT column alone (its rule
        # weighs more).
        self.assertIn("  @container final-standings (max-width: 998px) {\n"
                      "    .final-standings table:has(.game-elo) .elo { display: none; }\n", self.page)
        steps = ["    font: 600 13px/1.2 var(--font-ui); letter-spacing: 0; container: final-standings / inline-size;\n",
                 "  .final-standings th, .final-standings td { padding: 4px 2.5px; text-align: right; font-variant-numeric: tabular-nums; }\n",
                 "  @container final-standings (min-width: 1051px) { .final-standings table { font-size: 14px; } }\n",
                 "  @container final-standings (min-width: 1095px) { .final-standings th, .final-standings td { padding-inline: 4px; } }\n",
                 "  @container final-standings (min-width: 1151px) { .final-standings th, .final-standings td { padding-inline: 6px; } }\n"]
        for rule in steps:
            self.assertEqual(self.page.count(rule), 1, rule)
        self.assertEqual(sorted(steps, key=self.page.index), steps)
        # Only a card with less room than the first scrolls it sideways.
        self.assertIn("  @container final-standings (max-width: 936px) {\n    .final-standings tr > :is(:first-child, :last-child) { position: sticky;", self.page)
        self.assertIn("  .final-stat.faith:has(.founded-religion-marker) { position: relative; padding-right: 17px; }\n", self.page)

    def test_the_winner_is_boxed_and_a_leader_tiled(self):
        self.assertIn("  .final-standings tr.final-winner > * {\n", self.page)
        self.assertIn("  .final-stat b.category-leader {\n"
                      "    border-radius: 4px; background: #000000a6; box-shadow: inset 0 0 0 1.5px var(--stat-color);\n", self.page)
        # The tile is the masthead's.
        self.assertIn("    border-radius: 4px; background: #000000a6;\n"
                      "    box-shadow: inset 0 0 0 1.5px var(--stat-color, currentColor);\n", self.page)

    def test_the_star_is_larger_and_the_cross_is_the_size_of_the_figures(self):
        # Operator 2026-12-20: "make the fpt * bit bigger", "red x can be
        # normal text size. maybe add a tad of space between the city and
        # the X".
        star = self.page[self.page.index("  .final-stat .founded-religion-marker {"):]
        self.assertIn("font-size: 1.7em;", star[:star.index("}")])
        cross = self.page[self.page.index("  .final-stat .lost-capital-marker {"):]
        cross = cross[:cross.index("}")]
        self.assertIn("margin-left: .3em;", cross)
        self.assertIn("color: #ff5148;", cross)
        self.assertNotIn("font-size", cross)
        self.assertIn("  .final-stat .absent { visibility: hidden; }\n", self.page)
        # The masthead's own star is the size of its figures, where it was
        # four fifths of one.
        masthead = self.page[self.page.index("  #playerhud .founded-religion-marker {"):]
        self.assertIn("font-size: 1em;", masthead[:masthead.index("}")])

    @unittest.skipUnless(NODE, "no node on this host; CI runners have one")
    def test_the_line_and_the_table_as_they_are_built(self):
        done = subprocess.run(
            [NODE, "-e", FINAL_STANDINGS_SCENARIOS.replace("__BLOCK__", seat_player_name() + final_standings_block())],
            capture_output=True, text=True, timeout=60,
        )
        self.assertEqual(done.returncode, 0, done.stderr.strip())
        self.assertIn("final standings checks passed", done.stdout)

    @unittest.skipUnless(NODE, "no node on this host; CI runners have one")
    def test_the_time_is_the_live_clocks_or_nothing(self):
        clock = (ASSETS / "app_clock.js").read_text(encoding="utf-8")
        clock = clock[clock.index("let liveClock = {"):clock.index("// The plate is only rebuilt when")]
        script = r"""
let now = 0, banked = null, state = null, specPaused = false, SPEC = true;
Date.now = () => now;
const window = {}, livePause = {available:false}, gameFinished = st => st.done === true, turnGauge = () => "";
const document = {querySelector: () => null};
const sessionStorage = {setItem: (_, v) => { banked = v; }, getItem: () => banked};
""" + clock + r"""
const check = (ok, note) => { if (!ok) throw new Error(`${note}: ${liveClockResult()}`); };
let shown = null;
const see = (at, seed, turn, more = {}) => {
  now = at; state = {seed, turn, paused:false, ...more}; specPaused = state.paused;
  syncLiveClock(state, seed !== shown); shown = seed;
};
const reload = () => { liveClock = {seed: undefined, ms: 0, runningSince: null, whole: false}; shown = null; };
see(1000, 1, 1); see(6000, 1, 90); see(10862, 1, 187, {done:true});
check(liveClockResult() === "9.86s", "a game watched whole has its time");
now = 14000; check(liveClockResult() === "9.86s", "which does not grow while the result is up");
reload(); see(15000, 1, 187, {done:true});
check(liveClockResult() === "9.86s", "and is still there after a reload");
see(20000, 2, 1); see(25000, 2, 50, {paused:true}); see(95000, 2, 50); see(100000, 2, 99, {done:true});
check(liveClockResult() === "10.00s", "a pause is left out of it");
see(200000, 3, 1); see(272340, 3, 250, {done:true});
check(liveClockResult() === "1:12.34", "a minute reads as the plate has it");
banked = null; reload(); see(300000, 4, 40); see(305000, 4, 99, {done:true});
check(liveClockResult() === null, "a game joined at turn 40 has none");
reload(); see(306000, 4, 99, {done:true});
check(liveClockResult() === null, "nor after a reload");
banked = null; reload(); see(400000, 5, 1, {done:true});
check(liveClockResult() === null, "nor a clock that never ran");
console.log("result time checks passed");
"""
        done = subprocess.run([NODE, "-e", script], capture_output=True, text=True, timeout=60)
        self.assertEqual(done.returncode, 0, done.stderr.strip())
        self.assertIn("result time checks passed", done.stdout)

    def test_five_seconds_between_games_by_default(self):
        # Operator 2026-12-20: "lets default back to 5s pause". Three seconds
        # stays the default between Tactics battles alone.
        self.assertIn("  const ms = tactics ? 3_000 : 5_000;\n", self.app)
        self.assertEqual(self.page.count('<option value="5000" selected>5s</option>'), 2)
        self.assertNotIn('<option value="3000" selected>', self.page)


class TheDedicatedDisplayShowsTheHud(unittest.TestCase):
    """The window the keeper opens beside a live game exists to show the player
    HUD. Its Chrome profile keeps this page's localStorage across launches, so
    one stray click that hid the players overlay hid it for every game after —
    on 2026-09-10 the display beside a live Emperor game showed a bare map."""

    def test_victory_tracker_keeps_its_scroll_box_and_ranks_by_estimate(self):
        # Operator, 2026-11-09: "trying to scroll doesn't really seem to work",
        # and the paths should stand "closest to victory based on our
        # estimation".
        source = (REPO / "web" / "assets" / "app.js").read_text(encoding="utf-8")
        self.assertIn("  if (!trackerIsDrawn) drawVictoryTracker();\n", source)
        draw = source[source.index("function drawVictoryTracker() {"):]
        draw = draw[:draw.index("\n}\n")]
        self.assertIn("patchHudMarkup(victoryHud, overview);", draw)
        self.assertNotIn("victoryHud.innerHTML", draw)
        # A keyed path keeps its element when the order changes, and what the
        # later passes write on a row survives the repaint.
        overview = source[source.index("function playerHudOverview()"):]
        overview = overview[:overview.index("\n}\n")]
        self.assertIn('class="victory-track" data-key="${track.id}"', overview)
        self.assertIn('data-key="${player.id}" data-victory-focus=', overview)
        self.assertIn('new Set(["hidden", "style", "data-fit-clipped", "data-away"])', source)
        # The planner's clock orders the paths everywhere but the dedicated
        # display, which keeps its own meter ranking.
        self.assertIn("rankVictoryTracksBySoonest(enabledVictoryTracks, contenders);", overview)
        road = source[source.index("function victoryRoadTurns("):]
        road = road[:road.index("\n}\n")]
        self.assertIn("player.victory_eta?.find(", road)
        self.assertIn('road === "score"', road)
        page = (REPO / "web" / "index.html").read_text(encoding="utf-8")
        self.assertIn("#victoryhud .hud-rail { overflow-x: hidden; overflow-y: auto; overflow-anchor: none; }", page)

    def test_dedicated_mode_shows_the_player_hud_and_victory_tracker(self):
        source = (REPO / "web" / "assets" / "app.js").read_text(encoding="utf-8")
        gate = source.index('get("display") === "dedicated"')
        # After the saved overlays are read, so the forced values win.
        self.assertGreater(gate, source.index("OVERLAY_STORAGE_KEY) ||"))
        block = source[gate:gate + 400]
        self.assertIn("OVERLAY_VISIBILITY.players = true", block)
        self.assertIn("OVERLAY_VISIBILITY.victory = true", block)
        for name in ("minimap", "controls", "lenses"):
            self.assertIn(f"OVERLAY_VISIBILITY.{name} = false", block)

    def test_the_tracker_is_the_right_hand_panel_to_the_bottom(self):
        # Operator, 2026-10-30: the standings span the top; the tracker stands
        # under them on the right, all the way to the bottom, at every width.
        source = (REPO / "web" / "assets" / "app.js").read_text(encoding="utf-8")
        gate = source.index('get("display") === "dedicated"')
        self.assertIn('document.body.classList.add("display-dedicated")',
                      source[gate:source.index("\n}\n", gate)])
        html = INDEX.read_text(encoding="utf-8")
        start = html.index("body.display-dedicated #maparea #victoryhud {")
        rule = html[start:html.index("}", start)]
        self.assertIn("right: var(--panel-edge)", rule)
        self.assertIn("bottom: var(--panel-edge)", rule)
        self.assertIn("left: auto", rule)
        # Two ids and a class plus `body`: outranks the compact band's
        # `#maparea.player-hud-compact #victoryhud` and its ribbon columns.
        self.assertIn("body.display-dedicated #maparea #victoryhud .victory-ribbon {", html)

    def test_a_saved_tracker_position_cannot_move_the_panel(self):
        source = (REPO / "web" / "assets" / "app.js").read_text(encoding="utf-8")
        loaded = source.index("localStorage.getItem(HUD_LAYOUT_STORAGE_KEY)")
        start = source.index("if (DEDICATED_DISPLAY && HUD_LAYOUT.victory) {")
        block = source[start:source.index("\n}\n", start)]
        self.assertGreater(start, loaded)
        self.assertLess(start, source.index("HUD_LAYOUT[name] = serializeHudWidget"))
        self.assertIn("delete HUD_LAYOUT.victory;", block)
        # Only a rail's width survives the reload, through the stylesheet.
        self.assertIn('"--dedicated-victory-width"', block)
        self.assertIn("window.innerWidth * .45", block)
        html = INDEX.read_text(encoding="utf-8")
        self.assertIn("width: var(--dedicated-victory-width, max(var(--victory-hud-width), 224px));", html)

    def test_the_paths_nearest_a_win_stand_first_with_two_leaders(self):
        # Operator, 2026-10-30: "rank the victory tracker victory types in
        # order of closest to victory ... top 2 only".
        source = (REPO / "web" / "assets" / "app.js").read_text(encoding="utf-8")
        self.assertIn("const DEDICATED_VICTORY_LEADERS = 2;", source)
        overview = source[source.index("function playerHudOverview()"):]
        overview = overview[:overview.index("\n}\n")]
        ranking = overview[overview.index("if (DEDICATED_DISPLAY) {"):]
        ranking = ranking[:ranking.index("\n  }\n")]
        self.assertIn("+victoryMetric(player, track.id).progress", ranking)
        self.assertIn("enabledVictoryTracks.sort((a, b) => leading.get(b.id) - leading.get(a.id));", ranking)
        # The ranking happens before the tracks are drawn from that list.
        self.assertLess(overview.index("enabledVictoryTracks.sort("),
                        overview.index("const victoryTracks = enabledVictoryTracks.map("))
        sync = source[source.index("function syncVictoryLeaderCapacity("):]
        sync = sync[:sync.index("\n}\n")]
        self.assertIn("fitVictoryTracker(victoryHud, tracks, DEDICATED_DISPLAY ? DEDICATED_VICTORY_LEADERS : null)", sync)
        # No third row for the viewed civilization on the dedicated display.
        self.assertIn('(DEDICATED_DISPLAY || entry.dataset.victoryFocus !== "true")', sync)

    def test_the_keeper_opens_the_page_in_dedicated_mode(self):
        keeper = (Path(__file__).resolve().parent / "ops" / "civvis-display-keeper.mjs").read_text(encoding="utf-8")
        self.assertIn("?display=dedicated", keeper)

    def test_the_tree_only_opens_on_request(self):
        html = INDEX.read_text(encoding="utf-8")
        self.assertRegex(html, r'<div id="tree">', "the tech/civics tree is a modal")
        self.assertNotRegex(html, r'<div id="tree"[^>]*class="[^"]*\bopen\b')


ACTIVE_AREA_SCENARIOS = r"""
const key = pos => pos[0] + "," + pos[1];
const militaryUnit = unit => !["builder", "trader", "settler"].includes(unit.type);
const whexDist = (a, b) => Math.max(Math.abs(a[0] - b[0]), Math.abs(a[1] - b[1]));
const statePlayerAnchor = (st, pid) =>
  st.cities.find(city => city.owner === pid && city.is_capital) || null;
__BLOCK__
const tiles = [];
for (let y = 0; y < 40; y++) for (let x = 0; x < 60; x++) tiles.push({pos:[x, y]});
const players = [{id:0}, {id:1, at_war_with_me:true}, {id:2, at_war_with_me:false}];
const capital = {owner:0, is_capital:true, pos:[10, 10], hp:200, wall_hp:0, wall_max:0};
const outpost = {owner:0, pos:[50, 5], hp:60, wall_hp:0, wall_max:0};
const world = (seed, turn, units, cities = []) =>
  ({seed, turn, units, cities:[capital, ...(seed === 1 ? [outpost] : []), ...cities], players, map:{tiles}});
const unit = (owner, pos, extra = {}) => ({owner, pos, type:"musketman", hp:100, ...extra});
const near = (pos, x, y, r = 0) => !!pos && whexDist(pos, [x, y]) <= r;
const check = (ok, why) => { if (!ok) throw new Error(why); };
let t = 0;
const at = (st, wait = 5000) => activeAreaCenter(st, 0, (t += wait));

check(near(at(world(1, 10, [unit(0, [11, 10])])), 10, 10), "no activity yet: frame the capital");

const army = [unit(0, [30, 20]), unit(0, [31, 20]), unit(0, [30, 21])];
const addis = {owner:1, pos:[32, 20], hp:200, wall_hp:100, wall_max:400};
const guard = unit(1, [33, 20]);
check(near(at(world(1, 10, [...army, guard], [addis])), 32, 20),
      "a siege of an enemy city outweighs a quiet capital, centred on the city");
check(activeAreaSubjects(world(1, 10, [...army, guard], [addis]), 0, (t += 5000)).length === (2 * ACTIVE_AREA.frame + 1) ** 2,
      "the frame is the hot tile's neighbourhood, not the empire");

check(near(at(world(1, 10, [...army, unit(0, [31, 21], {hp:40}), guard], [addis])), 32, 20),
      "more fighting in the same place keeps the frame");
check(near(at(world(1, 10, [...army, guard, unit(0, [5, 35], {type:"builder"})], [addis])), 32, 20),
      "a builder elsewhere does not steal the frame from a siege");
const rivalsTown = {owner:2, pos:[13, 10], hp:0, wall_hp:0, wall_max:200};
check(near(at(world(1, 10, [...army, guard, unit(0, [11, 10]), unit(2, [12, 10])], [addis, rivalsTown])), 32, 20),
      "a city at peace with us is not our front");

const raid = [unit(1, [50, 6]), unit(1, [51, 6]), unit(1, [49, 5])];
const defenders = [unit(0, [50, 4], {hp:20}), unit(0, [51, 5], {hp:30}), unit(0, [49, 4], {hp:10})];
const twoFronts = world(1, 10, [...army, guard, ...raid, ...defenders], [addis]);
check(near(at(twoFronts), 50, 5, 1), "a clearly hotter front takes the frame");
const breached = {...addis, wall_hp:0, hp:50};
const raidOver = world(1, 10, [...army, guard, ...defenders], [breached]);
check(near(at(raidOver, 1000), 50, 5, 1), "the next hotter front waits out the hold");
check(near(at(world(1, 10, [...army, guard, ...defenders], [breached]), 4000), 32, 20),
      "and takes the frame once the hold has passed");

const sieged = [...army, guard, ...defenders];
const west = [[10, 30], [11, 30], [10, 31], [11, 31]].map(pos => unit(0, pos, {hp:30}));
const westRaider = unit(1, [12, 32]);
check(near(at(world(1, 10, [...sieged, ...west, westRaider], [breached])), 32, 20),
      "a front only slightly hotter does not take the frame");
const westWorse = [...west, unit(0, [10, 32], {hp:0}), unit(0, [11, 32], {hp:0})];
check(near(at(world(1, 10, [...sieged, ...westWorse, westRaider], [breached])), 11, 31, 1),
      "a front clearly hotter does");
check(near(activeAreaTrack.center, 10, 32), "centred on the west front's hottest tile");
const beside = [[13, 32], [14, 32], [15, 32], [16, 32]].map(pos => unit(0, pos, {hp:0}));
check(near(at(world(1, 10, [...sieged, ...westWorse, westRaider, unit(1, [15, 33]), ...beside], [breached])), 10, 32),
      "a hotter tile three tiles over is still the same view");

check(near(at(world(2, 3, [unit(0, [11, 10])])), 10, 10), "a new world starts over at its capital");
let marching = [unit(0, [11, 10])];
at(world(2, 3, marching));
for (let step = 0; step < 4; step++) {
  marching = [unit(0, [11, 10]), ...[0, 1, 2, 3].map(i => unit(0, [40 + i, 30 + step]))];
  at(world(2, 4 + step, marching));
}
check(near(activeAreaTrack.center, 41, 32, 3), "where our units keep arriving is where we are acting");
check(near(at(world(2, 30, marching)), 41, 32, 3),
      "a quiet stretch keeps the last front rather than snapping home");
check(activeAreaTrack.memory.size <= 1, "arrivals older than the memory are forgotten");
const founded = {owner:0, pos:[5, 5], hp:200, wall_hp:0, wall_max:0};
check(near(at(world(2, 30, marching, [founded])), 5, 5), "a city that becomes ours is where we are acting");
check(near(at(world(2, 5, [unit(0, [11, 10])])), 10, 10), "a reload to an earlier turn starts over");
// The war-only camera uses current contact rather than domestic activity
// or the location of a wounded unit with no visible rival nearby.
const lone = [unit(0, [10, 10], {hp:10})];
check(!warCameraSubjects(world(9, 10, lone), 0, 0).length,
      "declaring a distant war does not grab the camera");
check(warCameraSubjects(world(9, 11, [...lone, ...army, guard], [addis]), 0, 100).length &&
      near(warCameraTrack.center, 32, 20), "war centres on the active siege, not a wounded unit elsewhere");
check(warCameraSubjects(world(9, 12, [...sieged, ...westWorse, westRaider], [breached]), 0, 200).length &&
      near(warCameraTrack.center, 32, 20), "two active fronts do not bounce during the hold");
check(warCameraSubjects(world(9, 13, [...westWorse, westRaider], []), 0, 300).length &&
      near(warCameraTrack.center, 10, 32), "when the previous front is gone, frame the remaining battle");
const peace = {...world(9, 14, [...westWorse, westRaider]), players:[{id:0}, {id:1}]};
check(!warCameraSubjects(peace, 0, 400).length && warCameraTrack === null,
      "peace releases the war camera even while the units are still beside each other");
const barbarians = {...world(9, 15, [...westWorse, westRaider]),
                    players:[{id:0}, {id:1, is_barbarian:true, at_war_with_me:true}]};
check(!warCameraSubjects(barbarians, 0, 500).length,
      "standing hostility with barbarians does not become a war shot");
console.log("active area checks passed");
"""


@unittest.skipUnless(NODE, "no node on this host; CI runners have one")
class TheDedicatedDisplayFollowsTheActiveArea(unittest.TestCase):
    """The page beside a live game is filmed with the Civ VI window, and the
    operator asked for both to stay close on where our civilization is acting
    (2026-10-04). Framing the whole empire showed the whole map."""

    def test_only_the_dedicated_display_frames_the_active_area(self):
        source = (ASSETS / "app_camera.js").read_text(encoding="utf-8")
        body = source[source.index("function watchedEmpireSubjects(player)"):]
        body = body[:body.index("\n}\n")]
        self.assertIn("if (DEDICATED_DISPLAY) {", body)
        self.assertIn("activeAreaSubjects(state, player)", body)
        self.assertLess(body.index("warCameraSubjects(state, player)"),
                        body.index("if (DEDICATED_DISPLAY) {"))

    def test_the_frame_follows_the_hottest_front(self):
        source = (ASSETS / "app_camera.js").read_text(encoding="utf-8")
        start = source.index("const ACTIVE_AREA = {")
        block = source[start:source.index("function watchedEmpireSubjects(player)")]
        done = subprocess.run(
            [NODE, "-e", ACTIVE_AREA_SCENARIOS.replace("__BLOCK__", block)],
            capture_output=True, text=True, timeout=60,
        )
        self.assertEqual(done.returncode, 0, done.stderr.strip())
        self.assertIn("active area checks passed", done.stdout)


@unittest.skipUnless(NODE, "no node on this host; CI runners have one")
class PangaeaOverviewFraming(unittest.TestCase):
    def test_overview_centres_on_connected_land_without_replacing_a_seat_view(self):
        # The camera, without the zoom that stands below it in the file.
        source = (ASSETS / "app_camera.js").read_text(encoding="utf-8").split("// ------------------------------------------------ what a zoom")[0]
        block = source[source.index("function unwrapPointAxis("):]
        stubs = r"""
const S = 25, SQ3 = Math.sqrt(3), MAPW = 1100, MAPH = 780;
const DIRS = [[1,0],[1,-1],[0,-1],[-1,0],[-1,1],[0,1]];
const REDUCED_MOTION_QUERY = {matches:false};
let COSR = 1, SINR = 0, state, globe = false, geometry = false, planetFallback = 0;
let cam = {x:0, y:0, scale:1}, cameraFlight = null, cameraZoom = null;
let watchedEmpireSubjectsCache = {};
let planetFacingOwed = false;
const key = pos => pos.join(",");
const xy = ([c, r]) => [c - Math.floor(r / 2), r];
const WW = () => state.map.width * S * SQ3;
const WH = () => state.map.height * S * 1.5;
const isWater = t => ["ocean", "coast", "lake"].includes(t.terrain);
const mapWrapsX = () => state.map.wrap_x;
const mapWrapsY = () => false;
const planetMap = () => globe;
const planetReady = () => geometry;
const planetCameraTargetFor = ([q, r]) => [S * SQ3 * (q + r / 2), S * 1.5 * r];
const planetScaleClamp = n => n;
const planetWholeScale = () => .05;
const mapProjectionY = () => .8;
const observedFrameRect = () => ({left:100, right:960, top:140, bottom:730});
const mapFocusPoint = () => ({x:515, y:431});
const clampCameraY = () => -999;  // ordinary scenes clamp, land and active battles must not
const clearCameraInertia = () => {};
const skyReturnHome = () => {};
const fitPlanetView = () => { planetFallback++; };
const observedPlayerAnchors = () => [state.anchor];
const watchedEmpireSubjects = () => [state.anchor, {pos:xy([2, 4])}];
const wrapX = (x, about) => mapWrapsX() ? x + Math.round((about - x) / WW()) * WW() : x;
const wrapY = y => y;
const worldCanonPos = ([q, r]) => xy([((q + Math.floor(r / 2)) % state.map.width + state.map.width)
                                     % state.map.width, r]);
const PLANET = {cells:new Map()};
"""
        scenarios = r"""
const check = (ok, why) => { if (!ok) throw Error(why); };
const close = (a, b) => Math.abs(a - b) < 1e-7;
function world(land, extras) {
  const width = 24, height = 18, tiles = [];
  for (let r = 0; r < height; r++) for (let c = 0; c < width; c++) {
    tiles.push({pos:xy([c,r]), terrain:land(c,r) ? "plains" :
      (c === 23 && r === 17 ? "unknown" : "ocean")});
  }
  return {spectate:true, view_player:null, anchor:{pos:xy([17, 13])},
          map:{width, height, script:"pangaea", wrap_x:true, tiles}, ...extras};
}
function groundAtFocus() {
  const d = mapFocusPoint();
  const vx = (d.x - MAPW / 2) / cam.scale, vy = (d.y - MAPH / 2) / cam.scale / mapProjectionY();
  return {x:cam.x + COSR * vx + SINR * vy, y:cam.y - SINR * vx + COSR * vy};
}
const hole = (c,r) => c >= 1 && c <= 7 && r >= 2 && r <= 8 &&
                          (c === 1 || c === 7 || r === 2 || r === 8);
state = world((c,r) => hole(c,r) || ((c === 17 || c === 18) && r === 13));
check(mainLandmassTiles().length === 24, "lake and distant islands cannot own the overview");
setObservedPlayersView();
let at = groundAtFocus();
check(unwrapObservedPoints(mainLandmassTiles()).some(p => close(p.x, at.x) && close(p.y, at.y)),
      "the centre of the uncovered screen is a mainland tile even with a sea at the centroid");
check(cam.y !== -999, "a Pangaea in a corner is not clamped back over the ocean");
const landScale = cam.scale;
COSR = 0; SINR = 1;
setObservedPlayersView();
at = groundAtFocus();
check(unwrapObservedPoints(mainLandmassTiles()).some(p => close(p.x, at.x) && close(p.y, at.y)),
      "facing the map sideways still places land at the screen focus");
COSR = 1; SINR = 0;
state.view_player = 0;
setObservedPlayersView();
check(cam.y === -999, "the fogged seat keeps its standard framing");
watchedEmpireSubjectsCache = {focus:state.anchor.pos};
setObservedPlayersView();
at = groundAtFocus();
const [fx, fy] = planetCameraTargetFor(state.anchor.pos);
check(close(fx, at.x) && close(fy, at.y), "the actual battle tile is at the focus, not the middle of its surroundings");
watchedEmpireSubjectsCache = {};
state.view_player = null;
state.map.script = "continents";
setObservedPlayersView();
check(cam.y === -999, "other scripts keep their old overview");
state = world((c,r) => (c < 2 || c > 21) && r >= 3 && r <= 6 ||
                       c >= 8 && c <= 10 && r === 16);
check(mainLandmassTiles().length === 16, "the two sides of the world seam are one landmass");
setObservedPlayersView();
check(cam.scale >= landScale, "the seam does not force zooming out across the whole ocean");
at = groundAtFocus();
check(unwrapObservedPoints(mainLandmassTiles()).some(p => close(p.x, at.x) && close(p.y, at.y)),
      "the seam-crossing land is still at screen centre");
globe = true;
setObservedPlayersView();
check(planetFallback === 1, "a globe waits for its geometry");
geometry = true;
const mainland = state.map.tiles.filter(t => !isWater(t) && t.terrain !== "unknown" && t.pos[1] !== 16);
for (const tile of mainland) PLANET.cells.set(key(tile.pos), {nbrs:mainland.map(t => key(t.pos))});
check(mainLandmassTiles().length === 16, "the rounded world reads its own neighbors, not the flat hex grid");
setObservedPlayersView();
check(planetFallback === 1 && cam.scale > 0, "a ready Pangaea globe frames land, not its arbitrary initial face");
"""
        done = subprocess.run([NODE, "-e", stubs + block + scenarios], capture_output=True,
                              text=True, timeout=20)
        self.assertEqual(done.returncode, 0, done.stderr.strip())


@unittest.skipUnless(NODE, "no node on this host; CI runners have one")
class AWatchedGlobeOpensOnItsCivilizations(unittest.TestCase):
    """Operator, 2026-12-22: "lets try to always roughly start the spinning
    planet view on www.civvis.ai viewing a landmass with civs [...] sometimes
    it starts viewing ocean and misses most of the game", and then "starting
    viewing the right side of the major landmass might work well as the planet
    spins".

    A globe in the stage is half a world, and the whole-world shot used to face
    the middle of the sheet whatever lay under it. These run the real framing
    and the real camera arithmetic on a small globe of two continents with the
    middle of the sheet in open ocean."""

    def test_the_whole_world_shot_faces_the_land_most_civilizations_live_on(self):
        camera = (ASSETS / "app_camera.js").read_text(encoding="utf-8")
        start = camera.index("function fitPlanetView()")
        framing = camera[start:camera.index("function setFullWorldView()", start)]
        app = (ASSETS / "app.js").read_text(encoding="utf-8")

        def between(first: str, after: str) -> str:
            begin = app.index(first)
            return app[begin:app.index(after, begin)]

        arithmetic = (
            between("function planetCameraBase()", "// A ground plane can be foreshortened")
            + between("function planetTiltBasis(", "function planetCamera()")
            + between("const dot3 = ", "// The globe's radius on screen")
            + between("function planetSpin(", "// The axis and angle that move the surface")
            + between("function statePlayerAnchor(", "function observedPlayerAnchors()")
        )
        stubs = r"""
const S = 25, SQ3 = Math.sqrt(3), COLUMNS = 72, ROWS = 19;
let state = null, PLANET = null, geometry = true, chart = false;
let WORLD_SPIN = false, turns = true;
let cam = {x:0, y:0, scale:1, rot:0, tilt:0}, cameraFlight = null, cameraZoom = null;
const key = pos => pos.join(",");
const WW = () => S * SQ3 * state.map.width;
const isWater = tile => ["ocean", "coast", "lake"].includes(tile.terrain);
const planetMap = () => true;
const planetReady = () => geometry;
const planetMainUsesChart = () => chart;
const clampCameraTilt = tilt => tilt;
const spinAvailable = () => turns;
const planetWholeScale = () => 1;
const clearCameraInertia = () => {};
const skyReturnHome = () => {};
"""
        scenarios = r"""
const check = (ok, why) => { if (!ok) throw Error(why); };
const RAD = Math.PI / 180;
// A globe ruled every five degrees of longitude and ten of latitude. Column 36
// is longitude zero: the middle of the sheet, where every world used to open.
const column = longitude => Math.round((longitude + 180) / 5) % COLUMNS;
const row = latitude => Math.round((90 - latitude) / 10);
const at = (longitude, latitude = 0) => [column(longitude), row(latitude)];
function globe() {
  const cells = new Map();
  for (let c = 0; c < COLUMNS; c++) for (let r = 0; r < ROWS; r++) {
    const longitude = (5 * c - 180) * RAD, latitude = (90 - 10 * r) * RAD;
    const nbrs = [[(c + 1) % COLUMNS, r], [(c + COLUMNS - 1) % COLUMNS, r]];
    if (r > 0) nbrs.push([c, r - 1]);
    if (r < ROWS - 1) nbrs.push([c, r + 1]);
    cells.set(key([c, r]), {pos:[c, r], nbrs:nbrs.map(key),
      center:[Math.cos(latitude) * Math.cos(longitude), Math.cos(latitude) * Math.sin(longitude),
              Math.sin(latitude)]});
  }
  return {cells};
}
// `lands` are [west, east, south, north] in degrees; a civilization is the
// places its cities stand, or with none, where its settler is.
function world(lands, civs, extras = {}) {
  const tiles = [];
  for (let c = 0; c < COLUMNS; c++) for (let r = 0; r < ROWS; r++) {
    const longitude = 5 * c - 180, latitude = 90 - 10 * r;
    const dry = lands.some(([west, east, south, north]) =>
      longitude >= west && longitude <= east && latitude >= south && latitude <= north);
    tiles.push({pos:[c, r], terrain:dry ? "plains" : "ocean"});
  }
  const cities = [], units = [];
  civs.forEach((civ, id) => {
    for (const place of civ.cities || []) cities.push({owner:id, pos:at(...place), is_capital:!cities.some(c => c.owner === id)});
    if (civ.settler) units.push({owner:id, pos:at(...civ.settler)});
  });
  return {spectate:true, view_player:null, map:{width:COLUMNS, height:ROWS, tiles}, cities, units,
          players:civs.map((civ, id) => ({id, alive:civ.alive !== false, is_minor:!!civ.minor})), ...extras};
}
const facing = () => cam.x / WW() * 360 - 180;
const near = (degrees, wanted, slack = 2.01) =>
  Math.abs(((degrees - wanted + 540) % 360) - 180) <= slack;
function open(next) { state = next; cam.x = -1; fitPlanetView(); return facing(); }
PLANET = globe();

// Two continents and an ocean under the middle of the sheet. Three peoples
// live on the eastern one and one on the western.
const EAST = [70, 130, -30, 30], WEST = [-100, -40, -30, 30];
const start = () => world([EAST, WEST], [
  {settler:[80, 0]}, {settler:[100, 10]}, {settler:[120, -10]}, {settler:[-70, 0]},
]);
check(near(open(start()), 100), "a world held still does not face the land most of its civilizations live on: " + facing());
check(cam.y === S * 1.5 * (ROWS - 1) / 2, "the camera left the equator");

// A world about to turn opens east of that, by as far east as they reach: the
// easternmost of them is in the middle of the picture.
WORLD_SPIN = true;
check(near(open(start()), 120), "a turning world does not open on the east side of that land: " + facing());
const wide = world([[20, 170, -40, 40], WEST], [
  {settler:[50, 0]}, {settler:[100, 0]}, {settler:[150, 0]}, {settler:[-70, 0]},
]);
check(near(open(wide), 145), "a wider land is not met further east, or is met past forty-five degrees: " + facing());
// Never so far that the bearing itself has left the middle of the picture.
const ring = world([[-180, 175, -20, 20]], [
  {settler:[95, 0]}, {settler:[100, 0]}, {settler:[105, 0]}, {settler:[-175, 0]},
]);
check(near(open(ring), 145, 4.01), "the lead is not held to forty-five degrees: " + facing());
// Ground already behind the world is not what the opening is waiting for.
const behind = world([[-180, 175, -20, 20]], [
  {settler:[95, 0]}, {settler:[100, 0]}, {settler:[105, 0]}, {settler:[-140, 0]},
]);
check(near(open(behind), 115), "ground behind the world pulled the opening east: " + facing());
// One city is still arriving rather than already leaving.
check(near(open(world([EAST], [{cities:[[100, 0]]}])), 115), "a single city is centred and so already leaving: " + facing());
// Ground beside a pole hardly moves, and asks for no more lead than that.
check(near(open(world([[70, 130, -30, 80]], [{settler:[100, 0]}, {settler:[160, 80]}])), 115, 4.01),
      "ground at the pole dragged the opening east: " + facing());
// The control turned off, a reader who asked for less motion, a watched seat:
// nothing is going to carry the ground anywhere, so it is simply faced.
turns = false;
check(near(open(start()), 100), "a world that cannot turn opens off its own bearing: " + facing());
turns = true; WORLD_SPIN = false;

// The same number of peoples on each: the larger land has it.
const even = world([[70, 130, -30, 30], [-100, -80, -10, 10]], [{settler:[-90, 0]}, {settler:[100, 0]}]);
check(near(open(even), 100), "an even count is not settled by the size of the land: " + facing());
// More peoples outweigh more cities: two capitals against one empire of three.
const crowded = world([EAST, WEST], [
  {cities:[[-90, 0], [-70, 0], [-50, 0]]}, {cities:[[95, 0]]}, {cities:[[105, 0]]},
]);
check(near(open(crowded), 100), "the land with more cities beat the land with more civilizations: " + facing());
// Land is what is looked for: two peoples afloat do not outweigh one ashore.
const afloat = world([EAST], [{settler:[-60, 0]}, {settler:[-60, 0]}, {settler:[100, 0]}]);
check(near(open(afloat), 100), "peoples at sea were counted as a landmass: " + facing());
// A founded civilization is its cities, wherever its units have wandered, and
// the fallen and the city-states are nobody's reason to look anywhere.
const settled = world([EAST, WEST], [
  {cities:[[-100, 0], [-60, 0], [-50, 0], [-40, 0]], settler:[100, 0]},
  {cities:[[-45, 0]]}, {settler:[80, 0]},
  {settler:[100, 0], alive:false}, {cities:[[110, 0], [120, 10]], minor:true},
]);
settled.units.push({owner:0, pos:at(120, 0)});
check(near(open(settled), -52, 4.01), "an empire is not all of its cities, or the land they stand on lost to a wandering unit, the fallen or a city-state: " + facing());
// Watching through one seat's eyes, the world is framed on that seat's land.
check(near(open({...start(), view_player:3}), -70), "one seat's world does not face that seat: " + facing());
// What a seat has not seen is not land, and joins no two lands into one.
const charted = world([EAST, [135, 170, -30, 30]], [{settler:[80, 0]}, {settler:[80, 0]}, {settler:[80, 0]},
                                                    {cities:[[90, 0], [110, 0], [160, 0]]}], {view_player:3});
for (const tile of charted.map.tiles)
  if (tile.pos[0] >= column(135) && tile.pos[0] <= column(145)) tile.terrain = "unknown";
check(near(open(charted), 100), "ground nobody has seen joined two lands: " + facing());
// A people still at sea have no land to be counted on and are faced as they are.
check(near(open(world([WEST], [{settler:[40, 0]}])), 40), "a people at sea are not faced: " + facing());

// The camera's own pitch looks further up the same meridian, and a rolled
// camera is still asked which bearing shows the most of them.
cam.tilt = .5;
check(near(open(start()), 100), "the pitch moved the bearing: " + facing());
cam.rot = Math.PI / 3;
const rolled = open(start());
const shown = longitude => {
  const out = planetTiltBasis(planetViewBasis({...planetCameraBase(), longitude:longitude * RAD})).out;
  return [80, 100, 120].reduce((sum, where, index) =>
    sum + dot3(out, PLANET.cells.get(key(at(where, [0, 10, -10][index]))).center), 0);
};
check(shown(rolled) > 2.4, "a rolled camera does not face them squarely: " + shown(rolled));
for (const aside of [-30, -20, -10, 10, 20, 30])
  check(shown(rolled) > shown(rolled + aside), `a pitched and rolled camera sees more of them ${aside} degrees round`);
// A camera looking straight down the pole has nothing carried across it.
cam.rot = 0; cam.tilt = Math.PI / 2; WORLD_SPIN = true;
check(near(open(start()), 0, .01), "a camera over the pole chose a bearing: " + cam.x);
cam.tilt = 0; WORLD_SPIN = false;
// A chart is flat on the stage whatever the pitch, and is centred the same way.
chart = true; cam.tilt = .5;
check(near(open(start()), 100), "the chart is not centred on them: " + facing());
chart = false; cam.tilt = 0;

// Nobody to face leaves the old opening, and so does a globe whose cells have
// not arrived, which owes the frame until they have.
check(near(open(world([EAST], [{alive:false, settler:[100, 0]}])), 0, .01), "an empty world left the middle of the sheet");
check(!planetFacingOwed, "a globe with its cells owes a frame");
geometry = false;
check(near(open(start()), 0, .01) && planetFacingOwed, "a globe without its cells does not wait for them");
geometry = true;
check(near(open(start()), 100) && !planetFacingOwed, "the frame owed was not paid when the cells arrived");
"""
        done = subprocess.run([NODE, "-e", stubs + arithmetic + framing + scenarios],
                              capture_output=True, text=True, timeout=20)
        self.assertEqual(done.returncode, 0, done.stderr.strip())

    def test_the_frame_owed_is_taken_when_the_globe_arrives(self):
        """`fitPlanetView` owes the frame while the cells are missing; the two
        ends of that are in different scripts, so each is held here."""
        app = (ASSETS / "app.js").read_text(encoding="utf-8")
        start = app.index("async function ensurePlanetGeometry()")
        arrival = app[start:app.index("\n}\n", start)]
        self.assertRegex(arrival, r"if \([^{;]*\bplanetFacingOwed\b[^{;]*\)\s*setObservedPlayersView\(false\);")
        camera = (ASSETS / "app_camera.js").read_text(encoding="utf-8")
        start = camera.index("function setObservedPlayersView(smooth = false)")
        self.assertIn("planetFacingOwed = false;", camera[start:camera.index("\n}\n", start)])


@unittest.skipUnless(NODE, "no node on this host; CI runners have one")
class TheWholePlanetOnlyJustFits(unittest.TestCase):
    """Operator, 2026-12-22: "lets zoom in the default view on the planet a tad
    more. the whole planet (+ atmosphere) should be in view but just barely.
    this makes action on the planet a bit more visible".

    The whole-world shot is measured from the middle of the map area, where the
    globe is drawn, to the nearest edge nothing stands on, and is taken again
    when the map area changes under it."""

    def setUp(self):
        self.camera = (ASSETS / "app_camera.js").read_text(encoding="utf-8")
        self.app = (ASSETS / "app.js").read_text(encoding="utf-8")

    def cut(self, source, first, after):
        start = source.index(first)
        return source[start:source.index(after, start)]

    def test_the_atmosphere_reaches_the_nearest_open_edge(self):
        fit = self.cut(self.camera, "const PLANET_ATMOSPHERE_REACH", "// Moving to a simpler display mode")
        stubs = r"""
let MAPW = 956, MAPH = 686, open = null, globe = true, net = false;
let cam = {x:123, y:45, scale:1}, cameraFlight = null, cameraZoom = null;
const WORLD = 5000, WW = () => WORLD;
const planetMap = () => globe, tetraNetIsOpen = () => net;
const planetStageCenter = () => [MAPW / 2, MAPH / 2];
const mapFocusBounds = () => open || {left:0, right:MAPW, top:0, bottom:MAPH};
let floor = 0;
const planetScaleClamp = scale => Math.max(floor, scale);
"""
        scenarios = r"""
const check = (ok, why) => { if (!ok) throw Error(why); };
// How far the outside of the atmosphere is drawn from the middle, in pixels.
const reach = scale => scale * WORLD / (2 * Math.PI) * PLANET_ATMOSPHERE_REACH;
const fits = (wanted, why) => {
  const got = reach(planetWholeScale());
  check(Math.abs(got - wanted) < 1e-6, `${why}: ${got}, not ${wanted}`);
};
fits(343, "a wide map area is not filled from top to bottom");
MAPW = 390; MAPH = 506;
fits(195, "a tall map area is not filled from side to side");
MAPW = 1000; MAPH = 800;
open = {left:0, right:1000, top:60, bottom:800};
fits(340, "a masthead over the map area covers the top of the world");
open = {left:0, right:1000, top:0, bottom:750};
fits(350, "a panel along the bottom covers the world");
open = {left:180, right:1000, top:0, bottom:800};
fits(320, "a deck over the left of the map area covers the world");
open = {left:0, right:830, top:0, bottom:800};
fits(330, "a rail over the right of the map area covers the world");
open = {left:0, right:1000, top:300, bottom:800};
fits(200, "panels that no zoom can clear shrank the world past half its size");
open = {left:0, right:1000, top:500, bottom:800};
fits(200, "panels over the middle of the map area lost the world");
open = null; floor = 9;
check(planetWholeScale() === 9, "the whole-world shot is let past the zoom's own stops");
floor = 0;

// The map area changes under a framed world: the zoom follows, and nothing
// else about the camera does.
cam.scale = planetWholeScale();
MAPW = 700; MAPH = 500;
keepWholePlanetInView();
check(Math.abs(reach(cam.scale) - 250) < 1e-6, "a smaller map area cuts the world off");
MAPW = 1600; MAPH = 1000;
keepWholePlanetInView();
check(Math.abs(reach(cam.scale) - 500) < 1e-6, "a larger map area leaves the world small");
check(cam.x === 123 && cam.y === 45, "a turning world lost its place");
// Whoever has the camera keeps it.
const left = (why, change, back) => {
  cam.scale = planetWholeScale();
  change();
  const before = cam.scale;
  MAPH = 600; keepWholePlanetInView();
  check(cam.scale === before, why);
  back?.(); MAPH = 1000;
};
left("a viewer's own zoom was taken away", () => { cam.scale *= 1.4; });
left("a flight was interrupted", () => { cameraFlight = {}; }, () => { cameraFlight = null; });
left("a zoom under way was interrupted", () => { cameraZoom = {}; }, () => { cameraZoom = null; });
left("a flat map was zoomed", () => { globe = false; }, () => { globe = true; });
left("an unfolded map was zoomed", () => { net = true; }, () => { net = false; });
// Nothing has been framed yet: there is no shot to keep.
planetWholeShot = null; cam.scale = 1;
keepWholePlanetInView();
check(cam.scale === 1, "a camera nobody has placed was moved");
"""
        done = subprocess.run([NODE, "-e", stubs + fit + scenarios],
                              capture_output=True, text=True, timeout=20)
        self.assertEqual(done.returncode, 0, done.stderr.strip())

    def reach(self):
        return float(re.search(r"const PLANET_ATMOSPHERE_REACH = ([\d.]+);", self.camera).group(1))

    def test_the_reach_is_where_the_atmosphere_stops_being_painted(self):
        painted = re.search(r"cx\.arc\(centerX, centerY, radius \* ([\d.]+), 0, Math\.PI \* 2\);\n"
                            r"\s*cx\.moveTo\(centerX \+ rimInner, centerY\);", self.app)
        self.assertEqual(float(painted.group(1)), self.reach())
        palette = (ASSETS / "app_palette.js").read_text(encoding="utf-8")
        shader = self.cut(palette, "const PLANET_GPU_OVERLAY_RIM_FS", "`;")
        self.assertEqual(float(re.search(r"float rClip = uRadius \* ([\d.]+);", shader).group(1)), self.reach())

    def test_every_whole_world_shot_is_that_one(self):
        shot = self.cut(self.camera, "function fitPlanetView()", "\n}\n")
        self.assertIn("cam.scale = planetWholeScale();", shot)
        widest = self.cut(self.camera, "function observedPlanetViewGoal(", "\n}\n")
        self.assertIn("const wholeWorld = planetWholeScale();", widest)

    def test_the_shot_follows_the_map_area(self):
        """Asked once the area has its new size, and only when that changed."""
        sync = self.cut(self.app, "function syncMapViewport()", "\n}\n")
        kept = sync.index("if (changed && state) keepWholePlanetInView();")
        self.assertLess(sync.index("MAPW = viewWidth; MAPH = viewHeight;"), kept)
        self.assertLess(kept, sync.index("return changed;"))

    def test_the_sky_bar_stands_on_the_whole_world_shot(self):
        """The bar about the sky comes down while home fills the frame, and the
        shot a world opens on is not that."""
        up, comes_up = re.search(r"stage \* \(SKY_NAV_UP \? ([\d.]+) : ([\d.]+)\);", self.app).groups()
        self.assertGreater(float(comes_up), 1 / self.reach())
        self.assertGreater(float(up), float(comes_up))


VICTORY_FIT_SCENARIOS = r"""
const clampPanelDimension = (value, low, high) => Math.min(high, Math.max(low, value));
__BLOCK__
const eq = (actual, wanted, note) => {
  if (JSON.stringify(actual) !== JSON.stringify(wanted))
    throw new Error(`${note}: got ${JSON.stringify(actual)}, wanted ${JSON.stringify(wanted)}`);
};
const layout = (width, height, total = 4, count = 6, focusRank = -1, fixedRows = null) =>
  chooseVictoryLayout({width, height, count, total, focusRank, fixedRows});
const brief = l => [l.columns, l.rows, l.type];

eq(brief(layout(191, 649)), [1, 3, 15], "a laptop rail holds all six paths with three leaders");
eq(brief(layout(1010, 92)), [6, 3, 13], "a short band is one row of columns with whole rows");
eq(brief(layout(155, 458)), [1, 2, 14], "a narrow rail gives up the third leader, not the type");
eq(layout(374, 593).columns, 2, "a widened rail divides into columns");
eq(layout(374, 593).rows, 4, "and the columns buy back the leaders");
eq(brief(layout(191, 449, 4, 6, 3)), [1, 1, 13.5], "a watched civilization takes the runner-up's place");
eq(layout(191, 854, 4, 6, -1, 2).rows, 2, "the dedicated display always lists two");

for (const total of [1, 2, 4, 8]) {
  for (const width of [141, 155, 191, 312, 374, 572, 797, 1010]) {
    for (let height = 30; height < 1400; height += 7) {
      const fit = layout(width, height, total);
      if (fit.rows >= DEFAULT_VICTORY_LEADERS && fit.type < VICTORY_TYPE_THIRD_ROW_FLOOR)
        throw new Error(`a third leader cost too much type at ${width}x${height}: ${fit.type}`);
      if (fit.type < VICTORY_TYPE_FLOOR)
        throw new Error(`below the type floor at ${width}x${height}: ${fit.type}`);
      if (victoryBandHeight(fit.rows, fit.type) > fit.room + 1e-6 && fit.type !== VICTORY_TYPE_FLOOR)
        throw new Error(`a row was cut at ${width}x${height}: ${brief(fit)}`);
    }
  }
}

// Play On: the Domination box lists four, and its further rows are paid for.
const playing = (width, height, total = 6, focusRank = -1, fixedRows = null, leadFocus = -1) =>
  chooseVictoryLayout({width, height, count:6, total, focusRank, fixedRows, leadFocus, playOn:true});
const snug = playing(191, 474);
eq([...brief(snug), snug.leaders, snug.whole], [1, 2, 12.5, 4, true], "four fit a laptop rail");
eq([playing(191, 458).leaders, playing(191, 458).whole], [4, false], "a shorter rail scrolls and still lists four");
eq(playing(191, 900, 3).leaders, 3, "three civilizations are three rows");
eq(playing(191, 854, 6, -1, 2).leaders, 0, "the dedicated display still lists two");
eq(layout(191, 649).leaders, 0, "and no path is longer than another before the result");
eq([playing(191, 496, 6, 0, null, 4).rows, playing(191, 496, 6, 0, null, 4).extraRows], [2, 3],
   "a civilization fifth in Domination and first elsewhere takes no row from the other paths");
for (const [focusRank, leadFocus] of [[-1, -1], [2, 2], [5, 5], [0, 5], [5, 0]]) {
  for (const width of [155, 191, 312, 572, 1010]) {
    for (let height = 30; height < 1400; height += 7) {
      const fit = playing(width, height, 6, focusRank, null, leadFocus), strip = fit.columns === 6;
      if (!strip && fit.leaders !== 4) throw new Error(`${fit.leaders} listed at ${width}x${height}`);
      if (!fit.whole) continue;
      const band = (rows, focus) => victoryBandHeight(rows + (focus >= rows ? 1 : 0), fit.type);
      const first = band(Math.max(fit.rows, fit.leaders), leadFocus) + PLAY_ON_EXTRA_HEIGHT;
      const further = strip ? 0 : Math.ceil(5 / fit.columns);
      const taken = first + further * (band(fit.rows, focusRank) + VICTORY_RIBBON_GAP);
      if (taken > height + 1e-6) throw new Error(`${taken}px of bands in ${width}x${height}: ${brief(fit)}`);
    }
  }
}
console.log("victory fit checks passed");
"""


@unittest.skipUnless(NODE, "no node on this host; CI runners have one")
class TheVictoryTrackerFitsItsRoom(unittest.TestCase):
    """The arrangement, the leaders shown and the one type size are one decision
    (operator, 2026-11-09: the tracker was "hard to read"). The numbers here are
    real boxes measured in Chrome at common window sizes."""

    def test_the_fit(self):
        source = (ASSETS / "app.js").read_text(encoding="utf-8")
        start = source.index("const DEFAULT_VICTORY_LEADERS = 3;")
        block = source[start:source.index("// Returns the arrangement and the rows")]
        done = subprocess.run(
            [NODE, "-e", VICTORY_FIT_SCENARIOS.replace("__BLOCK__", block)],
            capture_output=True, text=True, timeout=60,
        )
        self.assertEqual(done.returncode, 0, done.stderr.strip())
        self.assertIn("victory fit checks passed", done.stdout)


class DominationMetersWearTheirCivilization(unittest.TestCase):
    """Operator, 2027-01-01: "for the domination bars per civ in the victory
    tracker, lets color code each to match the civs color"."""

    def test_the_meter_is_the_color_of_the_dot(self):
        page = (ASSETS.parent / "index.html").read_text(encoding="utf-8")
        rule = page[page.index('.victory-track[data-key="domination"] .victory-meter b {'):]
        self.assertIn("var(--civ);", rule[:rule.index("}")])
        source = (ASSETS / "app.js").read_text(encoding="utf-8")
        entry = source[source.index('return `<div class="victory-entry'):]
        self.assertIn('style="--civ:${pcol(player.id)}"', entry[:entry.index("victoryMeter(")])


@unittest.skipUnless(NODE, "needs node to draw the tracker")
class PlayOnVictoryTracker(unittest.TestCase):
    def test_the_result_stays_put_while_the_cities_change_hands(self):
        source = (ASSETS / "app.js").read_text(encoding="utf-8")
        standings = (ASSETS / "app_standings.js").read_text(encoding="utf-8")

        def cut(start, end):
            return source[source.index(start):source.index(end, source.index(start))]

        script = (standings[standings.index("const HUD_PART = "):standings.index("function hudUnescaped(")]
                  + cut("const VICTORY_TRACKS = [", "\n];") + "\n];\n"
                  + cut("function victoryMetric(", "function fitVictoryTracker(")
                  + cut("const VICTORY_METER_READ_FROM", "function spectatorIdentity(")
                  + cut("function victoryVerdict(", "\n}\n") + "\n}\n"
                  + cut("function syncVictoryLeaderCapacity(", "\n}\n") + "\n}\n"
                  + cut("function compactStat(", "\n}\n") + "\n}\n" + r"""
const assert = require("node:assert/strict");
const SPEC = true, DEDICATED_DISPLAY = false;
const capitalIndex = () => null, empireCapitalFrom = () => null, noCapitalTitle = () => "";
const escapeAttr = String, onTeam = () => false, trackLabel = track => track.label;
const metPlayer = p => p.met !== false, amongMet = () => "", pcol = id => ["red","blue","green"][id];
const simulationStatsSection = () => "", hudFoldButton = () => "", hudResizeHandles = () => "";
const seat = (id, civ, cities, points) => ({id, civ, alive:true, score:points, victories:{
  diplomatic:{points, progress:points * 5}, domination:{cities, city_total:20, capitals:1, target:3}
}});
const players = [seat(0,"Rome",8,20), seat(1,"Mali",6,14), seat(2,"Egypt",4,12)];
const state = {seed:7, turn:151, winner:0, victory_type:"diplomatic", victory_turn:150, players};
const paths = html => [...html.matchAll(/class="victory-track" data-key="(\w+)"/g)].map(m => m[1]);
const rows = html => [...html.matchAll(/class="victory-entry[^"]*" data-key="(\d+)"/g)].map(m => m[1]);
const section = (html, id) => html.split('class="victory-track" data-key="' + id + '"')[1].split("</section>")[0];
const result = playerHudOverview();
assert.doesNotMatch(result, /data-winner|domination-shares/);
state.decided = {winner:0, civ:"Rome", turn:150, victory_type:"diplomatic", mode:"last_civ_standing"};
state.winner = state.victory_type = state.victory_turn = null;
state.turn_limit = null;
// Both the ETA and seat rankings have changed by the first extra frame.
players[0].victories.diplomatic = {points:3, progress:15};
players[2].victory_eta = [["science",0]];
const first = playerHudOverview();
assert.ok(hudParts(first), "city shares and rows need distinct keys for incremental updates");
assert.deepEqual(paths(first), ["domination", ...paths(result).filter(id => id !== "domination")]);
const win = section(first, "diplomatic");
assert.deepEqual(rows(win), rows(section(result,"diplomatic")));
assert.match(win, /data-winner-rank="0" style="--track:#8dd6b1"/);
assert.match(win, /data-key="0" data-victory-focus="false" data-winner style="--civ:red"/);
assert.equal(first.match(/ data-winner /g).length, 1);
assert.match(win, /3\/20/);
assert.match(win, /width:15%/);
assert.match(first, /flex-grow:8;--owner:red.*flex-grow:6;--owner:blue.*flex-grow:4;--owner:green.*Other · 2 of 20/);
players[0].victories.domination.cities = 1;
players[2].victories.domination.cities = 11;
const next = playerHudOverview();
assert.deepEqual(paths(next), paths(first));
for (const id of paths(first).filter(id => id !== "domination"))
  assert.deepEqual(rows(section(next, id)), rows(section(first, id)), id);
// That race is still being run: capitals first, then cities, as ever.
assert.deepEqual(rows(section(first, "domination")), ["0","1","2"]);
assert.deepEqual(rows(section(next, "domination")), ["2","1","0"]);
players[1].victories.domination.progress = 66.7;
assert.deepEqual(rows(section(playerHudOverview(), "domination")), ["1","2","0"]);
players[1].victories.domination.progress = 0;
// Egypt now holds the most and Rome the least, and each part of the bar over
// the rows is still where it was when Play On started.
const parts = html => [...section(html, "domination").matchAll(/<span data-key="(\w+)" title="[^"]*" style="flex-grow:(\d+)/g)].map(m => m[1] + ":" + m[2]);
assert.deepEqual(parts(first), ["0:8", "1:6", "2:4", "other:2"]);
assert.deepEqual(parts(next), ["0:1", "1:6", "2:11", "other:2"]);
players[0].alive = false;
const gone = playerHudOverview();
assert.match(section(gone, "diplomatic"), /data-winner .*Rome won by Diplomacy on turn 150 · Eliminated/);
assert.doesNotMatch(section(gone, "domination"), /Rome/);
assert.deepEqual(parts(gone), ["1:6", "2:11", "other:3"]);
players[0].alive = true;
assert.deepEqual(parts(playerHudOverview()), ["0:1", "1:6", "2:11", "other:2"]);
players.push(seat(3,"Nubia",2,1));
assert.deepEqual(parts(playerHudOverview()), ["0:1", "1:6", "2:11", "3:2"]);
players.pop();
players[0].alive = false;
state.seed++;
state.decided = null;
const fresh = playerHudOverview();
assert.doesNotMatch(fresh, /data-winner|domination-shares|data-play-on/);
assert.equal(paths(fresh)[0], "science");

// Last Civ Standing still needs the city view with Domination switched off.
state.victory_conditions = {domination:false, score:false};
state.decided = {winner:1, civ:"Mali", turn:155, victory_type:"mercy",
                 victory_label:"Mercy Rule - Science", mode:"last_civ_standing"};
const mercy = playerHudOverview();
assert.equal(paths(mercy)[0], "domination");
assert.match(mercy, /play-on-result.*Mercy Rule - Science.*Mali/);
assert.doesNotMatch(mercy, /data-winner-rank|Domination Off/);
assert.match(mercy, /Score Off/);
state.decided.mode = "until_next_victory";
assert.doesNotMatch(playerHudOverview(), /domination-shares|play-on-result/);

// A late spectator gets the winner even if the current figures put it
// behind two other seats. Retain the watched seat as well.
const entries = players.map(p => ({dataset:{victoryFocus:String(p.id === 1)}}));
let fitted = {rows:2, type:null, trackEntries:[entries]};
const fitVictoryTracker = () => fitted;
syncVictoryLeaderCapacity({querySelectorAll:() => [{dataset:{winnerRank:"2"}}]});
assert.deepEqual(entries.map(e => "away" in e.dataset), [true, false, false]);

// The Domination box lists four where the other paths have room for two.
const five = () => Array.from({length:5}, () => ({dataset:{victoryFocus:"false"}}));
fitted = {rows:2, leaders:4, type:null, trackEntries:[five(), five()]};
syncVictoryLeaderCapacity({querySelectorAll:() => [{dataset:{}}, {dataset:{}}]});
assert.deepEqual(fitted.trackEntries.map(track => track.filter(e => !("away" in e.dataset)).length), [4, 2]);
""")
        done = subprocess.run([NODE, "-e", script], capture_output=True, text=True, timeout=20)
        self.assertEqual(done.returncode, 0, done.stderr.strip())


LIVE_STANDINGS_SCENARIOS = r"""
const applied = [], refits = [], reframed = [], writes = [], boxes = {};
const document = {querySelector: selector => (boxes[selector] = boxes[selector] || {checked: false})};
const localStorage = {getItem: () => null, setItem: key => writes.push(key)};
let OVERLAY_VISIBILITY = {};
const applyOverlayVisibility = () => applied.push({...OVERLAY_VISIBILITY});
const currentMapFocusWorld = () => "the empire on screen";
const refitMapAreaToChrome = () => refits.push(1);
const reframeCurrentMapFocus = focus => reframed.push(focus);
__BLOCK__
const page = saved => {
  applied.length = refits.length = reframed.length = writes.length = 0;
  for (const key of Object.keys(boxes)) delete boxes[key];
  OVERLAY_VISIBILITY = {players: true, victory: true, minimap: true, controls: true, lenses: true, ...saved};
  liveStandingsShown = false;
};
const check = (ok, note) => { if (!ok) throw new Error(note); };

// A browser that once closed both panels on this address: a live game opens
// them, puts the map back around them, and leaves everything else alone.
page({players: false, victory: false, minimap: false});
showLiveStandings();
check(OVERLAY_VISIBILITY.players && OVERLAY_VISIBILITY.victory, "the standings and the tracker are shown");
check(OVERLAY_VISIBILITY.minimap === false, "the minimap stays as it was chosen");
check(applied.length === 1 && applied[0].players && applied[0].victory, "the page is told once, with both");
check(refits.length === 1 && reframed.length === 1 && reframed[0] === "the empire on screen",
  "the map is fitted around the panels and keeps what it was looking at");
check(boxes['[data-overlay="players"]'].checked && boxes['[data-overlay="victory"]'].checked,
  "the Display menu agrees");
check(!writes.length, "the saved choice is not replaced: wrote " + writes.join(", "));

// Closed by hand afterwards, a panel stays closed for the rest of this page.
OVERLAY_VISIBILITY.players = false;
showLiveStandings();
check(OVERLAY_VISIBILITY.players === false && applied.length === 1, "a later status opened it again");

// Only the one that was hidden is touched.
page({victory: false});
showLiveStandings();
check(OVERLAY_VISIBILITY.victory && Object.keys(boxes).length === 1, "only the tracker was hidden");

// Nothing hidden, nothing done: no refit of a map nobody moved.
page({});
showLiveStandings();
check(!applied.length && !refits.length && !reframed.length, "an untouched browser is left alone");
console.log("live standings checks passed");
"""


def live_standings_block() -> str:
    standings = (ASSETS / "app_standings.js").read_text(encoding="utf-8")
    shown = standings[standings.index("let liveStandingsShown = false;"):]
    return shown[:shown.index("\n}\n") + 3]


@unittest.skipUnless(NODE, "no node on this host; CI runners have one")
class ALostCapitalWearsItsCrossInTheMasthead(unittest.TestCase):
    """Operator, 2026-12-23: "we should use the X notation in the player hud for
    when players lose their capital", the final standings' red cross."""

    @classmethod
    def setUpClass(cls):
        cls.app = (ASSETS / "app.js").read_text(encoding="utf-8")
        cls.standings = (ASSETS / "app_standings.js").read_text(encoding="utf-8")
        cls.page = (REPO / "web" / "index.html").read_text(encoding="utf-8")

    def rule(self, selector: str) -> str:
        self.assertEqual(self.page.count(selector), 1, selector)
        body = self.page[self.page.index(selector) + len(selector):]
        return body[:body.index("}")]

    @unittest.skipUnless(NODE, "no node on this host; CI runners have one")
    def test_the_count_of_a_civilization_without_its_capital_wears_it(self):
        index = self.app[self.app.index("function capitalIndex() {"):]
        index = index[:index.index("\n}\n") + 3]
        shared = self.standings[self.standings.index("function lostItsCapital("):]
        shared = shared[:shared.index("\n}\n") + 3]
        cell = self.app[self.app.index('        if (kind === "cities") {'):]
        cell = cell[:cell.index('        if (kind === "p10_happiness")')]
        script = r"""
const escapeAttr = text => String(text), ribbonStat = String, kind = "cities", isLeader = false;
let hudOpenCityList = null, state = null;
__INDEX__
__SHARED__
const draw = (p, capitals, value = 3, label = `Cities controlled: ${value}`) => { __CELL__ };
const check = (ok, note) => { if (!ok) throw new Error(note); };
const city = (owner, original_owner, is_capital = true) => ({owner, original_owner, is_capital});
const civ = (id, name) => ({id, civ:name});
// Rome took Egypt's capital, Egypt holds Nubia's, and China has founded none.
state = {cities:[city(0, 0), city(0, 1), city(1, 2), city(1, 1, false)]};
let capitals = capitalIndex();
for (const [id, name] of [[1, "Egypt"], [2, "Nubia"]]) {
  const html = draw(civ(id, name), capitals);
  check(html.includes('<b>3</b><span class="lost-capital-marker" aria-hidden="true">✕</span></button>'), `${name} wears the cross after its count`);
  check(!html.includes("hud-city-caret"), `${name}'s cross has the caret's place`);
  check(html.includes("· ✕ Lost its capital ·") && html.includes("; lost its capital;"), `${name}'s cell says so in words`);
  check(html.includes('data-hud-action="cities"') && html.includes("List the cities of"), `${name}'s count still opens its cities`);
}
for (const [id, name] of [[0, "Rome"], [3, "China"]]) {
  const html = draw(civ(id, name), capitals);
  check(!html.includes("lost-capital-marker") && !/lost its capital/i.test(html), `${name} lost none`);
  check(html.includes('<span class="hud-city-caret" aria-hidden="true">▸</span></button>'), `${name} keeps the caret`);
}
// Retaken, the cross goes.
state.cities[1].owner = 1;
check(!draw(civ(1, "Egypt"), capitalIndex()).includes("lost-capital-marker"), "a capital retaken");
console.log("masthead cross checks passed");
""".replace("__INDEX__", index).replace("__SHARED__", shared).replace("__CELL__", cell)
        done = subprocess.run([NODE, "-e", script], capture_output=True, text=True, timeout=60)
        self.assertEqual(done.returncode, 0, done.stderr.strip())
        self.assertIn("masthead cross checks passed", done.stdout)

    def test_it_is_the_final_standings_cross(self):
        masthead = self.rule("  #playerhud .lost-capital-marker {")
        table = self.rule("  .final-stat .lost-capital-marker {")
        for shared in ("color: #ff5148;", "font-weight: 900;"):
            self.assertIn(shared, masthead)
            self.assertIn(shared, table)
        # One rule says who lost a capital, and one line explains the mark at
        # the head of both columns.
        self.assertIn("lostItsCapital({founded, seat}, player.id)", self.standings)
        self.assertIn("lostItsCapital(capitals, p.id)", self.app)
        self.assertEqual(self.standings.count("✕ means it lost its capital."), 1)

    def test_the_count_keeps_its_line(self):
        # Out of flow, with a spring at the left as wide as the extra room at
        # the right: one digit stands where the other rows' do.
        self.assertIn("position: absolute; inset-inline-end: 1px;",
                      self.rule("  #playerhud .lost-capital-marker {"))
        self.assertIn("padding-inline: 3px 12px;",
                      self.rule("  #playerhud .hud-city-toggle:has(.lost-capital-marker) {"))
        self.assertIn("flex: 0 1 9px;",
                      self.rule("  #playerhud .hud-city-toggle:has(.lost-capital-marker)::before {"))


class ALiveGameShowsItsStandings(unittest.TestCase):
    """Operator, 2026-12-11: "please show player hud and victory tracker by
    default in testing mode". The window beside a live game on the M4 Max
    showed a map alone: the overlay choice is kept per address, and one saved
    there long before had closed both panels for every game since."""

    def test_a_saved_choice_does_not_hide_them_beside_a_live_game(self):
        done = subprocess.run(
            [NODE, "-e", LIVE_STANDINGS_SCENARIOS.replace("__BLOCK__", live_standings_block())],
            capture_output=True, text=True, timeout=60,
        )
        self.assertEqual(done.returncode, 0, done.stderr.strip())
        self.assertIn("live standings checks passed", done.stdout)


class TheLiveStatusShowsTheStandings(unittest.TestCase):
    def test_the_live_status_asks_for_them(self):
        source = (ASSETS / "app.js").read_text(encoding="utf-8")
        adopt = source[source.index("function adoptLivePause(status) {"):]
        self.assertIn("if (livePause.available) showLiveStandings();", adopt[:adopt.index("\n}\n")])

    def test_it_never_writes_the_saved_choice(self):
        # `setOverlayVisibility` is how a person's click is kept; a default
        # that went through it would replace the choice of every other page
        # on the address.
        block = live_standings_block()
        self.assertNotIn("setOverlayVisibility", block)
        self.assertNotIn("localStorage", block)


VICTORY_ROAD_TURNS_SCENARIOS = r"""
__BLOCK__
const victoryMetric = (player, road) => player.victories[road] || {progress:0};
const reportedTurn = () => 100;
const near = (actual, wanted, note) => {
  if (!(Math.abs(actual - wanted) < 1e-9) && actual !== wanted)
    throw new Error(`${note}: got ${actual}, wanted ${wanted}`);
};
const seat = (road, progress, eta) => ({victories:{[road]:{progress}}, victory_eta:eta});
// The server's clock wins whenever it has one.
near(victoryRoadTurns(seat("science", 90, [["science", 12]]), "science"), 12, "priced road");
// Below three quarters the meter says nothing: a duel starts at half the
// Domination meter.
near(victoryRoadTurns(seat("domination", 50), "domination"), Infinity, "a duel's own capital");
near(victoryRoadTurns(seat("religious", 74), "religious"), Infinity, "under the floor");
// Past it, the pace that got the seat there, straight for most roads...
near(victoryRoadTurns(seat("domination", 80), "domination"), 25, "linear meter");
// ...and on the square of the turn for Diplomatic points.
near(victoryRoadTurns(seat("diplomatic", 80), "diplomatic"), 100 * (Math.sqrt(1.25) - 1), "points on the square");
near(victoryRoadTurns(seat("diplomatic", 100), "diplomatic"), 0, "a full meter");
near(victoryRoadTurns(seat("score", 99), "score"), Infinity, "score is the turn limit");
console.log("victory road turns checks passed");
"""


@unittest.skipUnless(NODE, "no node on this host; CI runners have one")
class TheVictoryTrackerReadsAMeterOnlyNearTheEnd(unittest.TestCase):
    """The tracker orders its roads by the soonest finish. Where the server has
    no clock, the page reads the public meter; 151 recorded host games fixed
    when that is worth reading and how fast Diplomatic points come in."""

    def test_the_meter_fallback(self):
        source = (ASSETS / "app.js").read_text(encoding="utf-8")
        start = source.index("const VICTORY_METER_READ_FROM = ")
        end = source.index("\n}\n", source.index("function victoryRoadTurns(")) + 3
        done = subprocess.run(
            [NODE, "-e", VICTORY_ROAD_TURNS_SCENARIOS.replace("__BLOCK__", source[start:end])],
            capture_output=True, text=True, timeout=60,
        )
        self.assertEqual(done.returncode, 0, done.stderr.strip())
        self.assertIn("victory road turns checks passed", done.stdout)


CLOSEST_VICTORY_SCENARIOS = r"""
let state = null;
__GAME__
__VERDICT__
const turnCapLabel = () => "250";
__BLOCK__
const eq = (actual, wanted, note) => {
  if (JSON.stringify(actual) !== JSON.stringify(wanted))
    throw new Error(`${note}: got ${JSON.stringify(actual)}, wanted ${JSON.stringify(wanted)}`);
};
const rome = {id:0, victory_eta:[["science", 0]]};
const korea = {id:1, victory_eta:[["science", 12], ["culture", 40]]};
// While the game runs, both read as estimates.
state = {turn:187, winner:null, winners:[], finished:false};
eq(closestVictoryTitle(korea),
  "Closest victory: Science in about 12 turns (turn 199) · then Culture in about 40 · estimated from this board and the pace of past games",
  "a live estimate");
// Won: the winner's reads as won, the loser's stays an estimate.
state = {turn:187, victory_turn:187, winner:0, winners:[0], finished:true, victory_type:"science"};
eq(playerClosestVictory(rome), {victory:"science", turns:0}, "the winner is at 0 turns");
eq(closestVictoryTitle(rome), "Won: Science victory on turn 187", "the winner's title");
eq(closestVictoryTitle(korea).startsWith("Closest victory: Science in about 12 turns"), true, "the loser's title");
// A team wins together, and a server that names no list still names a winner.
state.winners = [0, 1];
eq(closestVictoryTitle(korea), "Won: Science victory on turn 187", "a winning teammate");
delete state.winners;
eq(closestVictoryTitle(rome), "Won: Science victory on turn 187", "the winner without a list");
// An ending no road is named for reads in words.
state = {turn:300, winner:0, winners:[0], finished:true, victory_type:"last_civ_standing"};
eq(playerClosestVictory({id:0, victory_eta:[["last_civ_standing", 0]]}), {victory:"last civ standing", turns:0}, "words, not a key");
eq(playerClosestVictory({id:0}), null, "no road, no reading");
// A player is sent their own estimate and nobody else's, and is told so.
let SPEC = false;
state = {turn:81, player:0, winner:null, winners:[], finished:false};
eq(closestVictoryTitle({id:3}), "Closest victory: shown for your own civilization only", "a rival's, while playing");
eq(closestVictoryTitle({id:0}), "Closest victory unavailable", "our own, where the server sends none");
SPEC = true;
eq(closestVictoryTitle({id:3}), "Closest victory unavailable", "a watched game");
// What a rank and a leader are read against, and a capital behind the fog.
const seat = (id, civ, met = true, rest = {}) => ({id, civ, met, alive:true, ...rest});
SPEC = false;
state = {player:0, players:[seat(0, "Australia"), seat(1, "Portugal", false), seat(2, "Khmer"), seat(3, "Mitla", false, {is_minor:true})]};
eq(amongMet(), " among the 2 civilizations met so far", "one is unmet");
eq(noCapitalTitle(state.players[2]), "You have not found Khmer's capital yet", "behind the fog");
eq(noCapitalTitle(state.players[0]), "Australia has no capital to view", "our own, before it is founded");
state.players[2].met = false;
eq(amongMet(), ", no other civilization met yet", "alone so far");
state.players[1].met = state.players[2].met = true;
eq(amongMet(), "", "a city-state unmet changes no rank");
SPEC = true; state.view_player = 0;
eq(noCapitalTitle(state.players[2]), "Australia has not found Khmer's capital yet", "watching as one");
state.view_player = null;
eq(noCapitalTitle(state.players[2]), "Khmer has no capital to view", "the whole map in view");
console.log("closest victory checks passed");
"""


@unittest.skipUnless(NODE, "no node on this host; CI runners have one")
class TheWinnersClosestVictoryIsTheOneItWon(unittest.TestCase):
    """Turns to victory for a civilization that has won are 0 (operator,
    2026-12-22). The server sends that; the page says it was won."""

    def test_the_reading_and_its_title(self):
        source = (ASSETS / "app.js").read_text(encoding="utf-8")

        def function(name):
            block = source[source.index(f"function {name}("):]
            return block[:block.index("\n}\n") + 3]

        title_case = next(line for line in source.splitlines() if line.startswith("function titleCase("))
        script = (CLOSEST_VICTORY_SCENARIOS
                  .replace("__GAME__", function("gameFinished") + function("reportedTurn"))
                  .replace("__VERDICT__", title_case + "\n" + function("victoryVerdict"))
                  .replace("__BLOCK__", function("playerClosestVictory") +
                           function("closestVictoryTurnsLabel") + function("closestVictoryTitle") +
                           "const civPossessive = civ => civ + (civ.endsWith('s') ? \"'\" : \"'s\");\n" +
                           function("metPlayer") + function("amongMet") + function("noCapitalTitle")))
        done = subprocess.run([NODE, "-e", script], capture_output=True, text=True, timeout=60)
        self.assertEqual(done.returncode, 0, done.stderr.strip())
        self.assertIn("closest victory checks passed", done.stdout)


PLAY_SCREEN_SCENARIOS = r"""
const assert = require("node:assert/strict");
const key = pos => pos.join(","), titleCase = text => String(text).replaceAll("_", " ").replace(/\b\w/g, c => c.toUpperCase());
const DIRS = [[1, 0], [0, 1], [-1, 1], [-1, 0], [0, -1], [1, -1]], canonPos = pos => pos;
let globe = false, PLANET = null;
const planetMap = () => globe, SPEC = false;
let sel = {id: 7, pos: [4, 4]};
const RULES = {
  units: {pikeman: {}, shotgun: {unique_to: "Rome", replaces: "pikeman"}, impi: {unique_to: "Zulu", replaces: "pikeman"}},
  improvements: {camp: {}, kurgan: {unique_to: "Scythia"}}, policies: {}};
const TMAP = new Map([["9,9", {terrain: "grassland", district: "aerodrome"}], ["8,8", {terrain: "tundra"}]]);
const state = {player: 0, players: [{civ: "Rome"}, {civ: "Egypt"}], cities: [{pos: [2, 2], name: "Ostia"}],
  units: [{pos: [3, 3], owner: 1, type: "giant_death_robot"}], legal_actions: [],
  me: {policies: [], policy_slots: {military: 1}, government: "chiefdom", governor_roster: {}, dedication_choices: 1,
       banked_study: {techs: {sailing: 10}, civics: {}}}};
const legalFor = type => state.legal_actions.filter(action => action.type === type);
__BLOCK__
// An airlift is a move past the next tile, and on a globe the next tile can be
// a distant row and column.
const move = to => ({type: "move", unit: 7, to});
state.legal_actions = [move([5, 4]), move([20, 9])];
assert.deepEqual(flightOrders("airlift").map(a => a.to), [[20, 9]], "a flat map");
globe = true; PLANET = {cells: new Map([["4,4", {nbrs: ["5,4", "20,9"]}]])};
assert.deepEqual(flightOrders("airlift"), [], "a neighbour across a globe's seam is a walk");

// What is waiting is decisions, not the ways each can go.
state.legal_actions = [];
for (const spy of [1, 2]) for (const city of [1, 2, 3]) state.legal_actions.push({type: "assign_spy", spy, city});
for (const government of ["autocracy", "oligarchy"]) state.legal_actions.push({type: "government", government});
for (const city of [1, 2, 3]) state.legal_actions.push({type: "assign_governor", city});
for (const dedication of ["monumentality", "free_inquiry"]) state.legal_actions.push({type: "choose_dedication", dedication});
assert.equal(empireBadge("spies"), 2, "two spies, six postings");
assert.equal(empireBadge("government"), 0, "a government held, and no card fits the empty slot");
state.legal_actions.push({type: "slot_policy", policy: "survey"});
assert.equal(empireBadge("government"), 1);
state.me.policies = ["survey"]; state.me.government = null;
assert.equal(empireBadge("government"), 1, "one government to choose, out of two");
assert.equal(empireBadge("governors"), 0, "nobody is unposted");
state.me.governor_roster = {amani: {city: null}, magnus: {city: 1}};
assert.equal(empireBadge("governors"), 1);
assert.equal(empireBadge("era"), 1, "one dedication, out of two");

// An order's target is named, and a study's boost is already paid.
assert.equal(targetWords([2, 2]), "Ostia");
assert.equal(targetWords([3, 3]), "Egypt Giant Death Robot");
assert.equal(targetWords([9, 9]), "Aerodrome");
assert.equal(targetWords([8, 8]), "Tundra");
assert.equal(studyBanked("techs", "sailing"), 10);
assert.equal(studyBanked("civics", "sailing"), 0);

// Only what this civilization can have, and its own in place of the common one.
const ids = spec => treeUnlocks(spec).map(entry => entry.id);
assert.deepEqual(ids({unlocks: [{kind: "improvement", id: "camp"}, {kind: "improvement", id: "kurgan"},
  {kind: "policy", id: "survey"}]}), ["camp", "survey"]);
assert.deepEqual(ids({unlocks: [{kind: "unit", id: "pikeman"}, {kind: "unit", id: "shotgun"}, {kind: "unit", id: "impi"}]}), ["shotgun"]);
state.players[0].civ = "Egypt";
assert.deepEqual(ids({unlocks: [{kind: "unit", id: "pikeman"}, {kind: "unit", id: "impi"}]}), ["pikeman"]);
console.log("play screen checks passed");
"""


@unittest.skipUnless(NODE, "no node on this host; CI runners have one")
class ThePlayScreenSaysWhatIsSo(unittest.TestCase):
    """A Settler was offered an Airlift on turn 1, thirty-one things waited on
    Espionage for a few spies, and Animal Husbandry unlocked Scythia's Kurgan
    for everybody."""

    def test_the_worth_of_the_policy_cards_wraps_inside_its_box(self):
        """Nine numbers in a row that could not shrink: the last three were cut off."""
        page = (ASSETS.parent / "index.html").read_text(encoding="utf-8")
        self.assertIn("#livetracker .lt-net .lt-worth { flex: 1 1 auto; min-width: 0; }", page)

    def test_nothing_that_names_a_thing_is_cut_off(self):
        """Read at 1280 wide: "Political Philo…", "Keyboard sho…", and deal cards shorter than their text."""
        page = (ASSETS.parent / "index.html").read_text(encoding="utf-8")

        def rule(selector):
            at = page.index(f"  {selector} {{")
            return page[at:page.index("}", at)]

        for selector in (".research-title", ".advanced-settings-summary small"):
            self.assertNotIn("nowrap", rule(selector), selector)
        self.assertIn("white-space: normal",
                      rule('#side[data-type-size="compact"] .sidebar-section[open] .section-title > :last-child'))
        self.assertIn("grid-auto-rows: max-content", rule("#tradelist"))

    def test_a_deal_says_what_its_numbers_are(self):
        app = (ASSETS / "app.js").read_text(encoding="utf-8")
        deals = app[app.index("function drawQuickDeals()"):]
        card = deals[deals.index("function quickDealCard("):]
        card = card[:card.index("\n}\n")]
        deals = deals[:deals.index("\n}\n")]
        self.assertIn("gains you ${compactStat(deal.my_value)} Gold, them ${compactStat(deal.partner_value)}", card)
        self.assertEqual(deals.count("the best for you first"), 1)

    def test_quick_deals_shows_all_the_rivals_would_sell(self):
        """What both gain by, what is dearer than that, what is out of reach, and what has no price."""
        app = (ASSETS / "app.js").read_text(encoding="utf-8")
        moments = (ASSETS / "app_moments.js").read_text(encoding="utf-8")

        def function(source, name):
            block = source[source.index(f"function {name}("):]
            return block[:block.index("\n}\n") + 3]

        parts = moments[moments.index("const DEAL_PARTS = ["):]
        block = parts[:parts.index("\n];\n") + 4]
        for name in ("workKindWords", "dealsByPart", "dealCityName", "askedGoods", "askingPriceCard",
                     "pricelessLines", "listInWords"):
            block += function(moments, name)
        for name in ("tradeItemIcon", "dealTerms", "drawQuickDeals", "quickDealCard"):
            block += function(app, name)
        done = subprocess.run([NODE, "-e", QUICK_DEAL_SCENARIOS.replace("__BLOCK__", block)],
                              capture_output=True, text=True, timeout=60)
        self.assertEqual(done.returncode, 0, done.stderr.strip())
        self.assertIn("quick deals checks passed", done.stdout)

    def test_the_words(self):
        app = (ASSETS / "app.js").read_text(encoding="utf-8")
        moments = (ASSETS / "app_moments.js").read_text(encoding="utf-8")

        def function(source, name):
            block = source[source.index(f"function {name}("):]
            return block[:block.index("\n}\n") + 3]

        banked = next(line for line in moments.splitlines() if line.startswith("const studyBanked = "))
        block = "".join(function(app, name) for name in
                        ("besideKeys", "flightOrders", "emptyPolicySlots", "empireBadge"))
        block += function(moments, "treeUnlocks") + function(moments, "targetWords") + banked + "\n"
        done = subprocess.run([NODE, "-e", PLAY_SCREEN_SCENARIOS.replace("__BLOCK__", block)],
                              capture_output=True, text=True, timeout=60)
        self.assertEqual(done.returncode, 0, done.stderr.strip())
        self.assertIn("play screen checks passed", done.stdout)


QUICK_DEAL_SCENARIOS = r"""
const assert = require("node:assert/strict");
const RESOURCE_PICTOGRAM = {}, tradeBusy = false;
let tradeFilter = "all", state = null;
const titleCase = text => String(text).replaceAll("_", " ").replace(/\b\w/g, letter => letter.toUpperCase());
const compactStat = String, exactStat = value => Math.round(value).toLocaleString("en-US");
const nodes = {};
const document = {
  getElementById: id => nodes[id] ||= {innerHTML: "", textContent: "", classList: {contains: () => true}},
  querySelectorAll: () => [],
};
__BLOCK__
const market = [
  {partner: 1, category: "luxury", item: "silk", direction: "sell", my_value: 60, partner_value: 60,
    offer: {resources: {silk: 1}}, request: {gold: 84}},
  {partner: 1, category: "luxury", item: "wine", direction: "buy", my_value: 40, partner_value: 40,
    offer: {gold: 90}, request: {resources: {wine: 1}}},
];
const ask = (category, item, asking, price, worth, request, more = {}) =>
  ({partner: 1, category, item, asking, worth, request, ...(price ? {price, offer: {gold: price}} : {}), ...more});
const prices = [
  ask("luxury", "wine", "open", 25, 145, {resources: {wine: 1}}),
  ask("strategic", "iron", "open", 201, 24, {resources: {iron: 10}}),
  ask("city", "7", "short", 2345, 1900, {cities: [7]}, {short: 1845}),
  ask("great_work", "music", "waits", 150, 170, {great_works: {music: 1}}, {why: "You have no free slot for it"}),
  ask("city", "6", "never", 0, 3000, {cities: [6]}, {why: "A capital changes hands in no trade"}),
];
state = {quick_deals: market, asking_prices: prices, me: {gold: 500}, players: [{civ: "Rome"}, {civ: "France"}],
  cities: [{id: 6, name: "Paris"}, {id: 7, name: "Lyon"}]};
const items = part => part.map(row => row.deal.item);
let parts = dealsByPart();
// The market's own price for the Wine makes room for the lower one.
assert.deepEqual(items(parts.fair), ["wine", "silk"]);
assert.equal(parts.fair[0].list, "asking_prices");
assert.deepEqual([items(parts.dear), items(parts.later), items(parts.never)], [["iron"], ["music", "7"], ["6"]]);
assert.deepEqual(Object.values(dealsByPart("sell")).map(part => part.length), [1, 0, 0, 0]);
assert.deepEqual(Object.values(dealsByPart("buy")).map(part => part.length), [1, 1, 2, 1]);
assert.deepEqual(Object.values(dealsByPart("city")).map(part => part.length), [0, 0, 1, 1]);
drawQuickDeals();
const list = nodes.tradelist.innerHTML, at = words => { assert.ok(list.includes(words), words); return list.indexOf(words); };
assert.ok(at("Buy Wine") < at("Sell Silk") && at("Sell Silk") < at("Also for sale") && at("Also for sale") < at("Buy 10 Iron"));
assert.ok(at("Out of reach for now") < at("Buy Lyon") && at("Buy Lyon") < at("Not for sale at any price"));
at("asks 2,345 Gold"); at("You are 1,845 Gold short"); at("You have no free slot for it"); at("🏙 Lyon");
at("<b>Paris</b> · France · A capital changes hands in no trade");
assert.equal(list.split("<button").length - 1, 3, "only what can be signed has a button");
at("acceptQuickDeal(1, 'asking_prices')"); at("acceptQuickDeal(0)");
assert.equal(nodes.tradecount.textContent, "2 good for both, the best for you first · 3 more at their price");
// A server from before the prices, and a table where no Gold changes hands.
state.asking_prices = undefined;
assert.deepEqual(items(dealsByPart().fair), ["silk", "wine"]);
state.asking_prices = []; state.quick_deals = [];
drawQuickDeals();
assert.match(nodes.tradelist.innerHTML, /No deal that both sides would gain by right now/);
console.log("quick deals checks passed");
"""


EVENT_LOG_SCENARIOS = r"""
const assert = require("node:assert/strict");
let eventLogs = new Map(), nextEventId = 1, lastLeaderByView = new Map();
let eventFilters = {player: "all", kind: "all"};
const titleCase = text => String(text).charAt(0).toUpperCase() + String(text).slice(1), ERA_NAMES = [];
__BLOCK__
const seat = (id, civ, more = {}) => ({id, civ, alive: true, score: 10 - id, ai_strategy: "science", ...more});
const world = more => ({seed: 7, spectate: true, view_player: null, player: 2, cities: [],
  players: [seat(0, "Rome"), seat(1, "Egypt"), seat(2, "Kongo"), seat(3, "Geneva", {is_minor: true}),
    seat(4, "Free Cities", {is_barbarian: true, is_free_city: true})], events: [], ...more});
const lines = st => eventsFor(st).map(e => `${e.turn} ${e.text}`);
const about = (st, words) => eventsFor(st).find(e => e.text.includes(words)).subjects;

// The whole world: everybody's news, an era once, and what is no defeat is not called one.
let before = world({turn: 30, cities: [{id: 1, owner: 0, name: "Ostia"}]});
chronicle(null, before);
let after = world({turn: 33, cities: [{id: 1, owner: 4, name: "Ostia"}, {id: 2, owner: 1, name: "Giza"}],
  players: before.players.map(p => p.id >= 3 ? {...p, alive: false} : p.id ? p : {...p, ai_strategy: "culture"}),
  events: [
    {turn: 31, player: 0, category: "General", text: "Rome entered the Classical era"},
    {turn: 31, player: 1, category: "General", text: "Egypt entered the Classical era"},
    {turn: 32, player: 1, category: "Cities", text: "Egypt founded Giza"},
    {turn: 32, player: 0, category: "War", text: "Rome declared war on Egypt"},
    {turn: 33, player: 0, category: "War", text: "Rome lost Ostia to the Free Cities"}]});
chronicle(before, after);
assert.deepEqual(lines(after), [
  "33 The city-state Geneva lost its independence.",
  "33 Rome changed its plan from Science to Culture.",
  "33 Rome lost Ostia to the Free Cities",
  "32 Rome declared war on Egypt",
  "32 Egypt founded Giza",
  "31 The world entered the Classical era",
  "1 A new world begins with seed 7."]);
assert.deepEqual([...new Set(about(after, "declared war"))], [0, 1], "a war is about both sides");
assert.deepEqual([...new Set(about(after, "The world entered"))].sort(), [0, 1, 2], "an era is everybody's");
chronicle(after, {...after, turn: 34});
assert.equal(lines(after).length, 7, "nothing is said twice");

// Twenty turns in one go, in a game somebody plays. Ostia rebelled and Kongo took it
// from the Free Cities: it was never captured from Rome.
eventLogs = new Map();
const mine = more => world({spectate: false, view_player: 0, player: 0, ...more});
before = mine({turn: 40, cities: [{id: 1, owner: 0, name: "Ostia"}, {id: 3, owner: 0, name: "Pisa"}]});
chronicle(null, before);
after = mine({turn: 60, cities: [{id: 1, owner: 2, name: "Ostia"}, {id: 3, owner: 1, name: "Pisa"},
    {id: 5, owner: 0, name: "Capua"}, {id: 6, owner: 0, name: "Nola"}],
  events: [{turn: 44, player: 0, category: "Cities", text: "Rome founded Capua"},
    {turn: 47, player: 0, category: "War", text: "Rome lost Ostia to the Free Cities"}]});
chronicle(before, after);
assert.deepEqual(lines(after), [
  "60 Rome founded Nola",                  // no note holds it any more
  "60 Egypt took over Pisa from Rome",     // nor this
  "47 Rome lost Ostia to the Free Cities",
  "44 Rome founded Capua",
  "1 A new world begins with seed 7."]);

// Whose opinion a row shows.
let SPEC = false, state = {view_player: 0, players: before.players};
assert.equal(opinionHolder(), "you");
SPEC = true; assert.equal(opinionHolder(), "Rome");
state.view_player = null; assert.equal(opinionHolder(), "", "the whole world holds no opinion");
console.log("event log checks passed");
"""


@unittest.skipUnless(NODE, "no node on this host; CI runners have one")
class TheEventLogSaysWhatHappenedAndWhen(unittest.TestCase):
    """The whole world's log was the news of one civilization, a rebellion was
    a city "captured", and a city founded during a run of turns was dated to
    the picture after it."""

    def test_the_log(self):
        source = (ASSETS / "app.js").read_text(encoding="utf-8")

        def end(name, start=0):
            return source.index("\n}\n", source.index(f"function {name}(", start)) + 3

        block = source[source.index("function eventViewKey("):end("chronicle")]
        holder = source[source.index("function opinionHolder("):end("opinionHolder")]
        done = subprocess.run([NODE, "-e", EVENT_LOG_SCENARIOS.replace("__BLOCK__", block + holder)],
                              capture_output=True, text=True, timeout=60)
        self.assertEqual(done.returncode, 0, done.stderr.strip())
        self.assertIn("event log checks passed", done.stdout)


PLAYER_SCREEN_SCENARIOS = r"""
const assert = require("node:assert/strict");
const escapeAttr = text => String(text), empireGroup = (...parts) => parts.join("\n");
const empireGrid = (cards, none) => cards.length ? cards.join("\n") : none;
const empireCard = card => JSON.stringify(card), empireAct = () => "";
const state = {me: {great_works: {}}, view_player: 0, players: [{id: 0}],
  cities: [{owner: 0, name: "Susa", is_capital: true, buildings: ["amphitheater"], wonders: {apadana: [3, 4]}}]};
const RULES = __RULES__;
__CODE__
// A wonder stands in an object by its tile; reading it as a list drew nothing.
assert.match(empireGreatWorks(), /2 Writing/);
assert.match(empireGreatWorks(), /"title":"Susa"/);
assert.match(empireGreatWorks(), /3 for any kind/);
state.players[0].civ = "Kongo";
assert.match(empireGreatWorks(), /7 for any kind/);
// The game's own name first, else the id in words.
assert.equal(titleCase("code_of_laws"), "Code of Laws");
assert.equal(titleCase("bronze_working"), "Bronze Working");
assert.equal(titleCase("constructor"), "Constructor");
assert.equal(studyName("civics", "digital_democracy"), "Distributed Sovereignty");
assert.equal(titleCase("digital_democracy"), "Digital Democracy");
// A Governor's words are the server's (crates/civvis-rules/src/pedia/people.rs
// has the test that every effect in the ruleset has some).
assert.equal(governorWords("amani/emissary"), "One · Two");
assert.equal(governorWords("nobody"), "");
// A city-state's card has the quest it set, and what Envoys bring, with a tick
// on what the player has.
const metPlayer = () => true, legalFor = () => [];
Object.assign(state, {me: {envoys: [[1, 1]], envoys_free: 1, city_state_quests:
  [{city_state: 1, description: "Train an Archer."}]}});
state.players.push({id: 1, civ: "Zanzibar", is_minor: true, alive: true, cs_type: "trade", suzerain: null});
assert.match(empireCityStates(), /1 envoy unspent[^]*Quest, for an Envoy: Train an Archer\./);
assert.match(empireCityStates(), /cs-gain has[^]*✓ 1 Envoy:[^]*\+2 Gold[^]*>3 Envoys:[^]*>As Suzerain:/);
assert.doesNotMatch(empireCityStates(), /✓ 3 Envoys|✓ As Suzerain|How to be Suzerain/);
// The Envoys that count are the engine's figure, the Governor Amani included,
// and the card says how many there are to beat.
Object.assign(state.players.at(-1), {my_envoys: 6, rival_envoys: 14, suzerain: 0});
assert.match(empireCityStates(), /You have <b>6<\/b> Envoys here · You are its Suzerain · the next has 14</);
state.players.at(-1).suzerain = null;
assert.match(empireCityStates(), /No Suzerain · the most anyone else has is 14</);
assert.equal(suzerainWords({suzerain: 1, rival_envoys: 14}), "Suzerain: Zanzibar, with 14");
assert.equal(suzerainWords({suzerain: 0, rival_envoys: 0}, true), "you");
// With every slot full, the cards in hand are not said to be slotted.
const gameFinished = () => over, currentPolicyLedger = () => null, emptyPolicySlots = () => 0;
const policySlotOf = () => "military", policySpec = () => ({}), policyWorthHtml = () => "";
let over = false;
RULES.governments = {chiefdom: {civic: "code_of_laws"}, oligarchy: {civic: "political_philosophy"}};
Object.assign(state.me, {government: "chiefdom", civics: ["code_of_laws"], policy_slots: {military: 1},
  policies: ["discipline"], available_policies: ["discipline", "survey"]});
assert.match(empireGovernment(), /No other government is unlocked yet[^]*1 unlocked[^]*Every slot that could take one is full/);
state.me.civics.push("political_philosophy");
assert.match(empireGovernment(), /on a turn you finish a civic/);
over = true;
assert.match(empireGovernment(), /The game is over/);
console.log("player screen checks passed");
"""

LATE_SCREEN_SCENARIOS = r"""
const assert = require("node:assert/strict");
const escapeAttr = text => String(text), empireGroup = (...parts) => parts.join("\n"), empireGrid = cards => cards.join("\n");
const empireCard = ({title, note = "", actions = []}) => [title, note, ...actions].join("|");
const empireAct = (action, label) => `<button>${label}</button>`, tradeItemIcon = () => "", YIELD_MARKS = {}, TMAP = new Map();
const NOTICE_ICONS = {}, compactStat = String, boostArticle = () => "a", eventViewPlayer = () => 0, key = String;
const RULES = {names: {at_crew: "AT Crew", grand_masters_chapel: "Grand Master's Chapel"},
  units: {at_crew: {strength: 75, maintenance: 5}, caravel: {strength: 55, domain: "sea", maintenance: 4}},
  civs: {Zulu: {effects: {formation_combat_strength: 5}}}};
const state = {me: {}, view_player: 0, players: [{id: 0, civ: "Babylon"}, {id: 1, civ: "Zanzibar", is_minor: true}, {id: 2, civ: "Mapuche"}],
  cities: [{id: 5, owner: 0, name: "Susa"}, {id: 7, owner: 2, name: "Villarrica"}, {id: 8, owner: 2, name: "Angol"}, {id: 9, owner: 1, name: "Zanzibar"}]};
let log = [];
const eventsFor = () => log;
__CODE__
// What a city builds has the game's own name, and a Fleet its own strength.
assert.equal(itemPlainName({unit: "at_crew"}), "AT Crew");
assert.equal(itemPlainName({unit: "at_crew", formation: 1}), "AT Crew Corps");
assert.equal(itemPlainName({repair: "grand_masters_chapel"}), "Repair Grand Master's Chapel");
assert.equal(itemPlainName({wonder: "apadana", pos: [3, 4]}), "Apadana");
assert.equal(itemNote({unit: "caravel"}), "55 strength · 4 Gold upkeep");
assert.equal(itemNote({unit: "caravel", formation: 2}), "72 strength · 8 Gold upkeep");
assert.equal(itemNote({unit: "at_crew", formation: 1}), "85 strength · 8 Gold upkeep");
state.players[0].civ = "Zulu";
assert.equal(itemNote({unit: "at_crew", formation: 1}), "90 strength · 8 Gold upkeep");
assert.equal(itemNote({unit: "caravel", formation: 1}), "65 strength · 6 Gold upkeep");
// A maker's name is printed as it is, and works alike share a line.
const work = creator => ({kind: "writing", era: 3, creator});
state.me.great_work_pieces = [work("Miguel de Cervantes"), work("Niccolò Machiavelli"), work("Niccolò Machiavelli"),
  work("edgar_allen_poe"), {kind: "art", era: 4, creator: "Rembrandt van Rijn", object: "portrait"}];
assert.match(empireGreatWorks(), /Miguel de Cervantes · Renaissance era<br>Niccolò Machiavelli · Renaissance era · 2 works<br>Edgar Allen Poe/);
assert.match(empireGreatWorks(), /Rembrandt van Rijn · Industrial era · Portrait/);
// A Spy's posts say whose each city is, yours first.
assert.equal(spyPosts([7, 9, 8, 5].map(city => ({city}))).join("|").replace(/<[^>]*>/g, ""),
  "Post to one of your cities:|Susa|Post to a city of Mapuche:|Angol|Villarrica|Post to a city-state:|Zanzibar");
// Whom you are at war with, and the letters that tell two leaders apart.
assert.equal(enemiesInWords([{civ: "Mapuche"}, {civ: "Granada", is_minor: true}, {civ: "Nan Madol", is_minor: true}]), "Mapuche and 2 city-states");
assert.equal(enemiesInWords([{civ: "Granada", is_minor: true}]), "Granada");
// Who is on a team, in a team game and in a free-for-all.
{
  const seats = ["Khmer", "Russia", "Japan", "America", "Portugal"].map((civ, id) => ({id, civ, team: id < 4 ? 0 : 1}));
  const before = state.players;
  state.players = seats;
  assert.equal(listInWords(teamOf(seats[0])), "Russia, Japan and America");
  assert.equal(listInWords(teamOf(seats[4])), "");
  assert.equal(trackLabel({id: "score", label: "Score"}, seats[1]), "Team score");
  assert.equal(trackLabel({id: "culture", label: "Culture"}, seats[1]), "Culture");
  assert.equal(trackLabel({id: "score", label: "Score"}, {id: 1, team: null}), "Score");
  state.players = before;
}
// A running Trade Route says what it pays, in the words of one on offer.
assert.equal(routePays({yields: {food: 0, production: 2.04, gold: 6}}, "Susa"), "Pays Susa +2 Production, +6 Gold a turn. ");
assert.equal(routePays({yields: null}, "Susa"), "");
const civs = ["Korea", "Kongo", "Rome", "Austria", "Australia"];
assert.deepEqual(civs.map(civ => ribbonTag(civ, civs)), ["KOR", "KON", "RO", "AUSTRI", "AUSTRA"]);
// The last phase has no next one.
Object.assign(state, {climate_phase: 2, climate_points: 3});
assert.match(empireClimate(), /3 climate points so far; the next phase comes at 4/);
Object.assign(state, {climate_phase: 7, climate_points: 8});
assert.match(empireClimate(), /8 climate points so far; this is the last phase/);
// An alliance offered to a friend is no second declaration of friendship.
const offer = {type: "propose_deal", player: 2, friendship: true, alliance: "research"};
assert.equal(dealWords(offer), "a declaration of friendship · a Research alliance");
state.players[2].friend = true;
assert.equal(dealWords(offer), "a Research alliance");
// Each event with a place has a button to it.
log = [{turn: 9, text: "Zulu: a river flooded", category: "World", pos: [1, 2]}];
assert.match(empireHistory(), /centerOn\(\[1,2\]\)[^]*>Go there</);
log.push({turn: 9, text: "Zulu founded Kish", category: "Cities", pos: [3, 4]}, {turn: 9, text: "Zulu researched Sailing"});
state.cities[0].pos = [3, 4];
assert.match(empireHistory(), />⌖ a river flooded<[^]*>⌖ Susa</);
console.log("late screen checks passed");
"""


@unittest.skipUnless(NODE, "node is not installed")
class PlayerScreens(unittest.TestCase):
    """The empire screens draw, and say what the game says (2026-12-25)."""

    def test_a_spy_s_missions_take_what_the_engine_takes(self):
        words = (ASSETS / "app_moments.js").read_text(encoding="utf-8")
        engine = (REPO / "src/game/espionage.rs").read_text(encoding="utf-8")
        # A fresh Spy counts as level 1 (`Spy::level_shown`).
        base, each = map(int, re.search(r"city\.loyalty - (\d+)\.0 - (\d+)\.0 \* level", engine).groups())
        self.assertIn(f"This city loses {base + each} Loyalty, and {each} more for each level above the first.", words)
        base = int(re.search(r"spread_a_scandal\(spy\.owner, defender, (\d+) \+ spy\.level_shown\(\)\)", engine)[1])
        self.assertIn(f"loses {base + 1}, and 1 more for each level above the first.", words)

    def test_the_works_the_names_and_the_governors(self):
        source = "\n".join((ASSETS / name).read_text(encoding="utf-8") for name in ("app.js", "app_moments.js"))

        def block(start):
            text = source[source.index(start):]
            return text[:text.index("\n}\n") + 3]

        def rules(table):
            return json.loads((REPO / "data" / (table + ".json")).read_text(encoding="utf-8"))

        catalog = {table: rules(table) for table in ("buildings", "wonders")}
        catalog["names"] = {"code_of_laws": "Code of Laws",
                            "civics/digital_democracy": "Distributed Sovereignty"}
        catalog["governor_words"] = {"amani/emissary": ["One", "Two"]}
        catalog["city_state_words"] = {"Zanzibar": [
            ["1 Envoy", "+2 Gold"], ["3 Envoys", "+4 Gold"], ["6 Envoys", "+6 Gold"],
            ["As Suzerain", "Cinnamon and Cloves"], ["How to be Suzerain", "Have 3 Envoys"]]}
        lines = [next(line for line in source.splitlines() if line.startswith(start))
                 for start in ("function titleCase(", "const governorWords = ", "const POLICY_KINDS = ",
                               "const fitsPolicySlot = ")]
        code = "\n".join(lines + [block("function " + name + "(") for name in (
            "studyName", "empireGreatWorks", "empireCityStates", "suzerainWords", "cityStateGains", "emptySlotCard",
            "empireGovernment")])
        script = (PLAYER_SCREEN_SCENARIOS.replace("__RULES__", json.dumps(catalog))
                  .replace("__CODE__", code))
        done = subprocess.run([NODE, "-e", script], capture_output=True, text=True, timeout=60)
        self.assertEqual(done.returncode, 0, done.stderr.strip())
        self.assertIn("player screen checks passed", done.stdout)

    def test_the_screens_of_a_late_game(self):
        """Read at turn 155 of a played game (2026-12-27)."""
        source = "\n".join((ASSETS / name).read_text(encoding="utf-8")
                           for name in ("app.js", "app_moments.js", "app_frontdoor.js"))

        def cut(start, end):
            begin = source.index(start)
            return source[begin:source.index(end, begin) + len(end)]

        code = "\n".join([cut("const ERA_NAMES = ", ";\n"), cut("function titleCase(", "\n")] + [
            cut("function " + name + "(", "\n}\n") for name in (
                "repairedThing", "itemName", "itemPlainName", "formationName", "itemNote", "yieldWords",
                "formationStrength", "formationUpkeep", "empireGreatWorks", "spyPosts", "routeYields", "routePays", "listInWords", "onTeam", "teamOf", "trackLabel", "enemiesInWords",
                "fdMonogram", "ribbonTag", "empireClimate", "dealWords", "empireHistory")])
        done = subprocess.run([NODE, "-e", LATE_SCREEN_SCENARIOS.replace("__CODE__", code)],
                              capture_output=True, text=True, timeout=60)
        self.assertEqual(done.returncode, 0, done.stderr.strip()[-3000:])
        self.assertIn("late screen checks passed", done.stdout)

    def test_the_figures_a_choice_names_are_the_engine_s(self):
        page = "\n".join((ASSETS / name).read_text(encoding="utf-8") for name in ("app_moments.js", "app_setup.js"))

        def table(name):
            text = page[page.index(f"const {name} = {{"):]
            return text[:text.index("};")]

        engine = (REPO / "src/game.rs").read_text(encoding="utf-8")
        engine = engine[engine.index("fn casus_belli_profile("):]
        wars = {kind: round(100 * float(part)) for kind, part in re.findall(
            r'id: "(\w+)",\s*declaration_multiplier: ([\d.]+)', engine[:engine.index("Some(profile)")])}
        del wars["joint_war"]  # agreed with a partner, never declared from this list
        self.assertEqual({kind: int(cost) for kind, cost in re.findall(r"(\w+): (\d+)", table("WAR_GRIEVANCES"))}, wars)
        rules = (REPO / "src/game/city/competitions.rs").read_text(encoding="utf-8")
        points = dict(re.findall(r'kind: "(EMERGENCY_\w+)",\s*diplomatic_victory_points: (\d+)', rules))
        self.assertEqual(len(points), 6)
        self.assertEqual(dict(re.findall(r'(EMERGENCY_\w+): \[".*", (\d+)\]', table("COMPETITION_SCORES"))), points)

    def test_a_choice_says_what_it_does_and_costs(self):
        source = "\n".join((ASSETS / name).read_text(encoding="utf-8") for name in ("app.js", "app_moments.js"))
        setup = (ASSETS / "app_setup.js").read_text(encoding="utf-8")

        def block(start):
            text = source[source.index(start):]
            return text[:text.index("\n}\n") + 3]

        def line(start):
            return next(row for row in source.splitlines() if row.startswith(start))

        words = (REPO / "src/game/congress/words.rs").read_text(encoding="utf-8")
        table = {row[0]: row[1:] for row in re.findall(r'\(\s*"(\w+)",\s*"([^"]+)",\s*"([^"]+)",\s*\)', words)}
        self.assertEqual(len(table), 19)
        dedications = json.loads((REPO / "data/dedications.json").read_text(encoding="utf-8"))
        code = "\n".join([line("function titleCase("), block("function escapeAttr("), block("function boostArticle("),
                          block("function dealWords("), line("const congressTarget"), block("function congressWords("),
                          line("const congressPicks"), block("function pickBallot("), block("function congressBallots("),
                          source[source.index("const WAR_GRIEVANCES"):source.index("// The turns a technology or civic takes")],
                          block("function tradeItemIcon("), block("function dealTerms("),
                          setup[setup.index("// One more than half"):setup.index("function emergencyRow(")],
                          setup[setup.index("// What calling a Special Session"):setup.index("// What each World Congress competition")],
                          setup[setup.index("// What each World Congress competition"):setup.index("function competitionRow(")],
                          block("function congressLaws("), block("function dedicationWords("),
                          source[source.index("const SPY_RANKS"):]])
        done = subprocess.run([NODE, "-e", CHOICE_SCENARIOS.replace(
            "__RULES__", json.dumps({"congress_words": table, "dedications": dedications, "names": {}}))
            .replace("__CODE__", code)], capture_output=True, text=True, timeout=60)
        self.assertEqual(done.returncode, 0, done.stderr.strip())
        self.assertIn("choice checks passed", done.stdout)


CHOICE_SCENARIOS = r"""
const RULES = __RULES__;
let drawn = 0;
const drawSide = () => { drawn++; }, drawTurnLoop = () => { drawn++; };
const vote = (resolution, choice, votes, cost) => ({type: "congress_vote", resolution, choice, votes, cost});
const state = {turn: 61, player: 0, me: {age: "heroic"}, players: [{civ: "Rome"}, {civ: "Mali"}], cities: [{id: 4, name: "Gao"}],
  pending_emergencies: [{id: 7, kind: "send_aid", target: 1}],
  congress: {resolutions: [{id: "patronage", title: "Patronage"}, {id: "border_control_treaty", title: "Border Control Treaty"},
    {id: "emergency:7", title: "Aid Request"}]},
  active_congress_effects: [{resolution: "trade_policy", outcome: "B", target: "1", expires: 70},
    {resolution: "patronage", outcome: "A", target: "general", expires: 61}],
  legal_actions: ["A:general", "A:admiral", "B:general", "B:admiral"].map(c => vote("patronage", c, 3, 30))
    .concat(["A:0", "A:1", "B:0", "B:1"].map(c => vote("border_control_treaty", c, 3, 30)),
      ["A:support", "B:oppose"].map(c => vote("emergency:7", c, 3, 30)))};
const legalFor = type => state.legal_actions.filter(action => action.type === type);
const PROMISE_WORDS = {}, RESOURCE_PICTOGRAM = {}, compactStat = String;
const key = pos => pos.join(","), TMAP = new Map([["3,4", {district: "campus"}], ["3,5", {}]]);
const empireAct = (action, label) => `<button>${label}</button>`;
__CODE__
const eq = (actual, wanted, note) => {
  if (JSON.stringify(actual) !== JSON.stringify(wanted))
    throw new Error(`${note}: got ${JSON.stringify(actual)}, wanted ${JSON.stringify(wanted)}`);
};
const has = (text, part) => { if (!text.includes(part)) throw new Error(`missing ${part} in ${text}`); };
// The engine counts a Spy's level from 0, the game from 1.
eq(spyRank({level: 0}), "Level 1 of 4 · Recruit", "a new Spy");
eq(spyRank({level: 1}), "Level 2 of 4 · Agent", "a Spy with one success");
// A mission says its odds, its length and what it does; a Counterspy says where.
const siphon = spyMissionRow({mission: "siphon_funds", target: [3, 5], turns: 4, odds: .7234});
has(siphon, "72% to succeed · 4 turns."); has(siphon, "Steals the Gold");
has(spyMissionRow({mission: "counterspy", target: [3, 4], turns: 8, odds: null}), "Counterspy: Campus</button>");
has(spyMissionRow({mission: "counterspy", target: [3, 5], turns: 8, odds: null}), "<b>8 turns.</b>");
// A Spy that was seen says each way out and the turns home by it.
has(spyWay("city_center")[1], "4 turns"); has(spyWay("aerodrome")[1], "1 turn");
if (spyWay("aerodrome")[1].includes("1 turns")) throw new Error("one turn is a turn");
has(spyWayOut({type: "spy_escape", spy: 3, by: "harbor"}), spyWay("harbor")[0]);
// Who pays whom, from this seat, whoever wrote the offer.
eq(dealWords({give_gold: 50}), "you pay them 50 Gold", "our offer");
eq(dealWords({give_gold: 50}, true), "they pay you 50 Gold", "a rival's offer");
eq(dealWords({demand: true, request_gold: 120}, true),
  "a demand, with nothing in return · you pay them 120 Gold", "a rival's demand");
eq(dealWords({request_gpt: 4, open_borders: true}, true),
  "their borders open to your units · you pay them 4 Gold a turn for 30 turns", "gold per turn");
// What a war costs in Grievances, from the engine's own figures.
has(warWords("surprise_war", {id: 1}), "They gain 150 Grievances against you, their allies up to half");
eq(warWords("formal_war", {id: 1}), "They gain 100 Grievances against you. A surprise war gives them 150", "a Formal War");
has(warWords("liberation_war", {id: 1}), "no Grievances against you");
has(warWords("surprise_war", {is_minor: true, suzerain: 1}), "Its Suzerain (Mali) gains 100 Grievances against you");
has(warWords("surprise_war", {is_minor: true, suzerain: null}), "Every civilization with an Envoy there gains 50");
has(denounceWords(), "From 5 turns later you may declare a Formal War");
// One luxury for 30 turns, never "1 Amber x30"; a Great Work by its own name.
const terms = dealTerms({gold_per_turn: 5, resources: {amber: 1}, great_works: {writing: 2, relic: 1}, open_borders: true}, "get").join("");
has(terms, "5 Gold a turn for 30 turns"); has(terms, "1 Amber for 30 turns"); has(terms, "2 Great Works of Writing");
has(terms, "1 Relic<"); has(terms, "Open Borders for 30 turns");
// A ballot says what each side does and what the votes cost, and starts free.
let ballots = congressBallots();
has(ballots, "Double points toward every Great General.");
has(ballots, "No points toward any Great General.");
has(ballots, "Each new district of Rome takes the land around it");
has(ballots, "1 vote · free"); has(ballots, "2 votes · 10 Favor"); has(ballots, "3 votes · 30 Favor");
has(ballots, "Aid Request: Mali"); has(ballots, "<b>Support</b> It goes ahead");
has(ballots, "and you take part. Score: 200 for each Send Aid project"); has(ballots, "earns 2 Diplomatic Victory Points.");
// A vote for an Emergency says it means war, and how that war is won.
const asked = (kind, more) => supportWords("emergency:9", {id: 9, kind, target: 1, city: 4, ...more});
eq(asked("military"), "It goes ahead if this side wins. You then go to war with Mali, unless a peace treaty holds, " +
  "and win if Mali loses Gao in time.", "a Military Emergency");
has(asked("nuclear"), "win if Mali loses its Capital, Gao, in time.");
has(sessionWords({kind: "betrayal", target: 1, city: 4}), "go to war with Mali and win if Mali loses its Capital, Gao, in time.");
has(sessionWords({kind: "send_aid", target: 0}), "compete to send you Gold.");
eq(asked("religious", {religion: "islam"}), "It goes ahead if this side wins, and you take part. " +
  "You win once Gao has spent more than half of the time without Islam as its religion.", "a Religious Emergency");
eq(asked("send_aid", {target: 0}), "It goes ahead if this side wins.", "a request of one's own");
has(supportWords("competition:EMERGENCY_WORLD_GAMES"), "50 for each Train Athletes project");
has(ballots, "&quot;votes&quot;:1"); eq(ballots.includes("&quot;votes&quot;:3"), false, "no vote spends Favor unasked");
pickBallot("patronage", "target", "admiral"); pickBallot("patronage", "votes", "3");
ballots = congressBallots();
has(ballots, "Double points toward every Great Admiral.");
has(ballots, "&quot;choice&quot;:&quot;B:admiral&quot;,&quot;votes&quot;:3"); eq(drawn, 4, "both panels are redrawn");
// Only what still holds is in force.
eq(congressLaws().map(law => [law.title, law.turns, law.words]), [["Trade Policy", 9,
  "Trade Routes between Mali and other civilizations end, and no new ones may start."]], "in force");
// A Golden or Heroic Age gives the bonus, any other Era Score.
eq(dedicationWords("monumentality"), RULES.dedications.monumentality.golden, "a Heroic Age");
state.me.age = "dark"; eq(dedicationWords("monumentality"), RULES.dedications.monumentality.normal, "a Dark Age");
console.log("choice checks passed");
"""


CULTURE_RANK_SCENARIOS = r"""
__FIGURES__
__COMPACT__
const victoryMetric = (player, road) => player.victories[road];
const reportedTurn = () => 2;
const track = {id:"culture"}, tieField = "civics";
const seat = (id, tourists, target, civics, progress) =>
  ({id, score:0, victories:{culture:{tourists, target, civics, civic_total:50, progress}}});
const order = contenders => {
__RANKED__
  return ranked.map(player => player.id);
};
const eq = (actual, wanted, note) => {
  if (JSON.stringify(actual) !== JSON.stringify(wanted))
    throw new Error(`${note}: got ${JSON.stringify(actual)}, wanted ${JSON.stringify(wanted)}`);
};
// The row prints what the game prints, and the heading names what is counted.
eq(victoryTrackerStats("culture", {tourists:34, target:87}), "34/87", "tourists over the tourists needed");
eq(victoryTrackerStats("culture", {tourists:1234, target:5678}), "1.2k/5.7k", "long counts are compacted");
eq(victoryTrackerStats("culture", {}), "0/1", "a seat with no figures yet");
eq(victoryTrackerSubheading("culture"), "<span>Civics</span><span>Tourists</span>", "the heading");
// Nearest its own bar leads, not the larger crowd.
eq(order([seat(0, 60, 120, 9, 50), seat(1, 40, 50, 3, 80)]), [1, 0], "the ratio outranks the count");
// One tourist against a far bar rounds to 0.0% on the meter. It still leads a
// seat with none, whatever that seat's civics.
eq(order([seat(0, 0, 10, 30, 0), seat(1, 1, 3000, 5, 0)]), [1, 0], "counts decide under the rounding");
// The meter stops at a hundred; the ratio does not.
eq(order([seat(0, 101, 100, 40, 100), seat(1, 150, 100, 2, 100)]), [1, 0], "past the bar");
// With no tourists anywhere the civics the left meter draws keep the order.
eq(order([seat(0, 0, 1, 4, 0), seat(1, 0, 1, 11, 0), seat(2, 0, 1, 7, 0)]), [1, 2, 0], "civics break a tie");
// Every other path still ranks on its meter and prints what it printed.
eq(victoryLead("science", {progress:45, tourists:9, target:1}), 45, "other paths rank on progress");
eq(victoryTrackerStats("science", {projects:1, project_target:4, techs:30, tech_total:77}), "1/4", "launches");
eq(victoryTrackerStats("religious", {converted:2, target:5}), "2/5", "religious");
eq(victoryTrackerStats("diplomatic", {points:7}), "7/20", "diplomatic");
eq(victoryTrackerStats("domination", {capitals:1, target:6}), "1/6", "domination");
eq(victoryTrackerStats("score", {points:412}), "412", "score");
console.log("culture rank checks passed");
"""


@unittest.skipUnless(NODE, "no node on this host; CI runners have one")
class CultureIsLedOnTouristsOverTheTouristsNeeded(unittest.TestCase):
    """Operator, 2026-11-15: the culture path should read "tourists / required
    tourists to win" like the game, sorted "by whoever is leading this ratio".
    It printed a bare tourist count under "Tourism" and ranked on the meter's
    percent, which is rounded to a tenth and stops at a hundred."""

    def test_the_rows_and_their_order(self):
        source = (ASSETS / "app.js").read_text(encoding="utf-8")
        figures = source[source.index("function victoryValue("):
                         source.index("function victoryDescription(")]
        compact = source[source.index("function compactStat("):]
        compact = compact[:compact.index("\n}\n") + 3]
        overview = source[source.index("function playerHudOverview()"):]
        overview = overview[:overview.index("\n}\n")]
        ranked = overview[overview.index("const ranked = [...contenders]"):]
        ranked = ranked[:ranked.index("      });\n") + len("      });")]
        # The tracker's own comparator is what runs below, not a copy of it.
        self.assertIn("victoryLead(track.id, bm) - victoryLead(track.id, am)", ranked)
        script = (CULTURE_RANK_SCENARIOS.replace("__FIGURES__", figures)
                  .replace("__COMPACT__", compact).replace("__RANKED__", ranked))
        done = subprocess.run([NODE, "-e", script], capture_output=True, text=True, timeout=60)
        self.assertEqual(done.returncode, 0, done.stderr.strip())
        self.assertIn("culture rank checks passed", done.stdout)


@unittest.skipUnless(NODE, "no node on this host; CI runners have one")
class ScienceExpeditionSpeed(unittest.TestCase):
    def test_each_row_shows_its_rate_from_the_launch_turn(self):
        source = (ASSETS / "app.js").read_text(encoding="utf-8")
        figures = source[source.index("function victoryMeter("):
                         source.index("const DEFAULT_VICTORY_LEADERS = 3;")]
        compact = source[source.index("function compactStat("):]
        script = figures + compact[:compact.index("\n}\n") + 3] + r"""
const assert = require("node:assert/strict");
const flight = {projects:4, project_target:4, distance:0, distance_target:30, speed:1};
const row = changes => victoryTrackerStats("science", {...flight, ...changes}).replace(/<[^>]+>/g, "");
assert.equal(row({projects:3}), "3/4");
assert.equal(row({}), "1LYpT 0/30ly");
assert.equal(row({distance:18, speed:3.5}), "3.5LYpT 18/30ly");
assert.equal(row({speed:0}), "0LYpT 0/30ly");
assert.match(victoryDescription("science", {...flight, speed:3.5}), /3\.5 light-years per turn/);
for (const speed of [undefined, null, NaN, Infinity, -1])
  assert.equal(row({speed}), "0/30ly");
const mars = {...flight, projects:5, project_target:5, speed:0};
assert.equal(row(mars), "5/5");
assert.match(victoryMeter("science", mars), /victory-dots/);
assert.doesNotMatch(victoryDescription("science", mars), /light-years/);
"""
        done = subprocess.run([NODE, "-e", script], capture_output=True, text=True, timeout=20)
        self.assertEqual(done.returncode, 0, done.stderr.strip())


DOMINATION_ROW_SCENARIOS = r"""
__FIGURES__
__COMPACT__
const victoryMetric = (player, road) => player.victories[road];
let turn = 2;
const reportedTurn = () => turn;
const seat = (id, capitals, cities, score = 0) => ({id, score, victories:{domination:
  {capitals, target:6, cities, city_total:40, progress:100 * capitals / 6}}});
const order = contenders => {
  const track = {id:"domination"};
__TIE__
__RANKED__
  return ranked.map(player => player.id);
};
const eq = (actual, wanted, note) => {
  if (JSON.stringify(actual) !== JSON.stringify(wanted))
    throw new Error(`${note}: got ${JSON.stringify(actual)}, wanted ${JSON.stringify(wanted)}`);
};
const metric = {capitals:2, target:6, cities:9, city_total:36, progress:33.3};
// The meter is cities out of every city on the map; the figure is capitals.
eq(victoryMeterFill("domination", metric), 25, "the meter is the share of the map's cities");
eq(victoryMeter("domination", metric, victoryMeterFill("domination", metric)),
   '<div class="victory-meter"><b style="width:25%"></b></div>', "one whole meter");
// The row prints that share as a column of its own, left of the capitals.
eq(victoryTrackerStats("domination", metric), '<i class="victory-share">25%</i>2/6',
   "the share of the map's cities, then capitals held over capitals in the game");
eq(victoryValue("domination", metric), "2/6", "the dossier's figure is still the capitals alone");
// It is blank on turn 1 and starts on turn 2.
turn = 1;
eq(victoryTrackerStats("domination", metric), "2/6", "turn 1 prints the capitals alone");
eq(victoryCityShare(metric), "", "turn 1 is blank");
eq(victoryCityShare(metric, 2), "25%", "turn 2 starts the column");
turn = 2;
eq(victoryCityShare({cities:1, city_total:15}), "7%", "a whole percent");
eq(victoryCityShare({city_total:15}), "0%", "a civilization that holds no city");
eq(victoryCityShare({cities:15, city_total:15}), "100%", "every city on the map");
// A seat that has not met everyone knows of too few cities: each it has not met
// counts as one, and the share is the most it can be. It once read 100%.
const alone = {capitals:1, target:6, cities:2, city_total:2, unmet:14, progress:16.7};
eq(victoryCityShare(alone), "\u226413%", "two cities known, fourteen more at the least");
eq(victoryMeterFill("domination", alone), 12.5, "and the meter with it");
eq(victoryDescription("domination", alone),
   "2 of at least 16 cities on the map (one counted for each of the 14 not met yet) · " +
   "1 of 6 original capitals controlled, their own counted", "and the hover");
eq(victoryCityShare({...metric, unmet:0}), "25%", "everyone met");
eq(victoryCityShare({capitals:3, target:6, progress:50}), "", "an older frame has no share to print");
eq(victoryTrackerStats("domination", {capitals:3, target:6, progress:50}), "3/6", "nor a column for it");
// Religion prints the spread of the faith, not the ownership of cities or
// the percent of civilizations converted. The meter and civ count stay put.
const religion = {converted:1, target:4, cities_following:8, city_total:36, progress:25};
eq(victoryTrackerStats("religious", religion), '<i class="victory-share">22%</i>1/4', "religious city share");
eq(victoryTrackerSubheading("religious"), "<span>Cities</span><span>Civs</span>", "religious headings");
eq(victoryDescription("religious", religion),
   "8 of 36 cities follow its religion · 1 of 4 civilizations converted", "religious hover");
eq(victoryReligionCityShare(religion, 1), "", "religious share starts on turn 2");
eq(victoryReligionCityShare({...religion, cities_following:0}), "0%", "no cities follow yet");
eq(victoryReligionCityShare({...religion, cities_following:36}), "100%", "every city follows");
eq(victoryReligionCityShare({...religion, cities_following:37}), "", "incomplete mirror");
for (const city_total of [undefined, null, 0]) {
  eq(victoryTrackerStats("religious", {...religion, city_total}), "1/4", "unknown or empty world");
}
eq(victoryTrackerStats("religious", {...religion, cities_following:undefined}), "1/4", "unknown numerator");
eq(victoryTrackerSubheading("domination"), "<span>Cities</span><span>Capitals</span>", "the heading");
eq(victoryDescription("domination", metric),
   "9 of 36 cities on the map · 2 of 6 original capitals controlled, their own counted", "the hover");
// A civilization with no city yet, and a map with none.
eq(victoryMeterFill("domination", {capitals:1, target:6, city_total:12, progress:16.7}), 0, "no city");
eq(victoryMeterFill("domination", {capitals:1, target:6, cities:0, city_total:0, progress:16.7}), 16.7,
   "an empty map has no share to draw");
// A frame recorded before the server counted cities keeps its capitals meter.
eq(victoryMeterFill("domination", {capitals:3, target:6, progress:50}), 50, "an older frame");
eq(victoryDescription("domination", {capitals:3, target:6}),
   "3 of 6 original capitals controlled, their own counted", "an older frame's hover");
// A team wins together, and these three figures are the whole team's.
eq(victoryDescription("domination", metric, true),
   "9 of 36 cities on the map · 2 of 6 original capitals held by its team, its own included", "a team's capitals");
eq(victoryDescription("religious", religion, true),
   "8 of 36 cities follow its religion · 1 of 4 rival civilizations converted by its team", "a team's conversions");
eq(victoryDescription("score", {points:1700}, true).split(" wins")[0],
   "1.7k points for its whole team · the highest team score at the turn limit", "a team's score");
eq(victoryDescription("score", {points:571}).split(" wins")[0],
   "571 points · the highest score at the turn limit", "and one civilization's");
// Every other path's meter is its progress, as before.
eq(victoryMeterFill("religious", religion), 25, "religious meter still tracks converted civilizations");
eq(victoryMeterFill("score", {points:400, progress:61.5}), 61.5, "score");
// Capitals lead. Level on capitals, the larger empire stands first.
eq(order([seat(0, 1, 12), seat(1, 2, 3), seat(2, 1, 5)]), [1, 0, 2], "capitals, then cities");
eq(order([seat(0, 1, 4, 90), seat(1, 1, 4, 300), seat(2, 1, 7)]), [2, 1, 0], "then score");
console.log("domination row checks passed");
"""


@unittest.skipUnless(NODE, "no node on this host; CI runners have one")
class DominationShowsCitiesOnItsMeterAndCapitalsBesideIt(unittest.TestCase):
    """Operator, 2026-11-19: "domination in victory tracker should track cities
    and capitals. bar can show cities by percent of cities on the map. on the
    right should be capitals count N/total". The meter had drawn the capitals
    the figure already printed, so it stood still for most of a game.

    Operator, 2026-11-19, later: "lets add a short city col to the left of
    capitalis. this col can list the percent of all cities on the map
    (including city states) that belong to the civ. should be left blank on
    turn 1 and start on turn 2."""

    def test_the_meter_the_figure_and_the_order(self):
        source = (ASSETS / "app.js").read_text(encoding="utf-8")
        figures = source[source.index("function victoryMeterFill("):
                         source.index("const DEFAULT_VICTORY_LEADERS = 3;")]
        compact = source[source.index("function compactStat("):]
        compact = compact[:compact.index("\n}\n") + 3]
        overview = source[source.index("function playerHudOverview()"):]
        overview = overview[:overview.index("\n}\n")]
        tie = overview[overview.index("    const tieField = "):]
        tie = tie[:tie.index("\n") + 1]
        ranked = overview[overview.index("const ranked = [...contenders]"):]
        ranked = ranked[:ranked.index("      });\n") + len("      });")]
        # Both places a path's meter is drawn take their fill from one rule.
        self.assertEqual(source.count("victoryMeterFill(track.id, metric)"), 2)
        script = (DOMINATION_ROW_SCENARIOS.replace("__FIGURES__", figures)
                  .replace("__COMPACT__", compact).replace("__TIE__", tie)
                  .replace("__RANKED__", ranked))
        done = subprocess.run([NODE, "-e", script], capture_output=True, text=True, timeout=60)
        self.assertEqual(done.returncode, 0, done.stderr.strip())
        self.assertIn("domination row checks passed", done.stdout)


HUD_WINDOW_SCENARIOS = r"""
const SPEC = false;
__CONSTS__
const stubHud = {style:{getPropertyValue:() => ""}};
const document = {getElementById:id => id === "maparea" ? {clientHeight:900} : ribbonHost};
const getComputedStyle = () => ({getPropertyValue:() => ""});
const playerHudRowPitch = () => 32;
let ribbonHost = null;
__BLOCK__
const eq = (actual, wanted, note) => {
  if (JSON.stringify(actual) !== JSON.stringify(wanted))
    throw new Error(`${note}: got ${JSON.stringify(actual)}, wanted ${JSON.stringify(wanted)}`);
};
const seats = n => Array.from({length:n}, (_, id) => ({id}));
const keys = majors => new Map(majors.map(p => [p.id, "s" + p.id]));
const plan = (n, scrollTop, clientHeight, locked = [], open = -1, cityRows = 0) => {
  const majors = seats(n);
  ribbonHost = {querySelector:() => clientHeight === null ? null : {scrollTop, clientHeight}};
  return {majors, w:planPlayerHudWindow(majors, keys(majors),
    new Set(locked.map(id => "s" + id)), open >= 0 ? majors[open] : null, cityRows)};
};
const built = ({majors, w}) => majors.map((p, i) => w.built(i) ? i : -1).filter(i => i >= 0);
// A stock-sized table is never windowed: every row stays real.
eq(plan(30, 0, 300).w, null, "thirty seats keep every row");
// A hundred seats at the top: what shows, plus eight rows of overscan.
const top = plan(100, 0, 320);
eq(built(top), Array.from({length:19}, (_, i) => i), "first rows");
// One spacer per unbuilt run, spanning exactly the rows it replaces.
eq(top.majors.map((p, i) => top.w.built(i) ? "" : top.w.gap(i)).join("").match(/span (\d+)/g),
   ["span 81"], "spacer spans the rest of the table");
const middle = plan(100, 1600, 320);
const seatsOf = built(middle);
eq(seatsOf[0], 42, "eight above row 50");
eq(seatsOf[seatsOf.length - 1], 68, "eight below");
const gaps = middle.majors.map((p, i) => middle.w.built(i) ? "" : middle.w.gap(i)).join("").match(/span (\d+)/g);
eq(gaps, ["span 42", "span 31"], "a spacer either side");
// A locked row exists wherever the table is scrolled, so it can hold at an edge.
eq(built(plan(100, 0, 320, [54])).includes(54), true, "locked row is built");
// An open city list hangs under its seat: the rows below read back through it.
const listed = plan(100, 0, 320, [], 2, 40);
eq(built(listed).includes(2), true, "open seat is built");
eq(built(listed).slice(-1)[0], 10, "the list fills the view, so overscan stops short of the rows under it");
const deep = plan(100, 1600, 320, [], 2, 20);
eq(built(deep).filter(i => i > 2)[0], 22, "the list's rows shift every later seat");
// Scrolling near the edge of what exists asks for more; inside it does not.
const live = plan(100, 0, 320);
eq(live.w.stale({scrollTop:0, clientHeight:320}), false, "top of a fresh window");
eq(live.w.stale({scrollTop:15 * 32, clientHeight:320}), true, "two rows from the unbuilt part");
// The masthead opens on six rows (operator 2026-12-13: all of a six-player
// world, the top six of a larger one), in whole rows and never more than its
// share of the map. Before a table is drawn its chrome is the 50px guess.
eq(playerHudSeatHeight(100, 900), 242, "six rows and the guessed chrome");
eq(playerHudSeatHeight(8, 900), 242, "a longer table scrolls past the sixth row");
// Once the drawn table is read, the last row ends at the masthead's edge.
playerHudChrome = 32;
eq(playerHudSeatHeight(6, 900), 224, "six seats, every one showing, no room past the sixth row");
eq(playerHudSeatHeight(7, 900), 224, "seven seats open on the top six");
eq(playerHudSeatHeight(12, 900), 224, "twelve seats open on six rows");
eq(playerHudSeatHeight(4, 900), 160, "four seats end under the fourth row");
eq(playerHudSeatHeight(3, 900), 128, "three seats take three rows");
eq(playerHudSeatHeight(6, 500), 192, "a short map keeps its share: five whole rows of the six");
eq(playerHudSeatHeight(100, 300), 106, "down to the two-seat floor");
console.log("hud window checks passed");
"""


TURN_GAUGE_SCENARIOS = r"""
let state = {};
__CLOCK__
const eq = (actual, wanted, note) => {
  if (JSON.stringify(actual) !== JSON.stringify(wanted))
    throw new Error(`${note}: got ${JSON.stringify(actual)}, wanted ${JSON.stringify(wanted)}`);
};
const rise = () => {
  const fill = /style="--rise:([\d.]+)%"/.exec(turnGauge());
  return fill ? +fill[1] : null;
};
// The operator's two ends: the bottom on turn 1 of 250, the top on turn 250.
state = {turn:1, turn_limit:250}; eq(rise(), 0, "turn 1 of 250");
state = {turn:250, turn_limit:250}; eq(rise(), 100, "the last turn");
// A server that sends only max_turns is read the way the turn plate reads it.
state = {turn:126, max_turns:251}; eq(rise(), 50, "halfway");
// It rises on every turn of the game and never falls.
let last = -1;
for (let turn = 1; turn <= 250; turn++) {
  state = {turn, turn_limit:250};
  const now = rise();
  if (!(now > last)) throw new Error(`turn ${turn} stands at ${now}, no higher than ${last}`);
  last = now;
}
// A score game is settled on the wrap out of its final turn: the bar reads the
// turn it was won on, and nothing takes it past the top or under the bottom.
state = {turn:251, victory_turn:250, turn_limit:250}; eq(rise(), 100, "a finished game");
state = {turn:300, turn_limit:250}; eq(rise(), 100, "past the cap");
state = {turn:0, turn_limit:250}; eq(rise(), 0, "before the first turn");
// A game won early stops where it was won.
state = {turn:181, victory_turn:180, turn_limit:250}; eq(rise(), 71.89, "won on turn 180");
// No cap, nothing to rise toward: no bar at all.
state = {turn:40, turn_limit:null, max_turns:250}; eq(turnGauge(), "", "an uncapped world");
state = {turn:40, turn_limit:100000}; eq(turnGauge(), "", "a cap nobody reaches");
state = {turn:1, turn_limit:1}; eq(turnGauge(), "", "a one-turn world");
// It says which turn it stands on, to a pointer and to a screen reader.
state = {turn:37, turn_limit:250};
for (const part of ['title="Turn 37 of 250"', 'role="progressbar"', 'aria-valuemin="1"',
                    'aria-valuemax="250"', 'aria-valuenow="37"', 'data-key="turn-gauge"'])
  if (!turnGauge().includes(part)) throw new Error(`the bar does not carry ${part}: ${turnGauge()}`);

// The scale. Both copies, the dim one for the track and the dark one for the
// gold, carry the same figures at the same heights.
const scales = () => {
  const found = [...turnGauge().matchAll(/<span class="turn-gauge-scale( lit)?" aria-hidden="true">(.*?)<\/span>/g)];
  eq(found.map(copy => copy[1] || ""), ["", " lit"], "one dim copy, then one lit");
  eq(found[0][2], found[1][2], "the two copies agree");
  return [...found[0][2].matchAll(/<b class="([a-z ]+)"(?: style="bottom:([\d.]+)%")?>([^<]+)<\/b>/g)]
    .map(([, kind, at, text]) => ({kind, at:at === undefined ? null : +at, text}));
};
const figures = cap => { state = {turn:1, turn_limit:cap}; return scales().map(mark => mark.text); };
// The cap comes first, under the top of the bar and at no height of its own.
state = {turn:1, turn_limit:250};
eq(scales()[0], {kind:"cap", at:null, text:"250"}, "the cap");
eq(figures(250), ["250", "50", "100", "150", "200"], "a 250-turn game");
eq(scales().slice(1).map(mark => mark.kind), ["minor", "major", "minor", "major"], "every other figure is a major one");
// A figure stands exactly where the bar stands on that turn.
for (const mark of scales().slice(1)) {
  state = {turn:+mark.text, turn_limit:250};
  eq(rise(), mark.at, `the bar on turn ${mark.text} against its line`);
}
eq(figures(500), ["500", "100", "200", "300", "400"], "Standard speed");
eq(figures(180), ["180", "50", "100", "150"], "a 180-turn score game");
// 300 of 330 would sit under the cap's own figure.
eq(figures(330), ["330", "100", "200"], "Quick speed");
eq(figures(60), ["60", "10", "20", "30", "40", "50"], "a short Tactics battle");
eq(figures(2), ["2"], "two turns have no round turn between them");
// Four figures do not fit the bar at full size: thousands are written short,
// and a long figure is marked to be set smaller.
eq(figures(1500), ["1.5k", "250", "500", "750", "1k", "1.25k"], "Marathon");
state = {turn:1, turn_limit:1500};
eq(scales().map(mark => mark.kind.includes("long")), [true, false, false, false, false, true], "long figures");
// Never more figures than the bar has room for, at any cap.
for (let cap = 2; cap <= 3000; cap++) {
  const marks = turnGaugeMarks(cap);
  if (marks.length > 6) throw new Error(`cap ${cap} draws ${marks.length} figures`);
  for (const mark of marks)
    if (!(mark.at >= .08 && mark.at <= .9)) throw new Error(`cap ${cap} puts ${mark.turn} at ${mark.at}`);
}
console.log("turn gauge checks passed");
"""


@unittest.skipUnless(NODE, "no node on this host; CI runners have one")
class AGoldBarRisesUpTheVictoryTrackerWithTheTurn(unittest.TestCase):
    """Operator, 2026-11-23: "on the left side of the victory tracker, add a
    rising gold bar. starts at the bottom when turn is 1 of 250 and rises
    throughout the game. tasteful. not too big." Then, of the three-pixel bar
    that made: "wider please. like 6mm wide-ish, with a bit for labels and
    such". """

    def test_the_bar_stands_where_the_turn_is(self):
        source = (ASSETS / "app.js").read_text(encoding="utf-8")
        clock = source[source.index("function reportedTurn("):
                       source.index("function victoryMeterFill(")]
        self.assertIn("function turnGauge()", clock)
        self.assertIn("function turnGaugeMarks(cap)", clock)
        done = subprocess.run([NODE, "-e", TURN_GAUGE_SCENARIOS.replace("__CLOCK__", clock)],
                              capture_output=True, text=True, timeout=60)
        self.assertEqual(done.returncode, 0, done.stderr.strip())
        self.assertIn("turn gauge checks passed", done.stdout)

    def test_it_is_the_trackers_own_left_column(self):
        source = (ASSETS / "app.js").read_text(encoding="utf-8")
        overview = source[source.index("function playerHudOverview()"):]
        overview = overview[:overview.index("\n}\n")]
        # Drawn once, inside the tracker's box and outside the rail that
        # scrolls, so the paths cannot carry it away.
        self.assertEqual(source.count("turnGauge()"), 2)
        region = overview.index('<section class="hud-region victory-region"')
        gauge = overview.index("turnGauge() +")
        rail = overview.index('<div class="hud-rail"')
        self.assertLess(region, gauge)
        self.assertLess(gauge, rail)
        page = INDEX.read_text(encoding="utf-8")
        style = page[page.index("  #victoryhud > .victory-region {\n    display: grid;"):]
        style = style[:style.index("  @media (prefers-reduced-motion: reduce) {\n    .turn-gauge {")]
        # The bar's column is as wide as the bar and no wider without one; the
        # heading and the "Off" line span both columns, the bar and the rail
        # share the row under them.
        self.assertIn("grid-template-columns: auto minmax(0, 1fr);", style)
        self.assertIn("#victoryhud > .victory-region > .hud-region-bar { grid-area: 1 / 1 / 2 / -1; }", style)
        self.assertIn("#victoryhud > .victory-region > .victory-off-note { grid-area: 2 / 1 / 3 / -1; }", style)
        self.assertIn("#victoryhud > .victory-region > .hud-rail { grid-area: 3 / 2; }", style)
        gauge_rule = style[style.index("  .turn-gauge {"):]
        gauge_rule = gauge_rule[:gauge_rule.index("}")]
        self.assertIn("grid-area: 3 / 1;", gauge_rule)
        # A folded tracker folds the bar away with its paths.
        self.assertIn("#victoryhud.victory-collapsed .turn-gauge { display: none; }", style)

    def test_six_millimetres_of_bar_come_off_the_map(self):
        source = (ASSETS / "app.js").read_text(encoding="utf-8")
        page = INDEX.read_text(encoding="utf-8")
        gauge_rule = page[page.index("  .turn-gauge {"):]
        gauge_rule = gauge_rule[:gauge_rule.index("}")]
        # 30px is six millimetres on the operator's 16-inch screen, which
        # draws 1728 points across 345 mm.
        width = re.search(r"\bwidth: (\d+)px;", gauge_rule)
        gap = re.search(r"margin: 2px (\d+)px 2px 0;", gauge_rule)
        self.assertEqual(width.group(1), "30")
        self.assertAlmostEqual(int(width.group(1)) / (1728 / 345), 6, delta=.25)
        # The panel is wider by exactly the bar and its gap, so the paths keep
        # the width they had before there was a bar.
        column = re.search(r"\nconst TURN_GAUGE_COLUMN = (\d+);", source)
        self.assertEqual(int(column.group(1)), int(width.group(1)) + int(gap.group(1)))
        self.assertIn("const victoryWidth = Math.round(clampPanelDimension(width * .15, 156, 340)) + "
                      "TURN_GAUGE_COLUMN;", source)
        self.assertLess(source.index("const TURN_GAUGE_COLUMN"),
                        source.index("function syncResponsivePanelGeometry() {"))

    def test_the_gold_is_cut_at_the_turn_and_the_scale_reads_on_both_sides(self):
        page = INDEX.read_text(encoding="utf-8")

        def rule(selector):
            body = page[page.index(f"  {selector} {{"):]
            return body[:body.index("}")]
        # Gold, filled from the bottom up to the turn's height.
        fill = rule(".turn-gauge-fill")
        self.assertIn("var(--gold-bright)", fill)
        self.assertIn("linear-gradient(to top,", fill)
        self.assertIn("clip-path: inset(calc(100% - var(--rise, 0%)) 0 0 0);", fill)
        # The head is what there is of the bar on turn 1, and stays inside it
        # on the last turn.
        head = rule(".turn-gauge > i")
        self.assertIn("height: 2px;", head)
        self.assertIn("bottom: clamp(0px, calc(var(--rise, 0%) - 2px), calc(100% - 2px));", head)
        # The dim copy of the scale is cut off where the gold begins and the
        # dark copy where it ends, so no figure is drawn twice in one place.
        self.assertIn("clip-path: inset(0 0 var(--rise, 0%) 0);", rule(".turn-gauge-scale"))
        self.assertIn("clip-path: inset(calc(100% - var(--rise, 0%)) 0 0 0);", rule(".turn-gauge-scale.lit"))
        # Operator, 2026-11-27: "theres a white line that lags behind and
        # catches up to the rising gold bar. please fix so it stays aligned".
        # The gold, its head and the scale each glided on a transition of
        # their own, and the head's fell behind on a climb. Now the height is
        # the one thing that glides: it is a registered value, so it can, and
        # every part drawn at the turn reads it from the bar and has no
        # motion of its own to fall behind with.
        self.assertIn('\n  @property --rise { syntax: "<percentage>"; inherits: true; initial-value: 0%; }\n', page)
        self.assertIn("transition: --rise .45s ease-out;", rule(".turn-gauge"))
        for part in (".turn-gauge-fill", ".turn-gauge > i", ".turn-gauge-scale", ".turn-gauge-scale.lit"):
            self.assertNotIn("transition", rule(part), part)
        self.assertIn("  @media (prefers-reduced-motion: reduce) {\n    .turn-gauge { transition: none; }\n  }", page)
        # Both copies come after the head in the markup, so they paint over it.
        source = (ASSETS / "app.js").read_text(encoding="utf-8")
        gauge = source[source.index("function turnGauge() {"):]
        gauge = gauge[:gauge.index("\n}\n")]
        self.assertLess(gauge.index('<span class="turn-gauge-fill"></span><i></i>'),
                        gauge.index('<span class="turn-gauge-scale" aria-hidden="true">'))
        self.assertLess(gauge.index('<span class="turn-gauge-scale" aria-hidden="true">'),
                        gauge.index('<span class="turn-gauge-scale lit" aria-hidden="true">'))
        # A figure hangs under its line, which is the element's top edge
        # brought down to the height it was placed at.
        figure = rule(".turn-gauge-scale > b")
        self.assertIn("transform: translateY(100%);", figure)
        self.assertIn("border-top: 1px solid", figure)
        # A short bar keeps every other figure, a narrow tracker keeps a slim
        # bar with no scale.
        short = page[page.index("@container turn-gauge (max-height: 150px) {"):]
        self.assertIn(".turn-gauge-scale > b.minor { font-size: 0; }", short[:short.index("\n  }\n")])
        narrow = page[page.index("@container victory-region (max-width: 170px) {"):]
        narrow = narrow[:narrow.index("\n  }\n")]
        self.assertIn(".turn-gauge { width: 6px;", narrow)
        self.assertIn(".turn-gauge-scale { display: none; }", narrow)
        self.assertIn("container: victory-region / inline-size;", page)
        self.assertIn("container: turn-gauge / size;", rule(".turn-gauge"))


TURN_GAUGE_NEW_GAME_SCENARIOS = r"""
let state = {};
__CLOCK__
let bar = null;
const did = [];
const document = {querySelector: selector => { did.push(["find", selector]); return bar; }};
const standing = () => ({
  classList: {add: name => did.push(["hold", name]), remove: name => did.push(["release", name])},
  style: {setProperty: (name, value) => did.push(["put", name, value])},
  get offsetHeight() { did.push(["read"]); return 0; },
});
__SETTLE__
const eq = (actual, wanted, note) => {
  if (JSON.stringify(actual) !== JSON.stringify(wanted))
    throw new Error(`${note}: got ${JSON.stringify(actual)}, wanted ${JSON.stringify(wanted)}`);
};
const settled = world => { state = world; did.length = 0; settleTurnGauge(); return did.slice(); };
const found = ["find", "#victoryhud .turn-gauge"];
const at = rise => [found, ["hold", "turn-gauge-settling"], ["put", "--rise", rise], ["read"],
                    ["release", "turn-gauge-settling"]];
// The bar of the game that just ended is still in the document. It is put at
// the new game's turn while its motion is held off: the hold goes on before
// the turn is written, the layout is read while it is on, and only then does
// it come off.
bar = standing();
eq(settled({turn:1, turn_limit:250, seed:2}), at("0%"), "turn 1 of 250");
// A new game first seen a few turns in stands on that turn, not at the foot.
eq(settled({turn:3, turn_limit:250, seed:3}), at("0.8%"), "first seen on turn 3");
eq(settled({turn:126, max_turns:251, seed:4}), at("50%"), "a game wound back to its middle");
// The height is the one the redraw is about to write, to the figure.
state = {turn:181, victory_turn:180, turn_limit:250};
eq(settled(state)[2][2], /--rise:([\d.]+%)/.exec(turnGauge())[1], "the redraw's own height");
// A new game with no cap draws no bar: nothing is put anywhere, and the
// redraw takes the old bar away.
eq(settled({turn:1, turn_limit:null, seed:5}), [found], "an uncapped new game");
// A page's first world has no bar in the document yet.
bar = null;
eq(settled({turn:1, turn_limit:250, seed:6}), [found], "the first world");
console.log("turn gauge new game checks passed");
"""


@unittest.skipUnless(NODE, "no node on this host; CI runners have one")
class ANewGamesGoldBarStartsAtItsFirstTurn(unittest.TestCase):
    """Operator, 2026-11-24: "on civvis have gold bar immediately start at
    1/250 rather than a motion down", and then "between games that is". The
    bar glides to each new turn, so a new game began with it gliding down
    from where the last game ended."""

    def setUp(self):
        self.source = (ASSETS / "app.js").read_text(encoding="utf-8")
        self.clock = (ASSETS / "app_clock.js").read_text(encoding="utf-8")
        self.page = INDEX.read_text(encoding="utf-8")
        settle = self.clock[self.clock.index("function settleTurnGauge() {"):]
        self.settle = settle[:settle.index("\n}\n") + 3]

    def test_the_bar_is_put_at_the_new_games_turn_with_its_motion_held_off(self):
        gauge = self.source[self.source.index("function reportedTurn("):
                            self.source.index("function victoryMeterFill(")]
        script = (TURN_GAUGE_NEW_GAME_SCENARIOS.replace("__CLOCK__", gauge)
                  .replace("__SETTLE__", self.settle))
        done = subprocess.run([NODE, "-e", script], capture_output=True, text=True, timeout=60)
        self.assertEqual(done.returncode, 0, done.stderr.strip())
        self.assertIn("turn gauge new game checks passed", done.stdout)

    def test_it_happens_when_the_world_on_screen_is_a_new_one_and_before_the_redraw(self):
        # A new world is the page's own reading of one, another game or the
        # same game wound back, and the stopwatch is told of it once the
        # world is on screen and before anything is redrawn for it. The bar
        # is settled there, in the script that is loaded ahead of the
        # renderer: app.js is at its ceiling and gains no line by this.
        self.assertIn("  const newWorld = !state || st.seed !== state.seed || (st.turn < state.turn && !rewound);", self.source)
        arrival = self.source[self.source.index("  const newWorld = !state ||"):]
        self.assertLess(arrival.index("\n  state = st;\n"), arrival.index("  syncLiveClock(st, newWorld);"))
        self.assertNotIn("drawPlayerHud(", arrival[:arrival.index("  syncLiveClock(st, newWorld);")])
        self.assertNotIn("settleTurnGauge", self.source)
        sync = self.clock[self.clock.index("function syncLiveClock(st, newWorld) {"):]
        sync = sync[:sync.index("\n}\n")]
        new_world = sync[sync.index("  if (newWorld) {"):sync.index("\n  }\n")]
        self.assertIn("    settleTurnGauge();", new_world)
        self.assertEqual(self.clock.count("settleTurnGauge();"), 1)
        self.assertIn("`turnGauge`", self.clock[:self.clock.index("let liveClock = {")])
        # It reads the height off the bar the redraw is about to draw, so
        # the two cannot stand apart.
        self.assertIn("/--rise:([\\d.]+%)/.exec(turnGauge())?.[1]", self.settle)
        self.assertIn('document.querySelector("#victoryhud .turn-gauge")', self.settle)

    def test_the_hold_stops_every_part_of_the_bar_that_glides(self):
        page = self.page
        gauge = page[page.index("\n  .turn-gauge {"):page.index("  .overlay-options {")]
        # The one part of the bar that glides to a new turn is its height,
        # which the gold, its head and the scale all read...
        gliding = sorted(selector.strip() for selector, body in re.findall(r"\n  ([^{}\n]+) \{([^}]*)\}", gauge)
                         if "transition:" in body and "none" not in body)
        self.assertEqual(gliding, [".turn-gauge"])
        # ...and the hold is on the bar itself, after the rule it holds.
        hold = "  .turn-gauge.turn-gauge-settling { transition: none; }\n"
        self.assertIn(hold, gauge)
        self.assertLess(gauge.index("  .turn-gauge {"), gauge.index(hold))
        self.assertIn("turn-gauge-settling", self.settle)
        # The markup never names the hold, so a redraw cannot leave it on.
        self.assertNotIn("turn-gauge-settling", self.source)


@unittest.skipUnless(NODE, "no node on this host; CI runners have one")
class AHundredSeatMastheadStaysOnItsShare(unittest.TestCase):
    """Operator, 2026-11-09: the player HUD should cap "such that it isn't taking
    over the whole screen". A hundred rows also rebuilt 790 KB of markup a turn,
    so only the rows near what is showing are built."""

    def test_the_window(self):
        source = (ASSETS / "app.js").read_text(encoding="utf-8")
        consts = source[source.index("const PLAYER_HUD_ROW_GAP = 2;"):
                        source.index("// The masthead's height helpers")]
        # The height helpers moved to app_standings.js, which ends with them.
        standings = (ASSETS / "app_standings.js").read_text(encoding="utf-8")
        heights = standings[standings.index("function playerHudSeatHeight"):]
        window = source[source.index("function planPlayerHudWindow"):
                        source.index("function refillPlayerHudWindow")]
        chrome = source[source.index("const PLAYER_HUD_CHROME_HEIGHT ="):
                        source.index("const PLAYER_HUD_ROW_GAP = 2;")]
        script = HUD_WINDOW_SCENARIOS.replace("__CONSTS__", chrome + consts).replace(
            "__BLOCK__", heights + window)
        done = subprocess.run(
            [NODE, "-e", script], capture_output=True, text=True, timeout=60)
        self.assertEqual(done.returncode, 0, done.stderr.strip())
        self.assertIn("hud window checks passed", done.stdout)


@unittest.skipUnless(NODE, "no node on this host; CI runners have one")
class DefeatedCivilizationsStandLast(unittest.TestCase):
    """Operator, 2026-12-13: with seven or more players the player HUD shows
    "the active top 6". The masthead opens on its table's first six rows, and
    a defeated civilization keeps a score, so the table lists every
    civilization still playing above every defeated one."""

    def test_the_order_under_any_sort(self):
        source = (ASSETS / "app.js").read_text(encoding="utf-8")
        block = source[source.index("function comparePlayerHudSortValues("):
                       source.index("// ── The cities behind a count")]
        scenarios = r"""
let playerHudSort = {key:"score", direction:"desc"};
const playerHudSortValue = (player, key) => player[key] ?? null;
__BLOCK__
const eq = (actual, wanted, note) => {
  if (JSON.stringify(actual) !== JSON.stringify(wanted))
    throw new Error(`${note}: got ${JSON.stringify(actual)}, wanted ${JSON.stringify(wanted)}`);
};
const order = players => sortedPlayerHudPlayers(players, new Map(), new Map()).map(p => p.id);
// Eight seats; seat 2 fell holding the third-highest score, seat 6 the lowest.
const table = [
  {id:0, alive:true, score:300, civ:"Rome"}, {id:1, alive:true, score:250, civ:"Egypt"},
  {id:2, alive:false, score:240, civ:"Aztec"}, {id:3, alive:true, score:200, civ:"Kongo"},
  {id:4, alive:true, score:150, civ:"India"}, {id:5, alive:true, score:120, civ:"Maya"},
  {id:6, alive:false, score:20, civ:"Zulu"}, {id:7, alive:true, score:90, civ:"Brazil"}];
eq(order(table), [0, 1, 3, 4, 5, 7, 2, 6], "by score: the six rows showing are the six still playing");
eq(order(table).slice(0, 6).every(id => table[id].alive), true, "no defeated seat in the first six");
playerHudSort = {key:"score", direction:"asc"};
eq(order(table), [7, 5, 4, 3, 1, 0, 6, 2], "reversed: the defeated are still last, in the sort's order");
playerHudSort = {key:"civ", direction:"asc"};
eq(order(table), [7, 1, 4, 3, 5, 0, 2, 6], "by name: the living in order, then the defeated in order");
// A frame that does not say is a civilization still playing.
playerHudSort = {key:"score", direction:"desc"};
eq(order([{id:0, score:10}, {id:1, alive:false, score:90}, {id:2, score:50}]), [2, 0, 1], "no alive field");
// With nobody defeated the order is the sort's own, as it always was.
eq(order(table.map(p => ({...p, alive:true}))), [0, 1, 2, 3, 4, 5, 7, 6], "nobody defeated");
console.log("defeated order checks passed");
""".replace("__BLOCK__", block)
        done = subprocess.run(
            [NODE, "-e", scenarios], capture_output=True, text=True, timeout=60)
        self.assertEqual(done.returncode, 0, done.stderr.strip())
        self.assertIn("defeated order checks passed", done.stdout)


class MaxSpeedReadsInTurnsOrSeconds(unittest.TestCase):
    """Operator, 2026-12-22: "lets add a 10turns/s speed. and lets convert
    turns/s < 1 to s/turn. so 2, 5, 10 instrad of 0.5, 0.2, 0.1".

    A cap's value is its whole-turn budget in milliseconds, and its name is
    worked out from that value here, so a cap cannot be renamed, or a new one
    added, with a name that says something else."""

    def offered(self) -> list[tuple[int, str]]:
        page = INDEX.read_text(encoding="utf-8")
        block = re.search(r'<select id="specspeed".*?</select>', page, re.S)
        self.assertIsNotNone(block, "#specspeed is not on the page")
        caps = re.findall(r'<option value="(\d+)"[^>]*>([^<]*)</option>', block.group(0))
        self.assertEqual(len(caps), block.group(0).count("<option"), "an option the test cannot read")
        return [(int(ms), label.strip()) for ms, label in caps]

    def test_each_cap_is_named_for_its_budget_and_none_as_a_fraction(self):
        for ms, label in self.offered():
            if ms == 0:
                wanted = "None"
            elif ms <= 1000:
                self.assertEqual(1000 % ms, 0, f"{ms} ms is not a whole number of turns a second")
                rate = 1000 // ms
                wanted = f"{rate} turn{'' if rate == 1 else 's'}/s"
            else:
                self.assertEqual(ms % 1000, 0, f"{ms} ms is not a whole number of seconds a turn")
                wanted = f"{ms // 1000} s/turn"
            self.assertEqual(label, wanted, f"the {ms} ms cap")

    def test_the_caps_run_from_max_through_ten_turns_a_second_to_the_slowest(self):
        budgets = [ms for ms, _ in self.offered()]
        self.assertEqual(budgets, sorted(budgets), "the caps are not in order, fastest first")
        self.assertEqual(budgets[:2], [0, 100], "None is not followed by 10 turns/s")
        self.assertEqual([ms // 1000 for ms in budgets if ms > 1000], [2, 5, 10])

    @unittest.skipUnless(NODE, "no node on this host; CI runners have one")
    def test_a_visitor_who_kept_the_four_second_cap_still_watches_slowly(self):
        """0.25 turns/s, four seconds a turn, became 5 s/turn. A browser that
        kept the old pick would find it off the list and open at Max, forty
        times faster than the game its owner asked for. This runs the viewer's
        own `restorePace` and the shim's own `openingSettings` over the list
        the page offers."""
        app = (ASSETS / "app.js").read_text(encoding="utf-8")
        shim = (REPO / "beta/shim.js").read_text(encoding="utf-8")

        def cut(source: str, start: str, end: str) -> str:
            begin = source.index(start)
            return source[begin:source.index(end, begin) + len(end)]

        restore = cut(app, "function paceOffered(", "\n}\n") + cut(app, "function restorePace() {", "\n}\n")
        opening = (cut(shim, "  const WATCH_PACE_KEY", "\n")
                   + cut(shim, "  const WATCH_PACES_MS", "\n") + cut(shim, "  const PUBLISHED_SITE_PACE_MS", "\n")
                   + cut(shim, "  const FINALE_KEY", "\n") + cut(shim, "  const DEFAULT_FINALE_MS", "\n")
                   + cut(shim, "  const ALWAYS_PLAY_ON_KEY", "\n")
                   + cut(shim, "  function openingSettings(", "\n  }\n"))
        script = r"""
const offered = JSON.parse(process.argv[1]);
let kept = null;
const localStorage = {getItem: () => kept};
const window = {CIVVIS_PUBLISHED_SITE: true};
function viewer(stored) {
  kept = stored;
  const select = {value: "", options: offered.map(ms => ({value: String(ms)}))};
  const document = {getElementById: () => select};
  const PACE_KEY = "civvis-watch-pace", PUBLISHED_SITE_PACE_MS = 0;
  let paceChoice = null, pacePreference = null;
  eval(process.argv[2] + "\nrestorePace();");
  if (paceChoice !== pacePreference || String(paceChoice) !== select.value)
    throw Error("the control, the choice and the preference disagree");
  return paceChoice;
}
function page(stored) {
  kept = stored;
  const OPENING_PRESET = null, FINALE_OPTIONS_MS = new Set([5000]);
  return eval("(() => {" + process.argv[3] + "\nreturn openingSettings().ms; })()");
}
const cases = [["4000", 5000], ["5000", 5000], ["100", 100], ["2000", 2000], ["10000", 10000],
               ["0", 0], [null, 0], ["", 0], ["250", 0], ["nonsense", 0]];
for (const [stored, pace] of cases) {
  for (const [who, read] of [["the viewer", viewer], ["the page", page]]) {
    const got = read(stored);
    if (got !== pace) throw Error(`${who}, having kept ${JSON.stringify(stored)}, opens at ${got} and not ${pace}`);
  }
}
"""
        offered = json.dumps([ms for ms, _ in self.offered()])
        done = subprocess.run([NODE, "-e", script, offered, restore, opening],
                              capture_output=True, text=True, timeout=30)
        self.assertEqual(done.returncode, 0, done.stderr.strip()[-2000:])


@unittest.skipUnless(NODE, "no node on this host; CI runners have one")
class PublishedViewingDefaults(unittest.TestCase):
    def test_fresh_visitors_spin_with_one_turn_trails_and_saved_choices_win(self):
        source = (REPO / "beta/shim.js").read_text(encoding="utf-8")
        start = source.index("  function applyPublishedViewDefaults(storage)")
        block = source[start:source.index("\n  if (!LOCAL_DESKTOP_HOST)", start)]
        scenarios = r'''
const values = new Map();
const storage = {getItem:k => values.has(k) ? values.get(k) : null,
                 setItem:(k,v) => values.set(k,v)};
applyPublishedViewDefaults(storage);
if (values.get("civvis-world-spin-2") !== "1" || values.get("civvis-unit-tail-turns") !== "1")
  throw Error("fresh public visitor does not get spin and one-turn trails");
values.set("civvis-world-spin-2", "0"); values.set("civvis-unit-tail-turns", "0");
applyPublishedViewDefaults(storage);
if (values.get("civvis-world-spin-2") !== "0" || values.get("civvis-unit-tail-turns") !== "0")
  throw Error("saved off preferences were overwritten");
// The first spin key was written by every drag of the map, so an "off" left
// there is not a choice and must not hold a returning visitor's world still.
values.clear(); values.set("civvis-world-spin", "0");
applyPublishedViewDefaults(storage);
if (values.get("civvis-world-spin-2") !== "1")
  throw Error("an old drag still holds a returning visitor's world still");
values.set("civvis-unit-tail-turns", "4"); applyPublishedViewDefaults(storage);
if (values.get("civvis-unit-tail-turns") !== "4") throw Error("saved trail length changed");
'''
        done = subprocess.run([NODE, "-e", block + scenarios], capture_output=True, text=True, timeout=15)
        self.assertEqual(done.returncode, 0, done.stderr)

    def test_turning_can_use_each_refresh_and_a_higher_canvas_budget(self):
        source = (ASSETS / "app.js").read_text(encoding="utf-8")
        start = source.index("const MAX_ANIMATION_PAINT_SHARE =")
        block = source[start:source.index("function animTick(now)", start)]
        scenarios = r'''
let drawCost = 2, state = {trail: {}};
function animationRefreshInterval() { return 1000 / 60; }
function paints(spinning) {
  let previous = 0, count = 0;
  for (let frame = 1; frame <= 120; frame++) {
    const now = frame * (1000 / 60) + (frame % 2 ? -.02 : .02);
    if (now - previous > animationPaintInterval(now, spinning)) { previous = now; count++; }
  }
  return count;
}
if (paints(true) !== 120 || paints(false) >= paints(true)) throw Error("turning skips browser refreshes");
state = {}; if (paints(false) !== 120) throw Error("a played map skips browser refreshes");
state = {trail: {}}; drawCost = 20;
if (paints(true) <= paints(false)) throw Error("busy Canvas rotation did not get smoother");
if (animationPaintInterval(0, false) !== 40) throw Error("normal paint budget changed");
if (animationPaintInterval(0, true, true) !== drawCost / .6) throw Error("GPU overlay stole terrain frame budget");
'''
        done = subprocess.run([NODE, "-e", block + scenarios], capture_output=True, text=True, timeout=15)
        self.assertEqual(done.returncode, 0, done.stderr)


@unittest.skipUnless(NODE, "no node on this host; CI runners have one")
class SimulationWorldRotation(unittest.TestCase):
    def test_player_games_stay_still_and_simulations_keep_the_saved_preference(self):
        source = (ASSETS / "app.js").read_text(encoding="utf-8")
        start = source.index("function spinAvailable()")
        block = source[start:source.index("function advanceWorldSpin(dt)", start)]
        scenarios = r'''
const WORLD_SPIN_STORAGE_KEY = "spin", saved = new Map([["spin", "1"]]);
const localStorage = {getItem:k => saved.has(k) ? saved.get(k) : null, setItem:(k,v) => saved.set(k, v)};
const window = {};
let state = {}, SPEC = false, WORLD_SPIN = true;
let dragState = null, touchGesture = null, cameraFlight = null, cameraZoom = null;
let cameraFollowManual = false, wraps = true, worldSpinPeriodMs = 36000;
let pangaeaOverviewAutoFrame = false;
const REDUCED_MOTION_QUERY = {matches:false};
const spinSpeedBar = null;
function mapWrapsX() { return wraps; }
const mobiusMainIsStrip = () => false;
let unfolded = false;
function tetraNetIsOpen() { return unfolded; }
const attributes = {};
const spinButton = {title:"", setAttribute:(k,v) => attributes[k] = v, style:{setProperty() {}}};
function expect(condition, message) { if (!condition) throw Error(message); }
updateSpinButton();
expect(!spinAvailable() && !spinRunning(), "player game rotates with saved spin enabled");
expect(spinButton.disabled && attributes["aria-pressed"] === "false", "player control advertises rotation");
expect(spinButton.title.includes("AI simulations"), "player control does not explain availability");
SPEC = true; updateSpinButton();
expect(spinRunning() && !spinButton.disabled, "simulation lost its saved rotation preference");
expect(attributes["aria-pressed"] === "true" && WORLD_SPIN, "mode switch changed spin preference");
unfolded = true; updateSpinButton();
expect(!spinRunning() && spinButton.disabled, "the net is turned like a globe");
expect(WORLD_SPIN && spinButton.title.includes("Fold the map"), "unfolding discarded the spin preference or explanation");
unfolded = false; updateSpinButton();
expect(spinRunning() && !spinButton.disabled, "folding did not restore the saved spin");
SPEC = false; expect(!spinRunning(), "switching into player game leaves rotation running");
SPEC = true; REDUCED_MOTION_QUERY.matches = true;
expect(!spinRunning(), "simulation ignores reduced motion");
REDUCED_MOTION_QUERY.matches = false; wraps = false;
expect(!spinRunning(), "unwrapped world rotates");
wraps = true; WORLD_SPIN = false;
expect(!spinRunning(), "simulation ignores saved spin off");
WORLD_SPIN = true; state = {view_player:1}; updateSpinButton();
expect(!spinAvailable() && !spinRunning(), "the world keeps turning under a watched empire");
expect(spinButton.disabled && spinButton.title.includes("watch one civilization"), "Watch as does not explain the hold");
stopWorldSpin();
expect(WORLD_SPIN, "looking around a watched empire cleared the saved rotation");
state = {view_player:null}; updateSpinButton();
expect(spinRunning() && !spinButton.disabled, "going back to All did not pick the turn up again");
stopWorldSpin();
expect(!WORLD_SPIN, "a hand on the turning world no longer stops it");
expect(!spinRunning() && attributes["aria-pressed"] === "false", "the button still reads as turning under a hand");
expect(saved.get("spin") === "1", "a hand on the world was saved as the viewer's choice");
restoreWorldSpin();
expect(WORLD_SPIN && spinRunning() && attributes["aria-pressed"] === "true", "the next world did not open turning again");
stopWorldSpin(); setWorldSpin(true);
expect(WORLD_SPIN && spinRunning(), "the button does not bring the turn back after a hand");
pangaeaOverviewAutoFrame = true;
setWorldSpin(true);
expect(!pangaeaOverviewAutoFrame, "explicit spin can leave the Pangaea overview");
setWorldSpin(false); restoreWorldSpin();
expect(!WORLD_SPIN && saved.get("spin") === "0", "the next world overrode the button's off");
'''
        done = subprocess.run([NODE, "-e", block + scenarios], capture_output=True, text=True, timeout=15)
        self.assertEqual(done.returncode, 0, done.stderr)

    def test_a_world_drawn_ahead_of_its_engine_holds_still_until_the_engine_has_loaded(self):
        """Operator, 2026-12-06: "lets not spin the world while the simulation
        is loaded. keep still, then spin".

        On civvis.ai a first visit's world is on screen while its engine
        downloads (beta/shim.js), and it turned all the while. The page that
        drew it says the engine is loading, and the world holds still until
        that flag comes down. `beta/shim_test.py` holds the other half: the
        shim raising the flag and lowering it when the engine answers."""
        source = (ASSETS / "app.js").read_text(encoding="utf-8")
        start = source.index("function spinAvailable()")
        block = source[start:source.index("function updateSpinButton()", start)]
        scenarios = r'''
const window = {}, REDUCED_MOTION_QUERY = {matches:false};
let state = {}, SPEC = true, WORLD_SPIN = true;
let dragState = null, touchGesture = null, cameraFlight = null, cameraZoom = null;
let cameraFollowManual = false;
function mapWrapsX() { return true; }
function tetraNetIsOpen() { return false; }
function expect(condition, message) { if (!condition) throw Error(message); }
// A page that draws no world ahead of its engine never raises the flag.
expect(spinRunning(), "a simulation's world does not turn");
window.CIVVIS_ENGINE_LOADING = true;
expect(!spinRunning(), "the world turns while its engine is loading");
// Waiting is not a choice: the control stays live and the choice stays made.
expect(spinAvailable() && WORLD_SPIN, "waiting on the engine took the control or the choice away");
window.CIVVIS_ENGINE_LOADING = false;
expect(spinRunning(), "the world did not turn once its engine had loaded");
'''
        done = subprocess.run([NODE, "-e", block + scenarios], capture_output=True, text=True, timeout=15)
        self.assertEqual(done.returncode, 0, done.stderr)
        shim = (REPO / "beta" / "shim.js").read_text(encoding="utf-8")
        self.assertIn("window.CIVVIS_ENGINE_LOADING = true", shim)
        self.assertIn("window.CIVVIS_ENGINE_LOADING = false", shim)

    def test_the_speed_bar_runs_from_a_halt_to_one_turn_a_second(self):
        source = (ASSETS / "app.js").read_text(encoding="utf-8")
        start = source.index("const WORLD_SPIN_SPEED_STORAGE_KEY")
        speeds = source[start:source.index("\n", source.index("let worldSpinPeriodMs", start))]
        start = source.index("function spinAvailable()")
        block = source[start:source.index("function advanceWorldSpin(dt)", start)]
        start = source.index("if (spinSpeedBar) {\n  spinSpeedBar.addEventListener")
        wiring = source[start:source.index("\n}\n", start) + 3]
        stubs = r'''
const WORLD_SPIN_PERIOD_MS = 36000, WORLD_SPIN_STORAGE_KEY = "spin";
const saved = new Map();
const localStorage = {getItem:k => saved.has(k) ? saved.get(k) : null, setItem:(k,v) => saved.set(k, v)};
let state = null, SPEC = true, WORLD_SPIN = true, wraps = true;
let dragState = null, touchGesture = null, cameraFlight = null, cameraZoom = null, cameraFollowManual = false;
let pangaeaOverviewAutoFrame = false;
const REDUCED_MOTION_QUERY = {matches:false};
function mapWrapsX() { return wraps; }
const mobiusMainIsStrip = () => false;
let unfolded = false;
function tetraNetIsOpen() { return unfolded; }
const window = {addEventListener() {}};
const heard = {};
const spinSpeedBar = {value:"0", attributes:{}, setAttribute(k, v) { this.attributes[k] = v; },
  addEventListener(name, listener) { heard[name] = listener; }};
const spinSpeedPanel = {hidden:false, classList:{add() {}, remove() {}}};
const spinButton = {title:"", setAttribute() {}, style:{setProperty() {}}};
'''
        scenarios = r'''
function expect(condition, message) { if (!condition) throw Error(message); }
function drag(...notches) { for (const n of notches) { spinSpeedBar.value = String(n); heard.input(); } heard.change(); }
updateSpinButton();
expect(worldSpinPeriodAt(WORLD_SPIN_DEFAULT_SPEED) === 36000, "the default notch is not today's pace");
expect(Math.abs(worldSpinPeriodAt(WORLD_SPIN_TOP_SPEED) - 1000) < 1e-6, "the rabbit is not one turn a second");
expect(worldSpinPeriodAt(1) > 36000, "the turtle is not slower than the default");
expect(spinSpeedBar.value === "8", "the bar does not open at the default pace");
drag(12, 20);
expect(WORLD_SPIN && Math.abs(worldSpinPeriodMs - 1000) < 1e-6, "the top of the bar is not the top speed");
expect(saved.get(WORLD_SPIN_SPEED_STORAGE_KEY) === "20", "the chosen speed is not remembered");
expect(spinSpeedBar.attributes["aria-valuetext"] === "One full turn a second", "the bar does not read out its speed");
drag(10, 4, 1, 0);
expect(!WORLD_SPIN && spinSpeedBar.value === "0", "the very bottom does not halt the world");
expect(worldSpinSpeed === 20 && saved.get(WORLD_SPIN_SPEED_STORAGE_KEY) === "20", "the way down to halt overwrote the speed");
expect(spinSpeedBar.attributes["aria-valuetext"] === "Halted", "the bar does not read out a halt");
setWorldSpin(true);
expect(spinSpeedBar.value === "20" && worldSpinPeriodMs === worldSpinPeriodAt(20), "the button does not bring the speed back");
stopWorldSpin();
expect(spinSpeedBar.value === "0", "a hand on the world leaves the bar reading a speed");
drag(3);
expect(WORLD_SPIN && worldSpinSpeed === 3, "raising the bar from a halt does not turn the world");
for (const value of ["0", "21", "1.5", "fast"]) {
  saved.set(WORLD_SPIN_SPEED_STORAGE_KEY, value);
  expect(savedWorldSpinSpeed() === WORLD_SPIN_DEFAULT_SPEED, "a bad saved speed was believed: " + value);
}
state = {view_player:1}; updateSpinButton();
expect(spinSpeedPanel.hidden, "the bar offers a speed while the world is held for Watch as");
'''
        done = subprocess.run([NODE, "-e", stubs + speeds + block + wiring + scenarios],
                              capture_output=True, text=True, timeout=15)
        self.assertEqual(done.returncode, 0, done.stderr)


class PlanetEmpireNames(unittest.TestCase):
    """A civ's name is a spot on the ground that the camera only projects."""

    def source(self):
        return (ASSETS / "app.js").read_text(encoding="utf-8")

    def test_names_keep_the_grounds_time_and_are_not_lettered_per_frame(self):
        source = self.source()
        start = source.index("function drawPlanetGpuAnimationFrame()")
        gpu_frame = source[start:source.index("\n}\n", start)]
        self.assertIn("paintPlanetEmpireLabelLayer(camera, radius, centerX, centerY);", gpu_frame)
        start = source.index("function drawPlanetEmpireLabels(")
        painter = source[start:source.index("\n}\n", start)]
        # fillText snaps its baseline to whole device pixels.
        self.assertNotIn("fillText", painter)
        self.assertIn("planetProject(label.at, camera, scale, centerX, centerY)", painter)
        start = source.index("function animTick(now)")
        self.assertIn("planetEmpireLabelsSettling()", source[start:])

    def test_names_are_the_top_of_the_map_under_only_what_flies(self):
        source = self.source()
        start = source.index("function drawPlanetMap()")
        frame = source[start:source.index("\n}\n", start)]
        for names in (frame.index("drawPlanetEmpireLabels(cx,"),
                      frame.index("paintPlanetEmpireLabelLayer(")):
            for below in ("drawCityIcon(cx", "drawCityNameplate(", "drawPlanetUnitFlag(",
                          "drawPlanetBlasts("):
                self.assertLess(frame.index(below), names, below)
            self.assertLess(names, frame.index("drawPlanetSky("))
        # The GPU path's own layer has to clear the map canvas, take no input
        # away from it, and go when the names move back onto the canvas.
        start = source.index("function paintPlanetEmpireLabelLayer(")
        layer = source[start:source.index("\n}\n", start)]
        self.assertIn("cv.after(canvas)", layer)
        self.assertIn('canvas.style.zIndex = "1"', layer)
        self.assertIn("gpu.canvas.style.cssText", layer)
        self.assertIn('"pointer-events:none"', source)
        self.assertIn('PLANET_GPU.labels.canvas.style.display = "none"', frame)
        # That layer is above the rockets' canvas, so it is only safe while
        # nothing is flying.
        start = source.index("function planetGpuEligible(")
        eligible = source[start:source.index("\n}\n", start)]
        self.assertIn("activeSkyLaunches().length", eligible)

    @unittest.skipUnless(NODE, "no node on this host; CI runners have one")
    def test_a_launch_leaving_the_frame_leaves_its_name_waiting_at_the_edge(self):
        source = self.source()
        def between(first, last):
            start = source.index(first)
            return source[start:source.index(last, start)]
        code = (between("function activeSkyLaunches(", "// What a launch is called on screen")
                + between("// What a launch is called on screen", "// When a body stops being a marble")
                + between("const SKY_NOSE_RATE", "// A body nobody could name is just a light."))
        scenarios = r"""
let T = 0, painted = [], panels = [];
const performance = {now:() => T};
const anim = {skyLaunches:[]};
const nothing = () => {};
const cx = {globalAlpha:1, save:nothing, restore:nothing, strokeText:nothing, beginPath:nothing,
  moveTo:nothing, lineTo:nothing, stroke:nothing, arc:nothing, rect:nothing, clip:nothing,
  fill:nothing, translate:nothing, rotate:nothing, scale:nothing,
  measureText:text => ({width:text.length * 6}),
  fillText(text, x, y) { painted.push({text, x, y, alpha:this.globalAlpha}); }};
function civName() { return "Gran Colombia"; }
function skyWidgetBoxes() { return panels; }
function pcol() { return "#fff"; }
function skySmooth(value) { const t = Math.max(0, Math.min(1, value)); return t * t * (3 - 2 * t); }
function skyRocketGeometry() { return {length:12, halfWidth:2}; }
function drawMissionRocket() {}
function drawLaunchSmoke() {}
function expect(condition, message) { if (!condition) throw Error(message); }
const near = (a, b) => Math.abs(a - b) < .01;
const STAGE = {left:0, top:0, right:800, bottom:500};
function film(end, leaving = true) {
  const start = {x:400, y:300};
  return {start, end, entering:false, leaving, law:clock => clock,
          pointAt:p => ({x:start.x + (end.x - start.x) * p, y:start.y + (end.y - start.y) * p})};
}
function flight(mission = "moon") {
  const launch = {playerId:1, mission, t0:0, duration:1000, endsAt:1000};
  anim.skyLaunches.push(launch);
  return launch;
}
function paint(launch, route, now, stage = STAGE, pixel = 1) {
  T = now; painted = [];
  if (activeSkyLaunches(now).includes(launch))
    drawLaunchFlight(launch, {id:1}, {rocket:"saturn_v"}, route, 4, now, pixel, stage);
  return painted[painted.length - 1];
}

expect(skyLaunchLabel({playerId:1, mission:"moon"}) === "GRAN COLOMBIA – MOON", "no dash in the label");
expect(skyLaunchLabel({playerId:1, mission:"expedition"}) === "GRAN COLOMBIA – EXOPLANET", "expedition label");

// Out through the bottom: the name stops at the edge, inside the frame, readable.
const down = flight(), exit = film({x:300, y:560});
const flying = paint(down, exit, 950);
expect(near(flying.alpha, .88), "the name faded with the rocket on the way out: " + flying.alpha);
const first = paint(down, exit, 1050);
expect(first && first.y <= 497 && near(first.alpha, .88), "name is not readable at the edge");
expect(!skyLaunchInFlight(1, "moon", 1050), "a waiting name holds up the craft it carried");
expect(activeSkyLaunches(1050).includes(down), "launch ended with its name");
// A second or so, and it does not move, whatever the camera does to the route.
const later = paint(down, film({x:600, y:560}), 2000);
expect(later.x === first.x && later.y === first.y, "a waiting name slid along the edge");
expect(near(later.alpha, .88), "name faded before its second was up: " + later.alpha);
const going = paint(down, exit, 2150);
expect(going.alpha < .88 && going.alpha > 0, "name did not fade at the end of its wait");
expect(!paint(down, exit, 2300) && !anim.skyLaunches.length, "launch outstayed its pause");

// Out through the top stops below the masthead's shadow.
const up = flight();
paint(up, film({x:300, y:-60}), 950);
const top = paint(up, film({x:300, y:-60}), 1100);
expect(top.y >= SKY_LABEL_TOP, "name sits in the masthead's shadow");
anim.skyLaunches.length = 0;

// Flights that stay in the picture are over when their film is.
const landing = flight(), landed = film({x:100, y:100}, false);
paint(landing, landed, 900);
expect(!paint(landing, landed, 1000) && !anim.skyLaunches.length, "a landing got a pause");
const hop = flight(), hopped = film({x:400, y:256});
paint(hop, hopped, 900);
expect(!paint(hop, hopped, 1000) && !anim.skyLaunches.length, "a hop inside the frame got a pause");

// A panel over the spot, and a second name arriving there, both move it clear.
panels = [{left:240, right:360, top:440, bottom:540}];
const under = flight(), route = film({x:300, y:560});
paint(under, route, 950);
const clear = paint(under, route, 1100), half = cx.measureText(clear.text).width / 2 + 4;
expect(clear.x + half <= 240.5 || clear.x - half >= 359.5 || clear.y <= 440.5, "name is under a panel");
const twin = flight();
paint(twin, route, 950);
const other = paint(twin, route, 1100);
expect(Math.abs(other.y - clear.y) >= 14 || Math.abs(other.x - clear.x) >= half * 2, "two names overprint");
panels = []; anim.skyLaunches.length = 0;

// A flat board's frame is centred and scaled, and the name stays on it.
const scale = 2, board = {left:-800, right:800, top:-500, bottom:500};
const flat = flight(), rise = {...film({x:0, y:-620}), start:{x:0, y:0}, pointAt:p => ({x:0, y:-620 * p})};
paint(flat, rise, 950, board, scale);
const onBoard = paint(flat, rise, 1100, board, scale);
expect(near(onBoard.y, board.top + SKY_LABEL_TOP * scale), "board name is off its edge: " + onBoard.y);
const zoomed = {left:-400, right:400, top:-250, bottom:250};
const held = paint(flat, rise, 1300, zoomed, 1);
expect(near(held.y, zoomed.top + SKY_LABEL_TOP), "board name did not keep its place on screen");
anim.skyLaunches.length = 0;

// A film that comes down to land keeps its name up for as long as the landing
// takes, and a launch played four times as fast lands four times as fast.
const lander = flight(), quick = flight();
quick.rate = 4;
const comingDown = {...film({x:100, y:100}, false), lands:true, hover:0};
paint(lander, comingDown, 900); paint(quick, comingDown, 900);
expect(lander.labelPause === SKY_TOUCHDOWN_MS && near(quick.labelPause, SKY_TOUCHDOWN_MS / 4) && !!quick.touchdown,
       "a landing's name does not keep the landing's own time: " + lander.labelPause + ", " + quick.labelPause);
anim.skyLaunches.length = 0;
// The name a rocket leaves at the edge is there to be read, at any pace.
const hurried = flight();
hurried.rate = 4;
paint(hurried, film({x:300, y:560}), 950);
expect(hurried.labelPause === SKY_LABEL_PAUSE, "a hurried launch took its name away sooner: " + hurried.labelPause);
"""
        launches = (ASSETS / "app_launches.js").read_text(encoding="utf-8")
        code += launches[launches.index("function skyLaunchMs("):
                         launches.index("// All launch views use one silhouette vocabulary.")]
        if "const SKY_TOUCHDOWN_MS" not in code:
            start = source.index("const SKY_TOUCHDOWN_MS")
            code += source[start:source.index("\n", start) + 1]
        done = subprocess.run([NODE, "-e", code + scenarios], capture_output=True, text=True, timeout=15)
        self.assertEqual(done.returncode, 0, done.stderr)

    @unittest.skipUnless(NODE, "no node on this host; CI runners have one")
    def test_a_name_is_fixed_to_the_ground_while_the_world_turns(self):
        source = self.source()
        start = source.index("const PLANET_PROJECT_TRIG")
        project = source[start:source.index("// ------------------------------------------------------- turning it by hand", start)]
        start = source.index("const PLANET_MAJOR_CITY_LABEL_SCALE")
        names = source[start:source.index("// While the GPU turns the ground on every display refresh", start)]
        # Where each territory's name belongs is worked out in the setup script.
        setup = (ASSETS / "app_setup.js").read_text(encoding="utf-8")
        ground = setup[setup.index("let PLANET_EMPIRE_GROUND = null;"):]
        for name in ("planetEmpireLabelSpots", "planetEmpireGroundSpots"):
            start = ground.index(f"function {name}(")
            names += "\n" + ground[start:ground.index("\n}\n", start) + 3]
        names += "\nlet PLANET_EMPIRE_GROUND = null;\n"
        scenarios = r'''
let T = 1000;
const performance = {now:() => T};
const DPR = 2, SKY_MARKERS = 100;
function key(p) { return p[0] + "," + p[1]; }
function jerseyLanes() { return ["#000", "#fff"]; }
function planetMap() { return true; }
function expect(condition, message) { if (!condition) throw Error(message); }
let drawn = [];
function fakeContext() {
  return {globalAlpha:1, save() {}, restore() {}, setTransform() {}, strokeText() {}, fillText() {},
    measureText:text => ({width:text.length * 8}),
    drawImage(image, x, y, width, height) {
      drawn.push({x:x + width / 2, y:y + height / 2, alpha:this.globalAlpha});
    }};
}
const document = {createElement:() => ({width:0, height:0, getContext:fakeContext})};
const COLUMNS = 40, ROWS = 20, cells = new Map(), blank = [];
for (let i = 0; i < COLUMNS; i++) for (let j = 0; j < ROWS; j++) {
  const longitude = 2 * Math.PI * i / COLUMNS - Math.PI;
  const latitude = Math.PI * ((j + .5) / ROWS - .5);
  cells.set(i + "," + j, {
    center:[Math.cos(latitude) * Math.cos(longitude), Math.cos(latitude) * Math.sin(longitude), Math.sin(latitude)],
    nbrs:[((i + 1) % COLUMNS) + "," + j, ((i + COLUMNS - 1) % COLUMNS) + "," + j, i + "," + (j + 1), i + "," + (j - 1)]});
  blank.push([i, j]);
}
const PLANET = {cells};
const store = PLANET_EMPIRE_LABELS;
let players = [{civ:"Rome"}];
let state;
function world(rule) {
  state = {players, map:{tiles:blank.map(([i, j]) => ({pos:[i, j], owner:rule(i, j)}))}};
}
const cameraAt = longitude => ({longitude, latitude:0, roll:0, radius:400});
const RADIUS = 100, CENTER = 300;
function paint(longitude, visible = new Set(), spectator = true) {
  drawn = [];
  drawPlanetEmpireLabels(fakeContext(), cameraAt(longitude), .25, RADIUS, CENTER, CENTER, visible, spectator);
}
const patch = (i, j) => i >= 18 && i <= 23 && j >= 7 && j <= 12 ? 0 : null;
world(patch);
paint(.2);
expect(store.list.length === 1, "one territory must carry one name");
const label = store.list[0], spot = label.target;
for (let step = 0; step < 50; step++) {
  T += 16;
  const longitude = .2 + step * .02;
  paint(longitude);
  const truth = planetProject(spot, cameraAt(longitude), .25, CENTER, CENTER);
  expect(drawn.length === 1, "a name in full view was not drawn");
  expect(Math.abs(drawn[0].x - truth.x) < 1e-9 && Math.abs(drawn[0].y - truth.y) < 1e-9,
         "a name left its spot on the ground as the world turned");
  expect(label.target === spot, "turning the world moved a name's spot");
}
T += 16; paint(Math.PI);
expect(drawn.length === 0, "a name was drawn through the far side of the world");

world((i, j) => patch(i, j) ?? (i === 24 && j === 9 ? 0 : null));
T += 16; paint(.2);
expect(label.target === spot, "one tile of border growth moved a name");

world((i, j) => i >= 20 && i <= 25 && j >= 7 && j <= 12 ? 0 : null);
T += 16; paint(.2);
expect(label.target !== spot, "a territory that really moved kept its old name spot");
expect(label.at !== label.target && planetSpotNearness(label.at, spot) > planetSpotNearness(label.target, spot),
       "a real move must glide rather than jump");
expect(planetEmpireLabelsSettling(), "the map went idle during a glide");
for (let step = 0; step < 400; step++) { T += 16; paint(.2); }
expect(label.at === label.target, "a glide never arrived");
expect(!planetEmpireLabelsSettling(), "settled names kept the painter awake");

store.list = [];
world(patch);
const seen = new Set(["18,7", "18,8"]);
T += 16; paint(.2, seen, false);
const rim = cells.get("18,7").center;
expect(store.list.length === 1 && planetSpotNearness(store.list[0].target, rim) > Math.cos(.15),
       "a name's spot drew on tiles this viewer cannot see");

store.list = [];
players = [{civ:"Rome", met:false}];
world(patch);
T += 16; paint(.2);
expect(store.list.length === 0 && drawn.length === 0, "an unmet civilization was named");

store.list = [];
players = [{civ:"Rome"}, {civ:"Geneva", is_minor:true}, {civ:"Barbarians", is_minor:true, is_barbarian:true}];
world((i, j) => i >= 20 && i <= 23 && j >= 7 && j <= 10 ? 0
  : i >= 20 && i <= 22 && j >= 14 && j <= 16 ? 1
  : i >= 24 && i <= 26 && j >= 3 && j <= 5 ? 2 : null);
function paintAt(scale) {
  drawn = [];
  drawPlanetEmpireLabels(fakeContext(), cameraAt(.2), scale, RADIUS, CENTER, CENTER, new Set(), true);
}
T += 16; paintAt(.25);
expect(store.list.map(item => item.name).join() === "ROME,GENEVA" && drawn.length === 2,
       "a city-state must be named as a civilization is, and a barbarian must not");
expect(store.sprites.has("9|#fff|ROME") && store.sprites.has("6|#fff|GENEVA"),
       "a city-state's name was not lettered at 60% of a civilization's");
const geneva = store.list.find(item => item.minor);
T += 16; paintAt(.7);
const genevaSpot = planetProject(geneva.at, cameraAt(.2), .7, CENTER, CENTER);
expect(drawn.length === 1 && Math.abs(drawn[0].x - genevaSpot.x) < 1e-6,
       "between the two hand-overs only the city-state keeps its territory's name");
T += 16; paintAt(1);
expect(drawn.length === 0, "a city-state's territory and its city both carried its name");

store.list = [];
world((i, j) => i === 22 && j >= 8 && j <= 11 ? 0
  : i >= 18 && i <= 21 && j >= 8 && j <= 11 ? 1 : null);
T += 16; paintAt(.25);
expect(!store.list[0].minor && store.list[0].shown && !store.list[1].shown,
       "a large city-state's name took the place of a small civilization's");
store.list = [];

players = [{civ:"Rome"}];
world((i, j) => j >= 8 && j <= 11 ? 0 : null);
T += 16; paint(.2);
expect(store.list.length >= 3, "a territory round the whole world had nothing to name its far side");
'''
        done = subprocess.run([NODE, "-e", project + names + scenarios], capture_output=True, text=True, timeout=15)
        self.assertEqual(done.returncode, 0, done.stderr)


@unittest.skipUnless(NODE, "no node on this host; CI runners have one")
class LaunchesBetweenDots(unittest.TestCase):
    """From the Solar System stop the Earth is nine pixels from the Sun.

    A launch drawn at its close-up size, flying a fixed hop, set off looking as
    though it had left the Sun and ended nowhere. These run the route planner
    itself on that picture: a trip ends where it is going, nothing flies over
    the Sun, and the pictures that had room all along are flown as before.
    """

    def test_a_launch_between_dots_leaves_home_and_ends_where_it_is_going(self):
        source = (ASSETS / "app.js").read_text(encoding="utf-8")

        def cut(start, end):
            begin = source.index(start)
            return source[begin:source.index(end, begin)]

        block = (cut("function skyFade(", "// ---")
                 + cut("function skyLaunchPoint(", "// How much of the straight line")
                 + cut("const SKY_WORLD_IS_A_DOT =", "\n") + "\n"
                 + cut("const SKY_HULL_SHARE =", "// The camera is parked at the destination"))
        scenarios = r'''
const easeIO = t => t;
const SKY_SUN = {id:"sun"};
let sun = {x:0, y:0, r:3.4}, pad = {x:0, y:0, z:0}, goal = {x:0, y:0};
function skyPlacement() { return sun; }
function planetProject() { return pad; }
function skyLaunchPad() { return null; }
function skyLaunchEnd() { return goal; }
function skyThrustLaw() { return clock => clock; }
const skyTransferLaw = clock => clock;
function expect(condition, message) { if (!condition) throw Error(message); }
const far = (a, b) => Math.hypot(a.x - b.x, a.y - b.y);
function fly(mission = "mars") {
  const film = skyTransferRoute({mission, route:{kind:"transfer"}}, {id:0}, {}, {}, {}, 1, 0, 0);
  let nearest = Infinity;
  for (let step = 0; step <= 60; step++) nearest = Math.min(nearest, far(film.pointAt(step / 60), sun));
  return {...film, nearest, length:far(film.start, film.end)};
}

// The Solar System stop: one astronomical unit is about nine pixels.
pad = {x:100, y:100, z:0}; sun = {x:100, y:109.3, r:3.4};

// Mars off to one side, a dozen pixels away: the rocket goes there and stops.
goal = {x:111, y:98};
let film = fly();
expect(far(film.start, pad) < 1e-9, "a launch must start at home");
expect(far(film.end, goal) < 1e-9 && !film.leaving, "a Mars rocket must end at Mars: " + JSON.stringify(film.end));
expect(film.hull <= film.length * .68 + 1e-9 && film.hull >= 4.5, "the hull was not fitted to its trip");
expect(film.nearest >= sun.r + 4 - 1e-6, "a clear trip was not left clear");

// Mars straight across the Sun: round it, never over it, and still to Mars.
goal = {x:100, y:123.4};
film = fly();
expect(far(film.end, goal) < 1e-9, "going round the Sun must not move the destination");
expect(film.nearest >= sun.r + 4 - 1e-6, "a Mars rocket flew across the Sun: " + film.nearest);

// The Moon, on top of the Earth from out here, bearing straight at the Sun:
// a short departure that stays in home's own room and off the Sun.
goal = {x:100, y:102};
film = fly("moon");
expect(film.leaving, "there is no trip to a place that is not a second place");
expect(film.length <= 9.3 && film.length >= 7 - 1e-9, "the departure was not scaled to the picture: " + film.length);
expect(film.nearest >= Math.min(sun.r + 4, 9.3 * .8) - 1e-6, "a departure flew at the Sun: " + film.nearest);
expect(film.hull < 6, "a close-up hull in a picture of the system: " + film.hull);

// The expedition departs towards where it is going; its lane begins close by.
goal = {x:94, y:100};
film = fly("expedition");
expect(film.leaving && film.end.x < pad.x - 6, "the expedition must depart along its lane");

// The whole system a speck, as at the Voyage stop: nothing to be in scale
// with, so the departure is the one it always was.
sun = {x:100.0004, y:100.0004, r:3.4}; goal = {x:100, y:100};
film = fly("moon");
expect(Math.abs(film.length - 44) < 1e-9 && film.hull >= 20.4, "the speck's departure changed: " + film.length);
expect(Math.abs(film.end.x - pad.x) < 1e-9 && film.end.y < pad.y, "with no bearing it goes up");

// Home a marble with the Sun far off the stage: also as it always was, and a
// world that is its own place on the stage gets the whole trip at full size.
sun = {x:9000, y:-4000, r:60}; goal = {x:101.5, y:100};
film = fly("moon");
expect(Math.abs(film.length - 44) < 1e-9 && Math.abs(film.end.y - pad.y) < 1e-9, "a clear departure was turned");
goal = {x:160, y:140};
film = fly("moon");
expect(far(film.end, goal) < 1e-9 && film.hull >= 20.4 && !film.leaving, "a trip in the picture changed");
'''
        done = subprocess.run([NODE, "-e", block + scenarios], capture_output=True, text=True, timeout=15)
        self.assertEqual(done.returncode, 0, done.stderr)

    def test_home_is_a_dot_among_the_dots_and_its_name_keeps_off_the_sun(self):
        source = (ASSETS / "app.js").read_text(encoding="utf-8")
        start = source.index("function drawPlanetSky(")
        sky = source[start:source.index("\n}\n", start)]
        # The marble the other planets get, by the rule the other planets get it.
        self.assertIn("const marble = {...SKY_EARTH, x:centerX, y:centerY, r:SKY_EARTH.floor};", sky)
        self.assertIn("skyFade(SKY_EARTH.separation * radius, 2.5, 7)", sky)
        # Its name goes to the side with less under it, and the Sun counts most.
        self.assertIn("const above = covers(true) < covers(false);", sky)
        self.assertIn('cost += place.id === "sun" ? 3 : 1;', sky)
        # A launch's own name is kept off home's name and off the Sun.
        self.assertIn("drawSkyLaunches(crews, placements, camera, radius, centerX, centerY, now, crowd);", sky)


LIVE_CLOCK_SCENARIOS = r"""
let now = 1_000_000;
Date.now = () => now;
const timers = [];
const setInterval = (fn, ms) => { timers.push([fn.name, ms]); };
const window = {addEventListener: () => {}};
// The value on the plate: its words and the attribute the stylesheet prints.
const writes = {words: 0, hundredths: 0, lookups: 0};
const value = () => {
  const dataset = {};
  let hundredths = "00", words = "0";
  Object.defineProperty(dataset, "hundredths", {
    get: () => hundredths, set: next => { hundredths = next; writes.hundredths++; }});
  return {isConnected: true, dataset, nextElementSibling: {firstElementChild: {dataset}},
    get textContent() { return words; },
    set textContent(next) { words = next; writes.words++; }};
};
let plate = value();
const document = {querySelector: selector => {
  if (selector !== "[data-live-time]") throw new Error(`looked for ${selector}`);
  writes.lookups++;
  return plate;
}};
__BLOCK__
const expect = (ok, note) => { if (!ok) throw new Error(note); };
const reads = (ms, text, hundredths, spoken = text) => {
  liveClock.ms = ms; liveClock.runningSince = null;
  const reading = liveClockReading();
  expect(reading.text === text && reading.hundredths === hundredths,
    `${ms} ms read ${reading.text}.${reading.hundredths}, wanted ${text}.${hundredths}`);
  expect(reading.spoken === spoken, `${ms} ms is spoken as ${reading.spoken}, wanted ${spoken}`);
};
// Under a minute the reading is seconds and hundredths and nothing else.
reads(0, "0", "00", "0 seconds");
reads(9, "0", "00", "0 seconds");
reads(10, "0", "01", "0 seconds");
reads(1_000, "1", "00", "1 second");
reads(9_990, "9", "99", "9 seconds");
reads(12_345, "12", "34", "12 seconds");
reads(59_999, "59", "99", "59 seconds");
// The minutes arrive at 60 seconds, and the hours at 60 minutes.
reads(60_000, "1:00", "00");
reads(65_430, "1:05", "43");
reads(754_560, "12:34", "56");
reads(3_599_990, "59:59", "99");
reads(3_600_000, "1:00:00", "00");
reads(5_025_678, "1:23:45", "67");
// The hundredths have no timer: the half-second tick is the only one.
expect(JSON.stringify(timers) === JSON.stringify([["paintLiveClock", 500]]),
  `the clock's timers are ${JSON.stringify(timers)}`);
// A stopped clock posts nothing with a frame, and does not look for the plate.
liveClock.ms = 4_000; liveClock.runningSince = null;
paintLiveClockWithFrame();
expect(writes.lookups === 0 && writes.words === 0 && writes.hundredths === 0, "a stopped clock posted");
// A running one posts with a frame every twentieth of a second or so, and
// writes the words only when the second turns.
liveClock.runningSince = now;
paintLiveClockWithFrame();
expect(plate.textContent === "4" && plate.dataset.hundredths === "00" &&
       writes.words === 1 && writes.hundredths === 0 && writes.lookups === 1, "the first frame");
for (const [later, text, hundredths] of [[16, "4", "00"], [33, "4", "00"], [50, "4", "05"], [67, "4", "05"], [83, "4", "05"], [100, "4", "10"]]) {
  now = 1_000_000 + later;
  paintLiveClockWithFrame();
  expect(plate.textContent === text && plate.dataset.hundredths === hundredths, `the frame at ${later} ms`);
}
expect(writes.words === 1 && writes.hundredths === 2 && writes.lookups === 1,
  `six frames wrote ${JSON.stringify(writes)}`);
// The second turns: the words and the fraction come from one reading.
now = 1_000_000 + 1_004;
paintLiveClockWithFrame();
expect(plate.textContent === "5" && plate.dataset.hundredths === "00" && writes.words === 2,
  "the second did not turn with its fraction");
// The plate was rebuilt: the next frame finds the new value, however soon it comes.
plate.isConnected = false;
plate = value();
now = 1_000_000 + 1_250;
paintLiveClockWithFrame();
plate.isConnected = false;
plate = value();
now = 1_000_000 + 1_258;
paintLiveClockWithFrame();
expect(writes.lookups === 3 && plate.textContent === "5" && plate.dataset.hundredths === "25",
  "a rebuilt plate was not followed");
// Ten seconds of a display's frames, at sixty a second and at a hundred and
// twenty: twenty posts a second, and every second with the frame it turns in.
for (const hz of [60, 120]) {
  liveClock.ms = 10_000; liveClock.runningSince = now;
  paintLiveClockWithFrame();
  const from = writes.hundredths, start = now;
  for (let frame = 1; frame <= 10 * hz; frame++) {
    now = start + Math.round(frame * 1000 / hz);
    paintLiveClockWithFrame();
    expect(plate.textContent === String(Math.floor((10_000 + now - start) / 1000)), `a second came late at ${hz} frames a second`);
  }
  const posts = writes.hundredths - from;
  expect(posts >= 190 && posts <= 215, `${posts} posts in ten seconds at ${hz} frames a second`);
}
// A world started over within the second: its clock has gone back, and says so.
liveClock.ms = 700; liveClock.runningSince = now;
paintLiveClockWithFrame();
liveClock.ms = 100; liveClock.runningSince = now;
paintLiveClockWithFrame();
expect(plate.textContent === "0" && plate.dataset.hundredths === "10", "a clock that went back waited for its old reading");
// The minute turns with a frame: the words grow their minutes there.
liveClock.ms = 59_990; liveClock.runningSince = now;
paintLiveClockWithFrame();
expect(plate.textContent === "59" && plate.dataset.hundredths === "99", "the last hundredth under a minute");
now += 10;
paintLiveClockWithFrame();
expect(plate.textContent === "1:00" && plate.dataset.hundredths === "00", "the minute did not arrive at 60 seconds");
// No plate at all (a hand-played game has no stopwatch) is not an error.
plate.isConnected = false;
plate = null;
paintLiveClockWithFrame();
paintLiveClock();
console.log("live clock checks passed");
"""


# The whole of app_clock.js, over the few names of the renderer it leans on.
LIVE_CLOCK_AWAITS_THE_ENGINE = r"""
let now = 1_000_000;
Date.now = () => now;
const setInterval = () => {};
const heard = {};
const window = {addEventListener: (name, fn) => { heard[name] = fn; }};
const document = {querySelector: () => null};
const sessionStorage = {getItem: () => null, setItem: () => {}};
const SPEC = true, specPaused = false, livePause = {available: false, held: false};
const gameFinished = () => false, turnGauge = () => "";
let state = null;
__CLOCK__
const expect = (ok, note) => { if (!ok) throw new Error(note); };
const answered = heard["civvis-engine-ready"];
expect(typeof answered === "function", "the clock does not listen for the engine's answer");
// The engine answers before any world is on screen: nothing to start.
answered();
expect(liveClock.runningSince === null && liveClockMs() === 0, "a clock ran with no world");
// A world drawn ahead of its engine: on screen, unpaused, and not playing.
window.CIVVIS_ENGINE_AWAITED = true;
state = {seed: 5, turn: 1, paused: false};
syncLiveClock(state, true);
now += 8_000;
expect(liveClock.runningSince === null && liveClockMs() === 0,
  `the clock read ${liveClockMs()} ms of a world nothing was playing`);
// A frame repainted while it waits does not start it either.
syncLiveClock(state, false);
expect(liveClockMs() === 0, "a repaint started the clock");
// The engine answers: the clock starts there, at zero.
window.CIVVIS_ENGINE_AWAITED = false;
answered();
expect(liveClock.runningSince === now, "the engine's answer did not start the clock");
now += 250;
expect(liveClockMs() === 250, `the clock read ${liveClockMs()} ms, 250 ms after the engine answered`);
// A page that draws no world ahead of its engine never says it awaits one:
// its next world's clock runs from that world's first frame, as it always did.
delete window.CIVVIS_ENGINE_AWAITED;
state = {seed: 6, turn: 1, paused: false};
syncLiveClock(state, true);
now += 40;
expect(liveClockMs() === 40, `a new world's clock read ${liveClockMs()} ms after 40 ms`);
console.log("awaited engine checks passed");
"""


@unittest.skipUnless(NODE, "no node on this host; CI runners have one")
class LiveTimeStartsWhenTheWorldIsBeingPlayed(unittest.TestCase):
    """Operator, 2026-12-05: "clock sometimes runs to 2s before the sim
    starts".

    On civvis.ai a first visit's world is drawn from a baked opening while
    the engine downloads (beta/shim.js). The stopwatch started with that
    picture and had counted 8.0 s on a 3 Mbit/s line before the first turn
    was played. The page that draws a world ahead of its engine says the
    engine is awaited, and the clock holds at zero until it has answered.
    `beta/shim_test.py` holds the other half: the shim raising the flag,
    lowering it, and saying so once."""

    def test_a_world_drawn_ahead_of_its_engine_has_no_live_time(self):
        clock = (ASSETS / "app_clock.js").read_text(encoding="utf-8")
        done = subprocess.run(
            [NODE, "-e", LIVE_CLOCK_AWAITS_THE_ENGINE.replace("__CLOCK__", clock.replace('"use strict";', "", 1))],
            capture_output=True, text=True, timeout=60)
        self.assertEqual(done.returncode, 0, done.stderr.strip())
        self.assertIn("awaited engine checks passed", done.stdout)

    def test_the_shim_and_the_clock_use_one_flag_and_one_event(self):
        clock = (ASSETS / "app_clock.js").read_text(encoding="utf-8")
        shim = (REPO / "beta" / "shim.js").read_text(encoding="utf-8")
        for word in ("CIVVIS_ENGINE_AWAITED", '"civvis-engine-ready"'):
            self.assertIn(word, clock)
            self.assertIn(word, shim)


@unittest.skipUnless(NODE, "no node on this host; CI runners have one")
class LiveTimeCountsHundredthsWithTheFramesAlreadyPainting(unittest.TestCase):
    """Operator, 2026-11-21: "add hundredths of a second to the live time count
    (not every one will post... only when frames are already updating".

    The fraction is posted by the two calls that put a picture of the map on
    screen and by the half-second tick the seconds already had. It is an
    attribute the stylesheet prints, because the type fitter answers every
    change of words in the masthead by measuring all of it.

    Not every such picture carries it either: each new pair of digits makes the
    browser style, lay out and paint the page once more, so they come twenty
    times a second, and ten on a lean page (docs/VIEWER_SMOOTHNESS.md).

    Operator, later the same day: "live time can just default to second and
    hundredths of a second. if we need minutes, we can add that in at 60s".
    The reading is `12.34` until it has a minute to show, then `1:00.00`.

    The stopwatch is a script of its own, ahead of the renderer: app.js stood
    three lines under this file's ceiling when the hundredths arrived."""

    def setUp(self):
        self.source = (ASSETS / "app.js").read_text(encoding="utf-8")
        self.clock = (ASSETS / "app_clock.js").read_text(encoding="utf-8")
        self.page = INDEX.read_text(encoding="utf-8")

    def cut(self, start, end):
        begin = self.source.index(start)
        return self.source[begin:self.source.index(end, begin)]

    def test_the_stopwatch_loads_ahead_of_the_renderer_that_calls_it(self):
        scripts = page_scripts()
        self.assertLess(scripts.index("app_clock.js"), scripts.index("app.js"))
        self.assertTrue(self.clock.startswith('"use strict";'))
        for name in ("liveClockReading", "syncLiveClockRun", "syncLiveClock", "paintLiveClock",
                     "paintLiveClockWithFrame"):
            self.assertIn(f"\nfunction {name}(", self.clock)
            self.assertNotIn(f"function {name}(", self.source)
        for call in ("syncLiveClockRun();", "syncLiveClock(st, newWorld);", "liveClockReading()"):
            self.assertIn(call, self.source)

    def test_the_reading_and_when_it_is_posted(self):
        clock = self.clock
        block = (clock[clock.index("let liveClock = {seed: undefined"):
                       clock.index("// Start or stop the accumulator")]
                 + clock[clock.index("let liveClockValue = null;"):])
        done = subprocess.run(
            [NODE, "-e", LIVE_CLOCK_SCENARIOS.replace("__BLOCK__", block)],
            capture_output=True, text=True, timeout=60)
        self.assertEqual(done.returncode, 0, done.stderr.strip())
        self.assertIn("live clock checks passed", done.stdout)

    def test_the_frames_that_carry_it_are_the_maps_own(self):
        for painter in ("function draw() {", "function drawPlanetGpuAnimationFrame() {"):
            body = self.cut(painter, "\n}\n")
            self.assertEqual(body.count("paintLiveClockWithFrame();"), 1, painter)
        # Nothing else asks for a frame on the clock's account.
        self.assertEqual(self.source.count("paintLiveClockWithFrame()"), 2)
        self.assertEqual(self.clock.count("paintLiveClockWithFrame()"), 1)
        self.assertEqual((self.source + self.clock).count("setInterval(paintLiveClock"), 1)
        self.assertNotIn("requestAnimationFrame(paintLiveClock", self.source + self.clock)

    def test_the_fraction_is_not_a_change_of_words(self):
        # The fitter follows text and child changes in the masthead, never
        # attributes, and the plate's value carries the fraction as one.
        self.assertIn(
            "responsiveTypeMutationObserver.observe(root, {subtree:true, childList:true, characterData:true});",
            self.source)
        self.assertIn('`<b><span data-live-time>${liveTimeText}</span>` +\n'
                      '        `<span class="live-fraction"><span data-hundredths="${liveTime.hundredths}"></span></span></b></div>`',
                      self.source)
        self.assertIn('.live-fraction > span::after { content: "." attr(data-hundredths); }', self.page)
        # It changes with the painted frames, and printed text that changes is
        # laid out from the document down unless its box is sealed: placed, with
        # a size and contents that are nothing to the page outside.
        self.assertIn(".live-fraction > span { position: absolute; inset: 0; contain: layout size style; }", self.page)
        self.assertIn('.live-fraction::before { content: ".00"; visibility: hidden; }', self.page)
        # What a screen reader is told stays in whole seconds, with the unit a
        # bare number under a minute does not carry.
        self.assertIn("(liveTime ? `live time ${liveTime.spoken}; ` : ``) +", self.source)

    def test_the_row_is_fitted_as_one_reading(self):
        self.assertIn('{selector:"#playerhud .turn-live", min:10, max:14},', self.source)
        self.assertNotIn('"#playerhud .turn-live .turn-label"', self.source)
        row = self.page[self.page.index("  .turn-live {"):self.page.index("  .turn-era {")]
        for piece in ("justify-content: safe center;", "margin: 0 12px 4px 0;", "font-size: 14px;",
                      ".turn-live .turn-label { font-size: .8em; }", "font: 900 1.04em/1 var(--font-ui);",
                      "font-variant-numeric: tabular-nums;"):
            self.assertIn(piece, row)

    def test_a_tick_of_the_same_width_is_not_a_change_for_the_fitter(self):
        # A tick that keeps the reading's shape stands as wide (the figures are
        # tabular, above), so the fitter's observer passes it over, before it
        # looks for the panel the change was in.
        clock = self.clock
        block = clock[clock.index("function liveClockTickKeepsShape("):clock.index("let liveClockValue = null;")]
        script = block + r"""
const text = data => ({textContent: data});
const clock = {matches: selector => selector === "[data-live-time]", textContent: ""};
const label = {matches: () => false, textContent: ""};
const tick = (target, was, now) => {
  target.textContent = now;
  return liveClockTickKeepsShape({type: "childList", target, removedNodes: was === null ? [] : [text(was)]});
};
const seen = [
  tick(clock, "1:04", "1:05"), tick(clock, "59", "12"), tick(clock, "1:09:59", "1:10:00"),
  tick(clock, "9", "10"), tick(clock, "59", "1:00"), tick(clock, "9:59", "10:00"),
  tick(clock, null, "0"), tick(label, "1:04", "1:05"),
  liveClockTickKeepsShape({type: "characterData", target: text("1:05"), removedNodes: []}),
];
console.log(JSON.stringify(seen));
"""
        done = subprocess.run([NODE, "-e", script], capture_output=True, text=True, timeout=60)
        self.assertEqual(done.returncode, 0, done.stderr.strip())
        self.assertEqual(json.loads(done.stdout),
                         [True, True, True, False, False, False, False, False, False])
        observer = self.cut("const responsiveTypeMutationObserver = new MutationObserver(records => {",
                            "flushResponsiveType(changedRoots);")
        self.assertIn("for (const record of records) {\n    if (liveClockTickKeepsShape(record)) continue;",
                      observer)
        # The clock still asks for a refit whenever its plate is rebuilt: that
        # is a change of the plate's children, not of the clock's own words.
        self.assertIn("record.target.matches?.(\"[data-live-time]\")", block)

    def test_the_host_readout_writes_no_words_it_already_shows(self):
        # Sampled every five seconds whether or not a host answers; a write of
        # the same words is still a change the fitter's observer answers.
        block = self.cut("function machineMetricText(", "function setDisplayResourceCap(")
        script = r"""
const DISPLAY_CPU_GUIDANCE_CONTROLS = [], DISPLAY_MEMORY_GUIDANCE_CONTROLS = [];
let displayResourceCaps = {cpu: 80, memory: 80};
let machineMetrics = {cpu: null, memory: null, status: "sampling", samples: 0, everAvailable: false};
const writes = [];
const element = id => {
  let words = "";
  return {id, hidden: false, style: {}, classList: {toggle() {}, add() {}, remove() {}},
    setAttribute() {}, removeAttribute() {}, closest: () => null,
    get textContent() { return words; },
    set textContent(next) { words = next; writes.push(id); }};
};
const elements = {};
const document = {getElementById: id => elements[id] ||= element(id)};
""" + block + r"""
const counts = [];
const sample = (status, cpu, memory) => {
  Object.assign(machineMetrics, {status, cpu, memory});
  writes.length = 0;
  updateMachineMetricsDisplay();
  counts.push(writes.length);
};
sample("sampling", null, null); sample("unavailable", null, null); sample("unavailable", null, null);
sample("available", 40, 50); sample("available", 40, 50); sample("available", 95, 50);
console.log(JSON.stringify({counts, cpu: elements["cpu-load-value"].textContent,
  advice: elements["display-load-advice"].textContent}));
"""
        done = subprocess.run([NODE, "-e", script], capture_output=True, text=True, timeout=60)
        self.assertEqual(done.returncode, 0, done.stderr.strip())
        seen = json.loads(done.stdout)
        # First fill: both values and the advice. Unchanged: nothing.
        self.assertEqual(seen["counts"], [3, 3, 0, 3, 0, 2])
        self.assertEqual(seen["cpu"], "95%")
        self.assertTrue(seen["advice"].startswith("CPU is over its warning threshold."))

    def test_a_world_turning_every_few_seconds_is_refitted_in_its_turns(self):
        # The full pass waits for content still as long as its period, so it
        # is never due in a frame between turns that come sooner than that.
        self.assertIn("const RESPONSIVE_TYPE_WHOLE_EVERY_MS = 4000;\n"
                      "const RESPONSIVE_TYPE_SETTLE_MS = RESPONSIVE_TYPE_WHOLE_EVERY_MS;", self.source)


ARENA_STATS_SCENARIOS = r"""
const stored = {};
const localStorage = {getItem: key => stored[key] ?? null, setItem: (key, value) => { stored[key] = value; }};
// The viewer's own calendar: every date here is built from local parts, so
// the day read back is the day written whatever zone the runner keeps.
let now = new Date(2026, 10, 21, 15, 0).getTime();
Date.now = () => now;
const RULES = {strategies: []};
const isBattlefieldMapScript = script => script === "battlefield";
const reportedTurn = st => st.turn;
const victoryVerdict = type => type;
const escapeAttr = text => text;
const hudFoldButton = (name, label) => `<fold ${name}: ${label}>`;
let hudDraws = 0;
const drawPlayerHud = () => { hudDraws++; };
const world = turn => ({server_instance: "one", turn, victory_type: "Science", map: {script: "continents"},
  players: [{id: 0, civ: "Rome"}, {id: 1, civ: "Greece"}]});
let state = world(120);
__SCRIPT__
const expect = (ok, note) => { if (!ok) throw new Error(note); };
const summary = () => {
  const markup = simulationStatsSection();
  const row = markup.match(/<div class="sim-stats-summary"( title="([^"]*)")?>(.*?)<\/div>/);
  expect(row, `no summary in ${markup}`);
  return {text: row[3].replace(/<[^>]+>/g, ""), parts: row[3], title: row[2] ?? null, markup};
};
const reads = (text, title, note) => {
  const got = summary();
  expect(got.text === text && got.title === title, `${note}: read "${got.text}" titled ${got.title}`);
};
// The panel is named for the product, in its heading and in what it tells a
// screen reader.
const titled = summary().markup;
// Its one break is after CIVVIS, so a narrow panel sets it on two lines.
expect(titled.includes("<span>CIVVIS Arena&nbsp;Stats</span>"), "the heading is not CIVVIS Arena Stats");
expect(titled.includes('aria-label="Move CIVVIS Arena Stats; use arrow keys or drag"'), "the handle");
expect(titled.includes("<fold simstats: CIVVIS Arena Stats>"), "the fold control");
expect(!/[^S] Arena Stats|>Arena Stats/.test(titled), "the old title is still printed somewhere");
// Before any game there is no record, so no day.
reads("No finished games yet", null, "an empty record");

// The first game a record counts stamps the day. The day is the summary's
// tooltip, and the line itself gives only the games (operator, 2026-12-06:
// "drop Dec 6 starts from the arena stats. lets just reclaim the space").
recordSimulationResult(state, "first", [0]);
expect(simulationStats.civ.since === now, "the first game did not stamp the start");
reads("1 game, avg 120 turns", "This record began Nov 21, 2026", "one game");
// The games are one part, kept whole, and no day stands before them. Reset
// is written ahead of the summary: it floats beside the first line.
expect(summary().parts === "<span>1 game, avg 120 turns</span>",
  `the summary's parts are ${summary().parts}`);
expect(/<div class="sim-stats-summary-row"><button class="sim-stats-clear"[^>]*>Reset<\/button><div class="sim-stats-summary"/
  .test(summary().markup), "Reset is not ahead of the summary it floats beside");
expect(JSON.parse(stored["civvis-simulation-stats-v1"]).civ.since === now, "the start was not saved");

// Later games add to the record and leave its start where it was.
const began = now;
now = new Date(2026, 10, 23, 9, 30).getTime();
state = world(180);
recordSimulationResult(state, "second", [1]);
expect(simulationStats.civ.since === began, "a later game moved the start");
reads("2 games, avg 150 turns", "This record began Nov 21, 2026", "two games");

// Reset drops the day with the rest; the next game begins a new record.
clearSimulationStats("civ");
expect(simulationStats.civ === undefined, "Reset left a record behind");
reads("No finished games yet", null, "a reset record");
now = new Date(2027, 0, 5, 0, 5).getTime();
recordSimulationResult(state, "third", [0]);
reads("1 game, avg 180 turns", "This record began Jan 5, 2027", "a record begun in January");

// Each mode keeps its own record and its own day.
now = new Date(2027, 0, 9, 23, 55).getTime();
state = {...world(40), map: {script: "battlefield"}};
recordSimulationResult(state, "fourth", [1]);
reads("1 game, avg 40 turns", "This record began Jan 9, 2027", "the Tactics record");
expect(simulationStats.civ.since === new Date(2027, 0, 5, 0, 5).getTime(), "Tactics moved the Civ start");

// A record kept before the stamp existed has no day to give. Its tooltip
// gives none, and counting another game does not date the games already in it.
state = world(200);
simulationStats.civ = {games: 5, turns: 500, civs: {}, agents: {}, victories: {}};
reads("5 games, avg 100 turns", null, "a record with no saved start");
recordSimulationResult(state, "fifth", [0]);
expect(simulationStats.civ.since === undefined, "an old record was dated by a later game");
reads("6 games, avg 117 turns", null, "an old record after another game");
for (const junk of ["soon", -1, 0, null, NaN, 8.7e15])
  expect(simulationStatsStart(junk) === null, `${junk} read as a day`);
// The day is a month and a date, never two numbers a win–loss record could be
// mistaken for, whatever the month.
for (let month = 0; month < 12; month++) {
  const day = simulationStatsStart(new Date(2026, month, 4, 12).getTime());
  expect(/^[A-Z][a-z]{2} 4$/.test(day.short) && day.full === `${day.short}, 2026`,
    `month ${month} reads ${day.short} / ${day.full}`);
}
expect(simulationStatsStart(new Date(2026, 11, 4, 12).getTime()).short === "Dec 4", "December 4");
// The first view opens by default. Switching views still saves the choice.
const views = [...summary().markup.matchAll(/data-sim-stats-view="([a-z]+)"/g)].map(match => match[1]);
expect(views.join() === "strategies,victories,civs", `the views stand as ${views}`);
const pressedView = () => [...summary().markup.matchAll(/data-sim-stats-view="([a-z]+)" aria-pressed="true"/g)]
  .map(match => match[1]).join();
expect(pressedView() === "strategies", "Strategies should open by default");
for (const view of ["victories", "civs"]) {
  rememberSimStatsView(view);
  expect(pressedView() === view && stored[SIM_STATS_VIEW_KEY] === view, `did not select and save ${view}`);
}
rememberSimStatsView("unknown");
expect(pressedView() === "strategies", "an unknown view should fall back to Strategies");
console.log("arena stats checks passed");
"""


@unittest.skipUnless(NODE, "no node on this host; CI runners have one")
class ArenaStatsNameTheProductAndTheDayTheRecordBegan(unittest.TestCase):
    """Operator, 2026-11-21: "change "arena stats" to CIVVIS Arena Stats. add a
    MM-DD start before games". And 2026-12-06: "change arena start to Dec 4
    format. so it doesn't look like a record": "12-04 start" read as a 12–4
    record beside the ledger's own records. Later that day: "drop Dec 6 starts
    from the arena stats. lets just reclaim the space": the day leaves the
    summary's line and is its tooltip only. The views share one line, with
    Strategies first by default. The panel sits below the tracker: "lest put arena
    stats below victory tracker. bottom third for arena stats. top two thirds
    for victory tracker".

    The record is the viewer's own, kept in their browser, so the day is read
    on their calendar. It is stamped with the first game the record counts and
    goes with the rest on Reset. A record that was already being kept when the
    stamp arrived never saved a day, and is given none."""

    def test_a_narrow_panel_breaks_the_line_and_never_a_part(self):
        page = INDEX.read_text(encoding="utf-8")
        for rule in (
            ".sim-stats-summary-row { flex: 0 0 auto; display: flow-root; min-width: 0; overflow: hidden; }",
            ".sim-stats-summary::first-line { line-height: 1.9; }",
            ".sim-stats-summary > span { white-space: nowrap; }",
            ".sim-stats-summary-row .sim-stats-clear { float: right; margin-left: 6px; }",
            # The title stands on two lines where its bar is too narrow for
            # one, and the bar's own width is what decides it.
            "#victoryhud > .sim-stats-region .hud-region-bar { container: sim-stats-bar / inline-size; }",
            "#sim-stats-title > span { min-width: 0; }",
            "@container sim-stats-bar (max-width: 157px) {\n"
            "    #sim-stats-title > span { white-space: normal; text-align: center; line-height: 1.1; }\n  }",
        ):
            self.assertIn(rule, page)
        # It is fitted by the run it really sets, after the rule every heading
        # in the panel shares: the later rule is the one an element keeps.
        source = (ASSETS / "app.js").read_text(encoding="utf-8")
        shared = '{selector:"#victoryhud .hud-section-heading > span", min:8.5, max:12, parentWidth:true},'
        own = '{selector:"#sim-stats-title > span", min:8.5, max:12, parentWidth:true, exact:true},'
        self.assertIn(shared, source)
        self.assertIn(own, source)
        self.assertLess(source.index(shared), source.index(own))

    def test_the_tracker_on_top_and_the_stats_in_the_bottom_third(self):
        page = INDEX.read_text(encoding="utf-8")
        source = (ASSETS / "app.js").read_text(encoding="utf-8")
        # Two thirds and one, until the seam is dragged; the seam then sets the
        # stats' height and the tracker keeps the rest.
        self.assertIn("grid-template-rows: minmax(0, 2fr) var(--sim-stats-height, minmax(0, 1fr));", page)
        self.assertIn("#victoryhud > .victory-region { grid-column: 1; grid-row: 1; min-height: 0; }", page)
        self.assertIn("#victoryhud > .sim-stats-region { grid-column: 1; grid-row: 2; min-height: 0; }", page)
        self.assertNotIn("--sim-stats-cap", page + source)
        # The tracker's bar is the first, under the panel's close control.
        self.assertIn("#victoryhud > .victory-region .hud-region-bar { margin-right: 27px; }", page)
        self.assertNotIn("#victoryhud > .sim-stats-region .hud-region-bar { margin-right: 27px; }", page)
        # The seam rides the stats' top edge, so up makes them taller.
        seam = page[page.index("  .sim-stats-seam {"):]
        seam = seam[:seam.index("}")]
        for piece in ("grid-row: 2;", "align-self: start;", "margin: -6px 9px 0;"):
            self.assertIn(piece, seam)
        self.assertIn("applySimStatsHeight(gesture.startHeight - dy, false);", source)
        self.assertIn('if (event.key === "ArrowUp") next = current + step;', source)
        self.assertIn('const SIM_STATS_HEIGHT_KEY = "civvis-sim-stats-height-v2";', source)
        # A folded section hands its share to the other, at its own end.
        self.assertIn("#victoryhud.sim-stats-collapsed { grid-template-rows: minmax(0, 1fr) min-content; }", page)
        self.assertIn("#victoryhud.victory-collapsed { grid-template-rows: min-content minmax(0, 1fr); }", page)
        # Drawn in that order, so the keyboard and a screen reader meet them so.
        overview = source[source.index("function playerHudOverview()"):]
        overview = overview[:overview.index("\n}\n")]
        tracker = overview.index('`<section class="hud-region victory-region"')
        seam_markup = overview.index('`<button class="sim-stats-seam"')
        stats = overview.index("simulationStatsSection() +")
        self.assertLess(tracker, seam_markup)
        self.assertLess(seam_markup, stats)

    def test_the_views_stand_on_one_line(self):
        page = INDEX.read_text(encoding="utf-8")
        source = (ASSETS / "app.js").read_text(encoding="utf-8")
        row = page[page.index("  .sim-stats-controls {"):]
        row = row[:row.index("}")]
        for piece in ("flex-wrap: nowrap;", "gap: .36em;", "width: max-content; max-width: 100%;",
                      "font-size: var(--type-small);", "white-space: nowrap;"):
            self.assertIn(piece, row)
        self.assertIn(".sim-stats-controls .sim-stats-view { flex: 0 0 auto; padding: .09em .64em; font-size: 1em; }",
                      page)
        self.assertIn('{selector:"#victoryhud .sim-stats-controls", min:7, max:11, slack:8, parentWidth:true},', source)

    def test_the_title_and_the_games_with_the_start_in_the_tooltip(self):
        script = (ASSETS / "app_arena.js").read_text(encoding="utf-8")
        done = subprocess.run(
            [NODE, "-e", ARENA_STATS_SCENARIOS.replace("__SCRIPT__", script)],
            capture_output=True, text=True, timeout=60)
        self.assertEqual(done.returncode, 0, done.stderr.strip())
        self.assertIn("arena stats checks passed", done.stdout)


@unittest.skipUnless(NODE, "no node on this host; CI runners have one")
class LaunchesLeaveTheirSpaceport(unittest.TestCase):
    """A launch starts at its Spaceport and flies its own path, or is not drawn.

    Looking at the whole globe, one satellite launch in six came in over the
    edge of the frame hundreds of pixels from its Spaceport, flew straight
    across the picture and left, and its craft then appeared in orbit somewhere
    else: the pad was round the back, and a climb seen for under a third of its
    film was swapped for a "crossing". Zoomed in, every launch whose pad was off
    the frame did the same. These run the planners themselves.
    """

    def setUp(self):
        self.source = (ASSETS / "app.js").read_text(encoding="utf-8")

    def cut(self, start, end):
        begin = self.source.index(start)
        return self.source[begin:self.source.index(end, begin)]

    def fn(self, name):
        return self.cut(f"function {name}(", "\n}\n") + "\n}\n"

    def line(self, start):
        return self.cut(start, "\n") + "\n"

    def run_node(self, code):
        done = subprocess.run([NODE, "-e", code], capture_output=True, text=True, timeout=60)
        self.assertEqual(done.returncode, 0, done.stderr[-3000:])
        return done.stdout

    STUBS = r'''
const MAPW = 1188, MAPH = 850;
let boxes = [];
function skyWidgetBoxes() { return boxes; }
function spinRunning() { return false; }
let worldSpinPeriodMs = 36000;
const anim = {skySettledOrbits:new Map(), skyOrbitSlots:new Map(), skyLaunches:[]};
function expect(condition, message) { if (!condition) throw Error(message); }
const far = (a, b) => Math.hypot(a.x - b.x, a.y - b.y);
// Places spread evenly over the whole world, the far side included.
function everywhere(count) {
  const out = [];
  for (let index = 0; index < count; index++) {
    const height = 1 - (2 * index + 1) / count, across = Math.sqrt(1 - height * height);
    out.push([Math.cos(index * 2.39996) * across, Math.sin(index * 2.39996) * across, height]);
  }
  return out;
}
'''

    def orbiters(self):
        """Whose orbit a launch flies to, out of app_launches.js."""
        launches = (ASSETS / "app_launches.js").read_text(encoding="utf-8")
        start = launches.index("const SKY_LASER_SEAT")
        return launches[start:launches.index("// Which Spaceports sent up the stations")]

    def projection(self):
        return (self.cut("const PLANET_PROJECT_TRIG", "function planetProjectTrig(")
                + self.fn("planetProjectTrig") + self.fn("planetProject")
                + self.fn("hash2") + self.fn("skyOnStage"))

    def test_a_satellite_starts_on_its_pad_or_comes_round_the_limb(self):
        block = (self.STUBS + self.projection()
                 + self.fn("skyOrbit") + self.line("const SKY_SATELLITE_ALTITUDE_SCALE")
                 + self.fn("skyOrbitSlot") + self.fn("skySatelliteOrbit")
                 + self.fn("skySatelliteAngle") + self.fn("skySatelliteSite")
                 + self.fn("skyCameraIn") + self.fn("skyFlightLens") + self.fn("skySightTest")
                 + self.line("const skyCoastLaw") + self.fn("skySatelliteClimb")
                 + self.line("const SKY_HIDDEN_START") + self.fn("skySatellitePlan")
                 + self.fn("skySatelliteRoute") + self.fn("skyHomeInPicture")
                 + self.line("const SKY_WORLD_IS_A_DOT") + self.line("const SKY_MARKERS")
                 + self.orbiters() + self.fn("skyGlobeFlight"))
        scenarios = r'''
function key(pos) { return pos[0] + "," + pos[1]; }
const PLANET = {cells:new Map([["3,4", {}]])};
let pad = [1, 0, 0];
function skyLaunchPad() { return pad; }
const stage = {left:0, top:0, right:MAPW, bottom:MAPH};
// The whole globe in the picture, as the page opens; pulled back; and zoomed
// in on one face, where most of the world's pads are out of the picture. A
// laser station flies the same climb to an orbit of its own, half a ring out.
for (const mission of ["satellite", "laser"])
for (const [R, least] of [[404.5, .7], [150, .8], [900, .1]]) {
  const CX = MAPW / 2, CY = MAPH / 2;
  const camera = {latitude:.35, longitude:1.1, roll:0}, view = {...camera, radius:1};
  const inSight = skySightTest(R, CX, CY);
  const pads = everywhere(240);
  let drawn = 0, lifted = 0, round = 0;
  pads.forEach((place, index) => {
    pad = place;
    anim.skySettledOrbits.clear(); anim.skyOrbitSlots.clear();
    const player = {id:index % 9 + 1}, now = 1000;
    const launch = {mission, station:2, duration:3200, t0:now, endsAt:now + 3200, originPos:[3, 4]};
    const film = skyGlobeFlight(launch, player, undefined, {satellite:[player]}, camera, R, CX, CY, stage, 36);
    expect(launch.route.kind === (film ? "orbit" : "unseen"), "a launch to orbit is its climb or nothing: " + launch.route.kind);
    // A station settles its own orbit and leaves its civilization's alone, or
    // the satellite already up there would jump onto a new one.
    const flyer = skyOrbiter(launch, player), ring = mission === "laser" ? SKY_LASER_RING : 0;
    expect(anim.skySettledOrbits.has(flyer.id) &&
           (mission === "satellite" || !anim.skySettledOrbits.has(player.id)), "the wrong orbit was settled");
    // Whatever is drawn of it, the climb is the one from this pad to this orbit.
    const climb = skySatelliteRoute(launch, flyer, ring, view, R, CX, CY);
    const site = planetProject(pad, view, R, CX, CY);
    expect(far(climb.pointAt(0), site) < 1e-6, "the climb does not start on the pad");
    const orbit = skySatelliteOrbit(flyer, ring, R);
    const craft = planetProject(skySatelliteSite(orbit, skySatelliteAngle(orbit, launch.endsAt)), view, R, CX, CY);
    expect(far(climb.pointAt(1), craft) < 1e-3, "the climb does not end where the craft is: " + far(climb.pointAt(1), craft));
    if (!film) return;
    drawn++;
    // The film opens with the rocket standing on a pad in sight, or out of sight.
    const clock = (now - launch.t0) / launch.duration, opens = film.pointAt(clock);
    if (inSight(site) && clock === 0) { lifted++; return; }
    expect(!inSight(opens) || far(opens, site) < 30,
      `pad ${index}: the film opens ${far(opens, site).toFixed(0)} px from a hidden pad, in plain sight`);
    // And where it first shows is the limb or the edge of the frame on its own
    // climb, never open sky, and it is in sight for longer than a blink.
    let first = null, shown = 0;
    for (let step = 0; step <= 800; step++) {
      const point = film.pointAt(clock + (1 - clock) * step / 800);
      if (!inSight(point)) continue;
      first = first || point;
      shown += (1 - clock) * launch.duration / 800;
    }
    expect(first && shown >= 200, `pad ${index}: a drawn launch in sight for ${shown.toFixed(0)} ms`);
    const limb = Math.abs(Math.hypot(first.x - CX, first.y - CY) - R);
    const edge = Math.min(first.x, MAPW - first.x, first.y, MAPH - first.y);
    expect(Math.min(limb, edge) < 14 || far(first, site) < 30,
      `pad ${index}: appears in open sky, ${limb.toFixed(0)} px off the limb and ${edge.toFixed(0)} px inside the frame`);
    round++;
  });
  expect(drawn >= pads.length * least, `${mission}, radius ${R}: only ${drawn} of ${pads.length} launches are drawn`);
  expect(lifted > 0 && (R > 500 || round > 0), `${mission}, radius ${R}: ${lifted} lift-offs and ${round} round the limb`);
}
'''
        self.run_node(block + scenarios)

    def test_the_mission_planner_never_flies_a_rocket_in_from_the_edge(self):
        block = (self.STUBS + self.projection()
                 + self.fn("skyLineSpanInBox") + self.fn("skyLaunchVisibleStretch") + self.fn("skyLaunchFilm")
                 + self.line("const SKY_THRUST_POWER") + self.fn("skyThrustLaw")
                 + self.line("const skyCoastLaw") + self.cut("const skyBrakeLaw", "};") + "};\n"
                 + self.fn("skyHomeInPicture") + self.fn("skyLaunchPassesHere")
                 + self.line("const SKY_WORLD_IS_A_DOT") + self.line("const SKY_MARKERS")
                 + self.fn("skyArrivalRoute")
                 + self.fn("skyPlanMission") + self.fn("skyOrbitSlot") + self.orbiters()
                 + self.fn("skyGlobeFlight"))
        scenarios = r'''
function key(pos) { return pos[0] + "," + pos[1]; }
const PLANET = {cells:new Map([["3,4", {center:[0, -1, 0]}]])};
let pad = [0, -1, 0], goal = {x:0, y:0}, ascent = null;
function skyLaunchPad() { return pad; }
function skyLaunchEnd() { return goal; }
function skyBestAscent() { return ascent; }
function skyAscentAt(shape, progress) { return {x:progress * 100, y:0, z:1}; }
function skyLandingApproach() { return null; }
function skyLaunchFlyby() { return {flyby:true}; }
function skyTransferRoute() { return {transfer:true}; }
function skySatellitePlan() { throw Error("not a satellite"); }
function skyDotDeparture() { throw Error("not a satellite"); }
const stage = {left:0, top:0, right:MAPW, bottom:MAPH};
const camera = {latitude:0, longitude:-Math.PI / 2, roll:0};
const crews = {satellite:[], moon:[], mars:[], expedition:[]};
function fly(radius, centerX, centerY, known = true) {
  const launch = {mission:"moon", duration:2800, t0:0, endsAt:2800, originPos:known ? [3, 4] : null};
  const film = skyGlobeFlight(launch, {id:1}, {id:"moon", x:goal.x, y:goal.y, r:6}, crews,
                              camera, radius, centerX, centerY, stage, 36);
  return {launch, film, kind:launch.route.kind};
}
const CX = MAPW / 2, CY = MAPH / 2;

// The world fills its share of the picture, the Moon is far off the frame, and
// no climb from this pad can be seen: nothing is drawn. It was a crossing.
goal = {x:-20000, y:-9000}; ascent = null;
let flown = fly(404.5, CX, CY);
expect(flown.kind === "unseen" && flown.film === null, "an unseen launch was drawn: " + flown.kind);
// One that can be seen is the climb from its pad.
ascent = {from:0, law:clock => clock};
flown = fly(404.5, CX, CY);
expect(flown.kind === "ascent" && flown.film && !flown.film.entering, "a visible climb was not flown");

// Home a marble and the Moon off the frame up and to the left: the rocket
// leaves the marble on the Moon's bearing, whatever way east is at its pad.
ascent = {from:0, law:clock => clock};
flown = fly(8, CX, CY);
expect(flown.kind === "depart", "a marble's rocket climbed east instead of leaving: " + flown.kind);
const out = {x:flown.film.end.x - flown.film.start.x, y:flown.film.end.y - flown.film.start.y};
const bearing = {x:goal.x - CX, y:goal.y - CY};
const cosine = (out.x * bearing.x + out.y * bearing.y) / (Math.hypot(out.x, out.y) * Math.hypot(bearing.x, bearing.y));
expect(far(flown.film.start, {x:CX, y:CY}) <= 8 + 1e-6, "the departure does not start at home");
expect(cosine > .999 && flown.film.leaving, "the departure is not on the Moon's bearing: " + cosine);
expect(flown.film.law(0) === 0 && flown.film.law(.5) < .3, "a departure starts from rest");
// Too small to show its cities is still a marble, and a pad round the back of
// it is behind it: the rocket comes out from behind the world.
pad = [0, 1, 0];
flown = fly(40, CX, CY);
expect(flown.kind === "depart" && flown.film.pointAt(0).z < 0 && flown.film.pointAt(1).z === 0,
  "a far-side departure was drawn across the face of the world");
pad = [0, -1, 0];

// Both ends in the picture: the whole trip, however big home is drawn.
goal = {x:CX + 420, y:CY - 60};
expect(fly(150, CX, CY).kind === "transfer", "a trip in the picture was not flown whole");
expect(fly(3, CX, CY).kind === "transfer", "a trip between dots was not flown whole");

// An empire whose lands were never seen has no pad to be watched leaving.
goal = {x:-20000, y:-9000};
expect(fly(404.5, CX, CY, false).kind === "unseen", "a rocket left a stand-in pad");
expect(fly(40, CX, CY, false).kind === "depart", "a marble needs no pad to leave from");

// Parked at another world with home far out of the picture: it goes by, as
// before. Home back in the picture before it has: nothing is flown across it.
goal = {x:MAPW * 4, y:CY};
flown = fly(40, -6000, CY);
expect(flown.kind === "crossing" && flown.film && flown.film.flyby, "the flyby went away");
const late = {mission:"moon", duration:2800, t0:0, endsAt:2800, originPos:[3, 4], route:{kind:"crossing"}};
expect(skyGlobeFlight(late, {id:1}, {id:"moon", x:goal.x, y:goal.y, r:6}, crews,
                      camera, 404.5, CX, CY, stage, 36) === null, "a crossing was flown over home");
'''
        self.run_node(block + scenarios)

    def test_a_board_shows_only_the_climb_that_is_in_its_frame(self):
        block = (self.STUBS + self.line("const SKY_THRUST_POWER") + self.fn("skyThrustLaw")
                 + self.fn("skyBoardFlight"))
        scenarios = r'''
const stage = {left:-500, right:500, top:-300, bottom:300};
const climb = (x, y) => ({start:{x, y}, law:clock => clock,
                          pointAt:progress => ({x:x + 40 * progress, y:y - 900 * progress})});
// A pad above the frame climbs away from it: not drawn. It used to come up
// through the picture from the bottom edge.
expect(skyBoardFlight({}, climb(0, -400), stage) === null, "a launch off the board was drawn passing through");
// A pad below the frame climbs up into it, already moving.
const entering = skyBoardFlight({}, climb(0, 500), stage);
expect(entering && entering.entering && entering.law(0) > .15, "a climb into the frame did not come in moving");
// A pad in the frame is the route as planned.
const plain = climb(0, 100);
expect(skyBoardFlight({}, plain, stage) === plain, "a launch in the frame was changed");
'''
        self.run_node(block + scenarios)

    def test_the_pad_is_the_spaceport_and_a_craft_keeps_its_ring(self):
        block = (self.STUBS + self.fn("districtIconPositions") + self.fn("citySpaceportPos")
                 + self.fn("skyLaunchOrigin") + self.fn("skyOrbitSlot"))
        scenarios = r'''
const RULES = {districts:{spaceport:{}, campus:{}, cosmodrome:{replaces:"spaceport"}}};
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const project = "launch_earth_satellite";
// The city that ran the project, then any Spaceport of the empire.
let prev = {cities:[{id:1, owner:2, queue:[{unit:"settler"}], districts:{spaceport:[9, 9]}},
                    {id:2, owner:2, queue:[{project}], districts:{campus:[1, 1], spaceport:[5, 6]}}]};
let next = {cities:prev.cities.map(city => ({...city, queue:[]})), map:{tiles:[]}};
expect(same(skyLaunchOrigin(prev, next, 2, project), [5, 6]), "not the Spaceport that ran the project");
expect(same(skyLaunchOrigin({cities:[]}, next, 2, project), [9, 9]), "not a Spaceport of the empire");
// Through another civilization's eyes the rival's cities keep their districts
// to themselves, but the map shows the Spaceport on its tile.
next = {cities:[{id:2, owner:2, queue:[]}],
        map:{tiles:[{pos:[4, 4], owner:2, district:"campus"}, {pos:[7, 2], owner:3, district:"spaceport"},
                    {pos:[8, 3], owner:2, district:"cosmodrome"}]}};
expect(same(skyLaunchOrigin({cities:[]}, next, 2, project), [8, 3]), "the map's own Spaceport was not found");
expect(skyLaunchOrigin({cities:[]}, {cities:[], map:{tiles:[]}}, 2, project) === null, "a pad was made up");

// Two craft up, then a civilization earlier in the roster launches: the two
// keep their rings and the newcomer takes the next one out.
const a = {id:0}, b = {id:1}, c = {id:2};
expect(skyOrbitSlot([b, c], b) === 0 && skyOrbitSlot([b, c], c) === 1, "rings are not dealt in order");
expect(skyOrbitSlot([a, b, c], b) === 0 && skyOrbitSlot([a, b, c], c) === 1, "a launch moved the craft already up");
expect(skyOrbitSlot([a, b, c], a) === 2, "the newcomer did not take the next ring");
expect(skyOrbitSlot([b, c], a) === -1, "a civilization with no craft was given a ring");
'''
        self.run_node(block + scenarios)

    def test_every_laser_station_leaves_the_spaceport_that_built_it(self):
        """A Lagrange Laser Station is the one launch a civilization repeats.

        It is a count, not a row of `science_projects`, and several can finish
        in one frame from different Spaceports. These run the queueing and the
        choice of pad themselves, out of the script the page loads.
        """
        launches = (ASSETS / "app_launches.js").read_text(encoding="utf-8")
        start = launches.index("const SKY_LASER_SEAT")
        block = (self.STUBS + self.fn("districtIconPositions") + self.fn("citySpaceportPos")
                 + self.fn("statePlayerAnchor")
                 + launches[launches.index("const SKY_LAUNCH_TOP_RATE"):
                            launches.index("// All launch views use one silhouette vocabulary.")]
                 + launches[start:launches.index("// How much of one station is out of its rocket")])
        scenarios = r'''
const RULES = {districts:{spaceport:{}, campus:{}, cosmodrome:{replaces:"spaceport"}}};
const SKY_LAUNCH_FLIGHTS = {laser:{project:"lagrange_laser_station", duration:3200, rocket:"orbital", station:true}};
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const laser = {project:"lagrange_laser_station"};
const city = (id, pad, queue, production) =>
  ({id, owner:2, queue, production, districts:{spaceport:pad}});
// Three cities were building stations. One has gone on to something else, one
// started a second station (its production began again), one is still at it.
let prev = {cities:[city(1, [3, 3], [laser], 400), city(2, [5, 6], [laser], 590),
                    city(3, [8, 1], [laser], 580), city(4, [9, 9], [{unit:"tank"}], 50)]};
let next = {cities:[city(1, [3, 3], [laser], 460), city(2, [5, 6], [{unit:"tank"}], 20),
                    city(3, [8, 1], [laser], 12), city(4, [9, 9], [{unit:"tank"}], 90)],
            map:{tiles:[]}};
expect(same(skyLaserOrigins(prev, next, 2, 2), [[5, 6], [8, 1]]),
       "not the two Spaceports that finished: " + JSON.stringify(skyLaserOrigins(prev, next, 2, 2)));
expect(same(skyLaserOrigins(prev, next, 2, 1), [[5, 6]]), "one station, and not from the city that finished it");
// More stations than cities seen finishing: the one still building is the
// likeliest of the rest, then any other Spaceport of the empire.
expect(same(skyLaserOrigins(prev, next, 2, 4), [[5, 6], [8, 1], [3, 3], [9, 9]]),
       "the spare pads are out of order: " + JSON.stringify(skyLaserOrigins(prev, next, 2, 4)));
// Through another civilization's eyes no queue is shown and no districts, but
// the map still has the Spaceport on its tile.
const fogged = {cities:[{id:2, owner:2}],
                map:{tiles:[{pos:[7, 2], owner:3, district:"spaceport"}, {pos:[8, 3], owner:2, district:"cosmodrome"}]}};
expect(same(skyLaserOrigins({cities:[]}, fogged, 2, 2), [[8, 3], [8, 3]]), "the map's own Spaceport was not found");
expect(same(skyLaserOrigins({cities:[]}, {cities:[], map:{tiles:[]}}, 2, 1), [null]), "a pad was made up");

// The count is what launches. One more station is one rocket, from its pad.
const seat = count => ({id:2, laser_stations:count});
queueSkyLaserLaunches(prev, next, seat(1), seat(0), 1000);
expect(anim.skyLaunches.length === 1, "one station did not queue one launch");
let [first] = anim.skyLaunches;
expect(first.mission === "laser" && first.station === 1 && first.playerId === 2, "the launch is not the station's");
expect(same(first.originPos, [5, 6]) && first.t0 === 1000 && first.endsAt === 4200, "wrong pad or clock");
// The same transition seen twice is still one launch, and a count that did
// not move, or a server that sends none, launches nothing.
queueSkyLaserLaunches(prev, next, seat(1), seat(0), 1500);
queueSkyLaserLaunches(prev, next, seat(1), seat(1), 1500);
queueSkyLaserLaunches(prev, next, {id:2}, {id:2}, 1500);
queueSkyLaserLaunches(prev, next, seat(0), seat(1), 1500);
expect(anim.skyLaunches.length === 1, "a launch was queued for no new station");
// Two in one frame go up one after the other, each from its own Spaceport.
anim.skyLaunches.length = 0;
queueSkyLaserLaunches(prev, next, seat(3), seat(1), 2000);
expect(same(anim.skyLaunches.map(l => [l.station, l.t0, l.originPos]),
            [[2, 2000, [5, 6]], [3, 2000 + SKY_LASER_STAGGER, [8, 1]]]), "two stations are not a volley of two");
// A page that fell a long way behind is not owed a rocket for every station
// it missed: the newest few fly and the rest are simply up there.
anim.skyLaunches.length = 0;
queueSkyLaserLaunches(prev, next, seat(9), seat(1), 3000);
expect(same(anim.skyLaunches.map(l => l.station), [7, 8, 9]), "the volley is not the newest stations");
expect(SKY_LASER_VOLLEY === 3 && skyLaserStations(seat(9)) === 9 && skyLaserStations({}) === 0 &&
       skyLaserStations(seat(1e6)) === SKY_LASER_MOST, "the count is not bounded");
// Nobody was seen building it and no Spaceport is in sight: the empire's city.
anim.skyLaunches.length = 0;
queueSkyLaserLaunches({cities:[]}, {cities:[{id:7, owner:2, is_capital:true, pos:[2, 2]}], map:{tiles:[]}},
                      seat(1), seat(0), 0);
expect(same(anim.skyLaunches[0].originPos, [2, 2]), "the fallback is not the empire's own city");

// A station's orbit is its own. No two stations share one and none is a
// civilization's, for any seat a game can hold.
const ids = new Set();
for (let player = 0; player < 64; player++) {
  ids.add(player);
  for (let station = 1; station <= SKY_LASER_MOST; station++)
    ids.add(skyLaserOrbiter(player, station).id);
}
expect(ids.size === 64 * (SKY_LASER_MOST + 1), "two craft share an orbit");
expect(skyOrbiter({mission:"laser", station:3}, {id:5}).id === skyLaserOrbiter(5, 3).id, "a station flew to another orbit");
const civ = {id:5};
expect(skyOrbiter({mission:"satellite"}, civ) === civ, "a satellite did not fly to its civilization's orbit");
'''
        self.run_node(block + scenarios)


@unittest.skipUnless(NODE, "no node on this host; CI runners have one")
class ALaunchKeepsUpWithTheGame(unittest.TestCase):
    """Operator, 2026-12-22: "lets make the rocket launch animations faster on
    faster game speeds. maybe up to 4x the current speed at max speed", and the
    same day "cut the new speed in half for rocket launches on max speed".

    A launch is a wall-clock film of about three seconds up and three down, and
    a world watched at Max plays a whole game in about ten. These run the
    queueing, the landing's clock and the fly-by themselves, out of the scripts
    the page loads."""

    def test_a_launch_is_played_up_to_twice_as_fast_the_faster_the_world_is_watched(self):
        app = (ASSETS / "app.js").read_text(encoding="utf-8")
        launches = (ASSETS / "app_launches.js").read_text(encoding="utf-8")

        def cut(source: str, start: str, end: str) -> str:
            begin = source.index(start)
            return source[begin:source.index(end, begin)]

        def fn(name: str) -> str:
            return cut(app, f"function {name}(", "\n}\n") + "\n}\n"

        def line(start: str) -> str:
            return cut(app, start, "\n") + "\n"

        code = (
            cut(launches, "const SKY_LAUNCH_TOP_RATE", "// All launch views use one silhouette vocabulary.")
            + cut(launches, "const SKY_LASER_SEAT", "// How much of one station is out of its rocket")
            + cut(app, "const SKY_CHAIN = {", "// A mission lifts off from the Spaceport")
            + fn("districtIconPositions") + fn("citySpaceportPos") + fn("statePlayerAnchor")
            + fn("skyLaunchOrigin") + fn("queueSkyLaunches") + fn("activeSkyLaunches")
            + fn("skyExpeditionArrived")
            + line("const SKY_TOUCHDOWN_MS") + line("const SKY_LANDING_MISSION") + fn("skyLandingUnderway")
            + line("const SKY_LABEL_TOP") + line("const SKY_FLYBY_MS") + line("const SKY_FLYBY_TOP")
            + fn("skyLaunchFlyby")
        )
        stubs = r"""
let state = null;
const livePause = {available:false};
const anim = {skyLaunches:[]};
const SHOW_ROCKET_ANIMATIONS = true, REDUCED_MOTION_QUERY = {matches:false};
const RULES = {districts:{spaceport:{}}};
const performance = {now:() => 0};
const skyCoastLaw = clock => clock;
function skyWidgetBoxes() { return []; }
function expect(condition, message) { if (!condition) throw Error(message); }
const near = (a, b) => Math.abs(a - b) < 1e-6;
"""
        scenarios = r"""
// The page's own caps, as milliseconds a turn. Max is none.
const watched = pace => ({spectate:true, pace});
expect(skyLaunchRate(watched(0)) === 2, "Max is not twice the film: " + skyLaunchRate(watched(0)));
expect(near(skyLaunchRate(watched(100)), 5 / 3), "ten turns a second is not five thirds: " + skyLaunchRate(watched(100)));
for (const pace of [1000, 2000, 5000, 10000])
  expect(skyLaunchRate(watched(pace)) === 1, `a world at ${pace} ms a turn does not play the film as it was cut`);
const ladder = [1000, 500, 200, 100, 0].map(pace => skyLaunchRate(watched(pace)));
for (let index = 1; index < ladder.length; index++)
  expect(ladder[index] > ladder[index - 1], "a faster world does not launch faster: " + ladder);
expect(skyLaunchRate(watched(1)) < 2, "a capped world launches as fast as Max");
// A seat somebody is playing, a live Civilization VI game and a world that
// has not said its pace are all played as the film was cut.
expect(skyLaunchRate({spectate:false, pace:0}) === 1, "a played seat's launch is hurried");
expect(skyLaunchRate({spectate:true}) === 1 && skyLaunchRate(null) === 1, "an unknown pace hurried a launch");
livePause.available = true;
expect(skyLaunchRate(watched(0)) === 1, "a live game's launch is hurried");
livePause.available = false;

const seat = (projects, extras = {}) => ({id:2, alive:true, science_projects:projects, ...extras});
const frame = (pace, projects, extras) => ({seed:7, spectate:true, pace, players:[seat(projects, extras)],
  cities:[{id:1, owner:2, is_capital:true, pos:[4, 4]}], map:{tiles:[]}});
function launched(pace, mission = "launch_moon_landing") {
  anim.skyLaunches.length = 0;
  queueSkyLaunches(frame(pace, []), frame(pace, [mission]), 1000);
  expect(anim.skyLaunches.length === 1, "one mission is not one launch");
  return anim.skyLaunches[0];
}
// The Moon flight is 2.8 s of film: all of it at one turn a second, three fifths
// at ten, half at Max. The record ends when the flight does.
for (const [pace, rate] of [[1000, 1], [100, 5 / 3], [0, 2]]) {
  const moon = launched(pace);
  expect(near(moon.rate, rate) && near(moon.duration, 2800 / rate) && near(moon.endsAt, 1000 + 2800 / rate),
         `the Moon flight at ${pace} ms a turn: ` + JSON.stringify(moon));
}
// The landing that follows runs on the same clock as the flight that brought it.
// (The painter leaves the landing's length on the record as `labelPause`.)
const touchDown = launch => { launch.touchdown = {}; launch.labelPause = 2800 / launch.rate; return launch; };
let moon = touchDown(launched(0));
let landing = skyLandingUnderway(2, "moon", moon.t0 + moon.duration + 350);
expect(landing && near(landing.progress, .25), "at Max the landing is not half of its film: " + landing?.progress);
moon = touchDown(launched(1000));
landing = skyLandingUnderway(2, "moon", moon.t0 + moon.duration + 350);
expect(landing && near(landing.progress, .125), "at one turn a second the landing is not its own film: " + landing?.progress);

// An expedition's arrival is a landing with no flight before it, and its
// record lasts exactly as long as that landing does.
anim.skyLaunches.length = 0;
const far = {exoplanet_distance:50, victories:{science:{distance_target:50}}};
queueSkyLaunches(frame(0, ["exoplanet_expedition"], {exoplanet_distance:49, victories:far.victories}),
                 frame(0, ["exoplanet_expedition"], far), 5000);
const arrival = anim.skyLaunches.find(launch => launch.mission === "arrival");
expect(arrival && arrival.rate === 2 && near(arrival.labelPause, 1400), "the arrival is not hurried: " + JSON.stringify(arrival));
expect(near(skyLandingUnderway(2, "exo", 5700).progress, .5), "the arrival's landing is out of step with its record");
expect(activeSkyLaunches(6399).includes(arrival) && !activeSkyLaunches(6400).includes(arrival),
       "the arrival's record does not end with its landing");

// A rocket going by another world crosses the frame at its own launch's rate.
const stage = {left:0, top:0, right:800, bottom:500};
const passing = {t0:100, rate:2}, unhurried = {t0:100};
skyLaunchFlyby(passing, stage, 20); skyLaunchFlyby(unhurried, stage, 20);
expect(near(passing.duration, 1100) && near(passing.endsAt, 1200), "a fly-by at Max: " + JSON.stringify(passing));
expect(unhurried.duration === 2200 && unhurried.endsAt === 2300, "a fly-by with no rate is not the film as cut");

// Laser stations finished together go up one after another, the gaps between
// them shortened with the flights.
anim.skyLaunches.length = 0;
const stations = count => ({id:2, laser_stations:count});
const sky = pace => ({spectate:true, pace, cities:[{id:1, owner:2, is_capital:true, pos:[4, 4]}], map:{tiles:[]}});
queueSkyLaserLaunches(sky(0), sky(0), stations(3), stations(0), 1000);
expect(anim.skyLaunches.length === 3 &&
       anim.skyLaunches.every((launch, index) => launch.rate === 2 && near(launch.t0, 1000 + index * 450) &&
         near(launch.duration, 1600) && near(launch.endsAt, launch.t0 + 1600)),
       "a volley at Max: " + JSON.stringify(anim.skyLaunches));
"""
        done = subprocess.run([NODE, "-e", stubs + code + scenarios], capture_output=True, text=True, timeout=30)
        self.assertEqual(done.returncode, 0, done.stderr.strip()[-3000:])


    def test_a_landing_site_is_chosen_for_as_long_as_that_landing_will_take(self):
        """A site has to face the viewer until its flag has stood a while, on a
        world that turns the whole time. A landing played four times as fast is
        down four times sooner, so the world has turned less by then, and ground
        the slower landing would have lost round the back is still a seat."""
        app = (ASSETS / "app.js").read_text(encoding="utf-8")
        launches = (ASSETS / "app_launches.js").read_text(encoding="utf-8")

        def cut(source: str, start: str, end: str) -> str:
            begin = source.index(start)
            return source[begin:source.index(end, begin)]

        code = (
            cut(launches, "function skyLaunchMs(", "// All launch views use one silhouette vocabulary.")
            + cut(app, "const SKY_SITE_STAYS_MS", "\n") + "\n"
            + cut(app, "const SKY_SITE_CHOICES", "\n") + "\n"
            + cut(app, "const SKY_TOUCHDOWN_MS", "\n") + "\n"
            + cut(app, "function skySettleLandingSite(", "\n}\n") + "\n}\n"
        )
        scenarios = r"""
const MAPW = 1000, MAPH = 800, SKY_LANDER_SCALE = .8;
const WORLD_SPIN = true, SPEC = true, worldSpinPeriodMs = 36000;
const SKY_LAUNCH_FLIGHTS = {moon:{body:"moon", rocket:"saturn_v"}};
const SKY_SETTLED_SITES = new Map();
function spinAvailable() { return true; }
function skyGroundFade() { return 1; }
function skyOnCanvas() { return true; }
function skyRocketGeometry() { return {length:10}; }
function skyLandingMarkSize() { return 10; }
function skyWidgetBoxes() { return []; }
function skyBodyCamera() { return {longitude:0}; }
function skyLandingSite() { return [1, 0, 0]; }
function hash2() { return .5; }
// Every lens the chooser looks through, as how long from now it is for.
let waits = [];
function planetProject(site, lens) {
  waits.push(Math.round(-lens.longitude / (2 * Math.PI) * worldSpinPeriodMs));
  return {x:500, y:400, z:1};
}
function expect(condition, message) { if (!condition) throw Error(message); }
function looked(launch) {
  waits = [];
  skySettleLandingSite(launch, {id:2}, {id:"moon", r:100, x:500, y:400}, [], 1000);
  return waits.join(",");
}
// Still two seconds out: now, at arrival, flag up, and four seconds standing.
expect(looked({t0:0, duration:3000}) === "0,2000,4800,8800",
       "a landing played as cut is not looked ahead to its own end: " + looked({t0:0, duration:3000}));
expect(looked({t0:0, duration:3000, rate:4}) === "0,2000,2700,6700",
       "a landing played four times as fast is looked ahead as if it were slow: " +
       looked({t0:0, duration:3000, rate:4}));
"""
        done = subprocess.run([NODE, "-e", code + scenarios], capture_output=True, text=True, timeout=30)
        self.assertEqual(done.returncode, 0, done.stderr.strip()[-3000:])


class AMapLensSaysItsKey(unittest.TestCase):
    def test_every_map_lens_names_the_key_that_opens_it(self):
        """Settler alone wore a "4", which on a phone read as a count."""
        page = (ASSETS.parent / "index.html").read_text(encoding="utf-8")
        app = (ASSETS / "app.js").read_text(encoding="utf-8")
        keys = dict(re.findall(r'key: "(\d)", spectator: true, run: \(\) => setMapLens\("(\w+)"\)', app))
        self.assertEqual(len(keys), 9)
        for key, lens in keys.items():
            title = re.search(rf'data-map-lens="{lens}"[^>]*title="([^"]*)"', page)[1]
            self.assertTrue(title.endswith(f" ({key})"), title)

    def test_the_map_tack_banner_names_its_own_key(self):
        """It said "3 to exit", and 3 opens the Appeal lens."""
        app = (ASSETS / "app.js").read_text(encoding="utf-8")
        self.assertIn('{id: "AddMapTack", key: "a", shift: true,', app)
        self.assertIn("MAP TACK — click a tile to put a 📍 there or take it away (Shift+A or Esc to stop)", app)

    @unittest.skipUnless(NODE, "no node on this host; CI runners have one")
    def test_a_district_lens_says_whether_the_district_earns_adjacency(self):
        """Vietnam's Thành does and Sweden's Encampment does not."""
        app = (ASSETS / "app.js").read_text(encoding="utf-8")
        code = """
const assert = require("node:assert/strict");
let state = {view_player:0, players:[{civ:"Sweden"}, {civ:"Vietnam"}]};
const RULES = {districts:{campus:{adjacency:{mountain:{science:1}}}, encampment:{},
  thanh:{replaces:"encampment", unique_to:"Vietnam", adjacency:{district:{culture:2}}}}};
const titleCase = s => s[0].toUpperCase() + s.slice(1);
"""
        code += app[app.index("function districtLensOmniscient("):app.index("function districtLensChoices(")]
        code += app[app.index("function districtLensFamily("):app.index("function districtLensIsFamily(")]
        code += app[app.index("function districtLensFamilyHasAdjacency("):app.index("const SETTLE_DISK = []")]
        code += """
assert.equal(districtLensInfo("campus"), "CAMPUS LENS — the number is what one would earn from the tiles beside it · counts only the tiles Sweden knows");
assert.match(districtLensInfo("encampment"), /^ENCAMPMENT LENS — the lit tiles can take one · it earns nothing /);
state.view_player = 1;
assert.match(districtLensInfo("thanh"), /^THANH LENS — the number is .* Vietnam knows$/);
state = {spectate:true, players:[]};
assert.match(districtLensInfo("encampment"), /^ENCAMPMENT LENS — the number is .* for every civilization$/);
"""
        done = subprocess.run([NODE, "-e", code], capture_output=True, text=True, timeout=30)
        self.assertEqual(done.returncode, 0, done.stderr.strip()[-3000:])


@unittest.skipUnless(NODE, "no node on this host; CI runners have one")
class AGreatGeneralSaysWhereToRetire(unittest.TestCase):
    def test_the_unit_panel_names_the_tile_and_shows_no_health(self):
        """The Retire button is there only on the right tile, and nothing said
        which. He read as a unit on 100 health too, and nobody can hurt him."""
        app = (ASSETS / "app.js").read_text(encoding="utf-8")
        code = """
const assert = require("node:assert/strict");
const RULES = {units:{great_general:{moves:4}, builder:{moves:2}, warrior:{moves:2, strength:20}},
  great_people:{gustavus_adolphus:{name:"Gustavus Adolphus"}},
  great_people_words:{gustavus_adolphus:["A free Bombard", "Retires on a tile with no military unit"]}};
const titleCase = s => s.replace(/_/g, " ").replace(/\\b\\w/g, c => c.toUpperCase());
const escapeAttr = s => String(s);
"""
        code += app[app.index("const CAPTURE_ONLY_CIVILIAN_UNITS"):app.index("// The command map uses")]
        code += app[app.index("const greatPersonWords ="):app.index("function empireGreatPeople(")]
        code += app[app.index("function unitPlaque("):app.index("function drawUbar(")]
        code += """
const plaque = unit => unitPlaque({hp:100, moves_left:4, ...unit}, {});
const his = plaque({type:"great_general", person:"gustavus_adolphus"});
assert.match(his, /Gustavus Adolphus/);
assert.match(his, />Great General<.*>A free Bombard<br>Retires on a tile with no military unit</);
assert.doesNotMatch(his, /health|capturable/);
assert.match(plaque({type:"warrior"}), /100 of 100 health/);
assert.match(plaque({type:"warrior", moves_left:3, max_moves:3}), /<b>3\\/3<\\/b>/);
assert.match(plaque({type:"warrior", moves_left:1, max_moves:3}), /<b>1\\/3<\\/b>/);
assert.match(plaque({type:"builder"}), /capturable/);
"""
        done = subprocess.run([NODE, "-e", code], capture_output=True, text=True, timeout=30)
        self.assertEqual(done.returncode, 0, done.stderr.strip()[-3000:])


@unittest.skipUnless(NODE, "no node on this host; CI runners have one")
class TheSolarSystemIsUnderTheRealEarthOnly(unittest.TestCase):
    """The Moon, Mars, the Sun's planets and the real stars stand over the real Earth.

    They used to stand over every globe: a rolled Continents planet was called
    Earth, had the Moon sixty of its radii away and Mars beyond it, and paid for
    all of it on every frame (the roster of some eighty bodies was rebuilt, and
    each one placed, whether or not any was on the stage). Only a map that is
    the Earth has that system now. Every other globe is a world alone: no other
    body is placed, tiled or drawn, the zoom stops at the world itself, and its
    rockets leave it. These run the client's own functions.
    """

    def setUp(self):
        self.source = "".join((ASSETS / name).read_text(encoding="utf-8") for name in ("app.js", "app_camera.js"))
        self.palette = (ASSETS / "app_palette.js").read_text(encoding="utf-8")
        self.launches = (ASSETS / "app_launches.js").read_text(encoding="utf-8")

    def cut(self, start, end, source=None):
        source = self.source if source is None else source
        begin = source.index(start)
        return source[begin:source.index(end, begin)]

    def fn(self, name, source=None):
        return self.cut(f"function {name}(", "\n}\n", source) + "\n}\n"

    def line(self, start, source=None):
        return self.cut(start, "\n", source) + "\n"

    def run_node(self, code):
        done = subprocess.run([NODE, "-e", code], capture_output=True, text=True, timeout=60)
        self.assertEqual(done.returncode, 0, done.stderr[-3000:])
        return done.stdout

    def engine_scripts(self):
        """Every map script's id, and those the engine draws from the real Earth."""
        setup = (REPO / "crates" / "civvis-rules" / "src" / "setup.rs").read_text(encoding="utf-8")
        setup = setup[setup.index("impl MapScript {"):]
        ids = dict(re.findall(r'Self::(\w+) => "([a-z0-9_]+)",', self.cut(
            "pub const fn id(self) -> &'static str {", "\n    }\n", setup)))
        fixed = re.findall(r"Self::(\w+)", self.cut(
            "pub const fn is_fixed_geography(self) -> bool {", "\n    }\n", setup))
        self.assertGreater(len(ids), 20, "src/setup.rs no longer lists the map scripts this reads")
        self.assertTrue(fixed, "src/setup.rs no longer says which scripts are the fixed Earth")
        return sorted(ids.values()), sorted(ids[name] for name in fixed)

    def test_the_client_lists_the_scripts_the_engine_draws_from_the_real_earth(self):
        _, earths = self.engine_scripts()
        listed = re.findall(r'"([a-z0-9_]+)"', self.cut(
            "const SKY_SOLAR_SYSTEM_SCRIPTS = new Set([", "]);", self.palette))
        self.assertEqual(
            sorted(listed), earths,
            "app_palette.js gives the solar system to a different set of map scripts than "
            "`MapScript::is_fixed_geography` calls the Earth in src/setup.rs",
        )

    STUBS = r"""
let state = null, swapped = false, worldWidth = 5237;
const cam = {scale:1};
let frame = {left:0, top:0, right:1600, bottom:1000};
function observedFrameRect() { return frame; }
function WW() { return worldWidth; }
function planetMap() { return true; }
function planetMainUsesChart() { return !knowsGlobe() || swapped; }
function mapOverlayVisible() { return true; }
function planetStageCenter() { return [(frame.left + frame.right) / 2, (frame.top + frame.bottom) / 2]; }
function planetChartFloor() { return 270; }
function planetKnownChartFloor() { return 0; }
function expect(condition, message) { if (!condition) throw Error(message); }
// A spectator's world, or the same world through one civilization's eyes.
const world = (script, me = null) =>
  ({spectate:!me, me, seed:7, map:{script, shape:"planet", width:84, height:54}, players:[]});
"""

    def sky(self):
        """The catalogue, the gates and the camera's stops, as the page has them."""
        return (self.STUBS
                + self.cut("const SKY_SYSTEM_SPECS", "// ── Colour arithmetic", self.palette)
                + self.cut("const EARTH_KM", "// ----------------------------------------------------------- where things are")
                + self.cut("function skyEpochSeed(", "// The far end of the zoom is the shot")
                + self.line("const SKY_SURFACE") + self.line("const SKY_MARKERS")
                + self.cut("function knowsGlobe(", "function globeDiscoveryLabel(")
                + self.fn("planetEarthRadius") + self.fn("hash2")
                + self.line("let SKY_PAN") + self.fn("skyFocusBody")
                + self.fn("skyDrawnRadius") + self.fn("skyStageSpan") + self.fn("skyWorldGrab")
                + self.fn("skySystemFrame") + self.fn("skyFrameFor") + self.fn("skyFramedBox")
                + self.fn("skyReachForStageWidth") + self.fn("skyOutermostFrame")
                + self.fn("skyVoyageFrame") + self.line("const SKY_VOYAGE_ALONG")
                + self.line("const SKY_STOP_LY") + self.fn("skyStopReach")
                + self.fn("planetMinScale")
                + self.line("const SKY_ARRIVALS") + self.line("const SKY_STOP_MARKS")
                + self.line("const SKY_STOP_LABELS") + self.fn("skyWorldStops")
                + self.fn("skyScaleStops") + self.fn("skyNavAvailable") + self.fn("skyDepth"))

    def test_only_the_real_earth_has_the_moon_mars_and_the_stars(self):
        scripts, earths = self.engine_scripts()
        scenarios = (f"const SCRIPTS = {json.dumps(scripts)}, EARTHS = new Set({json.dumps(earths)});\n"
                     + r'''
const everything = SKY_SYSTEM.length - 1 + SKY_STARS.length + 1;
for (const script of SCRIPTS) {
  state = world(script);
  const seen = visibleSkyBodies().map(body => body.id);
  if (EARTHS.has(script)) {
    // The whole sky, as before: a spectator is on the top rung.
    expect(skyRung() === "space", `${script}: the real Earth is on rung ${skyRung()}`);
    expect(seen.length === everything, `${script}: ${seen.length} of ${everything} bodies`);
    for (const id of ["sun", "moon", "mars", "saturn", "neptune", "alpha_cen", "exo"])
      expect(seen.includes(id), `${script}: the real Earth lost ${id}`);
    expect(skyWorldStops().map(stop => stop.id).join() === "earth,moon,mars,exo", `${script}: the places`);
    expect(skyScaleStops().map(stop => stop.id).join() === "system,voyage", `${script}: the shots`);
    expect(skyNavAvailable(), `${script}: the way about the sky is down over the real Earth`);
    continue;
  }
  // A rolled world: itself, and nothing else out there.
  expect(skyRung() === "alone", `${script}: a rolled world is on rung ${skyRung()}`);
  expect(seen.length === 0, `${script}: a rolled world was given ${seen.join()}`);
  expect(skyKnownWorlds().map(body => body.id).join() === "earth", `${script}: its known worlds`);
  expect(!knowsNeighbourhood() && !seesDestination(), `${script}: a rolled world has a neighbourhood`);
  expect(skyScaleStops().length === 0, `${script}: a Solar System or Voyage shot of no system`);
  expect(!skyNavAvailable(), `${script}: a way about a sky with nowhere in it`);
}

// Nothing a civilization discovers or launches gives a rolled world a system.
state = world("continents", {knows_globe:true, sees_outer_system:true, sees_exoplanet:true});
expect(skyRung() === "alone" && visibleSkyBodies().length === 0, "a launch found a rolled world a solar system");
// Over the real Earth the rungs are the ones there were.
const eyes = (outer, exo) => world("true_start_earth",
  {knows_globe:true, sees_outer_system:outer, sees_exoplanet:exo});
state = eyes(false, false);
expect(skyRung() === "eye" && visibleSkyBodies().some(body => body.id === "saturn") &&
       !visibleSkyBodies().some(body => body.id === "neptune"), "the naked eye's sky changed");
state = eyes(true, false);
expect(skyRung() === "glass" && visibleSkyBodies().some(body => body.id === "neptune") &&
       !visibleSkyBodies().some(body => body.id === "exo"), "the telescope's sky changed");
state = eyes(true, true);
expect(skyRung() === "space" && visibleSkyBodies().length === everything, "the top rung changed");
// And a world nobody has proved round is a chart, whichever world it is.
for (const script of ["continents", "earth"]) {
  state = world(script, {knows_globe:false});
  expect(skyRung() === "chart" && visibleSkyBodies().length === 0, `${script}: the chart rung changed`);
}
''')
        self.run_node(self.sky() + scenarios)

    def test_background_stars_fade_in_before_the_sky_scale(self):
        paint = self.cut("const depth = skyDepth(", "\n\n")
        sky = (self.sky() + self.line("const SKY_BUBBLE_LY") + self.line("let SKY_STAR_BUCKETS")
               + self.fn("skyFade") + self.fn("drawSkyStars"))
        self.run_node(sky + r'''
const MAPW = 1600, MAPH = 1000, PLANET_GPU = null;
let brightest;
const cx = {save(){}, restore(){}, fillRect(){ brightest = Math.max(brightest, this.globalAlpha); }};
function stars(radius, chart = false) {
  const camera = {chart};
  brightest = 0;
  ''' + paint + r'''
  return brightest;
}
for (const script of ["earth", "continents"]) {
  state = world(script);
  expect(stars(120) === 0 && stars(108) > 0, script + ": stars should appear before the scale");
  expect(stars(108) < stars(96) && stars(96) < stars(skyOpenRadius()), script + ": stars should fade in gradually");
  expect(skyDepth(96) === 0, script + ": the scale came up early");
  expect(stars(108, true) === 0, script + ": stars appeared over a chart");
}
state = world("earth");
const far = planetMinScale() * WW() / (2 * Math.PI);
expect(stars(far) === 0, "background stars cover the named stars at the far stop");
''')

    def test_a_world_alone_stops_at_the_world_and_is_always_what_a_drag_turns(self):
        scenarios = r'''
const near = (a, b) => Math.abs(a - b) < 1e-9;
state = world("continents");
// The far stop is the coin: the world drawn SKY_ALONE_STOP in radius, which
// still has its cities marked on it, with the sky fully open behind it. It is
// a size on the screen, so a Duel world and a Huge one stop at the same coin:
// the zoom floor every globe once had was a scale, and left a small world
// thirty-five pixels in radius with its cities gone.
let unit, stop;
for (worldWidth of [2743, 6609, 5237]) {
  unit = WW() / (2 * Math.PI);
  stop = planetMinScale() * unit;
  expect(near(stop, SKY_ALONE_STOP), `a world ${worldWidth} wide stops at a radius of ${stop}`);
}
expect(stop >= SKY_MARKERS, "the far stop is below where cities stop being drawn");
expect(skyDepth(stop) > 1 - 1e-9 && skyDepth(SKY_SURFACE) === 0, "the stars are not up by the far stop");
// There it is still what the camera is looking at, so a drag turns it, and a
// pointer on it means that spot on it: the zoom leans in and does not travel.
cam.scale = planetMinScale();
expect(skyFocusBody() && skyFocusBody().body.id === "earth", "a drag at the far stop moves the camera off the world");
expect(skyWorldGrab(planetEarthRadius()) === 0, "a zoom on a world alone travels");
expect(near(skySystemFrame().x, 0) && near(skySystemFrame().y, 0), "the far stop is not centred on the world");
// A stage too small for the coin still leaves the world clear of the frame.
frame = {left:0, top:0, right:300, bottom:160};
const inside = skyFramedBox();
expect(2 * planetMinScale() * unit <= .8 * Math.min(inside.width, inside.height) + 1e-9,
       "a world alone overflows a small stage at its far stop");
frame = {left:0, top:0, right:1600, bottom:1000};
// Swap maps, or a world not yet proved round: the chart's own limit, as ever.
swapped = true;
expect(near(planetMinScale() * unit, 270), "the swapped chart lost its limit");
swapped = false;
state = world("continents", {knows_globe:false});
expect(near(planetMinScale() * unit, 270), "the unknown world's chart lost its limit");

// Over the real Earth none of that moved. Twenty light-years means twenty on
// the screen, a coin-sized Earth is a marble a drag flies past, and the sky
// opens over the span it always did.
state = world("earth");
const across = skyStageSpan() / (planetMinScale() * unit) / LIGHT_YEAR;
expect(Math.abs(across - SKY_STOP_LY) < 1e-6, "the real sky's far stop is " + across + " light-years across");
cam.scale = SKY_ALONE_STOP / unit;
expect(skyFocusBody() === null, "a coin-sized Earth under the real sky took the drag");
expect(skyWorldGrab(SKY_ALONE_STOP) > 0, "an approach to the real Earth no longer travels");
expect(near(skyDepth(SKY_ALONE_STOP), (SKY_SURFACE - SKY_ALONE_STOP) / (SKY_SURFACE - 26)), "the real sky opens differently");
'''
        self.run_node(self.sky() + scenarios)

    def test_a_world_alone_is_painted_without_placing_a_single_other_body(self):
        block = (self.STUBS
                 + self.cut("const SKY_SOLAR_SYSTEM_SCRIPTS", "// ── Colour arithmetic", self.palette)
                 + self.line("const SKY_RUNG_ORDER")
                 + self.cut("function knowsGlobe(", "function globeDiscoveryLabel(")
                 + self.fn("drawPlanetSky") + self.fn("drawAloneSky", self.launches))
        scenarios = r'''
let calls = [];
const crews = {satellite:[{id:1}], moon:[], mars:[], expedition:[]};
function skyCrews() { return crews; }
function drawSkySatellites(crew) { calls.push(crew === crews.satellite ? "satellites" : "someone else's satellites"); }
function drawSkyLaunches(crew, placements) { calls.push(placements === null ? "launches with nowhere to go" : "launches"); }
// Everything the real sky's painter does first, and every way it places a body.
function skyStageSpan() { return 1000; }
function skyFade() { return 0; }
const SKY_BUBBLE_LY = 10, LIGHT_YEAR = 1.485e9;
class RealSky extends Error {}
function skyLabelReset() { throw new RealSky("the whole sky is being painted"); }
for (const name of ["drawSkyNeighbourhood", "drawSkyOrbits", "drawSkyBelt", "skyPlacement",
                    "drawSkyExpeditions", "drawSkyScale", "drawSkyCaption", "drawSkyBall"])
  globalThis[name] = () => { throw Error(name + " ran over a world alone"); };

state = world("continents");
drawPlanetSky({chart:false}, 300, 800, 500);
expect(calls.join() === "satellites,launches with nowhere to go", "a world alone painted: " + calls.join());
// Not over its chart, which has no sky at all.
calls = [];
drawPlanetSky({chart:true}, 300, 800, 500);
expect(calls.length === 0, "a chart was given a sky");
// And the real Earth still gets the whole painter.
state = world("earth");
let whole = false;
try { drawPlanetSky({chart:false}, 300, 800, 500); } catch (error) { whole = error instanceof RealSky; }
expect(whole && calls.length === 0, "the real Earth was painted as a world alone");
'''
        self.run_node(block + scenarios)

    def test_a_rocket_for_the_moon_leaves_a_world_that_has_none(self):
        block = (LaunchesLeaveTheirSpaceport.STUBS
                 + self.cut("const PLANET_PROJECT_TRIG", "function planetProjectTrig(")
                 + self.fn("planetProjectTrig") + self.fn("planetProject")
                 + self.fn("hash2") + self.fn("skyOnStage")
                 + self.fn("skyLineSpanInBox") + self.fn("skyLaunchVisibleStretch") + self.fn("skyLaunchFilm")
                 + self.line("const SKY_THRUST_POWER") + self.fn("skyThrustLaw")
                 + self.line("const skyCoastLaw") + self.cut("const skyBrakeLaw", "};") + "};\n"
                 + self.fn("skyHomeInPicture") + self.fn("skyLaunchPassesHere")
                 + self.line("const SKY_WORLD_IS_A_DOT") + self.line("const SKY_MARKERS")
                 + self.fn("skyArrivalRoute")
                 + self.fn("skyPadEast") + self.fn("skyCameraIn") + self.fn("skyFlightLens")
                 + self.fn("skySightTest") + self.fn("skyPitchArc") + self.fn("skyRayLeavesBox")
                 + self.cut("const SKY_ASCENT_AZIMUTHS", "// Below this the world is a marble")
                 + self.fn("skyAscentAt") + self.fn("skyBestAscent")
                 + self.fn("skyLaunchEnd") + self.fn("skyPlanMission") + self.fn("skyOrbitSlot")
                 + self.cut("const SKY_LASER_SEAT", "// Which Spaceports sent up the stations", self.launches)
                 + self.fn("skyGlobeFlight") + self.fn("drawSkyLaunches")
                 + self.fn("skyRocketGeometry", self.launches) + self.line("const SKY_AWAY", self.launches))
        scenarios = r'''
function key(pos) { return pos[0] + "," + pos[1]; }
const PLANET = {cells:new Map([["3,4", {center:[0, -1, 0]}]])};
function skyLaunchPad() { return [0, -1, 0]; }
const camera = {latitude:0, longitude:-Math.PI / 2, roll:0};
const crews = {satellite:[], moon:[], mars:[], expedition:[]};
const stage = {left:0, top:0, right:MAPW, bottom:MAPH}, CX = MAPW / 2, CY = MAPH / 2;
const offStage = point => point.x < 0 || point.x > MAPW || point.y < 0 || point.y > MAPH;
let queue = [], painted = [];
function skyLaunchesToPaint() { return queue; }
function drawLaunchFlight(launch, player, flight, film) { painted.push(film); }
function fly(mission, body, placements, radius, known = true) {
  const launch = {mission, duration:2800, t0:0, endsAt:2800, originPos:known ? [3, 4] : null};
  queue = [{launch, player:{id:1}, flight:{body, rocket:"saturn_v"}}];
  painted = [];
  drawSkyLaunches(crews, placements, camera, radius, CX, CY, 0);
  return {launch, film:painted[0] || null};
}
const site = radius => planetProject([0, -1, 0], {...camera, radius:1}, radius, CX, CY);

for (const [mission, body] of [["moon", "moon"], ["mars", "mars"], ["expedition", "exo"]]) {
  // Under the real sky a rocket for a body that is not out there to be seen is
  // not flown, as before: this change is not a way round that.
  let flown = fly(mission, body, new Map(), 404.5);
  expect(!flown.film && !flown.launch.route, `${mission}: flown to a body nobody placed`);
  // From a world alone it climbs off its own Spaceport and out of the frame,
  // with the world filling the stage and with the world a coin at its far stop.
  for (const radius of [404.5, 64]) {
    flown = fly(mission, body, null, radius);
    expect(flown.film && flown.launch.route.kind === "ascent", `${mission} at ${radius}: ${flown.launch.route?.kind}`);
    expect(far(flown.film.start, site(radius)) < 1e-6, `${mission} at ${radius}: it did not leave its Spaceport`);
    expect(flown.film.leaving && !flown.film.entering && offStage(flown.film.end),
           `${mission} at ${radius}: it did not leave the picture`);
  }
}
// An empire whose lands this viewer has never seen has no Spaceport to be
// watched leaving, alone or not.
let flown = fly("moon", "moon", null, 404.5, false);
expect(!flown.film && flown.launch.route.kind === "unseen", "a rocket left a stand-in pad on a world alone");
// A world too small to show its cities has no east to climb into: its rocket
// departs on the bearing of nowhere in particular, up and to the right.
flown = fly("mars", "mars", null, 40);
expect(flown.launch.route.kind === "depart" && flown.film.leaving, "a marble's rocket: " + flown.launch.route.kind);
expect(flown.film.end.x > flown.film.start.x && flown.film.end.y < flown.film.start.y, "it left on some other bearing");
'''
        self.run_node(block + scenarios)


GAME_STATS_SCENARIOS = r"""
const SPEC = true;
const document = {querySelector: () => null};
const isBattlefieldMapScript = script => script === "battlefield";
// Two reds that are all but one colour, a black and a blue that are lost on
// the card, the blue's other colour that is a later player's first, and one more.
const JERSEYS = [["#ca1415", "#f0ead8"], ["#c81a18", "#3fa7d6"], ["#101418", "#e0c040"], ["#004fce", "#eae19d"], ["#eae19d", "#783d02"], ["#b57edc", "#222222"]];
const pcol = id => JERSEYS[id % 6][0], pcol2 = id => JERSEYS[id % 6][1];
const playerHudEloValue = player => player.ai_elo ?? null;
const playerEloLabel = player => String(Math.round(player.ai_elo));
const escapeAttr = text => String(text ?? "");
__COMPACT__
__BLOCK__
const expect = (condition, note) => { if (!condition) throw new Error(note); };
const eq = (actual, wanted, note) => expect(JSON.stringify(actual) === JSON.stringify(wanted),
  `${note}: got ${JSON.stringify(actual)}, wanted ${JSON.stringify(wanted)}`);
const KEYS = ["cities", "production", "science", "culture", "gold", "score"];

// A world: `count` civilizations over `turns` turns, each a little richer
// than the one before it, the second in deficit and the last one fallen.
const world = (count, turns, fallen = false) => {
  const axis = Array.from({length: turns}, (_, i) => i + 1);
  const grow = (rate, gone) => axis.map((turn, i) => gone && i > turns / 2 ? null : Math.round(rate * turn));
  return {winner: 1, winners: [1], map: {script: "continents"},
    players: Array.from({length: count}, (_, id) => ({id, civ: `Civ ${id}`, score: 100 + id, cities: 3 + id,
      population: 20 + id, wonder_count: id % 2, ai_username: `Agent${id}`, ai_elo: 1100 + id,
      alive: !(fallen && id === count - 1)})),
    game_stats: {turns: axis, players: Array.from({length: count}, (_, id) => {
      const gone = fallen && id === count - 1;
      return {id, science: grow(0.5 + id, gone), production: grow(1 + id, gone), culture: grow(0.5 + id, gone),
        gold: grow(id === 1 ? -0.1 : 0.4, gone), faith: grow(0.45, gone), cities: grow(0.05 + id * 0.01, gone),
        score: grow(1.5 + id * 0.2, gone)};
    })}};
};

// The markup: one chart a measure, in the order the operator gave, 3 by 2, and
// on a card taller than it is wide 2 by 3. Every civilization is on each.
eq([gameStatsLayout(), gameStatsLayout(true)], [{cols: 3, rows: 2}, {cols: 2, rows: 3}], "the arrangement");
for (const count of [2, 4, 6, 12]) {
  const markup = gameStatsMarkup(world(count, 120));
  expect(markup.includes('style="--gs-cols:3;--gs-rows:2"'), `${count} civilizations: not 3 by 2`);
  eq([...markup.matchAll(/<figure class="game-stats-measure" data-chart="(\w+)"/g)].map(match => match[1]), KEYS, "a chart a measure");
  for (const [i, svg] of markup.split('<svg class="game-stats-chart"').slice(1).entries()) {
    const ids = [...svg.matchAll(/class="gs-line( gs-dashed)?" data-player="(\d+)" stroke="([^"]+)"/g)];
    eq(ids.filter(match => !match[1]).map(match => +match[2]).sort((a, b) => a - b), gameStatsView.rows.map(row => row.id).sort((a, b) => a - b),
      `${KEYS[i]}: every civilization`);
    // Gold and Faith share a chart, so there each has two lines of one colour.
    eq(ids.length, KEYS[i] === "gold" ? 2 * count : count, `${KEYS[i]}: lines`);
    for (const [, , id, stroke] of ids)
      eq(stroke, gameStatsView.rows.find(row => row.id === +id).color, `${KEYS[i]}: in the civilization's colour`);
  }
  eq(gameStatsView.rows.map(row => row.id), [1, ...Array.from({length: count}, (_, i) => count - 1 - i).filter(id => id !== 1)],
    "the winner first, then by score");
  eq(markup.split('<span class="gs-key"').length - 1, count, "the key names each civilization once");
  expect(markup.includes('<small class="gs-by">Agent1</small>') && markup.includes("Civ 1, played by Agent1, Elo 1101"), "the agent and its rating are not named");
  eq(markup.split('<small class="gs-won">Winner</small>').length - 1, 1, "the winner is marked once");
}
expect(gameStatsMarkup(world(6, 120, true)).includes('<small class="gs-out">Out on turn 61</small>'), "a fallen civilization's last turn");
eq(gameStatsMarkup({...world(4, 120), map: {script: "battlefield"}}), "", "a Tactics battle has no charts");
eq(gameStatsMarkup({...world(4, 1)}), "", "one turn is not a history");
// A game begun before the record kept the score has no such chart, not an empty one.
{
  const old = world(4, 120);
  for (const row of old.game_stats.players) row.score = row.score.map(() => null);
  expect(!gameStatsMarkup(old).includes('data-chart="score"') && gameStatsView.charts.length === 5, "an empty chart of the score");
}
// The card opens small; the charts are behind a Charts button, offered only
// when there is a history to chart.
expect(gameStatsButton(world(4, 120)).includes('id="finale-charts"'), "no Charts button on a finished game");
eq(gameStatsButton({...world(4, 120), map: {script: "battlefield"}}), "", "a Tactics battle offers no charts");
eq(gameStatsButton(world(4, 1)), "", "one turn offers no charts");

// Only an explicit choice of log scale checks the box when the charts open.
for (const [value, log] of [[null, false], ["0", false], ["1", true], ["invalid", false]]) {
  kept = value;
  eq(gameStatsLogScale(), log, "the opening scale");
  eq(/id="game-stats-log"\s+checked/.test(gameStatsMarkup(world(4, 120))), log, "the log switch");
}
kept = null;
const readScale = localStorage.getItem;
localStorage.getItem = () => { throw new Error("storage unavailable"); };
eq(gameStatsLogScale(), false, "linear without browser storage");
localStorage.getItem = readScale;

// A civilization's lines are its jersey's first colour wherever that shows and
// is free. The black goes to its other colour. The blue is made lighter, so it
// is still blue and leaves the cream to the civilization whose own it is.
{
  const inks = gameStatsInks([5, 3, 1, 0, 2, 4]);
  eq([0, 2, 4, 5].map(id => inks.get(id)), ["#ca1415", "#e0c040", "#eae19d", "#b57edc"], "the colours");
  const [red, green, blue] = rgbOf(inks.get(3));
  expect(blue > 200 && blue > green + 60 && green > red, `the blue is ${inks.get(3)}`);
  for (const count of [6, 12, 24]) {
    const all = [...gameStatsInks(Array.from({length: count}, (_, id) => id)).values()];
    expect(all.every(col => contrastRatio(col, GAME_STATS_GROUND) >= 3), "a line lost on the card");
    if (count === 6) eq(new Set(all).size, 6, "a colour each");
  }
}

// The drawing, at every size a chart is given from a phone to a large screen,
// on both scales: everything drawn is inside the chart, every line is inside
// its plot, and no two last figures are printed over each other.
for (const [w, h] of [[150, 120], [194, 130], [233, 210], [337, 300], [519, 300], [706, 390], [1060, 400]])
  for (const log of [false, true])
    for (const [count, turns, fallen] of [[4, 120, false], [6, 250, true], [12, 500, false]]) {
      gameStatsMarkup(world(count, turns, fallen));
      const view = gameStatsView, scales = gameStatsScales(view, log, w, h), box = scales[0].box;
      expect(box.left < box.right && box.top < box.bottom && box.bottom < h, `${w}x${h}: the parts are out of order`);
      const charts = gameStatsCharts(view, log, w, h);
      eq(charts.length, 6, `${w}x${h}: a drawing each`);
      for (const [index, svg] of charts.entries()) {
        const chart = view.charts[index], scale = scales[index], where = `${w}x${h} ${log ? "log" : "linear"} ${count} civs ${chart.key}`;
        eq(scale.box, box, `${where}: one turn is not at one place in every chart`);
        expect(svg.includes(`width="${w}" height="${h}" viewBox="0 0 ${w} ${h}"`), `${where}: not drawn for its pixels`);
        for (const [, path] of svg.matchAll(/class="gs-line[^>]* d="([^"]*)"/g)) for (const [, x, y] of path.matchAll(/[ML]([\d.-]+) ([\d.-]+)/g))
          expect(+x >= box.left - 0.1 && +x <= box.right + 0.1 && +y >= box.top - 0.1 && +y <= box.bottom + 0.1,
            `${where}: a line leaves its plot at ${x},${y}`);
        for (const [, x, y] of svg.matchAll(/<text[^>]* x="([\d.-]+)" y="([\d.-]+)"/g))
          expect(+x >= 0 && +x <= w && +y >= box.font * 0.6 && +y <= h, `${where}: a label is off the chart at ${x},${y}`);
        const ends = gameStatsEnds(view, chart, scale), written = ends.filter(end => end.y !== null);
        eq(ends.length, count * chart.lines.length, `${where}: an end for each line`);
        const stayed = (count - (fallen ? 1 : 0)) * chart.lines.length, fits = Math.floor((box.bottom + 2 - box.top) / (box.font + 1)) + 1;
        eq(written.length, Math.min(stayed, fits), `${where}: as many last figures as there is room for`);
        const at = written.map(end => end.y).sort((a, b) => a - b);
        for (let i = 1; i < at.length; i++) expect(at[i] - at[i - 1] >= box.font + 1 - 0.01, `${where}: two last figures overprint`);
        expect(at[0] >= box.top - 0.01 && at[at.length - 1] <= box.bottom + 2.01, `${where}: a last figure left its plot`);
        for (const end of written) expect(box.right + GAME_STATS_LEAD - 2 + end.text.length * box.font * 0.62 <= w + 0.5,
          `${where}: the last figure ${end.text} runs off the chart`);
        const steps = scale.ticks.filter(tick => tick > 0).sort((a, b) => a - b);
        expect(steps.length >= 2 || h < 200, `${where}: too few rules to read a height from`);
        // Linear: the highest figure stands in the top half step, so no step is empty.
        if (!log) {
          const high = Math.max(...view.rows.flatMap(row => chart.lines.flatMap(line => row[line.key].filter(value => value !== null))));
          expect(scale.y(high) >= box.top && scale.y(high) - box.top <= (box.bottom - box.top) * 0.36, `${where}: the lines do not take the plot's height`);
        }
      }
    }
// Five-character right-edge figures (such as "-1.5k" deficits or decimal
// yields) widen the right margin so the last digit is never clipped.
{
  const st = world(4, 120, false);
  st.game_stats.players[0].gold[119] = -1500;
  st.game_stats.players[1].science[119] = 221.3;
  gameStatsMarkup(st);
  for (const [w, h] of [[194, 130], [337, 300]]) for (const [index, scale] of gameStatsScales(gameStatsView, false, w, h).entries())
    for (const end of gameStatsEnds(gameStatsView, gameStatsView.charts[index], scale))
      expect(end.y === null || scale.box.right + GAME_STATS_LEAD - 2 + end.text.length * scale.box.font * 0.62 <= w + 0.5,
        `5-char endpoint ${end.text} clipped at ${w}x${h}`);
}
console.log("game stats checks passed");
"""


@unittest.skipUnless(NODE, "no node on this host; CI runners have one")
class TheResultScreenIsAScreenOfCharts(unittest.TestCase):
    """Operator, 2026-11-21: "4p game should have 2 x 2 enx screen of charts.
    6p game is 3 wide x 2 tall. all on screen. no screen. maximize information
    conveyed cleanly" (read as: end screen, and no scrolling). Since 2026-12-30
    a chart is a measure and not a civilization: "cities, prod, science,
    culture, gpt and fpt on the same chart, and score. then all civs on each
    graph", "in the color of the civ". Charts start on a linear scale.

    A finished game's card takes the map area. Its verdict is one band across
    the top and the charts share the rest in a fixed arrangement, each drawn
    for the pixels it is given, so nothing is cut off and nothing scrolls."""

    def test_the_arrangement_and_the_drawing(self):
        moments = (ASSETS / "app_moments.js").read_text(encoding="utf-8")
        app = (ASSETS / "app.js").read_text(encoding="utf-8")
        block = moments[moments.index("const GAME_STATS_CHARTS = ["):moments.index("// Hover: one turn cursor")]
        palette = (ASSETS / "app_palette.js").read_text(encoding="utf-8")
        colours = "let kept = null; const localStorage = {getItem: () => kept, setItem() {}};\n" + "".join(
            palette[palette.index(head):palette.index("\n}\n", palette.index(head))] + "\n}\n"
            for head in ("function rgbOf(", "function contrastRatio(")) + next(
            line + "\n" for line in palette.splitlines() if line.startswith("const srgbLinear = "))
        start = app.index("function compactStat(")
        compact = app[start:app.index("\n}\n", start)] + "\n}\n"
        done = subprocess.run(
            [NODE, "-e", GAME_STATS_SCENARIOS.replace("__COMPACT__", colours + seat_player_name() + compact).replace("__BLOCK__", block)],
            capture_output=True, text=True, timeout=120)
        self.assertEqual(done.returncode, 0, done.stderr.strip()[-3000:])
        self.assertIn("game stats checks passed", done.stdout)

    def test_the_charts_open_from_a_charts_button(self):
        """Operator, 2026-11-21: "change the end game charts option to only
        show if the user clicks on a new "Charts" button. Otherwise a smaller
        screen with the next game countdown".

        The card is built without the charts; its Charts button puts them in
        and takes them out. A watched game's count is the simulation's, so
        opening the charts holds the result with Pause."""
        app = (ASSETS / "app.js").read_text(encoding="utf-8")
        self.assertNotIn("${gameStatsMarkup(st)}", app)
        # Both rows of answers, a watched game's and a played one's.
        self.assertEqual(app.count("${gameStatsButton(st)}"), 2)
        moments = (ASSETS / "app_moments.js").read_text(encoding="utf-8")
        self.assertIn('card.insertAdjacentHTML("beforeend", markup);', moments)
        self.assertIn("if (SPEC && !specPaused) { toggleSpecPause(); gameStatsHeld = true; }", moments)
        self.assertIn("if (gameStatsHeld && SPEC && specPaused) toggleSpecPause();", moments)

    def test_the_card_takes_the_map_area_and_does_not_scroll(self):
        page = INDEX.read_text(encoding="utf-8")
        start = page.index("#winner:has(.game-stats) {")
        card = page[start:page.index("}", start)]
        self.assertIn("height: min(1180px, calc(var(--result-height) - 2 * var(--panel-edge)));", card)
        self.assertIn("overflow: hidden;", card)
        self.assertNotIn("overflow-y", card)
        for rule in (
            # Every chart the same size, and together what the card has left.
            "grid-template-columns: repeat(var(--gs-cols, 3), minmax(0, 1fr));",
            "grid-template-rows: repeat(var(--gs-rows, 2), minmax(0, 1fr));",
            ".game-stats-plot { flex: 1; position: relative; min-height: 0; overflow: hidden; }",
            # The drawing lies over the box it was measured from.
            ".game-stats-chart { position: absolute; inset: 0; display: block; }",
            # The charts are the last row of the card and the one that stretches.
            '"stats   stats   stats   stats   stats   stats";',
        ):
            self.assertIn(rule, page)
        moments = (ASSETS / "app_moments.js").read_text(encoding="utf-8")
        # Drawn again whenever the card is given a different size.
        self.assertIn("gameStatsObserver = new ResizeObserver(gameStatsFit);", moments)
        self.assertIn("queueMicrotask(gameStatsMount);", moments)


A_WORLD_ASKS_ONLY_FOR_ITS_TURNS = r"""
const asked = [], timers = [];
let pane = false;
const group = {style: {}};
const document = {
  documentElement: {classList: {contains: name => pane && name === "strange-pane"}},
  getElementById: () => group,
};
const SPEC = false, readSetting = () => "single", escapeAttr = text => String(text), titleCase = text => String(text);
const fetchJSON = async path => { asked.push(path); return {saves: [], cards: []}; };
const setTimeout = (work, ms) => { timers.push(work); return timers.length; }, clearTimeout = () => {};
let state = {turn: 7, view_player: 0, me: {government: "chiefdom", policies: ["discipline"]}};
let autoplaying = false;
const paintLiveTracker = () => {}, empireOpen = () => false;
let savesKnown = null;
__SAVES__
__LEDGER__
(async () => {
  const check = (held, why) => { if (!held) { console.error(why); process.exit(1); } };
  // A page of the game reads its saves when a turn opens, and prices the
  // deck once the turn has stood a moment.
  await refreshSaves();
  check(asked.join() === "/saves", `a page of the game reads its saves: ${asked}`);
  check(currentPolicyLedger() === null && timers.length === 1, "the deck is priced once the turn has stood");
  timers[0]();
  await null;
  check(asked.join() === "/saves,/policy-effects", `and asks the engine for it: ${asked}`);
  // A world of Doctor Strange's Civ 6 is a map: no lobby to list saves in,
  // no deck in sight. Each turn it is shown it asks for nothing but the turn.
  pane = true; asked.length = 0; timers.length = 0; state = {...state, turn: 8};
  await refreshSaves();
  check(currentPolicyLedger() === null, "a world of Doctor Strange's CIVVIS has no ledger");
  check(asked.length === 0 && timers.length === 0, `and asks for neither: ${asked}, ${timers.length} waiting`);
  console.log("a world asks only for its turns");
})();
"""


@unittest.skipUnless(NODE, "no node on this host; CI runners have one")
class AWorldOfDoctorStrangeAsksOnlyForItsTurns(unittest.TestCase):
    """Operator, 2026-11-24: "Right now Doctor Strange's Civ 6 goes 4 turns and
    pauses. This should not happen. It should be a continuous effort. and
    blazingly fast." Each world is a whole page of the game, and on every
    turn it was shown it read every save again for a lobby it does not show
    (184 requests in 30 s of two worlds, measured on the published page), and
    had the engine price a deck of policy cards nobody can see whenever a
    turn stood for a third of a second (0.6 s of the one engine at nine
    cards), which is what a turn waiting on the engine does."""

    def test_a_world_reads_no_saves_and_prices_no_deck(self):
        setup = (ASSETS / "app_setup.js").read_text(encoding="utf-8")
        saves = setup[setup.index("async function refreshSaves() {"):]
        saves = saves[:saves.index("\n}\n") + 3]
        app = (ASSETS / "app.js").read_text(encoding="utf-8")
        ledger = app[app.index("const POLICY_LEDGER_RETRY_MS ="):]
        ledger = ledger[:ledger.index("\n}\n", ledger.index("function currentPolicyLedger() {")) + 3]
        script = A_WORLD_ASKS_ONLY_FOR_ITS_TURNS.replace("__SAVES__", saves).replace("__LEDGER__", ledger)
        done = subprocess.run([NODE, "-e", script], capture_output=True, text=True, timeout=60)
        self.assertEqual(done.returncode, 0, done.stderr.strip())
        self.assertIn("a world asks only for its turns", done.stdout)

    def test_the_page_is_a_world_before_any_turn_opens(self):
        # The page says it is a world as its last script loads, which is
        # before it is given a state to draw.
        debugger = (ASSETS / "app_debugger.js").read_text(encoding="utf-8")
        self.assertIn('if (STRANGE_PANE) {\n  document.documentElement.classList.add("strange-pane");', debugger)


class SimulatorOnboardingGuidesTest(unittest.TestCase):
    def test_sidebar_guides_and_watch_as_tooltip_are_clear(self):
        page = (REPO / "web" / "index.html").read_text(encoding="utf-8")
        self.assertNotIn("train and test", page)
        watch = page.split('<details class="sim-guide watch">', 1)[1].split("</details>", 1)[0]
        for phrase in ("build and test", "deterministic, no-cheat AI", "(not an LLM)",
                       "proven beating Lv 8 Deity with zero AI bonuses", "no rule or unit changes",
                       "<b>Watch as</b>", "fog of war", "<b>Speed Ceiling</b>", "<b>AI strategy</b>"):
            self.assertIn(phrase, watch)
        play = page.split('<details class="sim-guide play">', 1)[1].split("</details>", 1)[0]
        for phrase in ("deterministic, no-cheat AI (not an LLM)", "full fog of war",
                       "exact same AI brain inside CIVVIS&#8217;s free Steam Workshop mod", "<b>Civ AI</b>", "<b>Branch</b>"):
            self.assertIn(phrase, play)
        fd_menu = page.split('<section class="fd-menu" id="fd-menu">', 1)[1].split("</section>", 1)[0]
        self.assertIn("without changing game rules", fd_menu)
        self.assertIn("beats Lv 8 Deity with zero bonuses", fd_menu)
        self.assertRegex(page, r'<select id="viewplayer"[^>]+title="[^"]*fog-of-war[^"]*"')

    def test_strategy_playbook_tooltips_in_standings_debugger_and_moneyball(self):
        standings = (ASSETS / "app_standings.js").read_text(encoding="utf-8")
        app = (ASSETS / "app.js").read_text(encoding="utf-8")
        debugger = (ASSETS / "app_debugger.js").read_text(encoding="utf-8")
        self.assertIn("Hover any CIVVIS strategy to read its playbook.", standings)
        self.assertIn('<td class="final-player" title="${escapeAttr(seatPlayerTitle(player))}">${playerNameLines(name)}</td>', standings)
        self.assertIn("const strategyBlurb = seatStrategyBlurb(p);", app)
        self.assertIn('`${strategyBlurb ? ` — ${strategyBlurb}` : ""}`', app)
        self.assertIn('${option.title ? ` title="${escapeAttr(option.title)}"` : ""}', debugger)
        self.assertIn('title="How many turns each strategy simulates ahead before you choose your next pick">Turns a pick', debugger)
        self.assertIn('title="How many anonymous AI strategies to compare side by side on each pick">Columns', debugger)
        self.assertIn('<summary title="Choose which empire stats appear as rows in the comparison table">Stats</summary>', debugger)
        if NODE:
            script = (
                'const assert = require("assert/strict");\n'
                'const escapeAttr = s => String(s ?? "");\n'
                + seat_player_name()
                + '\nassert.equal(seatStrategyBlurb({ai_agent:"holy"}), "");\n'
                + 'global.RULES = {strategies:[{name:"holy", username:"LeapOfFaith", blurb:"Founds a faith."}]};\n'
                + 'assert.equal(seatStrategyBlurb({ai_agent:"holy"}), "Founds a faith.");\n'
                + 'assert.equal(seatStrategyBlurb({ai_username:"LeapOfFaith"}), "Founds a faith.");\n'
                + 'assert.equal(seatStrategyBlurb({player_username:"You", ai_agent:"holy"}), "");\n'
                + 'assert.equal(seatPlayerTitle({ai_player:"Lv 4 (Prince) CIVVIS LeapOfFaith", ai_agent:"holy", ai_strat_label:"Religion"}), '
                  '"Lv 4 (Prince) CIVVIS LeapOfFaith · Religion — Founds a faith.");\n'
            )
            done = subprocess.run([NODE, "-e", script], capture_output=True, text=True, timeout=30)
            self.assertEqual(done.returncode, 0, done.stderr.strip())

    def test_open_sim_guide_releases_sticky_section_stops_and_deck_tooltips(self):
        page = (REPO / "web" / "index.html").read_text(encoding="utf-8")
        self.assertIn(
            'html[data-guide="watch"] body:not(.watching-tactics) #side.deck-stops '
            '.side-scroll:has(> .sim-guide.watch[open]) > .sidebar-section:not([open]),\n'
            '  html[data-guide="play"] #side.deck-stops '
            '.side-scroll:has(> .sim-guide.play[open]) > .sidebar-section:not([open]) {\n'
            '    position: static; box-shadow: none;\n'
            '  }',
            page,
        )
        self.assertIn(
            'html[data-guide="tomorrow"] #side.deck-stops '
            '.side-scroll:has(> .sim-guide.tomorrow[open]) > .sidebar-section:not([open]) {\n'
            '    position: static; box-shadow: none;\n'
            '  }',
            page,
        )
        self.assertIn(".sim-guide summary { padding: 10px 4px; }", page)
        self.assertRegex(page, r'<button class="primary" id="specpause" title="[^"]+">')
        summaries = re.findall(r'<summary class="section-label"([^>]*)>', page)
        self.assertEqual(len(summaries), 9)
        for attrs in summaries:
            self.assertIn('title="', attrs)
        for guide_cls in ("watch", "play", "tomorrow"):
            block = page.split(f'<details class="sim-guide {guide_cls}">', 1)[1].split("</details>", 1)[0]
            self.assertRegex(block, r'<summary title="[^"]+">')

    def test_debugger_branch_and_doctor_strange_surface_strategy_playbooks_and_tooltips(self):
        debugger = (ASSETS / "app_debugger.js").read_text(encoding="utf-8")
        self.assertIn("for (const btn of box.querySelectorAll('[data-dbg-ask=\"seat\"]'))", debugger)
        self.assertIn("if (tip) btn.title = tip;", debugger)
        self.assertIn("function strangeStrategyBlurb(strategy, held)", debugger)
        self.assertIn(
            'title="Compares each open timeline’s current standing against its simulated finish"><span>Outcome Tracker</span>',
            debugger,
        )
        self.assertIn('title="Where this timeline stands right now: score rank and war status">Current</em>', debugger)
        self.assertIn('title="How this timeline ends when simulated ahead to completion">Predicted</em>', debugger)
        self.assertIn('<a href="home" target="_top" title="Overview, live ELO Leaderboard, game totals, and showcase videos.">Home</a>', debugger)
        self.assertIn('<a href="charts/general/" target="_top" title="Charts of the games CIVVIS AI agents play, and thought exercises to play yourself.">Other</a>', debugger)
        self.assertIn('<a class="strange-civvis" href="./" target="_top" title="Every civilization is played by a CIVVIS AI agent.">CIVVIS</a>', debugger)
        self.assertIn('title="${escapeAttr(`${name} · ${series}: ${held} plays it now${blurb ? ` — ${blurb}` : ""}`)}"', debugger)
        self.assertIn("Hover any strategy to read its playbook", debugger)

    def test_game_setup_and_ai_strategy_controls_have_newcomer_tooltips(self):
        page = (REPO / "web" / "index.html").read_text(encoding="utf-8")
        for control_id in (
            "np",
            "mapshape",
            "maptype",
            "startera",
            "gamespeed",
            "baseruleset",
            "leaderpool",
            "leaderselection",
            "mappoles",
            "worldage",
            "startposition",
            "disasters",
            "barbarians",
            "leader",
            "difficulty",
            "setup-start",
            "strategyplayer",
            "reasonlevel",
            "reasontopic",
        ):
            with self.subTest(control=control_id):
                self.assertRegex(page, rf'id="{re.escape(control_id)}"[^>]+title="[^"]+"')
        for victory in ("science", "culture", "religious", "diplomatic", "domination", "score"):
            with self.subTest(victory=victory):
                self.assertRegex(
                    page,
                    rf'<label class="victory-option" title="[^"]+"><input type="checkbox" id="victory-{victory}"',
                )
        for details_id in ("game-advanced-settings", "game-mod-settings"):
            block = page.split(f'id="{details_id}"', 1)[1].split("</details>", 1)[0]
            self.assertRegex(block, r'<summary title="[^"]+">')
        self.assertRegex(page, r'onclick=\'openPedia\(\)\' title="[^"]+"')
        self.assertRegex(page, r'onclick=\'openTree\("techs"\)\' title="[^"]+"')
        self.assertRegex(page, r'onclick=\'openTree\("civics"\)\' title="[^"]+"')
        for control_id in (
            "fd-play",
            "fd-watch",
            "fd-map",
            "fd-size",
            "fd-speed",
            "fd-advanced",
            "fd-begin",
            "warplayer",
            "warstatus",
            "eventplayer",
            "eventkind",
            "reset-hud-columns",
            "reset-overlay-layout",
        ):
            with self.subTest(control=control_id):
                self.assertRegex(page, rf'id="{re.escape(control_id)}"[^>]+title="[^"]+"')
        self.assertIn('<div class="fd-field" title="Choose which CIVVIS AI strategy plays your computer opponents"><label for="fd-rivals">', page)
        for details_id in (
            "map-overlays-settings",
            "map-options-settings",
            "performance-options-settings",
            "host-resource-details",
        ):
            block = page.split(f'id="{details_id}"', 1)[1].split("</details>", 1)[0]
            self.assertRegex(block, r'<summary title="[^"]+">')
        for chk_id in ("gridchk", "reschk", "yieldchk", "artifactchk", "rocketanimchk", "inertiachk"):
            self.assertRegex(page, rf'<label class="setting-row" title="[^"]+"><span><input type="checkbox" id="{chk_id}"')

    def test_thought_exercises_surface_strategy_playbooks_and_plain_english_tooltips(self):
        debugger = (ASSETS / "app_debugger.js").read_text(encoding="utf-8")
        # Edge of Tomorrow header & loop counter
        self.assertIn(
            '<div class="tmr-name" title="Play one civilization with time-loop checkpoints: '
            'jump back to turn 1 or your checkpoint whenever a timeline goes wrong"><b>CIVVIS: Edge of Tomorrow</b> '
            '<span class="tmr-loop" title="How many timelines you have lived through in this game">Loop <i id="tmr-loop">1</i></span></div>',
            debugger,
        )
        # Moneyball board header, table column headers, revealed strategy playbooks, and pick history
        self.assertIn(
            '<h2 class="mb-title" title="Draft anonymous CIVVIS AI strategies from their stats alone, '
            'several turns at a time, to guide your civ to victory">CIVVIS: <i>Moneyball</i></h2>',
            debugger,
        )
        self.assertIn('<span class="mb-turn" id="mb-turn" title="Current game turn and draft pick number"></span>', debugger)
        self.assertIn(
            'title="Reveal or hide which CIVVIS AI strategy is behind each column '
            '(hover a revealed column to read its playbook)">Names</button>',
            debugger,
        )
        self.assertIn('statHead.title = "Click any stat row to sort candidate strategies highest first";', debugger)
        self.assertIn('nowHead.title = `Your civilization’s current stats on turn ${dealt.turn} before picking the next strategy`;', debugger)
        self.assertIn('const blurb = strangeStrategyBlurb(column.name, label);', debugger)
        self.assertIn('pick.title = `Commit to ${group.label}’s simulated path through turn ${dealt.turn + dealt.turns}`;', debugger)
        self.assertIn(
            'endsHead.title = "Projected final winner, turn, and victory type if each strategy keeps playing your civ to the end";',
            debugger,
        )
        self.assertIn("if (blurb) item.title = `${label}: ${blurb}`;", debugger)
        # Three Fronts & At World's End panels
        self.assertIn('<h2 class="fr-title" title="Track every diplomatic border, active war, military balance, and war event across a four-civilization game">Three Fronts</h2>', debugger)
        self.assertIn('<button type="button" class="fr-fold" aria-controls="fronts-body" title="Show or hide the Three Fronts panel">Hide</button>', debugger)
        self.assertIn('<span class="fr-civs-label" title="Click a civilization to follow wars and diplomacy from its point of view">Watching</span>', debugger)
        self.assertIn('<h3 title="Diplomatic status and war updates between the other civilizations you are not watching">The wire · every other war</h3>', debugger)
        self.assertIn('<h2 class="we-title" title="Four civilizations on a two-sided Möbius strip world — sail once around to reach the opposite side, twice to come home">At World\'s End</h2>', debugger)
        self.assertIn('<button type="button" class="we-fold" aria-controls="worldsend-body" title="Show or hide the At World\'s End panel">Hide</button>', debugger)

    @unittest.skipUnless(NODE, "needs node")
    def test_arena_stats_and_front_door_surface_playbooks_and_hover_previews(self):
        arena = (ASSETS / "app_arena.js").read_text(encoding="utf-8")
        frontdoor = (ASSETS / "app_frontdoor.js").read_text(encoding="utf-8")
        self.assertIn("hover a CIVVIS strategy for its playbook", arena)
        self.assertIn("const blurbByHandle =", arena)
        self.assertIn("function fdLeaderTip(entry)", frontdoor)
        self.assertIn('title="${FD_ESCAPE(option.title)}"', frontdoor)
        self.assertIn("const tip = fdDifficultyNote(option.value);", frontdoor)
        script = (
            'const assert = require("assert/strict");\n'
            'const localStorage = { getItem: () => null, setItem() {} };\n'
            'const RULES = { strategies: [{username: "LeapOfFaith", elo: 1680, blurb: "Races for a Great Prophet and sends Apostles."}] };\n'
            'const isBattlefieldMapScript = () => false, reportedTurn = st => st.turn, victoryVerdict = t => t;\n'
            'const escapeAttr = s => String(s), hudFoldButton = () => "", drawPlayerHud = () => {};\n'
            'let state = { server_instance: "x", turn: 120, victory_type: "Religion", map: { script: "continents" },\n'
            '  players: [{id: 0, civ: "Rome", ai_username: "LeapOfFaith"}, {id: 1, civ: "Greece"}] };\n'
            + arena
            + '\nrecordSimulationResult(state, "g1", [0]);\n'
            + 'const html = simulationStatsSection();\n'
            + 'assert.ok(html.includes("LeapOfFaith (Elo 1680) — 1 win, 0 losses · Races for a Great Prophet and sends Apostles."), html);\n'
        )
        done = subprocess.run([NODE, "-e", script], capture_output=True, text=True, timeout=30)
        self.assertEqual(done.returncode, 0, done.stderr.strip())

    def test_victory_tracker_and_endgame_charts_surface_plain_english_tooltips(self):
        app = (ASSETS / "app.js").read_text(encoding="utf-8")
        moments = (ASSETS / "app_moments.js").read_text(encoding="utf-8")
        for phrase in (
            "Science Victory: complete Earth Satellite",
            "Culture Victory: attract more visiting foreign tourists",
            "Religious Victory: convert over half of the cities",
            "Diplomatic Victory: reach 20 Diplomatic Victory points",
            "Domination Victory: control the original capital",
            "Score Victory: highest empire score",
        ):
            self.assertIn(phrase, app)
        self.assertIn('<div class="victory-heading"${track.tip ? ` title="${escapeAttr(track.tip)}"` : ""}>', app)
        self.assertIn("typeof seatStrategyBlurb === \"function\" ? seatStrategyBlurb(player) : \"\"", moments)
        self.assertIn('return `<span class="gs-key" data-player="${row.id}" title="${escapeAttr(about)}">', moments)
        self.assertIn("row.blurb,", moments)
        self.assertIn('<figcaption title="${escapeAttr(`${chart.about ?? `${chart.label} ${chart.unit}, for each civilization`}, '
                      'over the course of the game`)}">', moments)
        self.assertIn('about: "How many cities each civilization held"', moments)
        self.assertIn(
            '<label class="game-stats-log" title="On a log scale equal steps up the side are equal multiples, so the early game is as easy to read as the late game">',
            moments,
        )

    def test_simulator_menus_trade_filters_and_final_standings_headers_have_tooltips(self):
        page = (REPO / "web" / "index.html").read_text(encoding="utf-8")
        standings = (ASSETS / "app_standings.js").read_text(encoding="utf-8")
        self.assertIn(
            '<th scope="col" class="final-civ" title="Civilization (badge shows its map color; highlighted row marks the winner)">Civ</th>',
            standings,
        )
        self.assertIn(
            '<th scope="col" class="final-player" title="Bonus level, AI maker/strategy, and version date (hover any row to read its playbook and bonus details)">Level-Player-Version</th>',
            standings,
        )
        for control_id in (
            "fd-resume",
            "fd-save",
            "fd-settings",
            "fd-sound",
            "fd-exit",
            "fd-intro-go",
            "fd-back",
            "site-pick-cancel",
            "phone-pause",
            "map-area-reset",
            "map-area-cancel",
            "map-area-apply",
            "livepause-button",
        ):
            with self.subTest(control=control_id):
                self.assertRegex(page, rf'id="{re.escape(control_id)}"[^>]+title="[^"]+"')
        for filt in ("all", "sell", "buy", "luxury", "strategic", "great_work"):
            with self.subTest(trade_filter=filt):
                self.assertRegex(page, rf'data-filter="{filt}"[^>]+title="[^"]+"')
        self.assertRegex(page, r'<th scope="col" title="[^"]+">Team</th>')
        self.assertRegex(page, r'<th scope="col" title="[^"]+">Civ — leader</th>')
        self.assertRegex(page, r'<label title="[^"]+"><input type="radio" name="game-elo-source" value="forecast"')
        self.assertRegex(page, r'<label title="[^"]+"><input type="radio" name="game-elo-source" value="performance"')
        for guide_cls in ("watch", "play", "tomorrow"):
            block = page.split(f'<details class="sim-guide {guide_cls}">', 1)[1].split("</details>", 1)[0]
            for link in re.findall(r"<a\b[^>]*>", block):
                self.assertIn('title="', link)

    def test_lens_picker_forwards_titles_and_play_mode_actions_have_tooltips(self):
        app = (ASSETS / "app.js").read_text(encoding="utf-8")
        setup = (ASSETS / "app_setup.js").read_text(encoding="utf-8")
        for expected in (
            'title="${escapeAttr(`Choose ${titleCase(a.dedication)} for this ${titleCase(me.age)} Age: ${dedicationWords(a.dedication)}`)}"',
            'title="${escapeAttr(`Join ${titleCase(a.society)} as your Secret Society for the rest of the game`)}"',
            'title="${escapeAttr(`Spend 30 Diplomatic Favor to call a Special World Congress session: ${sessionWords(request)}`)}"',
            'title="${escapeAttr(`Send ${a.gold} Gold toward ${civilization}’s active Aid Request for competition score`)}"',
            'title="${a.type === "accept_deal" ? "Accept this diplomatic deal proposal" : "Decline this diplomatic deal proposal"}"',
            'title="Clear the queued research path"',
            'title="Order the selected unit to attack this target"',
        ):
            self.assertIn(expected, app)
        self.assertIn('title="${escapeAttr(`Load saved game ${save.name} (Turn ${save.turn})`)}"', setup)
        block = app[app.index("function drawLensPicker()"):]
        block = block[:block.index("\n}\n") + 3]
        script = (
            'const assert = require("node:assert/strict");\n'
            'const escapeAttr = s => String(s).replace(/"/g, "&quot;");\n'
            'let mapLens = "settler", SHOW_YIELDS = true;\n'
            'const picker = { hidden: false, innerHTML: "" };\n'
            'const stripButtons = [\n'
            '  { hidden: false, dataset: { mapLens: "settler" }, title: "Settler lens: show fresh water and loyalty",\n'
            '    querySelector: sel => sel === ".map-lens-icon" ? { textContent: "⛺" } : { textContent: "Settler" } },\n'
            '];\n'
            'const document = {\n'
            '  getElementById: id => id === "lens-picker" ? picker : null,\n'
            '  querySelectorAll: () => stripButtons,\n'
            '};\n'
            + block
            + '\ndrawLensPicker();\n'
            'assert.ok(picker.innerHTML.includes(\'title="Settler lens: show fresh water and loyalty"\'), picker.innerHTML);\n'
            'assert.ok(picker.innerHTML.includes(\'title="Toggle Food, Production, Gold, Science, Culture, and Faith yield icons on every map tile"\'), picker.innerHTML);\n'
        )
        done = subprocess.run([NODE, "-e", script], capture_output=True, text=True, timeout=30)
        self.assertEqual(done.returncode, 0, done.stderr.strip())

    def test_difficulty_tooltip_matches_prince_bonuses_and_remaining_buttons_have_tooltips(self):
        page = (REPO / "web" / "index.html").read_text(encoding="utf-8")
        debugger = (ASSETS / "app_debugger.js").read_text(encoding="utf-8")
        frontdoor = (ASSETS / "app_frontdoor.js").read_text(encoding="utf-8")
        moments = (ASSETS / "app_moments.js").read_text(encoding="utf-8")
        self.assertNotIn("Prince gives AI opponents zero extra bonuses", page)
        self.assertIn("choose No difficulty bonuses for pure zero-bonus fair play", page)
        self.assertIn("+8% Science/Culture/Faith, +20% Production/Gold, +10% unit XP", page)
        self.assertRegex(page, r'id="fd-continue"[^>]+title="[^"]+"')
        self.assertRegex(page, r'id="reasonmore"[^>]+title="[^"]+"')
        self.assertIn('title="Load this saved turn snapshot">Load</button>', debugger)
        self.assertIn('data-dbg="break-clear" title="Clear all active debugger breakpoints">Clear all</button>', debugger)
        self.assertIn('data-sr="map" title="Hide this result card and inspect the finished map">View map</button>', debugger)
        self.assertIn('title="Select a simpler scripted opponent built for a first game" id="fd-first-rivals"', frontdoor)
        self.assertIn('`Cast ${cast} vote${cast === 1 ? "" : "s"} (${cast > 1 ? `${price(cast)} Favor` : "free"}) for this side`', moments)

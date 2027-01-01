#!/usr/bin/env python3
"""A slow computer's page: what it leaves out, when it decides to, and the first world it no longer draws twice.

Operator, 2026-12-05, on a 4 GB Snapdragon laptop (Edge, Adreno graphics,
1536x960 at 1.25): "help optimize www.civvis.ai and related pages for slower
computers like this one." Measured there that day through a caching relay of
`/test` (the method of `docs/VIEWER_SMOOTHNESS.md`), the exhibition ran at
6 to 10 frames a second and showed its first world 12 to 15 s after the page.
The page's own thread was a third idle. The browser's graphics process was
not: its one thread was 95% busy, and nothing the page times is spent there.

  * The grain over the window and the blur behind each panel are drawn again
    on every frame the map under them moves. `html.lean-fx` leaves them out
    (`web/index.html`); the head script sets it on a computer that says it
    is small, and `web/assets/app_setup.js`, "A page that cannot hold its
    frame rate", sets it on one it measures as slow.
  * The corner chart followed the turning globe four times a second, every
    cell of it filled again. On a lean page it follows once a second
    (`miniTurningPaintInterval` in `web/assets/app.js`).
  * A unit's flag was four drawings, every frame, for every unit. On a lean
    page it is painted once onto one sheet of pictures and stamped from
    there ("On a lean page a unit's flag is stamped from one sheet").
  * `render` painted a new world twice, the first time from a map-area refit
    on its way to placing the camera: a whole globe baked at 2048 texels a
    face with a 3456-texel atlas, then thrown away for the one the stage
    shows. `refreshMapArea` now leaves that paint to `render`.

Each rule is cut out of the script as it ships and run in node on stand-ins
for the browser, so what is checked is the page's own code.
"""

from __future__ import annotations

import json
import math
import pathlib
import re
import shutil
import subprocess
import unittest

WEB = pathlib.Path(__file__).resolve().parent.parent / "web"
ASSETS = WEB / "assets"

LEAN = "// ---- A page that cannot hold its frame rate sheds what the reader barely sees"
AFTER_LEAN = "// ---- On a lean page a unit's flag is stamped from one sheet of pictures"
FLAGS = AFTER_LEAN
AFTER_FLAGS = "// ---- The globe's programs compile while the first world's panels are drawn"
NODE = shutil.which("node")


def text(path: pathlib.Path) -> str:
    return path.read_text(encoding="utf-8").replace("\r\n", "\n")


def cut(script: str, begin: str, end: str) -> str:
    source = text(ASSETS / script)
    start = source.index(begin)
    return source[start:source.index(end, start)]


def function(script: str, name: str) -> str:
    source = text(ASSETS / script)
    start = source.index(f"function {name}(")
    return source[start:source.index("\n}\n", start) + 3]


def node(script: str):
    # The city nameplate probe exceeds the Windows command line limit.
    out = subprocess.run([NODE, "-"], input=script, check=True, capture_output=True, text=True, encoding="utf-8").stdout
    return json.loads(out)


def head_rule() -> str:
    """The head script's block that decides whether the page opens lean."""
    index = text(WEB / "index.html")
    start = index.index("      let asked = null, measured = 0, lessTransparency = false;")
    end = index.index('document.documentElement.classList.add("lean-fx");', start)
    return index[start:index.index("\n", end)]


HEAD_STAND_INS = """
const classes = new Set();
const document = {documentElement: {classList: {add: name => classes.add(name)}}};
const window = {};
function opened({search = "", memory, stored = null, storage = true, lessSeeThrough = false, now = 1e12} = {}) {
  classes.clear();
  delete window.CIVVIS_LEAN_FX;
  const location = {search};
  const navigator = memory === undefined ? {} : {deviceMemory: memory};
  const localStorage = {getItem() { if (!storage) throw new Error("no storage"); return stored; }};
  const matchMedia = query => ({matches: lessSeeThrough && query === "(prefers-reduced-transparency: reduce)"});
  const Date = {now: () => now};
  { RULE }
  return [classes.has("lean-fx"), window.CIVVIS_LEAN_FX];
}
"""


@unittest.skipUnless(NODE, "needs node to run the page's code")
class ThePageOpensLeanOnASmallComputer(unittest.TestCase):
    def opened(self, cases: str):
        return node(HEAD_STAND_INS.replace("RULE", head_rule()) + f"console.log(JSON.stringify([{cases}]));")

    def test_four_gigabytes_or_less_is_a_small_computer(self):
        self.assertEqual(self.opened("opened({memory: 4}), opened({memory: 2}), opened({memory: 8}), opened({})"),
                         [[True, "memory"], [True, "memory"], [False, ""], [False, ""]])

    def test_a_system_that_asks_for_less_transparency_gets_less(self):
        self.assertEqual(self.opened("opened({memory: 8, lessSeeThrough: true})"), [[True, "transparency"]])

    def test_a_slow_measurement_is_kept_for_a_week(self):
        day = 86400e3
        self.assertEqual(
            self.opened(f"opened({{memory: 8, stored: String(1e12 - 3 * {day})}}),"
                        f" opened({{memory: 8, stored: String(1e12 - 8 * {day})}}),"
                        " opened({memory: 8, stored: 'nonsense'})"),
            [[True, "measured"], [False, ""], [False, ""]])

    def test_the_address_decides_for_any_computer(self):
        self.assertEqual(
            self.opened("opened({search: '?fx=full', memory: 2, lessSeeThrough: true, stored: String(1e12)}),"
                        " opened({search: '?game=7&fx=lean', memory: 16})"),
            [[False, "full"], [True, "asked"]])

    def test_a_browser_that_keeps_nothing_still_gets_an_answer(self):
        self.assertEqual(self.opened("opened({memory: 4, storage: false}), opened({memory: 8, storage: false})"),
                         [[True, "memory"], [False, ""]])


class TheStylesheetLeavesOutWhatEveryFramePaysFor(unittest.TestCase):
    def test_every_blur(self):
        index = text(WEB / "index.html")
        self.assertIn("html.lean-fx *, html.lean-fx *::before, html.lean-fx *::after "
                      "{ backdrop-filter: none !important; }", index)
        # A blur the lean rule could not undo would be one marked important itself.
        blurs = re.findall(r"backdrop-filter:\s*([^;]+);", index)
        self.assertGreater(len(blurs), 20)
        self.assertEqual([blur for blur in blurs if "!important" in blur], ["none !important"])

    def test_nothing_is_blended_over_the_page(self):
        # A blend has the browser compose the whole window twice for every picture of the map. The
        # grain that did (3.5%, soft light) moved a pixel in twenty by one step of 255.
        index = text(WEB / "index.html")
        sheet = re.sub(r"/\*.*?\*/", "", index[index.index("<style>"):index.index("</style>")], flags=re.S)
        self.assertNotIn("mix-blend-mode", sheet)
        self.assertNotIn("background-blend-mode", sheet)
        self.assertNotIn("feTurbulence", index)

    def test_the_panels_that_always_stand_over_the_map_have_no_blur_on_any_page(self):
        # A `backdrop-filter` is drawn again for every picture of the map under it, paused or not.
        # The stylesheet and not the whole page: the pattern tries again from every character of a
        # stretch without a brace, and the page has one of 68,000, which was 100 s of every gate.
        index = text(WEB / "index.html")
        sheet = re.sub(r"/\*.*?\*/", "", index[index.index("<style>"):index.index("</style>")], flags=re.S)
        rules = re.findall(r"([^{}]+)\{([^{}]*)\}", sheet)
        for panel in ("#playerhud", "#victoryhud", "#zoomctl-main", ".launch", "#buildmark"):
            grounds = []
            for names, body in rules:
                # A played game's launch buttons are discs on a bar that has a ground of its own.
                if any(name.split()[-1:] == [panel] and name.split() != ["body.civ6-frame", ".launch"]
                       for name in names.split(",")):
                    self.assertNotIn("backdrop-filter", body, names)
                    grounds += re.findall(r"background:([^;]+);", body)
            # The ground that wins, the last, lets no shape through: 95% or more at every stop.
            stops = re.findall(r"#[0-9a-f]{6}([0-9a-f]{2})\b", grounds[-1])
            self.assertTrue(stops, panel)
            self.assertGreaterEqual(min(int(stop, 16) for stop in stops), 0xf2, panel)

    def test_lean_pages_stop_per_frame_chrome_animations_and_hud_transitions(self):
        index = text(WEB / "index.html")
        # The spin button's animated meridian has specificity (2,2,1); the lean
        # override must match or exceed it so the animation stops even while
        # aria-pressed="true" and enabled.
        self.assertIn(
            'html.lean-fx #spin[aria-pressed="true"]:not(:disabled) #spin-globe::after,',
            index,
        )
        self.assertIn("html.lean-fx .notice.blocking::before { animation: none; }", index)
        self.assertIn("html.lean-fx .notice.blocking::after { display: none; }", index)
        self.assertIn("html.lean-fx .turn-gauge,", index)
        self.assertIn("html.lean-fx #playerhud .ribbon-stat { transition: none; }", index)
        self.assertIn("html.lean-fx body { text-rendering: optimizeSpeed; font-kerning: none; }", index)
        self.assertIn("html.lean-fx .diplomacy-card.dead { filter: none; }", index)
        self.assertIn("html.lean-fx #buildmark { box-shadow: none; }", index)
        self.assertIn("html.lean-fx #buildmark { contain: layout style; }", index)
        self.assertIn("html.lean-fx .world-transition-mark::after { animation: none; }", index)

    def test_a_cell_of_the_standings_fades_only_while_a_pointer_is_over_them(self):
        # Some column's lead changes nearly every turn, and a cell that faded for it
        # had the standings styled and painted in every picture of a running game.
        index = text(WEB / "index.html")
        at = index.index("\n  #playerhud .ribbon-stat {\n")
        self.assertIn("transition: none;", index[at:index.index("\n  }\n", at)])
        fades = re.findall(r"^\s*([^\n{]*\.ribbon-stat[^\n{]*)\{[^}]*transition: (?!none)", index, re.MULTILINE)
        self.assertEqual([rule.strip() for rule in fades], ["#playerhud:hover .ribbon-stat"])
        # It comes after the rule it overrules only by a pseudo-class, and a lean page
        # has no fade even then: `html.lean-fx` weighs one element more.
        self.assertLess(at, index.index("#playerhud:hover .ribbon-stat {"))

    def test_display_settings_says_which_it_is(self):
        index = text(WEB / "index.html")
        slow = index.index('id="performance-slow-value"')
        effects = index.index('id="performance-effects-value"')
        self.assertLess(slow, effects)
        self.assertLess(effects, index.index('id="performance-simulation-value"'))
        words = cut("app_setup.js", "const LEAN_FX_WORDS = {", "};")
        for why in ('""', "full", "asked", "memory", "transparency", "measured"):
            self.assertIn(f"  {why}: ", words)


WATCH_STAND_INS = """
const classes = new Set(START_CLASSES);
const readout = {textContent: "untouched"};
const listeners = {};
const document = {
  documentElement: {classList: {contains: name => classes.has(name), add: name => classes.add(name)}},
  getElementById: id => id === "performance-effects-value" ? readout : null,
  addEventListener: (name, heard) => { listeners[name] = heard; },
};
const window = {CIVVIS_LEAN_FX: START_WHY};
const stored = {};
const localStorage = {setItem: (key, value) => { stored[key] = value; }};
const Date = {now: () => 1765000000000};
const ticked = [];
let state = null;
const firstTick = function (now) { ticked.push(now); };
let animTick = firstTick;
"""


@unittest.skipUnless(NODE, "needs node to run the page's code")
class ASlowPageGoesLean(unittest.TestCase):
    def section(self) -> str:
        return cut("app_setup.js", LEAN, AFTER_LEAN)

    def watched(self, steps: str, classes: str = "[]", why: str = '""'):
        stand_ins = WATCH_STAND_INS.replace("START_CLASSES", classes).replace("START_WHY", why)
        return node(stand_ins + self.section() + "\n" + steps)

    def test_a_stretch_is_slow_by_its_share_of_late_frames(self):
        said = node(self.section().split("\n{\n  const page = document.documentElement;")[0] + """
console.log(JSON.stringify([
  leanFxWindowSlow(Array(180).fill(16.7)),
  leanFxWindowSlow(Array(30).fill(100)),
  // One long frame a turn on a page that is otherwise on time.
  leanFxWindowSlow([...Array(160).fill(16.7), 300, 300, 300]),
  // Just under and just over forty frames a second.
  leanFxWindowSlow(Array(100).fill(24)), leanFxWindowSlow(Array(100).fill(26)),
  // One frame in five is late, and one in ten: 50 and 55 pictures a second.
  leanFxWindowSlow([...Array(80).fill(16.7), ...Array(20).fill(33.3)]),
  leanFxWindowSlow([...Array(90).fill(16.7), ...Array(10).fill(33.3)]),
  // Too few frames to say anything.
  leanFxWindowSlow([400, 400]), leanFxWindowSlow([]),
]));""")
        self.assertEqual(said, [0, 2, 0, 0, 2, 1, 0, 0, 0])

    def frames(self, interval: float, seconds: float, start: float = 0.0) -> str:
        """Script lines that feed the watcher frames `interval` ms apart and note when it answers."""
        return (f"for (let now = {start}; now <= {start} + {seconds} * 1000; now += {interval})"
                " if (watcher.frame(now)) answered.push(Math.round(now));")

    def test_two_slow_stretches_after_the_load_s_own(self):
        said = self.watched("const watcher = leanFxWatcher(), answered = [];"
                            + self.frames(100, 20) + "console.log(JSON.stringify(answered));")
        # The first three seconds are the load's; the next two stretches are slow; it answers once more per stretch
        # after that, and the page stops asking at the first.
        self.assertEqual(said[0], 9000)

    def late_one_in(self, every: int, seconds: float) -> str:
        """Script lines for a page whose every `every`-th frame comes a refresh late."""
        return (f"{{ let now = 0; for (let i = 0; now <= {seconds} * 1000; i++) {{ now += i % {every} ? 16.7 : 33.4;"
                " if (watcher.frame(now)) answered.push(Math.round(now / 1000)); } }")

    def test_a_page_a_fifth_of_whose_frames_are_late_is_slow_after_four_stretches(self):
        said = self.watched("const watcher = leanFxWatcher(), answered = [];"
                            + self.late_one_in(4, 40) + "console.log(JSON.stringify(answered));")
        # The load's stretch and four more; a page half of whose frames are late needs two.
        self.assertEqual(said[0], 15)
        said = self.watched("const watcher = leanFxWatcher(), answered = [];"
                            + self.late_one_in(8, 60) + "console.log(JSON.stringify(answered));")
        self.assertEqual(said, [])

    def test_a_stretch_on_time_starts_the_count_again(self):
        said = self.watched(
            "const watcher = leanFxWatcher(), answered = []; let now = 0;"
            # Three stretches of four with a quarter of the frames late, over and over.
            "for (let i = 0; now <= 90000; i++) {"
            " now += Math.floor(now / 3000) % 4 && i % 4 === 0 ? 33.4 : 16.7;"
            " if (watcher.frame(now)) answered.push(now); }"
            "console.log(JSON.stringify(answered));")
        self.assertEqual(said, [])

    def test_a_page_on_time_is_never_slow(self):
        said = self.watched("const watcher = leanFxWatcher(), answered = [];"
                            + self.frames(16.7, 60) + "console.log(JSON.stringify(answered));")
        self.assertEqual(said, [])

    def test_a_hidden_tab_or_a_frame_over_a_second_is_not_a_measurement(self):
        said = self.watched(
            "const watcher = leanFxWatcher(), answered = [];"
            # Slow from the start, and hidden once in the second stretch and once in the fourth.
            "for (let now = 0; now <= 16000; now += 100) {"
            " if (now === 4000 || now === 10000) watcher.spoil();"
            " if (watcher.frame(now)) answered.push(now); }"
            "const sleeper = leanFxWatcher(), woke = [];"
            # A computer that slept for a minute in every stretch, 60 frames a second otherwise.
            "let at = 0; for (let i = 0; i < 2000; i++) { at += i % 150 === 149 ? 60000 : 16.7;"
            " if (sleeper.frame(at)) woke.push(at); }"
            "console.log(JSON.stringify([answered, woke]));")
        # Stretches end at 3, 6, 9, 12 and 15 s: the load's, spoiled, slow, spoiled, slow, so the count of two
        # running slow stretches is never reached by 15 s, and is at 18 s had it gone on.
        self.assertEqual(said, [[], []])

    def test_the_page_goes_lean_once_and_writes_the_day_down(self):
        said = self.watched(
            "const before = animTick === firstTick;"
            # Frames before the first world are not counted, however slow.
            "for (let now = 0; now < 30000; now += 100) animTick(now);"
            "const early = classes.has('lean-fx');"
            "state = {turn: 1};"
            "for (let now = 30000; now <= 50000; now += 100) animTick(now);"
            "console.log(JSON.stringify({before, early, lean: classes.has('lean-fx'), why: window.CIVVIS_LEAN_FX,"
            " stored, said: readout.textContent, ticked: ticked.length, heard: Object.keys(listeners)}));")
        self.assertEqual(said["before"], False)  # the page's tick is wrapped
        self.assertEqual(said["early"], False)
        self.assertEqual(said["lean"], True)
        self.assertEqual(said["why"], "measured")
        self.assertEqual(said["stored"], {"civvis-lean-measured": "1765000000000"})
        self.assertEqual(said["said"], "Lean · slow frames were measured here")
        self.assertEqual(said["ticked"], 501)  # every frame still reaches the page's own tick
        self.assertEqual(said["heard"], ["visibilitychange"])

    def test_a_page_told_to_keep_its_effects_or_already_lean_is_not_watched(self):
        kept = self.watched("console.log(JSON.stringify([animTick === firstTick, readout.textContent]));",
                            why='"full"')
        self.assertEqual(kept, [True, "Full · kept by ?fx=full"])
        small = self.watched("console.log(JSON.stringify([animTick === firstTick, readout.textContent]));",
                             classes='["lean-fx"]', why='"memory"')
        self.assertEqual(small, [True, "Lean · a computer with 4 GB of memory or less"])
        full = self.watched("console.log(JSON.stringify([animTick === firstTick, readout.textContent]));")
        self.assertEqual(full, [False, "Full"])

    def test_a_world_in_a_box_and_doctor_strange_are_not_measured(self):
        # Doctor Strange ticks a world it does not show a few times a second. Each such world
        # wrote down that the computer was slow, and the front page opened lean for a week.
        slow = ("state = {turn: 1}; for (let now = 0; now <= 40000; now += 250) animTick(now);"
                "console.log(JSON.stringify([classes.has('lean-fx'), stored, readout.textContent, ticked.length]));")
        stand_ins = WATCH_STAND_INS.replace("START_CLASSES", "[]").replace("START_WHY", '""')
        for where, measured in (("window.parent = window;", True), ("window.parent = {};", False),
                                ('window.CIVVIS_PAGE_MODE = "strange";', False)):
            said = node(stand_ins + where + self.section() + slow)
            self.assertEqual(said[0], measured, where)
            if not measured:
                self.assertEqual(said, [False, {}, "Full", 161], where)

    def test_the_week_is_the_head_script_s_and_the_key_is_one_key(self):
        # Not `civvis-lean-fx`, which holds marks that worlds in boxes left on fast computers.
        self.assertIn('const LEAN_FX_KEY = "civvis-lean-measured";', self.section())
        self.assertIn('localStorage.getItem("civvis-lean-measured")', head_rule())
        self.assertIn("7 * 86400e3", head_rule())


@unittest.skipUnless(NODE, "needs node to run the page's code")
class TheChartFollowsALeanPageOnceASecond(unittest.TestCase):
    def painted(self, why: str, dragged: str) -> int:
        source = text(ASSETS / "app.js")
        constants = source[source.index("const MINI_TURNING_PAINT_MS = 100;"):
                           source.index("function miniTurningPaintInterval()")]
        return node(
            f"const window = {{CIVVIS_LEAN_FX: {why}}};\n"
            "let lastMiniDraw = 0, paints = 0;\n"
            "const performance = {now: () => 0};\n"
            "function drawMini() { paints++; }\n"
            + function("app.js", "leanEffects") + constants
            + function("app.js", "miniTurningPaintInterval") + function("app.js", "paintMiniWithCamera")
            # Ten seconds of a turning world at sixty frames a second.
            + f"for (let now = 1000; now < 11000; now += 1000 / 60) paintMiniWithCamera(now, {dragged});\n"
            "console.log(JSON.stringify(paints));")

    def test_once_a_second_while_the_world_turns_by_itself(self):
        self.assertEqual(self.painted('"memory"', "false"), 10)
        self.assertEqual(self.painted('"measured"', "false"), 10)

    def test_a_hand_on_the_camera_gets_it_thirty_times_a_second(self):
        # Every second frame at sixty a second, or every third where the two fall a hair short of the interval.
        self.assertIn(self.painted('"memory"', "true"), range(200, 302))

    def test_a_page_that_is_not_lean_is_as_it_was(self):
        for why in ('""', '"full"', "undefined"):
            self.assertIn(self.painted(why, "false"), range(85, 101))

    def test_the_worlds_own_turn_is_no_hand_on_the_camera(self):
        """The page's own frame clock, for ten seconds of a world that turns by itself, then of
        a flight, a throw and a spring back. The clock called every one of them a hand until 2026-12-23, so
        the chart followed a turning world some twenty times a second, lean or not."""
        source = text(ASSETS / "app.js")
        constants = source[source.index("const MINI_TURNING_PAINT_MS = 100;"):
                           source.index("function miniTurningPaintInterval()")]
        def drawn(why: str) -> dict:
            return node(
                f"const window = {{CIVVIS_LEAN_FX: {why}}};\n" + """
let clock = 1000, paints = 0, lastMiniDraw = 0, lastIdleDraw = 0, worldTurnsAlone = false, cameraMotionLast = 0;
let cameraZoom = null, cameraFlight = null, touchGesture = null, dragState = null, dragOwesPaint = false;
let gpuNeedsSettledPaint = false, cameraHandAt = -Infinity, turning = true, springs = false;
const HAND_ON_CAMERA_MS = 150, state = {}, cam = {x: 0, y: 0}, performance = {now: () => 0};
const still = () => ({vx: 0, vy: 0, vrot: 0, vtilt: 0, spin: null, skyPan: null, skyTurn: null});
let cameraInertia = still();
const stoppedCameraInertia = still, settleCameraBounce = () => springs, advanceWorldSpin = () => turning;
const worldSpinStep = ms => ms, mobiusPanCut = () => {}, mapVeilPanBounds = () => null, clampCameraY = y => y;
const requestAnimationFrame = () => {}, recordPerformanceFrame = () => {}, advanceCameraFollow = () => false;
const spinRunning = () => turning, planetGpuCanAnimate = () => true, animationPaintInterval = () => 0;
const planetEmpireLabelsSettling = () => false, planetSkyAnimating = () => false, flatSkyAnimating = () => false;
const draw = () => {}, noteDrawCost = () => {}, drawPlanetGpuAnimationFrame = () => {};
const anim = {moves: new Map(), slotMoves: new Map(), floats: [], sparks: [], deaths: [], blasts: []};
function drawMini() { paints++; }
""" + function("app.js", "leanEffects") + constants
                + function("app.js", "miniTurningPaintInterval") + function("app.js", "paintMiniWithCamera")
                + function("app.js", "advanceUserCameraMotion")
                + source[source.index("function animTick(now) {"):source.index("\nrequestAnimationFrame(animTick);")] + """
const tenSeconds = each => {
  const from = paints;
  for (let frame = 0; frame < 600; frame++) { each?.(); animTick(clock += 1000 / 60); }
  return paints - from;
};
const alone = tenSeconds();
// A flight that sets off from a world turning by itself.
cameraFlight = {x: 1e9, y: 0, scale: 1}; const flown = tenSeconds(); cameraFlight = null;
const thrown = tenSeconds(() => { cameraInertia.vx = 1; });
cameraInertia = still(); springs = true; const sprung = tenSeconds(); springs = false;
console.log(JSON.stringify({alone, thrown, sprung, flown, again: tenSeconds()}));
""")
        for why, turns in (('"measured"', range(9, 12)), ('""', range(80, 101))):
            seen = drawn(why)
            for moved in ("alone", "again"):
                self.assertIn(seen[moved], turns, (why, seen))
            for moved in ("thrown", "sprung", "flown"):
                self.assertIn(seen[moved], range(195, 302), (why, seen))


FLAG_STAND_INS = """
const window = {CIVVIS_LEAN_FX: __WHY__};
let DPR = 1.25, CIV6_FLAG_PLATE_REACH = 0.8, sel = null;
// The page's clock, and how much of it a flag's picture takes to paint.
let clock = 1000, paintTime = 0;
const performance = {now: () => clock};
const canvases = [], painted = [], plates = [];
const context = (label) => ({label, globalAlpha: 1, stamped: [], did: [], transform: null,
  save() { this.did.push("save"); }, restore() { this.did.push("restore"); },
  beginPath() {}, rect(...box) { this.did.push(["rect", ...box]); }, clip() { this.did.push("clip"); },
  clearRect(...box) { this.did.push(["clear", ...box]); },
  setTransform(...matrix) { this.transform = matrix; },
  drawImage(...what) { this.stamped.push(what); }});
const map = context("map");
let cx = map;
const document = {createElement: () => {
  // "making": a canvas the page asked to have painted by the processor.
  const canvas = {width: 0, height: 0, context: context("sheet"),
                  getContext(kind, asked) { if (asked?.willReadFrequently) this.context.label = "making"; return this.context; }};
  canvases.push(canvas);
  return canvas;
}};
// The painters as the page has them: whatever context is current gets the flag, where its transform puts it.
let drawPlanetUnitFlag = function (unit, x, y, r, outline, style = civ6UnitFlagStyle(unit), type = unit.type) {
  painted.push([cx.label, type, x, y, Math.round(r * 1e4) / 1e4, outline, sel?.id === unit.id,
                cx.transform ? cx.transform.slice() : null]);
  plates.push(style);
  if (cx !== map) clock += paintTime;
  return style;
};
const civ6UnitFlagStyle = (unit) => "style of " + unit.type;
const pcol = (owner) => "fill " + owner, unitTokenInk = (owner) => "ink " + owner;
const art = {shape: true, plate: true, icon: true};
const civ6FlagPlateShape = () => art.shape ? {} : null;
const civ6UnitFlagPlate = () => art.plate ? {} : null;
const civ6UnitIconSprite = () => art.icon ? {} : null;
const warrior = {id: 1, type: "warrior", owner: 0}, scout = {id: 2, type: "scout", owner: 0};
const theirs = {id: 3, type: "warrior", owner: 1};
const rounded = (values) => values.map(v => typeof v === "number" ? Math.round(v * 1e3) / 1e3 : v);
"""


@unittest.skipUnless(NODE, "needs node to run the page's code")
class AFlagIsStampedFromOneSheetOnALeanPage(unittest.TestCase):
    def flags(self, steps: str, why: str = '"memory"'):
        return node(FLAG_STAND_INS.replace("__WHY__", why) + function("app.js", "leanEffects")
                    + cut("app_setup.js", FLAGS, AFTER_FLAGS) + "\n" + steps)

    @staticmethod
    def half(made: float, outline: float = 1.2, reach: float = 0.8, dpr: float = 1.25) -> int:
        """Half a picture's side in device pixels: the plate's box, the outline and a pixel of room."""
        return math.ceil((max(1, 1 / reach) * made + outline + 1) * dpr)

    def test_a_page_asked_to_be_full_paints_every_flag(self):
        said = self.flags("const styles = [drawPlanetUnitFlag(warrior, 10, 20, 8, 1.2), drawPlanetUnitFlag(warrior, 11, 20, 8, 1.2)];"
                          "console.log(JSON.stringify({styles, painted, canvases: canvases.length, stamped: map.stamped.length}));",
                          '"full"')
        self.assertEqual(said, {"styles": ["style of warrior", "style of warrior"],
                                "painted": [["map", "warrior", 10, 20, 8, 1.2, False, None],
                                            ["map", "warrior", 11, 20, 8, 1.2, False, None]],
                                "canvases": 0, "stamped": 0})

    def test_a_page_that_is_not_lean_stamps_from_finer_pictures(self):
        for why in ('""', "undefined"):
            said = self.flags(
                "const styles = [drawPlanetUnitFlag(warrior, 100, 50, 8, 1.2), drawPlanetUnitFlag(warrior, 300, 70, 7.9, 1.2)];"
                "const made = unitFlagPictureRadius(8, DPR, UNIT_FLAG_FULL_STEP);"
                "console.log(JSON.stringify({styles, painted, made, canvases: canvases.map(c => [c.width, c.height]),"
                " fine: UNIT_FLAG_FULL_FINE, step: UNIT_FLAG_FULL_STEP,"
                " stamped: map.stamped.map(([canvas, ...where]) => [canvases.indexOf(canvas), ...rounded(where)]), back: cx === map}));", why)
            fine, step, made = said["fine"], said["step"], said["made"]
            # Finer than the page, so an icon and an outline are averaged down to it, by no more than two or so to one,
            # past which a stamp would step over pixels of its picture.
            self.assertGreater(fine, 1.5)
            self.assertLessEqual(fine * step, 2.1)
            self.assertTrue(8 <= made < 8 * step)
            # Its outline is as wide as the middle of the step wants: never off by more than half a step.
            line, scale = 1.2 * math.sqrt(step), 1.25 * fine
            half = math.ceil((made / 0.8 + line + 1) * scale)
            label, kind, x, y, radius, width, selected, matrix = said["painted"][0]
            self.assertEqual([len(said["painted"]), label, kind, x, y, radius, selected], [1, "making", "warrior", 0, 0, round(made, 4), False])
            self.assertAlmostEqual(width, line)
            self.assertEqual(matrix, [scale, 0, 0, scale, half, half])
            # The sheet, whole from the start, and the canvas its pictures are painted on.
            self.assertEqual(said["canvases"], [[2048, 2048], [128, 128]])
            # And each stamp is the flag at its own radius and place, as a lean page's is.
            for row, (px, py, r) in zip(said["stamped"], [(100, 50, 8), (300, 70, 7.9)], strict=True):
                reach = half / scale * r / made
                self.assertEqual(row[:5], [0, 0, 0, half * 2, half * 2])
                for got, wanted in zip(row[5:], [px - reach, py - reach, reach * 2, reach * 2], strict=True):
                    self.assertAlmostEqual(got, wanted, places=2)
            self.assertEqual([said["styles"], said["back"]], [["style of warrior", "style of warrior"], True])

    def test_a_new_picture_brings_its_pixels_when_the_overlay_stamps_from_the_sheet(self):
        steps = ("const read = []; const planetGpuOverlayState = {active: ACTIVE};"
                 "const make = document.createElement; document.createElement = () => { const c = make(), g = c.context;"
                 " g.getImageData = (x, y, w, h) => { read.push([g.label, x, y, w, h]); return {width: w, height: h}; }; return c; };"
                 "drawPlanetUnitFlag(warrior, 100, 50, 8, 1.2); drawPlanetUnitFlag(scout, 100, 50, 8, 1.2); drawPlanetUnitFlag(warrior, 101, 50, 8, 1.2);"
                 "const sheet = unitFlagSheet, side = sheet.dirty[0].w;"
                 "const first = {read: read.slice(), side, serial: sheet.serial, dirty: sheet.dirty.map(d => ({...d, pixels: d.pixels && d.pixels.width}))};"
                 "for (let i = 0; i < 40; i++) { clock += 100; drawPlanetUnitFlag({...warrior, type: 'kind ' + i}, 0, 0, 8, 1.2); }"
                 "console.log(JSON.stringify({...first, later: [sheet.serial, sheet.dirty.length, read.length], most: PICTURE_SHEET_DIRTY}));")
        for why in ('""', '"memory"'):
            said = self.flags(steps.replace("ACTIVE", "true"), why)
            side = said["side"]
            # Read off the canvas the processor painted, which is in memory, and never off the sheet.
            self.assertEqual(said["read"], [["making", 0, 0, side, side]] * 2)
            self.assertEqual(said["dirty"], [{"x": x, "y": 0, "w": side, "h": side, "pixels": side} for x in (0, side)])
            self.assertEqual(said["serial"], 2)
            # Past what the overlay takes one by one nothing more is read: the sheet goes whole.
            self.assertEqual(said["later"], [42, said["most"] + 1, said["most"] + 1])
            # With no overlay to stamp from the sheet, nothing is read at all.
            said = self.flags(steps.replace("ACTIVE", "false"), why)
            self.assertEqual([said["read"], [d["pixels"] for d in said["dirty"]], said["later"][2]], [[], [None, None], 0])

    def test_a_flag_seen_close_on_a_page_that_is_not_lean_is_painted(self):
        said = self.flags(
            "const seen = [];"
            "for (const dpr of [1, 1.25, 2]) { DPR = dpr; for (let r = 4; r <= 60; r += 2) {"
            " const stamps = map.stamped.length, paints = painted.filter(p => p[0] === 'map').length;"
            " drawPlanetUnitFlag(warrior, 0, 0, r, 1.2);"
            " seen.push([dpr, r, map.stamped.length - stamps, painted.filter(p => p[0] === 'map').length - paints, map.stamped.at(-1)[3]]); } }"
            "console.log(JSON.stringify({seen, most: UNIT_FLAG_FULL_BOX, side: canvases[0].width}));", '""')
        for dpr, r, stamped, painted, side in said["seen"]:
            self.assertEqual(stamped + painted, 1, (dpr, r))        # drawn once, one way or the other
            self.assertLessEqual(side, said["most"])
        ways = {dpr: [stamped for at, _r, stamped, _painted, _side in said["seen"] if at == dpr] for dpr in (1, 1.25, 2)}
        for dpr, stamped in ways.items():
            self.assertEqual(stamped, sorted(stamped, reverse=True), dpr)   # small ones stamped, large ones painted
            self.assertEqual([stamped[0], stamped[-1]], [1, 0], dpr)
        # A world of units at the exhibition's zoom (some 9 px, on a screen of two pixels to one) is stamped.
        self.assertEqual([row[2] for row in said["seen"] if row[:2] == [2, 8]], [1])
        # Two hundred and more of the largest stand on the sheet together.
        self.assertGreaterEqual((2048 // said["most"]) ** 2, 200)

    def test_a_page_found_slow_while_it_runs_makes_its_own_smaller_pictures(self):
        said = self.flags(
            "drawPlanetUnitFlag(warrior, 0, 0, 8, 1.2); const full = map.stamped.at(-1)[3];"
            "window.CIVVIS_LEAN_FX = 'measured';"
            "drawPlanetUnitFlag(warrior, 0, 0, 8, 1.2); drawPlanetUnitFlag(warrior, 1, 0, 8, 1.2); const lean = map.stamped.at(-1)[3];"
            "console.log(JSON.stringify({full, lean, places: unitFlagSheet.places.size, sizes: painted.map(p => [p[0], p[5], p[7][0]])}));", '""')
        self.assertGreater(said["full"], said["lean"])
        self.assertEqual(said["places"], 2)
        self.assertEqual(said["sizes"][1], ["making", 1.2, 1.25])    # as a page that opened lean has them
        self.assertEqual(len(said["sizes"]), 2)
        # Under a pixel both ladders stand on their first rung, and only the fineness tells the two pictures apart.
        said = self.flags(
            "drawPlanetUnitFlag(warrior, 0, 0, 0.5, 1.2); drawPlanetUnitFlag({...warrior}, 0, 0, 0.5, 1.2);"
            "window.CIVVIS_LEAN_FX = 'measured';"
            "drawPlanetUnitFlag(warrior, 0, 0, 0.5, 1.2); drawPlanetUnitFlag({...warrior}, 0, 0, 0.5, 1.2);"
            "console.log(JSON.stringify({painted: painted.map(p => [p[4], p[7][0]]), sides: map.stamped.map(s => s[3])}));", '""')
        self.assertEqual(said["painted"], [[0.8, 2.25], [0.8, 1.25]])
        first, second, third, fourth = said["sides"]
        self.assertEqual([first, third], [second, fourth])
        self.assertGreater(first, third)

    def test_the_smallest_flags_share_a_picture(self):
        said = self.flags(
            "DPR = 1; const seen = [];"
            "for (const r of [1, 1.5, 1.7, 3]) {"
            " const from = painted.length, before = unitFlagSheet.places.size;"
            " const gave = [warrior, scout, theirs].map(unit => drawPlanetUnitFlag({...unit}, 0, 0, r, 1.2));"
            " seen.push({r, gave, made: unitFlagSheet.places.size - before, types: painted.slice(from).map(p => p[1]), plates: plates.slice(from)}); }"
            "console.log(JSON.stringify({seen}));")
        pictures = {round(at["r"], 2): at for at in said["seen"]}
        # One a colour, whatever the unit: a warrior's, on its plate for the smallest and on their own for the next.
        self.assertEqual(pictures[1]["types"], ["warrior", "warrior"])
        self.assertEqual(pictures[1]["plates"], ["base", "base"])
        self.assertEqual(pictures[1.5]["types"], ["warrior"] * 3)
        self.assertEqual(pictures[1.5]["plates"], ["style of warrior", "style of scout", "style of warrior"])
        # From there on each type has its own.
        self.assertEqual(pictures[1.7]["types"], ["warrior", "scout", "warrior"])
        self.assertEqual(pictures[3]["types"], ["warrior", "scout", "warrior"])
        # The health bar is laid by the plate the unit has, whatever its picture shows.
        for at in said["seen"]:
            self.assertEqual(at["gave"], ["style of warrior", "style of scout", "style of warrior"], at["r"])

    def test_a_flag_that_outgrows_the_shared_picture_keeps_it_until_its_own_is_made(self):
        said = self.flags(
            "DPR = 1; const unit = {...scout}; drawPlanetUnitFlag(unit, 0, 0, 1.5, 1.2);"
            "unitFlagMaking.spent = 1e6; unitFlagMaking.asOf = clock;"
            "drawPlanetUnitFlag(unit, 0, 0, 1.6, 1.2); const waiting = [painted.length, map.stamped.length];"
            "unitFlagMaking.spent = 0; drawPlanetUnitFlag(unit, 0, 0, 1.6, 1.2);"
            "console.log(JSON.stringify({waiting, types: painted.map(p => p[1]), where: painted.map(p => p[0])}));")
        self.assertEqual(said["waiting"], [1, 2])
        self.assertEqual(said["types"], ["warrior", "scout"])
        self.assertEqual(said["where"], ["making", "making"])

    def test_a_finer_ladder_s_picture_is_never_stamped_larger_than_it_was_made(self):
        said = self.flags(
            "const out = [];"
            "for (const dpr of [1, 1.25, 2]) for (let r = 2; r <= 24; r += 0.37) {"
            " const made = unitFlagPictureRadius(r, dpr, UNIT_FLAG_FULL_STEP); out.push(made >= r - 1e-9 && made < r * UNIT_FLAG_FULL_STEP + 1e-9); }"
            "console.log(JSON.stringify({held: out.every(Boolean), count: out.length}));", '""')
        self.assertEqual(said, {"held": True, "count": 180})

    def test_a_flag_is_painted_once_by_the_page_s_painters_and_stamped_after(self):
        said = self.flags(
            "const styles = [drawPlanetUnitFlag(warrior, 100, 50, 8, 1.2), drawPlanetUnitFlag(warrior, 300, 70, 7.6, 1.2)];"
            "const made = unitFlagPictureRadius(8, DPR), sheet = canvases[0];"
            "console.log(JSON.stringify({styles, painted, made, canvases: canvases.map(c => [c.width, c.height]),"
            " did: canvases[1].context.did, laid: sheet.context.stamped.map(([canvas, ...where]) => [canvases.indexOf(canvas), ...where]), stamped: map.stamped.map(([canvas, ...where]) => [canvases.indexOf(canvas), ...rounded(where)]),"
            " back: cx === map, places: unitFlagSheet.places.size}));")
        made, half = said["made"], self.half(said["made"])
        self.assertEqual(said["styles"], ["style of warrior", "style of warrior"])
        # One sheet, and the flag painted once, on a canvas the processor paints: a graphics processor loses an outline
        # now and then when many are painted on the sheet itself (2026-12-23). At its box's centre, at the picture's
        # radius, in device pixels. Normal-sized flags start on a 512x512 sheet and it grows only if needed.
        self.assertEqual(said["canvases"], [[512, 512], [128, 128]])
        self.assertEqual(said["painted"], [["making", "warrior", 0, 0, round(made, 4), 1.2, False, [1.25, 0, 0, 1.25, half, half]]])
        # Nothing of it can land on a neighbour's place, and it is laid on its own as it was painted, pixel for pixel.
        self.assertEqual(said["did"], ["save", ["rect", 0, 0, half * 2, half * 2], "clip", "restore"])
        self.assertEqual(said["laid"], [[1, 0, 0, half * 2, half * 2, 0, 0, half * 2, half * 2]])
        first, second = (half / 1.25) * 8 / made, (half / 1.25) * 7.6 / made
        self.assertEqual(said["stamped"], [
            [0, 0, 0, half * 2, half * 2, round(100 - first, 3), round(50 - first, 3), round(first * 2, 3), round(first * 2, 3)],
            [0, 0, 0, half * 2, half * 2, round(300 - second, 3), round(70 - second, 3), round(second * 2, 3), round(second * 2, 3)],
        ])
        self.assertEqual([said["back"], said["places"]], [True, 1])

    def test_a_picture_is_made_at_the_next_size_up_a_ladder_and_only_stamped_smaller(self):
        said = self.flags(
            "const out = [];"
            "for (const dpr of [1, 1.25, 2]) for (let r = 2; r <= 24; r += 0.37) {"
            " const made = unitFlagPictureRadius(r, dpr); out.push([made >= r - 1e-9, made < r * UNIT_FLAG_PICTURE_STEP + 1e-9]); }"
            "const rungs = new Set(); for (let r = 4; r <= 16; r += 0.01) rungs.add(unitFlagPictureRadius(r, 1.25));"
            "console.log(JSON.stringify({held: out.every(([up, near]) => up && near), rungs: rungs.size,"
            " exact: unitFlagPictureRadius(UNIT_FLAG_PICTURE_STEP ** 9 / 1.25, 1.25) === UNIT_FLAG_PICTURE_STEP ** 9 / 1.25}));")
        self.assertEqual(said["held"], True)
        # A fourfold range of radii is seven sizes of picture, not twelve hundred.
        self.assertIn(said["rungs"], (7, 8))
        self.assertEqual(said["exact"], True)

    def test_everything_the_painters_read_has_its_own_place(self):
        said = self.flags(
            "const count = () => unitFlagSheet.places.size, seen = [];"
            "drawPlanetUnitFlag(warrior, 0, 0, 8, 1.2); seen.push(count());"
            "drawPlanetUnitFlag(scout, 0, 0, 8, 1.2); seen.push(count());"       # another kind of unit
            "drawPlanetUnitFlag(theirs, 0, 0, 8, 1.2); seen.push(count());"      # another owner
            "drawPlanetUnitFlag(warrior, 0, 0, 8, 2.3); seen.push(count());"     # the selected outline's width
            "sel = {id: 1}; drawPlanetUnitFlag(warrior, 0, 0, 8, 1.2); seen.push(count()); sel = null;"
            "drawPlanetUnitFlag(warrior, 0, 0, 12, 1.2); seen.push(count());"    # another rung of the ladder
            "DPR = 2; drawPlanetUnitFlag(warrior, 0, 0, 8, 1.2); seen.push(count()); DPR = 1.25;"
            # Art that arrives after a flag was painted without it: the sheet's reach, its shapes, the plate, the icon.
            "CIV6_FLAG_PLATE_REACH = 0.7; drawPlanetUnitFlag(warrior, 0, 0, 8, 1.2); seen.push(count()); CIV6_FLAG_PLATE_REACH = 0.8;"
            "for (const piece of ['shape', 'plate', 'icon']) { art[piece] = false; drawPlanetUnitFlag(warrior, 0, 0, 8, 1.2); seen.push(count()); art[piece] = true; }"
            "drawPlanetUnitFlag(warrior, 5, 5, 8, 1.2); seen.push(count());"     # and the first again: nothing new
            "const laid = canvases[0].context.stamped.map(what => what.slice(5)), places = [...unitFlagSheet.places.values()].map(p => [p.x, p.y, p.side, p.side]);"
            "console.log(JSON.stringify({seen, selected: painted.filter(p => p[6]).length, canvases: canvases.length, laid, places,"
            " cleared: canvases[1].context.did.filter(d => d[0] === 'clear').length}));")
        self.assertEqual(said["seen"], [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 11])
        self.assertEqual(said["laid"], said["places"])      # each in its own place
        self.assertEqual(said["cleared"], 10)   # and nothing of the one before it is still on the canvas it is painted on
        self.assertEqual(said["selected"], 1)   # the selected flag was painted while it was the selection
        self.assertEqual(said["canvases"], 2)   # and all of them are on the one sheet, from the one canvas they are painted on

    def test_a_turning_frame_joins_no_key_for_a_flag_it_already_keyed(self):
        said = self.flags(
            "const join = Array.prototype.join; let joins = 0;"
            "Array.prototype.join = function (...args) { joins++; return join.apply(this, args); };"
            "const seen = [];"
            "for (const x of [0, 4, 9]) { drawPlanetUnitFlag(warrior, x, 0, 8, 1.2); seen.push(joins); }"  # the globe turning
            "drawPlanetUnitFlag(warrior, 0, 0, 8.2, 1.2); seen.push(joins);"   # the same rung of the ladder
            "drawPlanetUnitFlag(warrior, 0, 0, 12, 1.2); seen.push(joins);"    # the next rung: a new key
            "drawPlanetUnitFlag(scout, 0, 0, 12, 1.2); seen.push(joins);"      # another unit
            "Array.prototype.join = join;"
            "console.log(JSON.stringify({seen, places: unitFlagSheet.places.size}));")
        self.assertEqual(said["seen"], [1, 1, 1, 1, 2, 3])
        self.assertEqual(said["places"], 3)

    def test_places_stand_along_shelves_by_size_and_never_overlap(self):
        said = self.flags(
            "const sides = [40, 40, 64, 40, 64, 900, 900, 900, 40];"
            "const places = sides.map(side => ({side, ...unitFlagSheetPlace(side)}));"
            "const overlap = (a, b) => a.x < b.x + b.side && b.x < a.x + a.side && a.y < b.y + b.side && b.y < a.y + a.side;"
            "let clash = 0; for (let i = 0; i < places.length; i++) for (let j = 0; j < i; j++) if (overlap(places[i], places[j])) clash++;"
            "console.log(JSON.stringify({places: places.map(p => [p.side, p.x, p.y]), clash,"
            " inside: places.every(p => p.x >= 0 && p.y >= 0 && p.x + p.side <= UNIT_FLAG_SHEET_SIDE && p.y + p.side <= UNIT_FLAG_SHEET_SIDE),"
            " tooBig: unitFlagSheetPlace(UNIT_FLAG_SHEET_SIDE + 1)}));")
        self.assertEqual(said["places"], [
            [40, 0, 0], [40, 40, 0], [64, 0, 40], [40, 80, 0], [64, 64, 40],
            [900, 0, 104], [900, 900, 104],             # two to a shelf of the sheet's width
            [900, 0, 1004],                             # the third begins a shelf of its own
            [40, 120, 0],                               # and the small ones go on where they were
        ])
        self.assertEqual([said["clash"], said["inside"], said["tooBig"]], [0, True, None])

    def test_a_full_sheet_is_wiped_and_begun_again(self):
        # Flags 250 px in radius are places 834 px square: two to a shelf, two shelves to the sheet.
        said = self.flags(
            "const out = [];"
            "for (let owner = 0; owner < 6; owner++) {"
            " drawPlanetUnitFlag({id: 9, type: 'warrior', owner}, 0, 0, 250, 1.2);"
            " out.push([unitFlagSheet.places.size, unitFlagSheet.wiped]); }"
            "const side = map.stamped[0][3];"
            "const cleared = canvases[0].context.did.filter(d => Array.isArray(d) && d[0] === 'clear');"
            "console.log(JSON.stringify({out, side, stamped: map.stamped.length, cleared, canvases: canvases.length}));")
        self.assertEqual(said["side"], 834)
        self.assertEqual(said["out"], [[1, 0], [2, 0], [3, 0], [4, 0], [1, 1], [2, 1]])
        self.assertEqual(said["cleared"], [["clear", 0, 0, 2048, 2048]])
        self.assertEqual([said["stamped"], said["canvases"]], [6, 2])  # every flag was still drawn, from the same sheet

    def test_a_full_sheet_the_overlay_is_to_stamp_from_is_wiped_with_the_next_frame(self):
        # Four of these fill the sheet, and the overlay stamps them when the frame's ink is done: wiped before that,
        # they would show what took their places.
        said = self.flags(
            "let held = false; function planetGpuOverlayHolds(sheet) { return held && sheet === unitFlagSheet; }"
            "const flag = owner => { const n = painted.length, unit = {id: 9, type: 'warrior', owner}; drawPlanetUnitFlag(unit, 0, 0, 250, 1.2);"
            " return [painted[n]?.[0] ?? 'stamped', unitFlagSheet.places.size, unitFlagSheet.wiped]; };"
            "const first = []; for (let owner = 0; owner < 6; owner++) { first.push(flag(owner)); held = true; }"
            "held = false; const second = []; for (const owner of [0, 4, 5]) { second.push(flag(owner)); held = true; }"
            "console.log(JSON.stringify({first, second, full: unitFlagSheet.full}));")
        self.assertEqual(said["first"], [["making", 1, 0], ["making", 2, 0], ["making", 3, 0], ["making", 4, 0], ["map", 4, 0], ["map", 4, 0]])
        self.assertEqual(said["second"], [["making", 1, 1], ["making", 2, 1], ["making", 3, 1]])   # wiped once, before any
        self.assertFalse(said["full"])

    def test_a_small_sheet_the_overlay_is_to_stamp_from_grows_with_the_next_frame(self):
        said = self.flags(
            "let held = false; function planetGpuOverlayHolds(sheet) { return held && sheet === unitFlagSheet; }"
            "drawPlanetUnitFlag(warrior, 0, 0, 8, 1.2); held = true; drawPlanetUnitFlag(theirs, 0, 0, 180, 1.2);"
            "const then = [canvases[0].width, unitFlagSheet.wiped]; held = false; drawPlanetUnitFlag(warrior, 0, 0, 8, 1.2);"
            "console.log(JSON.stringify({then, now: [canvases[0].width, unitFlagSheet.wiped], painted: painted.map(p => p[0])}));")
        self.assertEqual([said["then"], said["now"]], [[512, 0], [1024, 1]])
        self.assertEqual(said["painted"], ["making", "map", "making"])

    def test_sheet_starts_small_and_grows_on_demand_up_to_cap(self):
        said = self.flags(
            "drawPlanetUnitFlag(warrior, 10, 20, 8, 1.2);"
            "const initial = [canvases[0].width, canvases[0].height, unitFlagSheet.wiped];"
            "drawPlanetUnitFlag({id: 2, type: 'warrior', owner: 1}, 10, 20, 180, 1.2);"
            "const grown = [canvases[0].width, canvases[0].height, unitFlagSheet.wiped, canvases.length];"
            "drawPlanetUnitFlag(warrior, 10, 20, 8, 1.2);"
            "console.log(JSON.stringify({initial, grown, stamped: map.stamped.length, places: unitFlagSheet.places.size}));")
        self.assertEqual(said["initial"], [512, 512, 0])
        self.assertEqual(said["grown"], [1024, 1024, 1, 3])   # and a larger canvas to paint so large a flag on
        self.assertEqual([said["stamped"], said["places"]], [3, 2])

    def test_pictures_are_made_as_the_time_allows_and_the_rest_are_painted(self):
        # A millisecond a flag: three milliseconds' worth at a go, a fifth of it back meanwhile, and then a fifth of the
        # time that passes.
        said = self.flags(
            "paintTime = 1;"
            "const units = Array.from({length: 8}, (_, i) => ({id: 10 + i, type: 'kind ' + i, owner: 0})), frames = [];"
            "for (let frame = 0; frame < 7; frame++) {"
            " const before = painted.length, stamps = map.stamped.length;"
            " for (const unit of units) drawPlanetUnitFlag(unit, 0, 0, 8, 1.2);"
            " const now = painted.slice(before);"
            " frames.push([now.filter(p => p[0] === 'making').length, now.filter(p => p[0] === 'map').length, map.stamped.length - stamps]);"
            " clock += 4; }"
            "console.log(JSON.stringify({frames, places: unitFlagSheet.places.size}));")
        # Every flag is on the page in every frame, once: painted, or stamped.
        self.assertEqual(said["frames"], [[4, 4, 4], [1, 3, 5], [1, 2, 6], [1, 1, 7], [1, 0, 8], [0, 0, 8], [0, 0, 8]])
        self.assertEqual(said["places"], 8)

    def test_until_its_picture_is_made_a_flag_is_stamped_from_its_last_one(self):
        said = self.flags(
            "const at = (r, unit = warrior) => { const p = painted.length, n = map.stamped.length; drawPlanetUnitFlag(unit, 100, 50, r, 1.2);"
            " const now = painted.slice(p).map(row => row[0]), stamp = map.stamped[n];"
            " return {now, side: stamp ? Math.round(stamp[7] * 1e3) / 1e3 : null, middle: stamp ? rounded([stamp[5] + stamp[7] / 2, stamp[6] + stamp[8] / 2]) : null, from: stamp ? stamp[3] : null}; };"
            "const small = at(8);"
            "unitFlagMaking.spent = 1e6;"                                  # no time for another
            "const larger = at(9), again = at(9), next = at(10), smaller = at(7), far = at(14);"
            "drawPlanetUnitFlag(warrior, 0, 0, 8, 1.2); at(9); unitFlagMaking.spent = 0; const soon = at(9); unitFlagMaking.spent = 1e6;"
            "const others = at(12, {id: 1, type: 'warrior', owner: 0});"    # another unit: nothing of its own to stamp
            "sel = {id: 1}; const chosen = at(8); sel = null;"             # the same unit in another ink is another flag
            "drawPlanetUnitFlag(warrior, 0, 0, 8, 1.2);"
            "at(10); wipeUnitFlagSheet(); const wiped = at(10);"           # what it had is gone from the sheet
            "unitFlagMaking.spent = 0; const made = at(9), kept = at(9);"
            "console.log(JSON.stringify({small, larger, again, next, smaller, far, soon, others, chosen, wiped, made, kept}));", '""')
        self.assertEqual(said["small"]["now"], ["making"])
        for name, r in (("larger", 9), ("again", 9), ("next", 10), ("smaller", 7)):
            self.assertEqual([said[name]["now"], said[name]["from"], said[name]["middle"]], [[], said["small"]["from"], [100, 50]], name)
            # At its own size, not its picture's.
            self.assertAlmostEqual(said[name]["side"], said["small"]["side"] * r / 8, places=2)
        self.assertEqual(said["soon"]["now"], ["making"])   # it was only standing in
        for name in ("far", "others", "chosen", "wiped"):
            self.assertEqual([said[name]["now"], said[name]["from"]], [["map"], None], name)
        self.assertEqual([said["made"]["now"], said["kept"]["now"]], [["making"], []])
        self.assertGreater(said["made"]["from"], said["small"]["from"])
        self.assertEqual(said["kept"], {**said["made"], "now": []})

    def test_where_the_processor_stamps_each_flag_is_painted_on_its_own_canvas_at_once(self):
        said = self.flags(
            "paintTime = 5; const PLANET_GPU = {soft: true};"
            "for (let i = 0; i < 6; i++) drawPlanetUnitFlag({id: 10 + i, type: 'kind ' + i, owner: 0}, 0, 0, 8, 1.2);"
            "console.log(JSON.stringify({on: painted.map(p => p[0]), stamped: map.stamped.length, canvases: canvases.length}));")
        self.assertEqual([said["on"], said["stamped"], said["canvases"]], [["sheet"] * 6, 6, 7])

    def test_a_flag_drawn_through_or_too_large_for_the_sheet_is_left_to_the_painters(self):
        said = self.flags("cx.globalAlpha = 0.45; drawPlanetUnitFlag(warrior, 10, 20, 8, 1.2); cx.globalAlpha = 1;"
                          "drawPlanetUnitFlag(warrior, 10, 20, 0, 1.2);"
                          "drawPlanetUnitFlag(warrior, 10, 20, 900, 1.2);"
                          "console.log(JSON.stringify({painted: painted.map(p => p.slice(0, 5)), stamped: map.stamped.length,"
                          " places: unitFlagSheet.places.size}));")
        self.assertEqual(said, {"painted": [["map", "warrior", 10, 20, 8], ["map", "warrior", 10, 20, 0], ["map", "warrior", 10, 20, 900]],
                                "stamped": 0, "places": 0})

    def test_the_globe_and_the_solid_ask_for_a_flag_by_this_name(self):
        self.assertIn("const style = drawPlanetUnitFlag(unit, ux, uy, r, outline);", text(ASSETS / "app.js"))
        self.assertIn("drawPlanetUnitFlag(unit, point.x + offset.x, point.y + offset.y, offset.r, outline);",
                      text(ASSETS / "app_solid.js"))

    def test_cache_hits_do_not_call_plate_or_icon_builders_when_atlas_globals_exist(self):
        stand_in = """
const window = {CIVVIS_LEAN_FX: "memory"};
let DPR = 1.25, CIV6_FLAG_PLATE_REACH = 0.8, sel = null;
const CIV6_FLAG_PLATE_SHAPES = new Map([["combat", {}]]);
let CIV6_UNIT_ICON_ATLAS_READY = true;
const CIV6_UNIT_ICON_INDEX = new Map(Array.from({length: 20}, (_, i) => ["u" + i, i]));
let plateCalls = 0, iconCalls = 0, paintCalls = 0;
const performance = {now: () => 1000};
const civ6FlagPlateShape = (style) => CIV6_FLAG_PLATE_SHAPES.get(style) || null;
const civ6UnitFlagPlate = (style, color) => { plateCalls++; return {}; };
const civ6UnitIconSprite = (type, color) => { iconCalls++; return {}; };
const civ6UnitFlagStyle = () => "combat";
const pcol = (owner) => "#c" + owner, unitTokenInk = (owner) => "#i" + owner;
const makeCtx = () => ({globalAlpha: 1, save(){}, restore(){}, beginPath(){}, rect(){}, clip(){},
  clearRect(){}, setTransform(){}, drawImage(){}});
const map = makeCtx();
let cx = map;
const document = {createElement: () => ({width: 0, height: 0, getContext: () => makeCtx()})};
let drawPlanetUnitFlag = function (unit, x, y, r, outline) {
  paintCalls++;
  civ6UnitFlagPlate("combat", pcol(unit.owner));
  civ6UnitIconSprite(unit.type, unitTokenInk(unit.owner));
  return "combat";
};
"""
        steps = """
const units = [];
for (let o = 0; o < 6; o++) for (let t = 0; t < 20; t++) units.push({id: o * 20 + t, type: "u" + t, owner: o});
for (const u of units) drawPlanetUnitFlag(u, 10, 20, 8, 1.2);
const after1 = {plateCalls, iconCalls, paintCalls, places: unitFlagSheet.places.size};
for (const u of units) drawPlanetUnitFlag(u, 30, 40, 8, 1.2);
const after2 = {plateCalls, iconCalls, paintCalls, places: unitFlagSheet.places.size};
CIV6_UNIT_ICON_ATLAS_READY = false;
drawPlanetUnitFlag(units[0], 30, 40, 8, 1.2);
const afterAtlasFlip = {plateCalls, iconCalls, paintCalls, places: unitFlagSheet.places.size};
console.log(JSON.stringify({after1, after2, afterAtlasFlip}));
"""
        said = node(stand_in + function("app.js", "leanEffects") + cut("app_setup.js", FLAGS, AFTER_FLAGS) + "\n" + steps)
        self.assertEqual(said["after1"], {"plateCalls": 120, "iconCalls": 120, "paintCalls": 120, "places": 120})
        # Warm frame hits unitFlagSheet for all 120 flags with zero plate/icon builder calls (no LRU eviction thrash).
        self.assertEqual(said["after2"], said["after1"])
        # Atlas readiness flip still invalidates the key and repaints.
        self.assertEqual(said["afterAtlasFlip"], {"plateCalls": 121, "iconCalls": 121, "paintCalls": 121, "places": 121})

    def test_city_nameplate_shell_is_rasterized_once_on_a_small_canvas_of_its_own(self):
        setup_src = text(ASSETS / "app_setup.js")
        start = setup_src.index("const CITY_PLATE_SCALE_STEP = ")
        end = setup_src.index("// ── deferred cross-file init")
        plate_block = setup_src[start:end]
        stand_in = """
const HEALTH_FIGURE_FONT = "";
const window = {CIVVIS_LEAN_FX: "memory"};
const shade = c => c;
let sheetTextDraws = 0, mapStamps = 0;
const canvases = [];
const makeCtx = (isSheet) => ({
  globalAlpha: 1, fillStyle: "", strokeStyle: "", lineWidth: 1, font: "", textAlign: "", textBaseline: "",
  save(){}, restore(){}, setTransform(){}, beginPath(){}, rect(){}, clip(){}, clearRect(){},
  roundRect(){}, fill(){}, stroke(){},
  fillText() { if (isSheet) sheetTextDraws++; },
  drawImage() { if (!isSheet) mapStamps++; },
});
const mapCtx = makeCtx(false);
const document = { createElement: () => {
  const c = { width: 0, height: 0, ctx: makeCtx(true), getContext() { return this.ctx; } };
  canvases.push(c); return c;
}};
"""
        steps = """
const ok1 = stampCityNameplateShell(mapCtx, 10, 20, 80, 21, 19, false, "#d44", "#fff", "#ff0", 5, "★ ROME", "800 12px Georgia, serif", {a: 1.2, b: 0, c: 0, d: 1.2});
const after1 = {ok1, sheetTextDraws, mapStamps, places: cityPlates.size, size: [canvases[0].width, canvases[0].height]};
// Same city on same 1.25x scale rung -> stamped again with nothing painted.
const ok2 = stampCityNameplateShell(mapCtx, 50, 60, 80, 21, 19, false, "#d44", "#fff", "#ff0", 5, "★ ROME", "800 12px Georgia, serif", {a: 1.15, b: 0, c: 0, d: 1.15});
const after2 = {ok2, sheetTextDraws, mapStamps, places: cityPlates.size};
// Pop changes 5 -> 6 -> a new canvas: painting on one already stamped would make the next stamp wait.
const ok3 = stampCityNameplateShell(mapCtx, 50, 60, 80, 21, 19, false, "#d44", "#fff", "#ff0", 6, "★ ROME", "800 12px Georgia, serif", {a: 1.15, b: 0, c: 0, d: 1.15});
const after3 = {ok3, sheetTextDraws, mapStamps, places: cityPlates.size, canvases: canvases.length};
// A long game drops the oldest shells.
for (let pop = 7; pop < 700; pop++) stampCityNameplateShell(mapCtx, 50, 60, 80, 21, 19, false, "#d44", "#fff", "#ff0", pop, "★ ROME", "800 12px Georgia, serif", {a: 1.15, b: 0, c: 0, d: 1.15});
const kept = cityPlates.size, painted = canvases.length;
stampCityNameplateShell(mapCtx, 50, 60, 80, 21, 19, false, "#d44", "#fff", "#ff0", 699, "★ ROME", "800 12px Georgia, serif", {a: 1.15, b: 0, c: 0, d: 1.15});
const newestHeld = canvases.length === painted;
// Rotated transform or non-lean or alpha < 1 cleanly returns false to fall back to live paint.
const rotRejected = stampCityNameplateShell(mapCtx, 0, 0, 80, 21, 19, false, "#d44", "#fff", "#ff0", 6, "★ ROME", "800 12px Georgia, serif", {a: 1, b: 0.2, c: -0.2, d: 1});
mapCtx.globalAlpha = 0.5;
const alphaRejected = stampCityNameplateShell(mapCtx, 0, 0, 80, 21, 19, false, "#d44", "#fff", "#ff0", 6, "★ ROME", "800 12px Georgia, serif", {a: 1, b: 0, c: 0, d: 1});
mapCtx.globalAlpha = 1;
window.CIVVIS_LEAN_FX = "full";
const fullRejected = stampCityNameplateShell(mapCtx, 0, 0, 80, 21, 19, false, "#d44", "#fff", "#ff0", 6, "★ ROME", "800 12px Georgia, serif", {a: 1, b: 0, c: 0, d: 1});
console.log(JSON.stringify({after1, after2, after3, kept, newestHeld, rotRejected, alphaRejected, fullRejected}));
"""
        said = node(stand_in + function("app.js", "leanEffects") + "\n" + plate_block + "\n" + steps)
        self.assertEqual(said["after1"], {"ok1": True, "sheetTextDraws": 2, "mapStamps": 1, "places": 1, "size": [105, 32]})
        self.assertEqual(said["after2"], {"ok2": True, "sheetTextDraws": 2, "mapStamps": 2, "places": 1})
        self.assertEqual(said["after3"], {"ok3": True, "sheetTextDraws": 4, "mapStamps": 3, "places": 2, "canvases": 2})
        self.assertEqual((said["kept"], said["newestHeld"]), (256, True))
        self.assertEqual((said["rotRejected"], said["alphaRejected"], said["fullRejected"]), (False, False, False))

    def test_a_zoom_makes_a_few_plates_a_picture_and_stretches_the_others(self):
        said = node("""
const HEALTH_FIGURE_FONT = "";
const window = {CIVVIS_LEAN_FX: "memory"}, shade = c => c, stamps = [];
let made = 0, clock = 1000, cameraZoom = null, gpuNeedsSettledPaint = false, viewChanging = false, state = {turn: 1};
const performance = {now: () => clock}, handOnCamera = () => false;   // a picture longer than a hand is remembered
const ink = () => new Proxy({}, {get: (o, k) => k in o ? o[k] : () => {}});
const document = {createElement: () => { made++; clock += 3; return {getContext: ink}; }};
const page = {globalAlpha: 1, drawImage(pic, x, y, w, h) { stamps.push([pic, w]); }};
const setTimeout = () => {};
""" + function("app.js", "leanEffects") + cut("app_setup.js", "const CITY_PLATE_SCALE_STEP = ", "// On an orthographic globe, a circular satellite orbit") + """
const picture = (scale, towns, pop = 5) => {
  cityTextSprites.spent = 0; made = 0; stamps.length = 0; gpuNeedsSettledPaint = false; const drawn = [];
  for (let i = 0; i < towns; i++) {
    const began = clock;
    drawn.push(stampCityNameplateShell(page, 10, 20, 80, 21, 19, false, "#d44", "#fff", "#ff0", pop, "TOWN" + i, "800 12px Georgia, serif", {a: scale, b: 0, c: 0, d: scale}));
    cityPlateDrawn(began);
  }
  return {made, stamped: stamps.length, missing: drawn.filter(d => d === null).length, again: gpuNeedsSettledPaint, wide: [...new Set(stamps.map(s => Math.round(s[1])))]};
};
const first = picture(1, 12), again = picture(1, 12);
cameraZoom = {}; const zoom = picture(1.6, 12), next = picture(1.6, 12), fresh = picture(1.6, 20);
cameraZoom = null; const rest = picture(1.6, 20), still = picture(1.6, 20);
// A plate that is only stamped again takes nothing from what a picture may make.
cityTextSprites.spent = 0; cityPlateDrawn(clock - 1); const stamped = cityTextSprites.spent; cityPlateDrawn(clock - 9);
console.log(JSON.stringify({first, again, zoom, next, fresh, rest, still, stamped, slow: cityTextSprites.spent}));
""")
        self.assertEqual((said["first"]["made"], said["first"]["stamped"], said["again"]["made"]), (12, 12, 0))
        # Three are made, the others are there at the size asked, from the picture they had.
        self.assertEqual((said["zoom"]["made"], said["zoom"]["stamped"], said["zoom"]["again"]), (3, 12, True))
        self.assertLessEqual(max(said["zoom"]["wide"]) - min(said["zoom"]["wide"]), 1)
        self.assertEqual((said["next"]["made"], said["next"]["stamped"]), (3, 12))
        # A town that has had none waits for its turn, and is not drawn some other way meanwhile.
        self.assertEqual((said["fresh"]["made"], said["fresh"]["missing"]), (3, 8))
        self.assertEqual((said["rest"]["missing"], said["rest"]["stamped"], said["rest"]["again"]), (0, 20, False))
        self.assertEqual(said["still"]["made"], 0)
        self.assertEqual((said["stamped"], said["slow"]), (0, 9))
        plate = function("app.js", "drawCityNameplate")
        self.assertIn("if (shell === null) { cx.restore(); return; }", plate)
        self.assertIn('  cx.restore();\n  if (typeof cityPlateDrawn === "function") cityPlateDrawn(began);', plate)


class RenderPaintsANewWorldOnce(unittest.TestCase):
    def test_a_refit_on_render_s_way_to_its_paint_leaves_the_paint_to_render(self):
        refresh = function("app.js", "refreshMapArea")
        self.assertIn("if (changed) repaintMap();", refresh)
        self.assertIn("if (!renderOwesMapPaint) { draw(); if (state) drawMini(); }", function("app.js", "repaintMap"))
        # The viewport is still laid out, so the camera is placed for the right stage.
        self.assertLess(refresh.index("const changed = syncMapViewport();"), refresh.index("repaintMap();"))

    def test_render_owes_the_paint_from_taking_the_state_to_painting_it(self):
        render = function("app.js", "render")
        taken = render.index("  state = st;\n")
        owed = render.index("  renderOwesMapPaint = true;\n")
        cleared = render.index("  renderOwesMapPaint = false;\n  draw(); drawMini();")
        self.assertLess(taken, owed)
        self.assertLess(owed, render.index("  updateBuildMarker(st);"))  # the refit that painted the second globe
        self.assertLess(owed, cleared)
        # Nothing may leave `render` in between, or the refits after it would never paint, but a turn drawn in
        # two pictures or three, whose first is that paint. A `return` in a callback written there later is harmless:
        # teach this test to tell the two apart then.
        between = render[owed:cleared]
        self.assertEqual(between.count("{ paintTurnMapFirst(st); return; }"), 1)
        self.assertIsNone(re.search(r"\breturn\b", between.replace("{ paintTurnMapFirst(st); return; }", "")))
        first = function("app.js", "paintTurnMapFirst")
        self.assertRegex(first, r"\{\n  renderOwesMapPaint = false;\n  sidesOwed = ")
        self.assertNotIn("return", first[:first.index("  draw();")])
        # A render that threw on the way leaves nothing owed to the next one.
        opening = render[:render.index("if (!acceptingSupervisedSuccessor")]
        self.assertIn("renderOwesMapPaint = false;", opening)

    @unittest.skipUnless(NODE, "needs node to run the page's code")
    def test_the_refit_paints_only_when_nothing_is_owed(self):
        said = node(
            "let renderOwesMapPaint = false, state = {}, changes = true;\n"
            "const did = [];\n"
            "function syncMapViewport() { did.push('viewport'); return changes; }\n"
            "function draw() { did.push('map'); }\n"
            "function drawMini() { did.push('chart'); }\n"
            "let mapPaintHold = null;\n"
            + function("app.js", "repaintMap") + function("app.js", "refreshMapArea") +
            "const out = [];\n"
            "out.push([refreshMapArea(), did.splice(0)]);\n"
            "renderOwesMapPaint = true; out.push([refreshMapArea(), did.splice(0)]);\n"
            "renderOwesMapPaint = false; changes = false; out.push([refreshMapArea(), did.splice(0)]);\n"
            "console.log(JSON.stringify(out));")
        self.assertEqual(said, [[True, ["viewport", "map", "chart"]], [True, ["viewport"]], [False, ["viewport"]]])

    def test_the_panels_that_move_the_map_area_are_laid_before_the_globe(self):
        # The standings fit the map area to their rows. Laid after the paint, a
        # refit wiped the canvas and painted the globe and the chart again: four
        # globes in a first visit's first render on a 4 GB laptop, two of them
        # 93 and 138 ms (2026-12-08, docs/VIEWER_SMOOTHNESS.md).
        render = function("app.js", "render")
        paint = render.index("  renderOwesMapPaint = false;\n  draw(); drawMini();")
        self.assertLess(render.index("  drawSide(newWorld); drawPlayerHud();\n"), paint)
        self.assertEqual(render.count("drawPlayerHud();"), 1)
        self.assertEqual(render.count("drawSide(newWorld);"), 1)

    @unittest.skipUnless(NODE, "needs node to run the page's code")
    def test_a_reframe_on_render_s_way_to_its_paint_leaves_the_paint_to_render(self):
        said = node(
            "let renderOwesMapPaint = false, cameraFlight = null, cameraZoom = null;\n"
            "let pangaeaOverviewAutoFrame = false, watchedEmpireAutoFrame = false;\n"
            "const watchedEmpireSubjectsCache = {}, cam = {x: 0, y: 0}, did = [];\n"
            "function planetMap() { return false; }\n"
            "function cameraCenterForWorld(x, y) { return [x + 1, y + 1]; }\n"
            "function clampCameraY(y) { return y; }\n"
            "function draw() { did.push('map'); }\n"
            "function drawMini() { did.push('chart'); }\n"
            "let mapPaintHold = null; const state = {};\n"
            + function("app.js", "repaintMap") + function("app.js", "reframeCurrentMapFocus") +
            "const out = [];\n"
            "reframeCurrentMapFocus([10, 20]); out.push([cam.x, cam.y, did.splice(0)]);\n"
            "renderOwesMapPaint = true; reframeCurrentMapFocus([30, 40]); out.push([cam.x, cam.y, did.splice(0)]);\n"
            "console.log(JSON.stringify(out));")
        # The camera moves either way; only the paint waits for `render`.
        self.assertEqual(said, [[11, 21, ["map", "chart"]], [31, 41, []]])

    def test_draw_planet_map_hooks_webgl_overlay_without_touching_draw_planet_gpu_map(self):
        planet = function("app.js", "drawPlanetMap")
        self.assertIn("planetGpuOverlayBegin(PLANET_GPU)", planet)
        self.assertIn("planetGpuOverlayPause(true)", planet)
        self.assertIn("planetGpuOverlayQueueRim(centerX, centerY, radius)", planet)
        self.assertIn("planetGpuOverlayFlush();", planet)
        gpu_map = function("app.js", "drawPlanetGpuMap")
        self.assertNotIn("planetGpuOverlay", gpu_map)

    @unittest.skipUnless(NODE, "needs node to run the page's code")
    def test_lazy_unit_boxes_coalesced_repaints_and_incremental_planet_updates(self):
        said = node(
            "let rafQueue = [], draws = 0, minis = 0, state = {seed: 1, view_player: null, cities: []}, falloutHeld = new Set();\n"
            "const requestAnimationFrame = fn => { rafQueue.push(fn); return rafQueue.length; };\n"
            "const draw = () => { draws++; }, drawMini = () => { minis++; };\n"
            "const readSizes = [], createdCanvases = [];\n"
            "const makeCellPixels = (cell) => {\n"
            "  const d = new Uint8Array(cell * cell * 4);\n"
            "  for (let y = 10; y <= 30; y++) for (let x = 8; x <= 24; x++) d[(y * cell + x) * 4 + 3] = 200;\n"
            "  return d;\n"
            "};\n"
            "const document = { createElement() {\n"
            "  const c = { width: 0, height: 0, getContext() {\n"
            "    return { drawImage(){}, getImageData(x, y, w, h) { readSizes.push([w, h]); return {data: makeCellPixels(w)}; },\n"
            "      setTransform(){}, fillRect(){}, save(){}, restore(){}, beginPath(){}, clip(){}, fill(){}, stroke(){}, drawImage(){} };\n"
            "  } }; createdCanvases.push(c); return c;\n"
            "} };\n"
            "const CIV6_UNIT_ICON_CELL = 64, CIV6_UNIT_ICON_COLUMNS = 12, CIV6_UNIT_ICON_ALPHA_FLOOR = 12;\n"
            "const CIV6_UNIT_ICON_FULL_CELL = {x:0, y:0, w:64, h:64};\n"
            "const CIV6_UNIT_ICON_INDEX = new Map([['warrior', 0], ['archer', 4], ['tank', 20]]);\n"
            "const CIV6_UNIT_ICON_BOXES = new Map();\n"
            "const CIV6_UNIT_ICON_ATLAS = {naturalWidth: 768, naturalHeight: 768};\n"
            "let CIV6_UNIT_ICON_ATLAS_READY = true;\n"
            "let assetRepaintFrame = 0, assetRepaintMini = false;\n"
            "const PLANET_MINI_RGB_STYLES = new Map();\n"
            + function("app_setup.js", "scheduleAssetRepaint")
            + function("app_setup.js", "measureCiv6UnitIconCell")
            + function("app_setup.js", "planetMiniRgbStyle")
            + function("app.js", "civ6UnitIconBox")
            + "scheduleAssetRepaint(false); scheduleAssetRepaint(true); scheduleAssetRepaint(false); scheduleAssetRepaint(true);\n"
            "const queuedCount = rafQueue.length;\n"
            "rafQueue.splice(0).forEach(fn => fn());\n"
            "const box1 = civ6UnitIconBox('warrior');\n"
            "const box1Again = civ6UnitIconBox('warrior');\n"
            "const scratchZeroed = createdCanvases.every(c => c.width === 0 && c.height === 0);\n"
            "let faceCalls = 0;\n"
            "const PLANET = { corners: new Float64Array([1,0,0, 1,.1,0, 1,0,.1, 1,.1,.1]), cells: new Map() };\n"
            "const planetGpuMapFaceCoords = (face, x, y, z) => { faceCalls++; return [x, y, z]; };\n"
            + function("app.js", "planetGpuMapFaceGeometry")
            + "const mapGeom = { faceCells: [[0, 1]], cells: [\n"
            "  {ids: [0, 1, 2], center: [1, .03, .03]},\n"
            "  {ids: [1, 2, 3], center: [1, .06, .06]},\n"
            "], trueArea: [0.01, 0.01], trueInradius: [0.05, 0.05] };\n"
            "const geom = planetGpuMapFaceGeometry(mapGeom, {radius: 100}, 0);\n"
            "const sharedCornerSameObj = geom.entries[0].points[1] === geom.entries[1].points[0];\n"
            "const PLANET_STRATEGIC_DETAIL_SCALE = 0.3, PLANET_GPU_RGB_HEX = new Map();\n"
            "let groundCalls = 0;\n"
            "const tileGroundColor = t => { groundCalls++; return t.c; };\n"
            "const rgbOf = h => h === '#112233' ? [17,34,51] : [68,85,102];\n"
            "const subUploads = [];\n"
            "const gl = { ARRAY_BUFFER: 1, DYNAMIC_DRAW: 2, bindBuffer(){}, bufferData(){},\n"
            "  bufferSubData(t, off, arr) { subUploads.push([off, arr.length]); } };\n"
            "const t0 = {pos:[0,0], c:'#112233'}, t1 = {pos:[1,0], c:'#112233'}, t2 = {pos:[2,0], c:'#112233'};\n"
            "let TMAP = new Map([['0,0', t0], ['1,0', t1], ['2,0', t2]]);\n"
            "const gMap = { cells: [{},{},{}], cellKeys: ['0,0','1,0','2,0'], dynamicBuffer: {}, marks_: null, instances: null };\n"
            "const frame = { scale: 1, visible: new Set(['0,0','1,0','2,0']), spectator: true };\n"
            + function("app_palette.js", "withGaps") + function("app_palette.js", "tilesBefore")
            + "let SIGHT_MOVED = null;\n" + function("app_palette.js", "sightMoved")
            + function("app.js", "planetGpuMapInstances")
            + "planetGpuMapInstances(gl, gMap, frame);\n"
            "const groundAfter1 = groundCalls;\n"
            "state = {seed: 1, turn: 2, view_player: null, cities: []};\n"
            "TMAP = new Map([['0,0', t0], ['1,0', {pos:[1,0], c:'#445566'}], ['2,0', t2]]);\n"
            "planetGpuMapInstances(gl, gMap, frame);\n"
            "const groundAfterPatch = groundCalls;\n"
            "let miniColorCalls = 0, DPR = 1;\n"
            "const planetReady = () => true, planetMap = () => true, syncMiniCanvas = () => ({width: 100, height: 100});\n"
            "const planetMiniProjection = () => ({kind:'azimuthal', width:100, height:100, half:50, centerX:50, centerY:50, basis:{out:[1,0,0], right:[0,1,0], up:[0,0,1]}});\n"
            "const tileSight = () => ({turnVisible: frame.visible});\n"
            "const miniEntries = ['0,0','1,0','2,0'].map(k => ({key:k, cell:{center:[1,0,0]}, tile:null, color:null}));\n"
            "const miniIdx = {entries: miniEntries, coloured: null};\n"
            "const planetMiniCellIndex = () => miniIdx, planetMiniClipPath = () => {}, planetMiniOutlinePath = () => {};\n"
            "const planetMiniCornerScreen = () => ({}), planetMiniCellShows = () => true, planetMiniCellPath = () => {};\n"
            "const planetMiniSeams = index => ({shown: new Int32Array(index.entries.length)}), planetMiniPatchPath = () => true;\n"
            "const dot3 = () => 1, drawPlanetMiniNaturalWonderPerimeters = () => {}, drawPlanetMiniViewportFootprint = () => {}, drawMiniFallout = () => {};\n"
            "const planetMiniCellColor = (t, v, s, out) => { miniColorCalls++; const c = t.c === '#112233' ? [17,34,51] : [68,85,102]; if (out) { out[0]=c[0]; out[1]=c[1]; out[2]=c[2]; return out; } return c; };\n"
            "const AZIMUTHAL_MINI_SQUARE_HALF = 1.9, AZIMUTHAL_MINI_FILL_CHUNK = 48, PARCH = '#d8c184';\n"
            "const anim = {blasts: []};\n"
            "let PLANET_MINI_BG = null, mx2 = document.createElement().getContext();\n"
            + function("app.js", "drawPlanetMini")
            + "drawPlanetMini();\n"
            "const miniCalls1 = miniColorCalls;\n"
            "state = {seed: 1, turn: 3, view_player: null, cities: []};\n"
            "TMAP = new Map([['0,0', t0], ['1,0', TMAP.get('1,0')], ['2,0', {pos:[2,0], c:'#445566'}]]);\n"
            "drawPlanetMini();\n"
            "const miniCalls2 = miniColorCalls;\n"
            "console.log(JSON.stringify({queuedCount, draws, minis, readSizes, box1, sameBox: box1 === box1Again,\n"
            "  measuredCount: CIV6_UNIT_ICON_BOXES.size, scratchZeroed, faceCalls, sharedCornerSameObj,\n"
            "  groundAfter1, groundAfterPatch, subUploads, miniCalls1, miniCalls2,\n"
            "  rgbCached: planetMiniRgbStyle(0x112233) === 'rgb(17,34,51)' && PLANET_MINI_RGB_STYLES.size >= 1}));\n"
        )
        self.assertEqual(said["queuedCount"], 1)
        self.assertEqual((said["draws"], said["minis"]), (1, 1))
        self.assertEqual(said["readSizes"], [[64, 64]])
        self.assertEqual(said["box1"], {"x": 8, "y": 10, "w": 17, "h": 21})
        self.assertTrue(said["sameBox"])
        self.assertEqual(said["measuredCount"], 1)
        self.assertTrue(said["scratchZeroed"])
        # 4 unique corners + 2 centers = 6 face projections (instead of 6 corners + 2 centers = 8).
        self.assertEqual(said["faceCalls"], 6)
        self.assertTrue(said["sharedCornerSameObj"])
        # Only the 1 patched tile was re-colored and uploaded (offset 32 bytes, 8 floats).
        self.assertEqual(said["groundAfter1"], 3)
        self.assertEqual(said["groundAfterPatch"], 4)
        self.assertEqual(said["subUploads"], [[32, 8]])
        # Only the 1 patched tile was re-colored in drawPlanetMini.
        self.assertEqual(said["miniCalls1"], 3)
        self.assertEqual(said["miniCalls2"], 4)
        self.assertTrue(said["rgbCached"])


if __name__ == "__main__":
    unittest.main()

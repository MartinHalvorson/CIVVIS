"""Doctor Strange's boxes: one size for each kind, and a world given another box is painted once.

The page's own functions run in Node around counted stand-ins for what they lay out and draw."""
import json
import shutil
import subprocess
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
STRANGE = (ROOT / "web/assets/app_debugger.js").read_text(encoding="utf-8")
APP = (ROOT / "web/assets/app.js").read_text(encoding="utf-8")


def between(text, start, end):
    at = text.index(start)
    return text[at:text.index(end, at)]


def function(text, name):
    return between(text, f"function {name}(", "\n}\n") + "\n}\n"


def run(script):
    done = subprocess.run([shutil.which("node"), "--input-type=module", "-e", script],
                          capture_output=True, text=True, timeout=60)
    if done.returncode:
        raise AssertionError(done.stderr)
    return json.loads(done.stdout)


BOXES = "\n".join([
    """
const window = {innerWidth: 0, innerHeight: 0}, strange = {divide: null, floor: 200, follow: "a", treeTop: 16};
const STRANGE_HEAD = 34, STRANGE_BOX_LEAST = 120, STRANGE_BOXES_MOST = 4, STRANGE_HEADLESS_NOTE = 26;
let open = [];
const strangeOpen = () => open, strangeBoxes = () => open;
""",
    function(STRANGE, "strangeGeometry"),
    function(STRANGE, "strangePlaceLabel"),
])

PANE = "\n".join([
    """
const did = [], window = {innerWidth: 451, innerHeight: 104}, state = {};
console.error = (...said) => { throw said.at(-1); };
const document = {documentElement: {classList: {toggle() {}}}}, STRANGE_PANE = true, REDUCED_MOTION_QUERY = {matches: true};
let mapPaintHold = null, renderOwesMapPaint = false, watchedEmpireAutoFrame = true, cameraFlight = null, laid = "";
let backs = 0, area = "451x104";
const cam = {rot: 0, tilt: 0};
const debugPaneNumbers = () => {}, clampCameraTilt = tilt => tilt, setTilt = () => {}, setRot = rot => { cam.rot = rot; };
const tetraNetIsOpen = () => false, mobiusMainIsStrip = () => false;
const takeCameraControl = () => { watchedEmpireAutoFrame = false; cameraFlight = null; };
const draw = () => did.push("map"), drawMini = () => {}, setObservedPlayersView = () => did.push("framed");
const refreshMapArea = () => { did.push("measured"); repaintMap(); };
let drawPlayerHud = () => { did.push(mapPaintHold?.fits ? "standings" : "standings, and the map refitted"); };
let syncFoundNorth = () => orbitCamera(-1);
""",
    function(APP, "repaintMap"), function(APP, "paintMapOnceAfter"), function(APP, "orbitCamera"),
    between(STRANGE, "let strangePaneHudsOn = false", "// Where a world's camera stands"),
    "strangePaneStandings = drawPlayerHud;",
    between(STRANGE, '  if (typeof syncFoundNorth === "function") {', "  // Given a box again, a headless world"),
])


@unittest.skipUnless(shutil.which("node"), "needs node")
class StrangeBoxes(unittest.TestCase):
    def test_boxes_of_a_kind_are_one_size_at_every_window(self):
        got = run(BOXES + """
            const wrong = [];
            for (const worlds of [1, 2, 3, 4, 11]) for (let W = 1360; W < 1366; W++) for (let H = 760; H < 764; H++) {
              open = [..."abcdefghijk"].slice(0, worlds); window.innerWidth = W; window.innerHeight = H;
              const g = strangeGeometry(), boxes = open.slice(0, 4).map(letter => g.boxes[letter]), at = `${worlds} worlds in ${W}x${H}`;
              const say = (good, what) => { if (!good) wrong.push(`${at}: ${what}`); };
              for (const box of boxes) say([box.x, box.y, box.w, box.h].every(Number.isInteger), "whole pixels");
              say(new Set(boxes.map(box => box.w)).size === 1, "one width");
              say(boxes[0].x === 0 && Math.max(...boxes.map(box => box.x + box.w)) === W, "the width of the window");
              for (const box of boxes) say(Math.abs(box.w - W / Math.min(3, worlds)) < 1, "a third, a half or all of it");
              if (worlds < 4) { say(boxes.every(box => box.h === H - g.cy), "to the foot of the window"); continue; }
              const [, , third, fourth] = boxes, foot = worlds > 4 ? g.note.y : H;
              say(third.h === fourth.h, "the small ones one height");
              say(third.y === g.cy && fourth.y + fourth.h === foot, "from the line to the note");
              say(fourth.y - third.y - third.h <= 1 && fourth.y >= third.y + third.h, "one over the other");
              if (worlds > 4) say(g.note.x === third.x && g.note.w === third.w, "the note under them");
            }
            console.log(JSON.stringify(wrong));""")
        self.assertEqual(got, [])

    def test_a_world_given_a_large_box_is_not_painted_for_its_old_one(self):
        got = run(PANE + """
            strangePaneSize = strangePaneSizeNow();
            window.innerHeight = 271; strangePaneHuds(true); const coming = [...did];
            did.length = 0; strangePaneSize = strangePaneSizeNow(); strangePaneHuds(true); const there = [...did];
            did.length = 0; strangePaneHuds(false);
            console.log(JSON.stringify([coming, there, did]));""")
        # A box of another size is told so by the browser, and painted then.
        self.assertEqual(got[0], ["standings"])
        # In a box of the size it had, nobody else will: once, framed.
        self.assertEqual(got[1], ["standings", "measured", "framed", "map"])
        self.assertEqual(got[2], [])

    def test_a_world_that_finds_north_goes_on_framing_its_ground(self):
        got = run(PANE + """
            renderOwesMapPaint = true; syncFoundNorth({}); const atOnce = [watchedEmpireAutoFrame, cam.rot, cameraFlight, [...did]];
            REDUCED_MOTION_QUERY.matches = false; cam.rot = 0; syncFoundNorth({}); const flown = [watchedEmpireAutoFrame, cam.rot, cameraFlight, [...did]];
            watchedEmpireAutoFrame = false; cam.rot = 0; syncFoundNorth({});
            console.log(JSON.stringify([atOnce, flown, [watchedEmpireAutoFrame, cam.rot, !!cameraFlight]]));""")
        # Turned at once and painted by the turn being shown, not before it.
        self.assertEqual(got[0], [True, -1, None, []])
        self.assertEqual(got[1], [True, -1, None, []])
        # A map somebody has moved is left as it is.
        self.assertEqual(got[2], [False, 0, True])

    def test_climb_labels_stay_inside_plot_and_never_collide(self):
        # 10 worlds tied near plot.top (as on turn 1) used to climb upward
        # out of the plot over the standings table and pile on top of each other.
        got = run(BOXES + """
            const plot = {left: 70, right: 1380, top: 280, bottom: 390};
            const written = [], placed = [];
            for (let i = 0; i < 10; i++) {
              const spot = strangePlaceLabel(written, plot, [], 1440, 145, 90, plot.top + 8, 1);
              if (spot) placed.push(spot);
            }
            let overlaps = 0;
            for (let i = 0; i < written.length; i++)
              for (let j = i + 1; j < written.length; j++) {
                const [l1, r1, y1] = written[i], [l2, r2, y2] = written[j];
                if (l1 < r2 + 6 && r1 > l2 - 6 && Math.abs(y1 - y2) < 13) overlaps++;
              }
            const outOfBounds = placed.filter(({y}) => y < plot.top + 20 || y > plot.bottom - 6).length;
            console.log(JSON.stringify({count: placed.length, overlaps, outOfBounds}));""")
        self.assertEqual(got, {"count": 10, "overlaps": 0, "outOfBounds": 0})


if __name__ == "__main__":
    unittest.main()

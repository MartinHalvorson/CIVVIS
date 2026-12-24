"""A new window size is laid out and painted once, before the resize event is over.

The page's own functions run in Node around counted stand-ins for what they lay out and draw."""
import json
import shutil
import subprocess
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
APP = (ROOT / "web/assets/app.js").read_text(encoding="utf-8")


def between(text, start, end):
    at = text.index(start)
    return text[at:text.index(end, at)]


def function(name):
    return between(APP, f"function {name}(", "\n}\n") + "\n}\n"


PAGE = "\n".join([
    """
const did = [], frames = new Map(), listeners = [], observers = [];
let frameId = 0, mapPaintHold = null, renderOwesMapPaint = false, state = {}, sidebarWidth = null, sidebarGeometryFrame = 0;
let mapAreaRefitDepth = 0, pangaeaOverviewAutoFrame = false, watchedEmpireAutoFrame = false, handle = 0;
const PLAYER_HUD_COMPACT_WIDTH = 900, SIDEBAR_COMPACT_WIDTH = 700, SIDEBAR_WIDTH_STORAGE_KEY = "w";
const said = name => (...given) => { did.push(name); };
const nothing = () => {};
const requestAnimationFrame = work => { frames.set(++frameId, work); return frameId; };
const cancelAnimationFrame = id => { frames.delete(id); };
const picture = () => { const due = [...frames.values()]; frames.clear(); for (const work of due) work(); };
const window = {addEventListener: (name, work) => { if (name === "resize") listeners.push(work); }};
const toldSize = () => { for (const work of listeners) work(); };
class ResizeObserver { constructor(work) { observers.push(work); } observe() {} }
const area = {clientWidth: 1000, style: {setProperty: nothing}, classList: {toggle: nothing}};
const mini = {clientWidth: 200, clientHeight: 140, width: 0, height: 0}, DPR = 1;
const sidebarDeck = {offsetWidth: 240, offsetHeight: 700, classList: {add: nothing}, style: {setProperty: nothing}};
const draw = said("map"), drawMini = () => { const {width, height} = syncMiniCanvas(); did.push(`chart ${width}x${height}`); };
const syncDefaultMinimapGeometry = nothing, applySavedHudLayouts = nothing, settleHudWidgets = nothing;
const syncResponsivePanelGeometry = nothing, syncBuildMarkerPosition = nothing, setObservedPlayersView = nothing;
const syncMapViewport = said("measured"), playerHudSidebarInset = () => 0, updateSidebarResizeHandle = nothing;
const clampSidebarWidth = width => width, currentMapFocusWorld = () => ({x: 1});
const reframeCurrentMapFocus = () => { did.push("framed"); repaintMap(); };
const placeLivePause = () => { did.push("controls"); repaintMap(); };
""",
    function("repaintMap"), function("paintMapOnceAfter"),
    between(APP, "let miniCssSize = null;", "// The command deck has one movable boundary"),
    function("setSidebarWidth"),
    between(APP, "// The deck's size when the page was last laid out around it.", "function beginSidebarResize("),
    between(APP, "const sidebarGeometryObserver = ", "sidebarGeometryObserver?.observe(sidebarDeck);"),
    """
const deckObserver = observers.at(-1), chartObserver = observers[0];
const drawn = () => did.filter(d => d === "map" || d.startsWith("chart"));
""",
])


def run(script):
    done = subprocess.run([shutil.which("node"), "--input-type=module", "-e", PAGE + script],
                          capture_output=True, text=True, timeout=60)
    if done.returncode:
        raise AssertionError(done.stderr)
    return json.loads(done.stdout)


@unittest.skipUnless(shutil.which("node"), "needs node")
class ResizeOnce(unittest.TestCase):
    def test_the_page_listens_for_its_size_in_one_place(self):
        self.assertEqual(run("console.log(JSON.stringify(listeners.length));"), 1)
        self.assertNotIn('addEventListener("resize", placeLivePause)', APP)

    def test_a_new_size_is_painted_once_and_before_the_event_is_over(self):
        for width in ("null", "260"):
            with self.subTest(own_width=width):
                got = run(f"sidebarWidth = {width};" + """
                    mini.clientWidth = 200; toldSize(); did.length = 0;
                    mini.clientWidth = 150; sidebarDeck.offsetWidth = 200; toldSize();
                    const atOnce = [...did];
                    picture(); deckObserver(); chartObserver(); picture();
                    console.log(JSON.stringify({atOnce, all: drawn()}));""")
                self.assertEqual(got["all"], ["map", "chart 150x140"])
                self.assertEqual(got["atOnce"][-2:], ["map", "chart 150x140"])
                # The controls are placed once the panels stand where they will stay.
                self.assertGreater(got["atOnce"].index("controls"), got["atOnce"].index("framed"))

    def test_a_deck_that_changes_by_itself_is_still_followed(self):
        got = run("""toldSize(); picture(); did.length = 0;
            sidebarDeck.offsetWidth = 300; deckObserver(); const waiting = drawn().length; picture();
            console.log(JSON.stringify([waiting, drawn()]));""")
        self.assertEqual(got, [0, ["map", "chart 200x140"]])


if __name__ == "__main__":
    unittest.main()

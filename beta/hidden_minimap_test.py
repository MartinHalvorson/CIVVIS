#!/usr/bin/env python3
"""Check the common minimap paint gate and opening a chart on a paused turn."""
from pathlib import Path
import shutil
import subprocess
import unittest

APP = (Path(__file__).resolve().parents[1] / "web/assets/app.js").read_text(encoding="utf-8")


def between(start, end):
    i = APP.index(start)
    return APP[i:APP.index(end, i)]


@unittest.skipUnless(shutil.which("node"), "needs node to run the viewer")
class HiddenMinimap(unittest.TestCase):
    def test_hidden_turns_do_no_chart_work_and_show_paints_the_current_one(self):
        scripts = (between("function setOverlayVisibility(", "const OVERLAY_LABELS") +
                   between("function mapOverlayVisible(", "// Box of a HUD widget") +
                   between("function drawMini() {", 'mini.addEventListener("click"'))
        subprocess.run(["node", "-"], input=scripts + """
const assert=require("node:assert/strict");
const OVERLAY_NAMES=["minimap","controls"], OVERLAY_VISIBILITY={minimap:false};
const OVERLAY_STORAGE_KEY="overlays", localStorage={setItem(){}};
const document={querySelector:()=>null};
function currentMapFocusWorld() {}
function applyOverlayVisibility() {}
function syncBuildMarkerPosition() {}
function refitMapAreaToChrome() {}
let reframe=false;
function reframeCurrentMapFocus() { if (reframe) drawMini(); }
let miniCssSize={width:200,height:140};
let state={turn:1};
const painted=[];
function drawPlanetMini() {
  assert.equal(miniCssSize,null); // cannot reuse dimensions taken while hidden
  miniCssSize={width:140,height:140};
  painted.push(state.turn);
  return true;
}
drawMini();
state.turn=2;
drawMini();
setOverlayVisibility("controls",true);
assert.deepEqual(painted,[]);
setOverlayVisibility("minimap",true);
assert.deepEqual(painted,[2]);
setOverlayVisibility("minimap",false);
state.turn=3;
drawMini();
assert.deepEqual(painted,[2]);
reframe=true; // a camera adjustment can already have painted the chart
setOverlayVisibility("minimap",true);
assert.deepEqual(painted,[2,3]);
state=null;
drawMini();
assert.deepEqual(painted,[2,3]);
""", text=True, check=True)


if __name__ == "__main__":
    unittest.main()

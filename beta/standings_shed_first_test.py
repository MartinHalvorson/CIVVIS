#!/usr/bin/env python3
"""The first standings table is built without the columns its width cannot seat.

`drawPlayerHud` asks `syncPlayerHudShedColumns` which columns to shed before it
builds the table, and the answer came from the table's own width. Before the
first table there was none, so every column was seated, and the table was
built again at once without the ones it could not seat (238-291 ms of the
first world's render on a 4 GB laptop, 2026-12-08). The table stands in the
panel's second grid track, so before it exists that track's width is asked.
These run the real function in node against a fake panel.
"""
from __future__ import annotations

import json
import pathlib
import shutil
import subprocess
import unittest

APP = pathlib.Path(__file__).resolve().parent.parent / "web" / "assets" / "app.js"
NODE = shutil.which("node")


def function(name: str) -> str:
    text = APP.read_text(encoding="utf-8").replace("\r\n", "\n")
    start = text.index(f"function {name}(")
    return text[start:text.index("\n}\n", start) + 3]


HARNESS = r"""
const PLAYER_HUD_TABLE_CHROME = 20, PLAYER_HUD_READABLE_GAP = 4, PLAYER_HUD_READABLE_STAT_WIDTH = 30;
const PLAYER_HUD_READABLE_WIDTH = {leader: 90};
const PLAYER_HUD_ALWAYS_SHOWN_COLUMNS = new Set(["civ"]);
const columns = ["civ", "leader", "age", "score", "nukes"].map(key => ({key, min: `--${key}-min`}));
const wantedPlayerHudColumns = () => columns;
const playerHudShedOrder = () => ["civ", "leader", "age", "nukes", "score"];
let playerHudShedColumns = new Set();
let panel = null;
const document = {getElementById: id => id === "playerhud" ? panel : null};
const getComputedStyle = element => ({
  gridTemplateColumns: element.tracks,
  getPropertyValue: name => name === "--civ-min" ? "60px" : "",
});
__FUNCTIONS__
// A panel whose grid tracks are `tracks`, holding a table of `width` or none.
const shedFor = (tracks, width) => {
  playerHudShedColumns = new Set();
  const table = width === null ? null : {clientWidth: width};
  panel = {tracks, querySelector: selector =>
    selector === ":scope > .player-standings" ? table : null};
  const changed = syncPlayerHudShedColumns();
  return [changed, [...playerHudShedColumns].join()];
};
console.log(JSON.stringify({
  ahead: [150, 200, 300].map(width => shedFor(`144px ${width}px`, null)),
  measured: [150, 200, 300].map(width => shedFor("144px 9px", width)),
  fraction: shedFor("144px 181.6px", null),
  notGrid: shedFor("144px minmax(0px, 1fr)", null),
  none: shedFor("none", null),
  folded: shedFor("144px 300px", 0),
}));
"""


def run() -> dict:
    script = HARNESS.replace("__FUNCTIONS__", function("playerHudSeatWidth") +
                             function("syncPlayerHudShedColumns"))
    out = subprocess.run([NODE, "-e", script], check=True, capture_output=True, text=True,
                         encoding="utf-8").stdout
    return json.loads(out.strip().splitlines()[-1])


@unittest.skipUnless(NODE, "node is not installed")
class TheFirstTableIsSeatedFromThePanelsTrack(unittest.TestCase):
    def test_before_the_table_its_track_sheds_what_the_table_would(self):
        out = run()
        # The seats want 20 + 4*4 + 60 + 90 + 30*3 = 276px; shedding the leader
        # frees 94 of them and the age 34.
        self.assertEqual(out["measured"], [[True, "leader,age"], [True, "leader"], [False, ""]])
        self.assertEqual(out["ahead"], out["measured"])
        # A track of a fraction of a pixel is read as the table's whole pixels,
        # rounded as `clientWidth` rounds: 182 seats all but the leader, 181 would not.
        self.assertEqual(out["fraction"], [True, "leader"])

    def test_a_panel_that_is_not_laid_out_as_two_tracks_sheds_nothing(self):
        out = run()
        self.assertEqual(out["notGrid"], [False, ""])
        self.assertEqual(out["none"], [False, ""])

    def test_a_folded_table_is_still_measured_and_sheds_nothing(self):
        self.assertEqual(run()["folded"], [False, ""])


class TheStandingsAskBeforeTheyBuild(unittest.TestCase):
    def test_the_shed_columns_are_settled_before_the_table_is_written(self):
        draw = function("drawPlayerHud")
        self.assertLess(draw.index("syncPlayerHudShedColumns();"),
                        draw.index("const visibleColumns = visiblePlayerHudColumns();"))
        self.assertLess(draw.index("const visibleColumns = visiblePlayerHudColumns();"),
                        draw.index("patchHudMarkup(hud, html);"))


if __name__ == "__main__":
    unittest.main()

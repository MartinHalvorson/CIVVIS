#!/usr/bin/env python3
"""The first standings are built once, and the second turn is drawn in pictures.

Two things the opening of a visit did that no later turn does. The first table
was seated without knowing how wide its names and its ratings are, so it was
built with two columns too many, measured, and built again (every visit, every
window size). And the page learnt what a turn costs from the first turn it drew
in one piece, so that one, right after the world appeared, held a slow page
twice as long as any after it. The page's own functions are run here in node.
"""
from __future__ import annotations

import json
import pathlib
import re
import shutil
import subprocess
import unittest

APP = (pathlib.Path(__file__).resolve().parent.parent / "web" / "assets" / "app.js").read_text(encoding="utf-8").replace("\r\n", "\n")
NODE = shutil.which("node")


def cut(begin: str, end: str) -> str:
    start = APP.index(begin)
    return APP[start:APP.index(end, start) + len(end)]


def node(script: str):
    out = subprocess.run([NODE, "-e", script], capture_output=True, text=True, encoding="utf-8", timeout=60)
    assert out.returncode == 0, out.stderr
    return json.loads(out.stdout.strip().splitlines()[-1])


PANEL = r"""
let named = true, widths = {name: 137, rating: 48}, wrote = [];
const namedTableInPlay = () => named, document = {fonts: {status: "loaded"}};
const HUD_ELO_MAX_TYPE_SIZE = 13;
const widestPlayerHudText = cells => cells[0].kind === "name" ? widths.name : widths.rating;
const held = {};
const hud = {
  style: {
    getPropertyValue: name => held[name] ?? "",
    setProperty: (name, value) => { held[name] = value; wrote.push(name + " " + value); },
    removeProperty: name => { delete held[name]; wrote.push("no " + name); },
  },
  cells: {".diplomacy-player": [], ".diplomacy-elo-value": []},
  querySelectorAll: selector => hud.cells[selector],
};
const seat = () => { hud.cells = {
  ".diplomacy-player": [{kind: "name", textContent: "Lv 8 CIVVIS"}], ".diplomacy-elo-value": [{kind: "rating", textContent: "1286"}]}; };
const did = () => wrote.splice(0);
""" + cut("const HUD_PLAYER_MIN_TYPE_SIZE", ";\n") + cut('let ratedPlayerFloorKey = "";', "\n}\n") + cut("function syncRatedPlayerFloors(hud) {", "\n}\n")


@unittest.skipUnless(NODE, "node is not installed")
class TheFirstTableIsSeatedByTheWidthsItWillHave(unittest.TestCase):
    def test_a_table_as_wide_as_usual_moves_no_floor_when_it_is_measured(self):
        out = node(PANEL + """
          openRatedPlayerFloors(hud); const opened = did(); seat();
          const moved = syncRatedPlayerFloors(hud);
          console.log(JSON.stringify({opened, moved, after: did(), again: syncRatedPlayerFloors(hud)}));""")
        self.assertEqual(out, {"opened": ["--hud-player-min 137px", "--hud-elo-min 48px"], "moved": False, "after": [], "again": False})

    def test_a_table_of_other_widths_is_still_measured_and_moves_them(self):
        out = node(PANEL + """
          openRatedPlayerFloors(hud); did(); seat(); widths = {name: 151, rating: 44};
          console.log(JSON.stringify([syncRatedPlayerFloors(hud), did(), syncRatedPlayerFloors(hud)]));""")
        self.assertEqual(out, [True, ["--hud-player-min 151px", "--hud-elo-min 44px"], False])

    def test_a_table_without_rated_players_opens_on_the_stylesheets_own(self):
        self.assertEqual(node(PANEL + "named = false; openRatedPlayerFloors(hud); console.log(JSON.stringify([did(), ratedPlayerFloorKey]));"), [[], ""])

    def test_widths_never_measured_leave_with_the_rated_table(self):
        # Both columns hidden: nothing to measure, and the next world has no ratings.
        out = node(PANEL + """
          openRatedPlayerFloors(hud); did(); const unseen = syncRatedPlayerFloors(hud); named = false;
          console.log(JSON.stringify([unseen, did(), syncRatedPlayerFloors(hud), did(), held, syncRatedPlayerFloors(hud)]));""")
        self.assertEqual(out, [False, [], True, ["no --hud-player-min", "no --hud-elo-min"], {}, False])

    def test_a_table_once_measured_is_not_opened_again(self):
        # The standings can be taken down and put up again: what was measured stays.
        out = node(PANEL + """
          openRatedPlayerFloors(hud); seat(); widths.name = 160; syncRatedPlayerFloors(hud); did(); openRatedPlayerFloors(hud);
          console.log(JSON.stringify([did(), held["--hud-player-min"]]));""")
        self.assertEqual(out, [[], "160px"])

    def test_they_are_set_before_the_columns_are_seated_and_only_without_a_table(self):
        draw = cut("function drawPlayerHud() {", "\n}\n")
        self.assertRegex(draw, r"\n  if \(!standingsExisted\) openRatedPlayerFloors\(hud\);\n  syncPlayerHudShedColumns\(\);\n")
        self.assertEqual(len(re.findall(r"openRatedPlayerFloors\(", APP)), 2)


@unittest.skipUnless(NODE, "node is not installed")
class TheSecondTurnKnowsWhatATurnCosts(unittest.TestCase):
    def opening(self, took: int) -> dict:
        body = cut("    await openingRead;\n", "turnCost = performance.now() - drawnFrom;\n")
        return node(r"""
          let clock = 500, turnCost = 0, drawCost = 2, drawn = 0; const performance = {now: () => clock}, window = {}, TURN_FITS_MS = 10;
          const adoptPlanetGeometry = st => st, adoptTiles = st => st, render = () => { drawn++; clock += TOOK; };
          const openingRead = new Promise(done => setTimeout(() => { clock += 9000; done({turn: 1}); }, 5));
          """.replace("TOOK", str(took)) + cut("function turnTakesTwoPictures() {", "\n}\n") + "(async () => {\n" + body + """
          console.log(JSON.stringify({turnCost, drawn, pictures: turnTakesTwoPictures()})); })();""")

    def test_a_first_world_that_took_long_has_the_next_turn_in_pictures(self):
        # The drawing alone is timed: the nine seconds waited for the world are not.
        self.assertEqual(self.opening(480), {"turnCost": 480, "drawn": 1, "pictures": True})

    def test_a_first_world_drawn_at_once_has_it_in_one(self):
        self.assertEqual(self.opening(8), {"turnCost": 8, "drawn": 1, "pictures": False})


if __name__ == "__main__":
    unittest.main()

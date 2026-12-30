#!/usr/bin/env python3
"""The box that tells what a figure of Player stats is made of.

Operator, 2026-12-30: "if you hover over a given box (like poland sci) you get
a quick breakdown of how poland is getting all their science ... lets also
split prod into base prod and effective prod". The engine takes the figures
apart (src/game/stat_sources.rs, and its tests). Here the page's own part is
cut out of web/assets/app_standings.js as it ships and run in node.
"""
from pathlib import Path
import shutil
import subprocess
import unittest


ASSETS = Path(__file__).resolve().parents[1] / "web" / "assets"
APP = (ASSETS / "app.js").read_text(encoding="utf-8")
STANDINGS = (ASSETS / "app_standings.js").read_text(encoding="utf-8")


def cut(begin, end, text=STANDINGS):
    start = text.index(begin)
    return text[start:text.index(end, start)]


@unittest.skipUnless(shutil.which("node"), "requires Node")
class StatBreakdown(unittest.TestCase):
    def check(self, test):
        js = """
const assert = require("node:assert/strict");
const PLAYER_HUD_AVERAGES = new Set(["loyalty", "housing", "food", "happiness"]);
const exactStat = value => String(Math.round(value));
""" + cut("function escapeAttr(", "\n}\n", APP) + "\n}\n" \
            + cut("function playerHudCityFigure(", "\n}\n", APP) + "\n}\n" \
            + cut("function productionRow(", "const hudStatAnswers") \
            + cut("function hudStatNumber(", "function drawHudStat(") + test
        done = subprocess.run(["node", "-"], input=js, capture_output=True, text=True, timeout=15)
        self.assertEqual(done.returncode, 0, done.stderr)

    def test_production_is_what_a_city_makes_and_what_goes_into_its_build(self):
        self.check("""
const rows = player => ["production", "production_effective"].map(key => productionRow(key, player));
const [base, effective] = rows({yields:{production:12}, production_base:6, production_effective:12});
assert.deepEqual([base[0], base[2]], ["production", 6]);
assert.deepEqual([effective[0], effective[2]], ["production_effective", 12]);
// Of a rival under fog the public figure is all there is.
const [known, hidden] = rows({yields:{production:40}, production_base:null, production_effective:null});
assert.equal(known[2], 40);
assert.equal(hidden[2], null);
assert.match(hidden[3], /not shown to this view/);
const city = {yields:{production:12, science:3}, production_base:6, production_effective:12};
assert.equal(playerHudCityYield(city, "production"), 6);
assert.equal(playerHudCityYield(city, "production_effective"), 12);
assert.equal(playerHudCityYield(city, "science"), 3);
assert.equal(playerHudCityYield({}, "production_effective"), null);
""")

    def test_a_box_lists_what_pays_and_what_takes(self):
        self.check("""
const {total, body} = hudStatLines({total:18.5, facts:[["Campus", "6, average adjacency +3.2"]],
  lines:[{label:"Library", count:6, amount:21}, {label:"Happiness", amount:-2.5}],
  list:{title:"Building now", rows:[["Kraków · Frigate", "6 → 12"]]}}, "science");
assert.equal(total, "18.5");
assert.match(body, /Library <i>×6<\\/i><\\/span><span class="hud-stat-said sum">21\\.0</);
assert.match(body, /hud-stat-said less">−2\\.5</);
assert.match(body, /average adjacency \\+3\\.2/);
assert.match(body, /6 → 12/);
const whole = hudStatLines({total:3, facts:[], lines:[{label:"<b>", amount:3}], list:null}, "happiness");
assert.equal(whole.total, "+3");
assert.match(whole.body, /&lt;b&gt;/);
assert.equal(hudStatNumber(12345, false), "12,345");
""")

    def test_the_box_stands_in_for_the_browsers_tooltip(self):
        self.check("""
assert.equal(explainedCell({key:"science"}, '<button title="a"><i title="b">'), '<button data-tip="a"><i data-tip="b">');
assert.equal(explainedCell({key:"watch"}, '<button title="a">'), '<button title="a">');
""")

    def test_a_layout_saved_with_one_production_column_gets_both(self):
        merge = cut("// PROD became two columns", "// Units joined just before Military", APP)
        self.check(f"""
const joined = saved => {{
  const known = saved.order;
  let merged = [...known, "production_effective"];
  {merge}
  return [merged, saved.hidden];
}};
assert.deepEqual(joined({{order:["score", "production", "science"], hidden:[]}}),
  [["score", "production", "production_effective", "science"], []]);
assert.deepEqual(joined({{order:["production", "science"], hidden:["production"]}})[1],
  ["production", "production_effective"]);
""")


if __name__ == "__main__":
    unittest.main()

#!/usr/bin/env python3
"""The map's letters are found before they are wanted, and a zoom makes no new ones.

A font the browser has not used yet, or a sign the named font does not have, is
looked for at its first use, and the picture waits for it. `sendForMapLetters`
(web/assets/app_setup.js) has a worker look first. `inOneFont` keeps the figures
of a health bar to one size of font while the map grows.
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


def cut(begin: str, end: str) -> str:
    source = text("app_setup.js")
    start = source.index(begin)
    return source[start:source.index(end, start)]


def function(name: str) -> str:
    source = text("app.js")
    start = source.index(f"function {name}(")
    return source[start:source.index("\n}\n", start) + 3]


def node(script: str):
    return json.loads(subprocess.run([NODE, "-"], input=script, check=True, capture_output=True,
                                     text=True, encoding="utf-8").stdout)


def one_font() -> str:
    return cut("const HEALTH_FIGURE_FONT = ", "// How many device pixels one unit of a canvas is.")


# A page whose timers, idle moments and workers are run by hand.
PAGE = """
const waits = [], idle = [], looked = [], workers = [], freed = [], sources = [];
const setTimeout = (run, ms) => waits.push([run, ms]);
let requestIdleCallback = run => idle.push(run);
const document = {createElement: () => ({getContext: () => ({measureText(letters) { looked.push([this.font, letters]); }})})};
const Blob = class { constructor(parts, how) { this.text = parts.join(""); this.type = how.type; } };
const URL = {createObjectURL: blob => { sources.push(blob); return "blob:" + sources.length; }, revokeObjectURL: url => freed.push(url)};
let Worker = class { constructor(url) { this.url = url; this.ended = 0; workers.push(this); }
  postMessage(list) { this.sent = JSON.parse(JSON.stringify(list)); } terminate() { this.ended++; } };
const rest = () => { const steps = []; while (idle.length) { idle.shift()(); steps.push(looked.length); } return steps; };
"""


@unittest.skipUnless(NODE, "needs node to run the page's code")
class TheMapsLetters(unittest.TestCase):
    def page(self, script: str):
        return node(PAGE + one_font() + cut("const CITY_SIGN_FONT = ", "// ── a nameplate's glow") + script)

    def test_a_worker_looks_first_and_the_page_after_it_one_idle_moment_at_a_time(self):
        said = self.page("""
const atOnce = workers.length + looked.length, count = MAP_LETTERS.length, wait = waits[0][1];
waits[0][0](); const before = idle.length + looked.length, worker = workers[0];
worker.onmessage(); const steps = rest();
console.log(JSON.stringify({atOnce, count, wait, before, sent: worker.sent, ended: worker.ended, url: worker.url,
                            freed, steps, looked, type: sources[0].type}));
""")
        self.assertEqual((said["atOnce"], said["before"], said["wait"]), (0, 0, 1500))
        self.assertEqual(said["looked"], said["sent"], "the page asks for what the worker has found")
        self.assertEqual(said["steps"], list(range(1, said["count"] + 1)))
        self.assertEqual((said["ended"], said["freed"], said["type"]), (1, [said["url"]], "text/javascript"))

    def test_without_the_worker_the_page_looks_for_them_itself(self):
        said = self.page("""
const count = MAP_LETTERS.length;
waits[0][0](); workers[0].onerror();
const afterError = rest().length, ended = workers[0].ended;
console.log(JSON.stringify({count, afterError, ended}));
""")
        self.assertEqual((said["afterError"], said["ended"]), (said["count"], 1))
        said = self.page("""
const count = MAP_LETTERS.length; Worker = class { constructor() { throw new Error("no workers here"); } };
waits[0][0](); console.log(JSON.stringify({count, looked: rest().length}));
""")
        self.assertEqual(said["looked"], said["count"])
        # A browser without idle moments looks when it comes to it.
        self.assertEqual(self.page("requestIdleCallback = undefined; waits[0][0](); workers[0].onmessage();"
                                   " console.log(JSON.stringify([looked.length, idle.length]));"), [0, 0])

    def test_the_worker_measures_each_in_its_own_font_and_answers(self):
        said = self.page("""
const asked = [], answers = [];
const OffscreenCanvas = class { getContext() { return {measureText(letters) { asked.push([this.font, letters]); }}; } };
const run = new Function("OffscreenCanvas", "postMessage", "let onmessage; " + MAP_LETTERS_WORKER + " return onmessage;");
run(OffscreenCanvas, answer => answers.push(answer))({data: MAP_LETTERS});
console.log(JSON.stringify({asked, answers: answers.length, list: MAP_LETTERS}));
""")
        self.assertEqual(said["asked"], said["list"])
        self.assertEqual(said["answers"], 1)

    def test_they_are_the_letters_the_map_writes(self):
        page = text("app.js")
        plate, table = function("drawCityNameplate"), page.index("const BLDG_ICON = {")
        glyphs = function("prodGlyph") + page[table:page.index("};", table)]
        self.assertIn('(c.is_capital ? "★ " : "") + c.name', plate)
        self.assertIn("`${minorPlate ? 700 : 800} ${minorPlate ? 10 : 12}px Georgia, serif`", plate)
        self.assertIn("`${minorPlate ? 10 : 12}px ${CITY_SIGN_FONT}`", plate)
        letters = self.page("console.log(JSON.stringify([MAP_LETTERS, HEALTH_FIGURE_FONT]));")
        self.assertIn([letters[1], "72"], letters[0])
        self.assertIn(["800 12px Georgia, serif", "★ CITY"], letters[0])
        signs = [(font, sign) for font, sign in letters[0] if "Segoe UI Symbol" in font]
        self.assertGreaterEqual(len(signs), 4)
        for font, sign in signs:
            self.assertRegex(font, r"^1[02]px 'Segoe UI Symbol', 'Segoe UI Emoji', sans-serif$")
            self.assertIn(sign, glyphs)


@unittest.skipUnless(NODE, "needs node to run the page's code")
class OneFontForEverySize(unittest.TestCase):
    def test_the_letters_stand_where_they_did_at_the_size_asked_for(self):
        said = node(one_font() + """
const fonts = new Set(), out = [];
for (const size of [3.1, 7.6, 10, 13.37, 28.9]) {
  let k = 1, dx = 0, dy = 0, kept = null;
  const g = {save() { kept = [k, dx, dy]; }, translate(x, y) { dx += k * x; dy += k * y; }, scale(a, b) { if (a !== b) throw new Error("squeezed"); k *= a; },
             set font(value) { fonts.add(value); this.px = parseFloat(value.split(" ")[1]); }, get font() { return ""; }};
  const grown = inOneFont(g, HEALTH_FIGURE_FONT, size, 321.5, 88.25);
  out.push([size, grown * g.px, k * g.px, k * 321.5 + dx, k * 88.25 + dy, kept !== null]);
}
console.log(JSON.stringify({fonts: [...fonts], out}));
""")
        self.assertEqual(len(said["fonts"]), 1, "one font, whatever the size")
        for size, told, drawn, x, y, saved in said["out"]:
            self.assertTrue(saved)
            for got, want in ((told, size), (drawn, size), (x, 321.5), (y, 88.25)):
                self.assertAlmostEqual(got, want, places=9)

    def test_a_health_bar_writes_its_figures_that_way_and_puts_the_canvas_back(self):
        painter = function("drawStrategicUnitHealth")
        at = painter.index("const grown = inOneFont(cx, HEALTH_FIGURE_FONT, bh * .76, x, by + bh / 2);")
        written = painter.index("cx.fillText(String(health), x, by + bh / 2);", at)
        self.assertLess(at, painter.index("cx.lineWidth = Math.max(.65, bh * .14) / grown;", at))
        self.assertLess(painter.index("cx.strokeText(String(health), x, by + bh / 2);", at), written)
        self.assertRegex(painter[written:], r"^cx\.fillText\(String\(health\), x, by \+ bh / 2\);\s+cx\.restore\(\); \}")
        self.assertNotIn("cx.font =", painter, "a size of its own is a font of its own")


if __name__ == "__main__":
    unittest.main()

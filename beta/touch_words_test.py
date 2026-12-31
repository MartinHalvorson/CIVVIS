#!/usr/bin/env python3
"""A finger reads what a mouse reads by pointing.

    python3 beta/touch_words_test.py

A phone has no hover, and the pages explain their symbols and figures in
hovers: thirty buttons of a played game were a bare sign there, and what
"≥2088 ±400" rests on could not be read at all. `web/assets/app_touch.js`
shows the words to a finger that holds a button, without pressing it, or taps
a figure that does nothing else. A page in Chrome is worked with touches here,
and the step that gives the script to every page of a lane is run on one.
"""

from __future__ import annotations

import pathlib
import sys
import tempfile
import time
import unittest

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import headless  # noqa: E402
import touch_words  # noqa: E402

SCRIPT = (HERE.parent / "web/assets/app_touch.js").read_text(encoding="utf-8")
PAGE = """<!doctype html><html><head><meta name="viewport" content="width=device-width"><title>t</title></head><body
  style="margin:0"><style>body > * { display: block; margin: 20px; width: 200px; height: 40px }</style>
  <button id="sign" title="Technology tree">⌬</button><button id="named" aria-label="Turn the globe"></button>
  <span id="figure" title="Won 6 of 7">86%</span><span id="row" title="Click to pin" style="cursor:pointer">Rome</span>
  <a id="link" href="#there" title="Every rating">Ratings</a><input id="field" title="A seed"><p id="plain">Words</p>
  <button id="press" data-tip="Culture: 103 per turn">103</button>
  <section title="The whole box"><button id="bare" style="height:30px">Go</button></section>
  <script>window.pressed = []; document.addEventListener("click", event => window.pressed.push(event.target.id));
    document.getElementById("press").addEventListener("mousedown", () => window.pressed.push("on the press"))</script></body></html>"""


class EveryPageHasTheScript(unittest.TestCase):
    def test_every_page_but_the_viewer_is_given_it_once(self):
        with tempfile.TemporaryDirectory() as folder:
            lane = pathlib.Path(folder)
            (lane / "assets").mkdir()
            (lane / touch_words.SCRIPT).write_text(SCRIPT, encoding="utf-8")
            viewer = '<html><head></head><script src="assets/app_touch.js"></script></html>'
            (lane / "index.html").write_text(viewer, encoding="utf-8")
            (lane / "charts").mkdir()
            (lane / "charts/index.html").write_text(PAGE, encoding="utf-8")
            for _ in range(2):
                touch_words.main(lane)
            self.assertEqual((lane / "index.html").read_text(encoding="utf-8"), viewer)
            chart = (lane / "charts/index.html").read_text(encoding="utf-8")
            self.assertEqual(chart.count(touch_words.MARK), 1)
            self.assertLess(chart.index(SCRIPT), chart.index("</head>"))

    def test_the_publish_gives_it_before_the_pages_are_packed(self):
        publish = (HERE / "publish.sh").read_text(encoding="utf-8")
        self.assertLess(publish.index("beta/touch_words.py"), publish.index("beta/minify_html.py\" \"$out\""))
        self.assertIn('<script src="/assets/app_touch.js"></script>', (HERE.parent / "web/index.html").read_text(encoding="utf-8"))
        self.assertNotIn("</script", SCRIPT, "it is written into a page between script tags")


@unittest.skipUnless(headless.chrome_installed(), "needs Chrome")
class AFinger(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.folder = tempfile.TemporaryDirectory()
        page = pathlib.Path(cls.folder.name) / "page.html"
        page.write_text(touch_words.with_words(PAGE, SCRIPT), encoding="utf-8")
        cls.chrome = headless.Chrome("touch-words", "--window-size=390,844")
        cls.dev = cls.chrome.dev
        cls.dev.call("Emulation.setDeviceMetricsOverride", {"width": 390, "height": 844, "deviceScaleFactor": 2, "mobile": True})
        cls.dev.call("Emulation.setTouchEmulationEnabled", {"enabled": True, "maxTouchPoints": 5})
        cls.dev.call("Page.navigate", {"url": page.as_uri()})
        for _ in range(100):
            if cls.chrome.dev.evaluate("document.readyState === 'complete' && !!document.getElementById('bare')"):
                break
            time.sleep(0.1)

    @classmethod
    def tearDownClass(cls):
        cls.chrome.close()
        cls.folder.cleanup()

    def touch(self, name, held=0.0, moved=0):
        """What a touch of `name` shows, and what of the page it pressed."""
        x, y = self.chrome.dev.evaluate(f"(() => {{ window.pressed = []; const r = document.getElementById('{name}').getBoundingClientRect(); "
                               "return [r.x + r.width / 2, r.y + r.height / 2]; })()")
        self.dev.call("Input.dispatchTouchEvent", {"type": "touchStart", "touchPoints": [{"x": x, "y": y}]})
        if moved:
            self.dev.call("Input.dispatchTouchEvent", {"type": "touchMove", "touchPoints": [{"x": x, "y": y + moved}]})
        # Until the words are there, and not for a set time: a busy computer is late.
        deadline = time.monotonic() + (10 if held and not moved else held)
        while time.monotonic() < deadline and not self.words():
            time.sleep(0.05)
        self.dev.call("Input.dispatchTouchEvent", {"type": "touchEnd", "touchPoints": []})
        time.sleep(0.3)
        return self.words(), self.chrome.dev.evaluate("window.pressed")

    def words(self):
        return self.chrome.dev.evaluate("(document.querySelector('.touch-words') || {}).textContent || null")

    def test_a_held_button_says_what_it_does_and_does_not_do_it(self):
        self.assertEqual(self.touch("sign", held=1), ("Technology tree", []))
        self.assertEqual(self.touch("named", held=1), ("Turn the globe", []))
        self.assertEqual(self.touch("row", held=1), ("Click to pin", []))

    def test_a_held_button_that_acts_on_the_press_is_only_read(self):
        self.assertEqual(self.touch("press", held=1), ("Culture: 103 per turn", []))
        self.assertEqual(self.touch("press"), (None, ["on the press", "press"]))

    def test_a_tap_presses_a_button_as_ever_and_takes_the_words_away(self):
        self.touch("sign", held=1)
        self.assertEqual(self.touch("sign"), (None, ["sign"]))
        self.assertEqual(self.touch("row"), (None, ["row"]))
        self.assertEqual(self.touch("plain"), (None, ["plain"]))

    def test_a_tap_on_a_figure_shows_its_words_whole_on_the_screen(self):
        self.assertEqual(self.touch("figure"), ("Won 6 of 7", ["figure"]))
        left, top, right, bottom = self.chrome.dev.evaluate(
            "(() => { const r = document.querySelector('.touch-words').getBoundingClientRect(); return [r.left, r.top, r.right, r.bottom]; })()")
        self.assertTrue(left >= 0 and top >= 0 and right <= 390 and bottom <= 844, (left, top, right, bottom))

    def test_a_drag_a_link_a_field_and_a_button_with_no_words_are_left_alone(self):
        self.assertIsNone(self.touch("figure", held=0.7, moved=40)[0])
        for name in ("link", "field", "bare"):
            with self.subTest(name):
                self.assertIsNone(self.held_for_a_while(name))

    def held_for_a_while(self, name):
        x, y = self.chrome.dev.evaluate(f"(() => {{ const r = document.getElementById('{name}').getBoundingClientRect(); return [r.x + 9, r.y + 9]; }})()")
        self.dev.call("Input.dispatchTouchEvent", {"type": "touchStart", "touchPoints": [{"x": x, "y": y}]})
        time.sleep(0.8)
        said = self.words()
        self.dev.call("Input.dispatchTouchEvent", {"type": "touchEnd", "touchPoints": []})
        return said


if __name__ == "__main__":
    unittest.main()

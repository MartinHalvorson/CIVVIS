#!/usr/bin/env python3
"""The screen opened last is in front, and the turn button clears the way.

    python3 beta/newest_screen_on_top_test.py

Each screen had a fixed layer. With the Government screen open, "Choose
research" opened the research tree behind it: the button seemed dead. Of the
30 ways to open one screen over another, 15 hid the new one on a phone.
"""

import json
import pathlib
import re
import shutil
import subprocess
import unittest

WEB = pathlib.Path(__file__).resolve().parents[1] / "web"
APP = (WEB / "assets" / "app.js").read_text(encoding="utf-8")
SCREENS = ["empire", "tree", "diplomacy", "trade", "pedia", "cityscreen"]


def part(start: str, end: str) -> str:
    return APP[APP.index(start):APP.index(end, APP.index(start))]


PAGE = """
const out = [], nodes = {};
const node = id => nodes[id] ||= {style: {}, open: false, classList: {
  contains: () => nodes[id].open, remove: () => { nodes[id].open = false; }}};
const document = {getElementById: node};
const shut = id => () => node(id).classList.remove("open");
const closePedia = shut("pedia"), closeTrade = shut("trade"), closeEmpire = shut("empire"),
      closeDiplomacy = shut("diplomacy"), closeCityScreen = shut("cityscreen");
const cityScreenOpen = () => node("cityscreen").open;
const show = id => { node(id).open = true; bringToFront(id); };
const open = () => Object.keys(nodes).filter(id => nodes[id].open).sort((a, b) => nodes[a].style.zIndex - nodes[b].style.zIndex);
""" + part("const SCREEN_CLOSERS", "// A visible screen keeps global")


@unittest.skipUnless(shutil.which("node"), "needs node to run the page's code")
class NewestScreenOnTop(unittest.TestCase):
    def play(self, script: str):
        ran = subprocess.run(["node", "-"], input=f"{PAGE}\n{script}\nconsole.log(JSON.stringify(out));",
                             capture_output=True, text=True, check=False)
        self.assertEqual(ran.returncode, 0, ran.stderr)
        return json.loads(ran.stdout)

    def test_whatever_is_open_the_newest_is_in_front_and_below_the_messages(self):
        layers = self.play(f"""
            const ids = {json.dumps(SCREENS)};
            for (const a of ids) for (const b of ids) if (a !== b) {{
              ids.forEach(id => node(id).open = false); show(a); show(b); out.push(open()[1] === b); }}
            ids.forEach(show); show("tree"); out.push(open(), ids.map(id => nodes[id].style.zIndex).sort());""")
        self.assertEqual(layers[:-2], [True] * 30)
        self.assertEqual(layers[-2], ["empire", "diplomacy", "trade", "pedia", "cityscreen", "tree"])
        self.assertEqual(layers[-1], [14, 15, 16, 17, 18, 19])

    def test_escape_takes_the_one_in_front(self):
        self.assertEqual(self.play("""
            show("cityscreen"); show("tree"); show("pedia");
            do out.push(open()); while (closeTopmostScreen());"""),
            [["cityscreen", "tree", "pedia"], ["cityscreen", "tree"], ["cityscreen"], []])

    def test_a_city_closes_what_covers_the_map(self):
        self.assertEqual(self.play("""
            show("empire"); show("cityscreen"); show("pedia"); closeScreens("cityscreen"); out.push(open());
            closeScreens(); out.push(open());"""), [["cityscreen"], []])

    def test_every_screen_comes_forward_when_it_opens(self):
        for screen in SCREENS:
            self.assertIn(f'bringToFront("{screen}")', APP)
        opened = set(re.findall(r'getElementById\("(\w+)"\)\.classList\.add\("open"\)', APP)) | {"tree"}
        self.assertEqual(opened, set(SCREENS))
        # A tree drawn again under another screen stays where it is.
        self.assertIn("openTree(treeKind, true)", part("function refreshOpenTree(", "\n}\n"))

    def test_the_turn_button_closes_them_before_its_next_step(self):
        press = part("function advanceTurn(", "\n}\n")
        self.assertLess(press.index("closeScreens()"), press.index("cornerAsks(next)"))
        self.assertLess(press.index("closeScreens()"), press.index("next.act()"))


if __name__ == "__main__":
    unittest.main()

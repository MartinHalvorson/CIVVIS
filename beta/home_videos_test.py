#!/usr/bin/env python3
"""The home page's video tiles on a small computer: the players it can see, and no others.

A tile on screen gives its picture's place to YouTube's player, which plays
without sound and loops (operator: "please have the videos autoplay if
possible (no audio)", "all loop indefinitely"). A player once started was
never taken away, so a visitor who had scrolled past all six kept six pages
of YouTube's decoding video out of sight. Measured 2026-12-05 on a 4 GB
Snapdragon laptop in Edge: 340 MB more than the page with none, and a quarter
of a processor with every one of them off screen.

On a computer that says it has 4 GB or less, or for a visitor whose browser
asks sites to save data, a tile that has left the screen takes its picture
back and gives it up again when it returns. Everywhere else the tiles are as
they were. The page's own script is cut out of `beta/landing.html` and run in
node on stand-ins for the browser.
"""

from __future__ import annotations

import json
import pathlib
import shutil
import subprocess
import unittest

PAGE = pathlib.Path(__file__).resolve().parent / "landing.html"
NODE = shutil.which("node")


def tiles_script() -> str:
    page = PAGE.read_text(encoding="utf-8").replace("\r\n", "\n")
    start = page.index("  (() => {\n    const VIDEO_ID = /^[\\w-]{11}$/;")
    return page[start:page.index("  })();\n  </script>", start) + len("  })();\n")]


STAND_INS = r"""
const SETTINGS = __SETTINGS__;
const heardMessages = new Set();
const scrolled = new Set();
// The page's clock and its timers stand still until a step moves them.
let clock = 0, timers = [];
const performance = {now: () => clock};
const setTimeout = (then, wait) => { timers.push({then, at: clock + wait}); return timers.length; };
const pass = (wait) => { clock += wait; const due = timers.filter((t) => t.at <= clock); timers = timers.filter((t) => t.at > clock); for (const t of due) t.then(); };
const scroll = () => { for (const heard of scrolled) heard(); };
const window = {
  matchMedia: () => ({matches: SETTINGS.still}),
  addEventListener: (name, heard) => { if (name === "message") heardMessages.add(heard); if (name === "scroll") scrolled.add(heard); },
  removeEventListener: (name, heard) => { if (name === "message") heardMessages.delete(heard); },
};
const navigator = {deviceMemory: SETTINGS.memory, connection: SETTINGS.saveData === undefined ? undefined : {saveData: SETTINGS.saveData}};
let observer = null;
class IntersectionObserver {
  constructor(heard, options) { this.heard = heard; this.options = options; this.watched = new Set(); observer = this; }
  observe(target) { this.watched.add(target); }
  unobserve(target) { this.watched.delete(target); }
}
window.IntersectionObserver = IntersectionObserver;
function element(tag) {
  const heard = {};
  return {
    tag, isConnected: false, dataset: {}, children: [], attributes: {},
    addEventListener(name, handler) { heard[name] = handler; },
    fire(name, event) { heard[name]?.(event); },
    setAttribute(name, value) { this.attributes[name] = value; },
    getAttribute(name) { return this.attributes[name]; },
    append(child) { this.children.push(child); },
    replaceWith(other) { other.isConnected = true; this.isConnected = false; other.tile = this.tile; this.tile.shown = other; },
  };
}
function tileOf(video, start) {
  const picture = element("img");
  const poster = Object.assign(element("a"), {isConnected: true, href: "", querySelector: () => picture});
  const tile = {
    dataset: start ? {video, start} : {video}, shown: poster,
    querySelector: (what) => what === ".watch-poster" ? poster : what === "b" ? {textContent: "A video"} : null,
  };
  poster.tile = tile;
  return tile;
}
const tiles = [tileOf("aaaaaaaaaaa"), tileOf("bbbbbbbbbbb", "6"), tileOf("ccccccccccc")];
const document = {
  getElementById: () => ({textContent: "null"}),
  querySelectorAll: () => tiles,
  createElement: element,
};
// What each tile shows: its picture, or a player and whether that player is muted.
const showing = () => tiles.map((tile) => tile.shown.tag === "a" ? "picture"
  : tile.shown.children[0].src.includes("mute=1") ? "quiet player" : "loud player");
const cross = (index, ratio) => observer.heard([{target: tiles[index], isIntersecting: ratio > 0, intersectionRatio: ratio}]);
const press = (index) => tiles[index].shown.fire("click", {preventDefault() {}, button: 0});
"""


def tiles(settings: dict, steps: str):
    script = STAND_INS.replace("__SETTINGS__", json.dumps(settings)) + tiles_script() + "\n" + steps
    out = subprocess.run([NODE, "-e", script], check=True, capture_output=True, text=True, encoding="utf-8").stdout
    return json.loads(out)


WALK = """
const seen = [];
const note = () => seen.push(showing().join(", "));
// Every tile is told where it stands when it is first watched: off screen.
if (observer) for (let index = 0; index < 3; index++) cross(index, 0);
note();
if (observer) { cross(0, 0.2); note(); cross(0, 0.6); cross(1, 0.6); note(); cross(0, 0); cross(1, 0.3); note(); cross(1, 0); note(); cross(1, 0.7); note(); }
console.log(JSON.stringify({seen, watched: observer ? observer.watched.size : null, threshold: observer ? observer.options.threshold : null,
                            listening: heardMessages.size}));
"""


@unittest.skipUnless(NODE, "needs node to run the page's code")
class TheTilesOfTheHomePage(unittest.TestCase):
    def test_a_small_computer_keeps_the_players_on_screen(self):
        said = tiles({"memory": 4, "still": False}, WALK)
        self.assertEqual(said["seen"], [
            "picture, picture, picture",                # nothing on screen yet
            "picture, picture, picture",                # a fifth of the first tile is not the tile
            "quiet player, quiet player, picture",      # half of it is
            "picture, quiet player, picture",           # the first has left; the second is leaving, still seen
            "picture, picture, picture",                # and now it has left
            "picture, quiet player, picture",           # back on screen, it plays again
        ])
        self.assertEqual(said["threshold"], [0, 0.5])
        self.assertEqual(said["watched"], 3)            # every tile is still watched
        # The tile that starts 6 s in listens to its player; the listener of the player taken away is gone.
        self.assertEqual(said["listening"], 1)

    def test_a_visitor_saving_data_is_treated_the_same(self):
        said = tiles({"memory": 16, "saveData": True, "still": False}, WALK)
        self.assertEqual(said["seen"][-2:], ["picture, picture, picture", "picture, quiet player, picture"])

    def test_any_other_computer_is_as_it_was(self):
        for settings in ({"memory": 8, "still": False}, {"still": False}, {"memory": 8, "saveData": False, "still": False}):
            said = tiles(settings, WALK)
            self.assertEqual(said["seen"], [
                "picture, picture, picture",
                # At a single threshold of a half, any crossing the browser reports is the tile coming on screen.
                "quiet player, picture, picture",
                "quiet player, quiet player, picture",
                "quiet player, quiet player, picture",
                "quiet player, quiet player, picture",
                "quiet player, quiet player, picture",
            ], settings)
            self.assertEqual(said["threshold"], 0.5)
            self.assertEqual(said["watched"], 1)        # a started tile is no longer watched

    def test_a_video_somebody_pressed_is_theirs(self):
        said = tiles({"memory": 2, "still": False},
                     "for (let index = 0; index < 3; index++) cross(index, 0);"
                     "press(2); cross(2, 0.8); cross(2, 0);"
                     "console.log(JSON.stringify({seen: showing(), watched: observer.watched.has(tiles[2])}));")
        self.assertEqual(said, {"seen": ["picture", "picture", "loud player"], "watched": False})

    def test_a_video_scrolled_past_is_not_started(self):
        # One scroll down Home started all six on its way: 0.8 s of YouTube's
        # work in the 1.2 s it took, on the 4 GB laptop.
        walk = """
const seen = [];
const note = () => seen.push(showing().join(", "));
for (let index = 0; index < 3; index++) cross(index, 0);
// Down past the first two without a stop, a picture every 50 ms.
for (const [index, ratio] of [[0, 0.6], [0, 1], [1, 0.6], [0, 0], [2, 0.6], [1, 0]]) { scroll(); cross(index, ratio); pass(50); }
note();
scroll(); pass(249); note();                                   // the last move was just now
pass(1); note();                                               // a quarter of a second of rest
console.log(JSON.stringify({seen, left: timers.length}));
"""
        for settings in ({"memory": 4, "still": False}, {"memory": 8, "still": False}, {"still": False}):
            self.assertEqual(tiles(settings, walk), {"seen": [
                "picture, picture, picture",
                "picture, picture, picture",
                "picture, picture, quiet player",
            ], "left": 0}, settings)

    def test_a_press_on_the_way_past_plays_at_once_and_once(self):
        said = tiles({"memory": 4, "still": False},
                     "scroll(); cross(0, 0.6); press(0); const at = showing(); pass(1000);"
                     "console.log(JSON.stringify({at, then: showing()}));")
        self.assertEqual(said, {"at": ["loud player", "picture", "picture"], "then": ["loud player", "picture", "picture"]})

    def test_less_motion_keeps_the_pictures_on_any_computer(self):
        for memory in (4, 16):
            said = tiles({"memory": memory, "still": True},
                         "press(0); console.log(JSON.stringify({seen: showing(), watching: observer !== null}));")
            self.assertEqual(said, {"seen": ["loud player", "picture", "picture"], "watching": False})


    def test_video_poster_images_lazy_load(self):
        import re
        page = PAGE.read_text(encoding="utf-8")
        imgs = re.findall(r"<img\b[^>]*i\.ytimg\.com[^>]*>", page)
        self.assertEqual(len(imgs), 6)
        for img in imgs:
            self.assertIn('loading="lazy"', img)


if __name__ == "__main__":
    unittest.main()

#!/usr/bin/env python3
"""A press is shown before the next turn, and what it moves restyles only what reads it.

Two halves. `specFrame` leaves the picture after a press to the press, and never
two in a row. And the measurements written on #maparea and the panels are custom
properties that are not inherited, so each element that reads one has to be given
it by the rule that asks for them: a reader that rule does not reach would lay
itself out from nothing. The page's own markup and style sheet are read here, and
every reader of every such property is looked for in it.
"""
from html.parser import HTMLParser
from pathlib import Path
import re
import shutil
import subprocess
import unittest

WEB = Path(__file__).resolve().parents[1] / "web"
PAGE = (WEB / "index.html").read_text(encoding="utf-8")
APP = (WEB / "assets" / "app.js").read_text(encoding="utf-8")
SCRIPTS = {path.name: path.read_text(encoding="utf-8") for path in (WEB / "assets").glob("app*.js")}
STYLE = re.sub(r"/\*.*?\*/", "", "\n".join(re.findall(r"<style[^>]*>(.*?)</style>", PAGE, re.S)), flags=re.S)
RULES = [(" ".join(selector.split()), body) for selector, body in re.findall(r"([^{}]+)\{([^{}]*)\}", STYLE)]
KEPT = set(re.findall(r'@property (--[\w-]+) \{ syntax: "\*"; inherits: false; \}', STYLE))


def parts(selector):
    """A selector list's own members: commas inside brackets do not part them."""
    return [one.strip() for one in re.split(r",(?![^(]*\))", selector)]


def subject(selector):
    """What a selector is about: its last compound, without what stands in brackets."""
    while (bare := re.sub(r":[\w-]+\([^()]*\)", "", selector)) != selector:
        selector = bare
    return re.split(r"[\s>+~]+", selector.strip())[-1]


class Tree(HTMLParser):
    """Each element's parent, by id and by class."""
    VOID = {"area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track", "wbr"}

    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.open, self.above = [], {}

    def handle_starttag(self, tag, attributes):
        named = dict(attributes)
        names = ["#" + named["id"]] if named.get("id") else []
        names += ["." + name for name in (named.get("class") or "").split()]
        for name in names:
            self.above.setdefault(name, set()).add(frozenset(self.open[-1]) if self.open else frozenset())
        if tag not in self.VOID:
            self.open.append(names or [tag])

    def handle_endtag(self, tag):
        if tag not in self.VOID and self.open:
            self.open.pop()


def asks():
    """The elements whose children ask, by the properties their children ask for."""
    out = {}
    for selector, body in RULES:
        asked = set(re.findall(r"(--[\w-]+): inherit;", body))
        for name in asked:
            for one in parts(selector):
                given = re.match(r":where\((.*)\) > \*$", one)
                for above in parts(given[1]) if given else [one]:
                    out.setdefault(name, set()).add(above)
    return out


@unittest.skipUnless(shutil.which("node"), "needs node to run the viewer")
class ThePressComesFirst(unittest.TestCase):
    def test_the_picture_after_a_press_is_its_own_and_never_two_in_a_row(self):
        begin = APP.index("let answerOwed = false")
        loop = APP[begin:APP.index("\n})();\n", begin) + 7]
        run = subprocess.run(["node", "-"], input=r"""
const assert = require('node:assert/strict');
let frame, state = {turn:0}, lastSpecFrameAt, specPending = null, specRestUntil = 0, turnGivesWayUntil = 0, lastSeed2 = 1, tileStore, sel, selCity, shown = [];
const HAND_TURN_WAIT_MS = 400, HAND_TURN_WAIT = 2, on = {}, requestAnimationFrame = next => { frame = next; }, handOnCamera = () => false;
const addEventListener = (kind, act, how) => { assert.equal(how.capture, true, 'a handler that stops the event may not hide it'); on[kind] = act; };
const HAND_ON_CAMERA_MS = 150, samePausedSnapshot = () => false, heldFinishedWorld = () => 0, adoptTiles = () => {}, render = turn => { state = turn; shown.push(turn.turn); };
let turn = 0; const specFetch = () => { specPending = {turn:++turn, seed:1}; };
""" + loop + r"""
frame(); frame(); assert.deepEqual(shown, [1, 2], 'a turn a picture');
for (const kind of ['pointerdown', 'click', 'keydown', 'change']) {
  const before = shown.length; on[kind](); frame(); assert.equal(shown.length, before, kind + ' has the next picture');
  frame(); assert.equal(shown.length, before + 1, 'and the turn the one after');
}
// A key held down, or hammered: a turn every other picture at the least.
const before = shown.length; for (let i = 0; i < 20; i++) { on.keydown(); frame(); }
assert.equal(shown.length, before + 10);
assert.deepEqual(shown, shown.map((_, index) => index + 1), 'no turn is passed over');
// A press while no turn waits costs nothing later.
specPending = null; on.click(); frame(); const now = shown.length; frame(); assert.equal(shown.length, now + 1);
""", text=True, capture_output=True)
        self.assertEqual(run.returncode, 0, run.stderr[-2500:])


class AnEdgeThatIsDragged(unittest.TestCase):
    def test_a_move_lays_the_page_out_and_paints_the_map_once(self):
        moved = APP[APP.index("  const gesture = hudLayoutGesture;\n  if (!gesture || event.pointerId"):]
        moved = moved[:moved.index("{passive:false}")]
        self.assertIn("paintMapOnceAfter(() => applyHudWidgetMetrics(gesture.name, next));", moved)


class SafariMakesRoomForTheNumber(unittest.TestCase):
    def test_the_turn_and_its_total_stand_in_a_row_and_not_in_a_grid(self):
        """Safari left the grid's column as wide as the number before (2026-12-25)."""
        rules = [b for sel, b in re.findall(r"([^{}]+)\{([^{}]*)\}", STYLE) if sel.strip() == ".turn-progress"]
        self.assertEqual(len(rules), 1)
        self.assertRegex(rules[0], r"display: flex;")
        self.assertNotIn("grid", rules[0])


class OnlyWhatReadsItIsRestyled(unittest.TestCase):
    def test_every_reader_of_a_kept_property_is_given_it(self):
        self.assertGreater(len(KEPT), 20)
        tree, given = Tree(), asks()
        tree.feed(re.sub(r"<(style|script)\b.*?</\1>", "", PAGE, flags=re.S))
        reads = 0
        for selector, body in RULES:
            for name in KEPT & set(re.findall(r"var\(\s*(--[\w-]+)", body)):
                for one in parts(selector):
                    about = subject(one)
                    about, _, pseudo = about.partition("::")
                    # Set where it is read.
                    owners = {"#playerhud", "#victoryhud"} if name not in given else {"#maparea"} | ({"#playerhud"} if name.startswith("--hud") else set())
                    names = re.findall(r"[#.][\w-]+", about)
                    reads += 1
                    if not pseudo and owners & set(names):
                        continue
                    with self.subTest(property=name, selector=one):
                        if pseudo:
                            self.assertIn(f"{about}::{pseudo}", given[name])
                            continue
                        above = set().union(*(tree.above.get(each, set()) for each in names))
                        if above:
                            self.assertTrue(any(parent & given[name] for parent in above), f"no parent of {names} hands {name} down: {above}")
                        else:                       # made by a script: into the standings, whose rows ask
                            self.assertLessEqual({"#playerhud", ".player-standings", ".diplomacy-ribbon"}, given.get(name, set()), f"{names} is not in the page")
        self.assertGreater(reads, 90)

    def test_safari_inherits_them_all(self):
        """Safari lays an element that asks out by the measurement before (2026-12-25)."""
        spared = re.search(r"@supports not \(font: -apple-system-body\) \{((?:\s*@property [^{}]*\{[^{}]*\})+)\s*\}", STYLE)
        self.assertIsNotNone(spared, "the @property rules have lost the condition that spares Safari")
        self.assertEqual(set(re.findall(r"@property (--[\w-]+)", spared[1])), KEPT)
        self.assertEqual(STYLE.count("inherits: false;"), len(KEPT))

    def test_a_kept_property_is_written_only_where_its_readers_ask(self):
        for name in KEPT:
            declared = {subject(one).split(":")[0].split("[")[0].split(".")[0]
                        for selector, body in RULES if re.search(re.escape(name) + r":(?! inherit)", body) for one in parts(selector)}
            self.assertLessEqual(declared, {"#maparea", "#playerhud", "#victoryhud"}, name)

    def test_no_script_reads_one_off_an_element_that_does_not_ask(self):
        for script, source in SCRIPTS.items():
            for name in KEPT:
                for line in source.splitlines():
                    if f"var({name}" in line:
                        self.assertRegex(line, r'"(left|top|width|height):var\(--map-area-', f"{script}: {line.strip()[:120]}")
                    if name in line and "getComputedStyle" in line and f'getPropertyValue("{name}")' in line:
                        self.fail(f"{script} reads {name} off a computed style: {line.strip()[:120]}")


if __name__ == "__main__":
    unittest.main(verbosity=2)

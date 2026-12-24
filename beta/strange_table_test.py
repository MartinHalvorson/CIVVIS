"""Doctor Strange's table is written once a turn while time runs, whole, and at once for everything else."""
import json
import re
import shutil
import subprocess
import unittest
from pathlib import Path

STRANGE = (Path(__file__).resolve().parent.parent / "web/assets/app_debugger.js").read_text(encoding="utf-8")


def function(name):
    """A function of the page: one line, or up to the brace at the margin."""
    return re.search(rf"^function {name}\(.*?(?:^\}}$|(?<=\}})(?=\n(?:function|//|const)))", STRANGE, re.M | re.S)[0]


def wrapper():
    at = STRANGE.index("  const draw = drawDebugSplit;\n  let drawing = null, late = 0;\n")
    return STRANGE[at:STRANGE.index("\n  };\n", STRANGE.index("  drawDebugSplit = function () {\n", at)) + 5]


STAGE = """
let clock = 1000, due = [], frames = [], ids = 0;
const performance = {now: () => clock};
const setTimeout = (work, ms) => { due.push({id: ++ids, at: clock + ms, work}); return ids; };
const clearTimeout = id => { due = due.filter(one => one.id !== id); };
const requestAnimationFrame = work => { frames.push(work); return frames.length; }, cancelAnimationFrame = () => { frames = []; };
const frame = () => { const now = frames; frames = []; clock += 16; now.forEach(work => work()); };
function pass(ms) { const end = clock + ms; for (;;) { due.sort((a, b) => a.at - b.at); if (!due.length || due[0].at > end) break; const next = due.shift(); clock = Math.max(clock, next.at); next.work(); } clock = end; }
const STRANGE_REPORT_MS = 500, letters = ["a", "b", "c"];
const strange = {run: null, locked: true, written: null};
const debugSplit = {panes: {}, history: {}};
for (const letter of letters) { debugSplit.panes[letter] = {turn: 5, numbers: {score: 50}}; debugSplit.history[letter] = new Map([[5, {score: 50}]]); }
const strangeOpen = () => letters, strangeShowing = () => strange.run ? strange.run.showing : debugSplit.panes.a.turn;
const wrote = [], strangeStep = () => {};
let drawDebugSplit = () => {};
"""
WRITES = """
function strangeDraw() {
  strange.written = {run: strange.run, who: strangeWho(), turn: strangeShowing(), at: performance.now()};
  wrote.push([strangeShowing(), letters.map(letter => strangeNumbers(letter).score)]);
}
const says = (letter, turn) => { const pane = debugSplit.panes[letter]; pane.turn = turn; pane.numbers = {score: turn * 10}; debugSplit.history[letter].set(turn, pane.numbers); drawDebugSplit(); };
"""


@unittest.skipUnless(shutil.which("node"), "needs node")
class Table(unittest.TestCase):
    def wrote(self, steps):
        script = STAGE + "\n".join(map(function, ["strangeNumbers", "strangeWho", "strangePaced", "strangeTurnWhole", "strangeDrawWait"])) + \
            WRITES + "{" + wrapper() + "}" + steps + "\nconsole.log(JSON.stringify(wrote));"
        done = subprocess.run([shutil.which("node"), "-e", script], capture_output=True, text=True, timeout=60)
        self.assertEqual(done.returncode, 0, done.stderr[-2000:])
        return json.loads(done.stdout)

    # Time runs, the table stands written on turn 5, and an unseen world
    # (c) is moved on to turn 6 as soon as that is asked for.
    RUNS = "strange.run = {showing: 5, stop: false}; strangeDraw(); wrote.length = 0; says('c', 6); frame(); "

    def test_a_turn_is_written_once_and_whole(self):
        # The last world shows the turn first and says its numbers after.
        flip = "says('b', 6); frame(); debugSplit.panes.a.turn = 6; strange.run.showing = 6; says('c', 7); frame(); "
        self.assertEqual(self.wrote(self.RUNS + flip), [])
        self.assertEqual(self.wrote(self.RUNS + flip + "says('a', 6); frame(); says('b', 7); frame();"), [[6, [60, 60, 60]]])

    def test_it_is_written_before_the_frame_it_is_seen_in(self):
        self.assertEqual(self.wrote(self.RUNS + "strange.run.showing = 6; says('b', 6); says('a', 6);"), [[6, [60, 60, 60]]])

    def test_a_row_is_never_a_turn_ahead_of_the_count(self):
        self.assertEqual(self.wrote(self.RUNS + "pass(600);"), [[5, [50, 50, 50]]])

    def test_a_long_turn_is_written_meanwhile_and_not_for_ever(self):
        self.assertEqual(len(self.wrote(self.RUNS + "pass(400);")), 0)
        self.assertEqual(len(self.wrote(self.RUNS + "pass(5000);")), 1)

    def test_all_else_is_written_with_the_next_frame(self):
        for change in ("strange.run.stop = true;", "strange.run = null;", "strange.locked = false;", "debugSplit.panes.b.over = {turn: 5};",
                       "letters.pop();", "strange.run = {showing: 5, stop: false};"):
            with self.subTest(change=change):
                self.assertEqual(len(self.wrote(self.RUNS + change + "drawDebugSplit(); drawDebugSplit(); frame();")), 1)

    def test_a_world_that_says_no_more_holds_nothing_up(self):
        for ended in ("over = {turn: 5}", "stood = 5"):
            with self.subTest(ended=ended):
                steps = f"debugSplit.panes.b.{ended}; strangeDraw(); wrote.length = 0; strange.run.showing = 6; says('a', 6);"
                self.assertEqual(self.wrote(self.RUNS + steps), [[6, [60, 50, 60]]])

    # A world deleted while time runs, found by deleting them at random: the
    # old page threw on 18 of 44 pages and time stood still on 3 (2026-12-24).
    def test_a_world_deleted_between_two_frames_leaves_the_rest_their_turn(self):
        script = """
            const later = [], told = [], strange = {run: {play: true, stop: false}, futures: true, peeks: {}};
            const STRANGE_FRAME_DRAW_MS = 12, STRANGE_DRAWN_MOST = 1, STRANGE_AHEAD_RUNNING = 2;
            const strangeNextFrame = work => later.push(work), strangeAheadOwed = () => 0, strangeBuffered = () => true;
            const strangeOpen = () => ["a", "b", "c", "d"], debugSplitTell = letter => told.push(letter);
            const pane = () => ({ready: 6, headless: false, frame: {contentWindow: {strangeDrawMs: 5}}});
            const debugSplit = {panes: {a: pane(), b: pane(), c: pane(), d: pane()}};
            """ + function("strangeDrawCost") + function("strangeShow") + """
            strangeShow(); delete debugSplit.panes.b;
            while (later.length) later.shift()();
            console.log(JSON.stringify(told));"""
        done = subprocess.run([shutil.which("node"), "-e", script], capture_output=True, text=True, timeout=60)
        self.assertEqual(done.returncode, 0, done.stderr[-2000:])
        self.assertEqual(json.loads(done.stdout), ["a", "c", "d"])

    def test_time_goes_on_when_the_world_it_waited_for_is_deleted(self):
        close = function("strangeClose")
        self.assertIn("if (strange.run) strangeStep();", close[close.index(" deleted`);"):])
        # And a step nobody asked for is taken all the same, a moment later.
        self.assertIn("strange.meterTimer = setInterval(() => { if (strange.run) strangeStep();", STRANGE)


if __name__ == "__main__":
    unittest.main()

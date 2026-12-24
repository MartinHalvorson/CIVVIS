#!/usr/bin/env python3
"""The AIs' notes come to the page while somebody reads them.

A turn's document names the last thought the page holds, and brings what was
recorded since, only while the AI strategy panel is open: folded, the notes were
a third of the document late in a game and nobody saw them (docs/VIEWER_SMOOTHNESS.md,
"The AIs' notes come when their panel is open"). An opened panel asks for them at
once, by itself. The page's own functions run in Node here.
"""

import pathlib
import shutil
import subprocess
import unittest

APP = (pathlib.Path(__file__).resolve().parents[1] / "web" / "assets" / "app.js").read_text(encoding="utf-8")


def between(start: str, end: str) -> str:
    at = APP.index(start)
    return APP[at:APP.index(end, at)]


PAGE = """
const assert = require("node:assert/strict");
const VIEWER_ID = "test", REASON_KEEP = 6, REASON_RENDER_PAGE = 5;
let SPEC = true, tileStore = null, reasonRenderLimit = 5;
let state = {seed: 1, turn: 3, view_player: null};
let paintedFrame = {seed: 1, turn: 3, finished: false, sequence: 2};
let reasoningLog = {cursor: 0, world: null, viewer: null, thoughts: [], dropped: 0, truncatedTurns: 0};
const panel = {id: "strategysec", open: false};
const document = {getElementById: id => id === "strategysec" ? panel : null};
let draws = [], strategies = 0, asked = [];
const drawReasoning = () => { absorbReasoning(state); draws.push([reasoningLog.thoughts.map(t => t.id).join(), reasoningAwaited !== null]); };
const drawStrategyPanel = () => { strategies++; };
const drawWarLog = () => {}, drawEvents = drawWarLog, drawWorldPolitics = drawWarLog;
const fetchJSON = path => new Promise((resolve, reject) => asked.push({path, resolve, reject}));
const settle = () => new Promise(done => setImmediate(done));
const notes = (from, to, more = {}) => ({cursor: to, reset: false, dropped: 0, truncated_turns: 0,
  thoughts: Array.from({length: to - from}, (_, i) => ({id: from + 1 + i, turn: 3, player: 0})), ...more});
const held = () => reasoningLog.thoughts.map(t => t.id);
const think = () => new URLSearchParams(paintedQuery().slice(1)).get("think");
"""


@unittest.skipUnless(shutil.which("node"), "needs node to run the viewer")
class ReasoningPanelTests(unittest.TestCase):
    def run_page(self, script: str) -> None:
        source = PAGE + between("function paintedQuery()", "// One published boundary") + \
            between("function drawOpenedSidebarSection(", "function closeOtherSidebarSections(") + \
            between("function absorbReasoning(st)", "// ------------------------------------------------ the three logs' civ filter") + \
            "(async () => {" + script + "})().catch(e => { console.error(e); process.exit(1); });"
        done = subprocess.run(["node", "-"], input=source, text=True, capture_output=True)
        self.assertEqual(done.returncode, 0, done.stderr[-3000:])

    def test_a_turn_names_a_thought_only_while_the_panel_is_open(self):
        self.run_page("""
paintedFrame = null;
assert.equal(think(), "0", "the site finds the opening read's baked answer by it");
paintedFrame = {seed: 1, turn: 3, finished: false, sequence: 2};
assert.equal(think(), null, "folded: the turn comes without the notes");
absorbReasoning({seed: 1, view_player: null, ai_reasoning: notes(0, 4)});
assert.equal(think(), null);
panel.open = true;
assert.equal(think(), "4");
""")

    def test_an_opened_panel_asks_at_once_for_what_it_missed(self):
        self.run_page("""
absorbReasoning({seed: 1, view_player: null, ai_reasoning: notes(0, 2)});
panel.open = true; drawOpenedSidebarSection(panel);
assert.deepEqual(asked.map(a => a.path), ["/reasoning?think=2"]);
assert.deepEqual([draws, strategies], [[["1,2", true]], 1], "what is held is on the page meanwhile");
asked[0].resolve({seed: 1, view_player: null, ai_reasoning: notes(2, 5)}); await settle();
assert.deepEqual(draws.at(-1), ["1,2,3,4,5", false]);
assert.equal(think(), "5");
""")

    def test_a_turn_already_on_its_way_repeats_no_thought(self):
        self.run_page("""
panel.open = true; drawOpenedSidebarSection(panel);
asked[0].resolve({seed: 1, view_player: null, ai_reasoning: notes(0, 4)}); await settle();
absorbReasoning({seed: 1, view_player: null, ai_reasoning: notes(0, 6)});   // asked for before the panel's answer
assert.deepEqual(held(), [1, 2, 3, 4, 5, 6]);
absorbReasoning({seed: 1, view_player: null, ai_reasoning: notes(0, 3, {reset: true})});
assert.deepEqual(held(), [1, 2, 3], "a log that began again is taken whole");
absorbReasoning({seed: 1, view_player: null, ai_reasoning: notes(3, 12)});
assert.deepEqual(held(), [7, 8, 9, 10, 11, 12], "no more than the page keeps");
""")

    def test_an_answer_about_another_world_or_other_eyes_is_not_shown(self):
        self.run_page("""
panel.open = true;
for (const [seed, view_player] of [[2, null], [1, 4]]) {
  drawOpenedSidebarSection(panel);
  asked.at(-1).resolve({seed, view_player, ai_reasoning: notes(0, 3)}); await settle();
  assert.deepEqual(held(), []);
  assert.deepEqual([reasoningLog.world, reasoningAwaited], [1, null]);
}
drawOpenedSidebarSection(panel);
asked.at(-1).reject(new Error("no such route")); await settle();
assert.equal(reasoningAwaited, null, "an older server: the next turn brings them");
assert.equal(think(), "0");
// Opened twice: the first answer is not the end of the wait.
drawOpenedSidebarSection(panel); drawOpenedSidebarSection(panel);
asked.at(-2).resolve({seed: 1, view_player: null, ai_reasoning: notes(0, 1)}); await settle();
assert.notEqual(reasoningAwaited, null);
asked.at(-1).resolve({seed: 1, view_player: null, ai_reasoning: notes(0, 2)}); await settle();
assert.deepEqual([held(), reasoningAwaited], [[1, 2], null]);
""")

    def test_a_game_somebody_plays_asks_for_none(self):
        self.run_page("""
SPEC = false; panel.open = true; drawOpenedSidebarSection(panel);
assert.deepEqual(asked, []);
""")

    def test_an_empty_panel_says_that_it_reads(self):
        draw = between("function drawReasoning()", "// Narrowing a log is answered now")
        self.assertIn('reasoningAwaited && !reasoningLog.thoughts.length ? "Reading the decision factors…" : civ', draw)
        self.assertIn("|${reasoningAwaited && !reasoningLog.thoughts.length ? 1 : 0}`;", draw)


if __name__ == "__main__":
    unittest.main(verbosity=2)

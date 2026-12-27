"""Going back in time takes every world with it, and never holds the page.

In Doctor Strange's Civ 6 a world whose game was over would not go back with the rest, and the page asked
after it without end (143,184 times in one press). A world that had let go of the turn asked for, to save
memory, was left behind as though its game were over. The page's own functions run in Node."""
import json
import shutil
import subprocess
import unittest
from pathlib import Path

ASSETS = Path(__file__).resolve().parent.parent / "web/assets"
DEBUGGER = (ASSETS / "app_debugger.js").read_text(encoding="utf-8")
APP = (ASSETS / "app.js").read_text(encoding="utf-8")


def function(text, name):
    at = text.index(f"function {name}(")
    start = at - len("async ") if text[at - len("async "):at] == "async " else at
    return text[start:text.index("\n}\n", at) + 3]


def run(script):
    done = subprocess.run(["node", "-"], input=script, capture_output=True, text=True, encoding="utf-8", timeout=60)
    if done.returncode:
        raise AssertionError(done.stderr)
    return json.loads(done.stdout)


@unittest.skipUnless(shutil.which("node"), "needs Node")
class Back(unittest.TestCase):
    def test_a_game_that_is_over_goes_back_and_does_not_play_on(self):
        out = run("""const DEBUG_PANE = "a", said = [], ops = [], location = {origin: ""};
          const window = {parent: {postMessage: data => said.push([data.turn, data.wanted])}};
          let state = {turn: 136, finished: true, debug: {last: 136}}, debugFollowWanted = null, debugFollowing = false, debugHolding = false;
          const debugTimeline = () => state.debug, debugRefresh = async () => {}, send = async () => ops.push("send"), debugStep = async () => ops.push("step");
          const debugOp = async body => { ops.push([body.op, body.turn]); state = {...state, turn: body.turn, finished: false}; };
          """ + function(APP, "gameFinished") + function(DEBUGGER, "debugFollow") + """
          (async () => { await debugFollow(140, "travel"); await debugFollow(128, "travel"); console.log(JSON.stringify([ops, said])); })();""")
        self.assertEqual(out, [[["jump", 128]], [[136, 140], [128, 128]]])

    def test_a_world_that_cannot_come_back_is_waited_on_no_more(self):
        step = """const strangeAsk = () => {}, strangeFlip = () => {}, strangeAwaitPaint = () => {}, strangeShow = () => {}, strangeForesee = () => {};
          const strangeAheadNext = () => {}, strangeBuffered = () => false, strangePainted = () => true, strangeOpen = () => strange.order;
          const strangeName = letter => letter.toUpperCase(), strangeOverNote = () => "over", told = [], said = [];
          const debugSplitTell = (letter, message) => told.push([letter, message.civvis]);
          const strangeSay = words => { said.push(words); if (said.length > 9) throw new Error("without end"); };
          const strangeRunOver = (run, note) => { strange.run = null; said.push(note); };
          const world = (turn, wanted) => ({turn, settled: {turn, wanted}});
          let debugSplit = null; const strange = {order: ["a", "b"], follow: "a", run: null};
          const back = (a, b) => { said.length = 0; debugSplit = {shown: true, locked: false, busy: false, running: 0, panes: {a, b}};
            const run = strange.run = {at: 138, end: 128, asked: 128, letters: ["a", "b"]}; strangeStep(); return [[...said], run.at, run.letters, strange.run !== null]; };
          """ + function(DEBUGGER, "strangeEnded") + function(DEBUGGER, "strangeStep")
        one, both = run(step + "console.log(JSON.stringify([back(world(128, 128), world(136, 128)), back(world(138, 128), world(136, 128))]));")
        self.assertEqual(one, [["B could not go back to turn 128. The rest did"], 128, ["a"], True])
        self.assertEqual(both, [["A, B could not go back to turn 128"], 138, [], False])

    def test_the_worlds_are_sent_to_a_turn_that_all_of_them_hold(self):
        out = run("""const kept = {a: [1, 100, 104, 108, 110, 111, 112], b: [1, 100, 102, 104, 106, 108, 110, 111, 112], c: [1, 64, 90]};
          const debugSplit = {panes: Object.fromEntries(Object.keys(kept).map(letter => [letter, {turn: 112, last: 112, marks: {turns: kept[letter]}}]))};
          debugSplit.panes.c.over = {turn: 90}; debugSplit.panes.c.turn = debugSplit.panes.c.last = 90;
          const strange = {order: ["a", "b", "c"], futures: false, run: null}, asked = [], said = [];
          const debugSplitTell = (letter, message) => asked.push([letter, message.turn]), strangeDrawWait = () => 1, strangeHeadlessHolds = () => false;
          const strangeRunOver = (run, note) => said.push(note || run.said || ""), strangeOverNote = () => "over", strangeStep = () => {};
          """ + "".join(function(DEBUGGER, name) for name in ("strangeKept", "strangeEnded", "strangeHolds", "strangeHeldTurn", "strangeAsk")) + """
          const go = (at, end, play = false) => { asked.length = said.length = 0; const run = {at, end, play, asked: null, stop: false, letters: ["a", "b", "c"]};
            strangeAsk(run); const first = [...asked]; for (let step = 0; step < 9 && run.asked !== null; step++) { run.at = run.asked; run.asked = null; strangeAsk(run); } return [first, run.at, said[0] ?? null]; };
          console.log(JSON.stringify([go(112, 110), go(112, 103), go(100, 101), go(100, 107), go(100, 200, true), go(112, 122), go(112, 80)]));""")
        cleared = "Older turns are cleared to save memory, and some worlds no longer have turn {}. This is turn {}, the nearest they all have".format
        both = lambda turn: [["a", turn], ["b", turn]]
        self.assertEqual(out[0], [both(110), 110, ""])
        self.assertEqual(out[1], [both(100), 100, cleared(103, 100)])
        self.assertEqual(out[2], [both(104), 104, cleared(101, 104)])
        self.assertEqual(out[3], [both(104), 108, cleared(107, 108)])
        # Time runs on from one turn they all hold to the next, and past the last as it did.
        self.assertEqual([out[4][0], out[4][2]], [both(104), None])
        self.assertEqual(out[5], [both(113), 121, None])
        # A world whose game was over by then comes back with the rest.
        self.assertEqual(out[6], [[["a", 1], ["b", 1], ["c", 1]], 1, cleared(80, 1)])

    def test_a_future_behind_the_open_turn_predicts_nothing(self):
        said = run("""const strangeFate = () => ({head: "", title: ""}), strangeEndedOn = () => false, strangeSightOf = pane => pane.sight;
          const pane = {turn: 129, numbers: {score: 5}}, debugSplit = {panes: {a: pane}};
          """ + "".join(function(DEBUGGER, name) for name in ("strangeSeesPast", "strangeOutcome", "strangeEndOutcome")) + """
          const told = sight => { pane.sight = sight && {seen: [], ...sight}; return strangeEndOutcome("a").text; };
          console.log(JSON.stringify([told(null), told({turn: 5}), told({turn: 129}), told({turn: 140}),
            told({turn: 129, done: true, seen: [{turn: 129, kind: "won", text: "Rome wins the game"}]})]));""")
        self.assertEqual(said, ["Looking ahead\u2026"] * 3 + ["Not decided by turn 140, no wars so far, no nuclear wars so far",
                                                              "Rome wins, turn 129, no wars, no nuclear wars"])


if __name__ == "__main__":
    unittest.main()

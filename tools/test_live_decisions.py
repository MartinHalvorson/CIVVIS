#!/usr/bin/env python3
"""`live_decisions.py` replays a recorded game as it was played and counts what moved."""

from __future__ import annotations

from contextlib import redirect_stdout
import gzip
import io
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import live_decisions as live

#: A decider that says how many events it has seen, gives up on turn `stop` and has no board on turn `blind`.
DECIDER = """#!{python}
import json, sys
folder = sys.argv[sys.argv.index("--mirror") + 1]
lane = sys.argv[sys.argv.index("--victory") + 1]
for asked in sys.stdin:
    if int(asked) == {stop}:
        sys.exit("the board made no sense")
    if int(asked) == {blind}:
        print(json.dumps({{"orders": [], "note": "{no_board}"}}), flush=True)
        continue
    with open(folder + "/events.jsonl") as log:
        lines = log.readlines()
    seen = len(lines)
    frame = 0 if {stale} else json.loads(lines[-1]).get("frame", 0)
    board = {{"turn": int(asked), "frame": frame}}
    print(json.dumps({{"turn": int(asked), "decision": board, "orders": [
        {{"kind": "order_verified", "subject": seen}},
        {{"kind": "unit", "verb": "MOVE_TO", "subject": 7, "x": seen, "y": 1}},
        {{"kind": "produce", "verb": lane, "subject": 1}}]}}), flush=True)
"""


def row(tag: str, target: str = "science", **changed) -> dict:
    return {"tag": tag, "target": target, "difficulty": "DIFFICULTY_DEITY", "players": 6,
            "turns": 150, "utc": tag, **changed}


def made(commit: str, *orders: list, trouble: str = "") -> dict:
    """A record of one game with a decision a turn."""
    decisions = [[turn, 0, [list(order) for order in turns]] for turn, turns in enumerate(orders, 1)]
    return {"commit": commit, "games": [
        {"game": "g", "lane": "science", "trouble": trouble, "decisions": decisions}]}


MOVE = ("unit", "MOVE_TO", "7", "3", "1")
STAY = ("unit", "FORTIFY", "7", "None", "None")


class TheGames(unittest.TestCase):
    def test_the_newest_long_deity_games_of_each_lane(self):
        rows = [row("a"), row("b"), row("c"), row("d", turns=60), row("e", difficulty="DIFFICULTY_KING"),
                row("f", players=2), row("g", target="culture"), row("h", target=None)]
        self.assertEqual(["g", "c", "b"], [game["tag"] for game in live.newest_games(rows, 2)])

    def test_a_seat_has_the_live_list_and_its_lane_s(self):
        genes = live.live_genes("science")
        self.assertEqual(len(genes), len(set(genes)))
        shared = live.live_genes("no such lane")
        self.assertEqual(shared, genes[:len(shared)])
        self.assertGreater(len(genes), len(shared))


class TheReplay(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = Path(folder.name)
        events = [{"kind": "seat"}, {"kind": "state", "turn": 1}, {"kind": "city"},
                  {"kind": "state", "turn": 2, "frame": 0}, {"kind": "state", "turn": 2, "frame": 1},
                  {"kind": "state", "turn": 400}]
        with gzip.open(self.folder / "science--g.gz", "wt") as log:
            log.writelines(json.dumps(event) + "\n" for event in events)

    def decider(self, stop: int = -1, blind: int = -1, stale: bool = False) -> Path:
        path = self.folder / f"decider{stop}{blind}"
        path.write_text(DECIDER.format(python=sys.executable, stop=stop, blind=blind,
                                       no_board=live.NO_BOARD, stale=stale))
        path.chmod(0o755)
        return path

    def test_each_frame_is_decided_on_what_was_known_then(self):
        game = live.record(self.decider(), self.folder, "new", 1)["games"][0]
        self.assertEqual("", game["trouble"])
        self.assertEqual([[1, 0], [2, 0], [2, 1]], [decision[:2] for decision in game["decisions"]])
        self.assertEqual(["2", "4", "5"], [decision[2][1][3] for decision in game["decisions"]])
        self.assertEqual(["produce", "science"], game["decisions"][0][2][0][:2])

    def test_a_build_that_stops_in_a_game_is_told(self):
        game = live.record(self.decider(stop=2), self.folder, "new", 1)["games"][0]
        self.assertEqual(1, len(game["decisions"]))
        self.assertIn("no answer on turn 2", game["trouble"])
        self.assertIn("the board made no sense", game["trouble"])

    def test_a_build_that_loses_the_board_is_told(self):
        game = live.record(self.decider(blind=2), self.folder, "new", 1)["games"][0]
        self.assertEqual(1, len(game["decisions"]))
        self.assertIn("no board on turn 2", game["trouble"])
        source = (live.REPO / "src/bin/civvis_orders/session.rs").read_text(encoding="utf-8")
        self.assertIn(live.NO_BOARD, source, "the decider words it otherwise now")

    def test_the_answer_must_match_the_board_and_supply_orders(self):
        board = {"turn": 1, "frame": 0}
        reply = {"turn": 1, "decision": board, "orders": []}
        self.assertEqual("", live.answer_error({"orders": []}, 1, 0))  # Older server.
        self.assertEqual("", live.answer_error(reply, 1, 0, require_trace=True))
        for key in ("decision", "turn"):
            partial = reply.copy()
            del partial[key]
            self.assertEqual("", live.answer_error(partial, 1, 0))
            self.assertIn("missing decision trace", live.answer_error(partial, 1, 0, require_trace=True))
        self.assertTrue(live.answer_error(None, 1, 0))
        self.assertTrue(live.answer_error(reply | {"note": live.NO_BOARD + " on replan"}, 1, 0))
        for change in ({"turn": True}, {"turn": 1.0}, {"decision": {"turn": True, "frame": 0}},
                       {"decision": {"turn": 1, "frame": False}}, {"decision": {"turn": 1, "frame": 0.0}},
                       {"turn": 2}, {"decision": {"turn": 2, "frame": 0}},
                       {"decision": {"turn": 1, "frame": 1}}, {"decision": None},
                       {"orders": None}, {"orders": [42]}):
            with self.subTest(change=change):
                self.assertTrue(live.answer_error(reply | change, 1, 0))

    def test_the_opening_board_cannot_answer_a_replan(self):
        game = live.record(self.decider(stale=True), self.folder, "new", 1)["games"][0]
        self.assertIn("2.1", game["trouble"])
        self.assertEqual(2, len(game["decisions"]))

    def test_a_duplicate_last_answer_is_not_a_complete_replay(self):
        worker = self.decider()
        with worker.open("a") as source:
            source.write("print('{}')\n")
        game = live.record(worker, self.folder, "new", 1)["games"][0]
        self.assertIn("extra", game["trouble"])

    def test_a_panic_is_named_and_not_the_line_after_it(self):
        said = ("warming up\n\nthread 'main' panicked at src/game/pathfinding.rs:2306:13:\n"
                "assertion failed: the two agree\nnote: run with `RUST_BACKTRACE=1` environment variable\n")
        self.assertEqual("thread 'main' panicked at src/game/pathfinding.rs:2306:13: assertion failed: the two agree",
                         live.why_it_ended(said))
        self.assertEqual("no such gene", live.why_it_ended("reading\nno such gene\n\n"))
        self.assertEqual("", live.why_it_ended(""))

    def test_no_games_is_no_record(self):
        with self.assertRaises(SystemExit):
            live.record(self.decider(), self.folder / "nowhere", "new", 1)


class TheCount(unittest.TestCase):
    def test_neither_end_of_a_replay_can_silently_disappear(self):
        old = made("old", [MOVE], [MOVE])
        for other in (made("new"), made("new", [STAY]), made("new", [STAY], [MOVE], [MOVE])):
            with self.subTest(game=other):
                result = live.compare(old, other)
                self.assertEqual((0, 0, 0), (result["games"], result["decisions"], result["changed"]))
                self.assertEqual("g", result["trouble"][0][0])
                self.assertIn(result["trouble"][0][1], live.report(result))

    def test_shifted_turns_and_replans_cannot_count_as_equal_orders(self):
        for board in ([3, 0], [2, 1]):
            new = made("new", [STAY], [MOVE])
            new["games"][0]["decisions"][1][:2] = board
            result = live.compare(made("old", [MOVE], [MOVE]), new)
            self.assertTrue(result["trouble"])
            self.assertEqual((0, 0), (result["decisions"], result["changed"]))
            self.assertIn("2.0", live.report(result))

    def test_an_empty_first_record_preserves_the_reason_for_failure(self):
        for why in ("", "worker exited before the opening"):
            result = live.compare({"commit": "", "games": []}, made("new", trouble=why))
            self.assertEqual([("g", why or "no decisions")], result["trouble"])
            self.assertIn("failed", live.line_of(result))
            self.assertIn(why or "no decisions", live.report(result))

    def test_a_decision_with_no_orders_still_counts(self):
        result = live.compare(made("old", []), made("new", []))
        self.assertEqual((1, 1, 0), (result["games"], result["decisions"], result["changed"]))
        self.assertEqual([], result["trouble"])

    def test_a_moved_order_is_counted_once_and_shown(self):
        result = live.compare(made("old", [MOVE], [MOVE, STAY]), made("new", [MOVE], [MOVE, MOVE]))
        self.assertEqual((1, 2), (result["changed"], result["decisions"]))
        self.assertEqual({"-unit:FORTIFY": 1, "+unit:MOVE_TO": 1}, dict(result["kinds"]))
        self.assertEqual("1 of 2 recorded live decisions differ from old", live.line_of(result))
        self.assertIn("| `g` | 2.0 | unit FORTIFY 7 | unit MOVE_TO 7 (3, 1) |", live.report(result))

    def test_a_game_the_older_record_lacks_is_left_out(self):
        result = live.compare({"commit": "", "games": []}, made("new", [MOVE]))
        self.assertEqual((0, 0), (result["games"], result["decisions"]))
        self.assertIn("First record", live.line_of(result))

    def test_a_failed_game_and_a_new_game_do_not_hide_a_later_change(self):
        new = made("new", [STAY])
        template = new["games"][0]
        new["games"][:0] = [dict(template, game="lost", trouble="no board"),
                            dict(template, game="recent")]
        result = live.compare(made("old", [MOVE]), new)
        self.assertEqual([("lost", "no board")], result["trouble"])
        self.assertEqual((1, 1, 1), (result["games"], result["decisions"], result["changed"]))

    def test_a_stop_fails_the_check(self):
        with tempfile.TemporaryDirectory() as folder:
            new = Path(folder) / "new.gz"
            for trouble, status in (("exit 101", 1), ("", 0)):
                with gzip.open(new, "wt") as sink:
                    json.dump(made("new", [MOVE], trouble=trouble), sink)
                with redirect_stdout(io.StringIO()):
                    self.assertEqual(status, live.main(["compare", str(Path(folder) / "none.gz"), str(new)]))


class TheNote(unittest.TestCase):
    def published(self, changed: int) -> list:
        calls = []

        def answer(*words, body=None):
            calls.append((words[0], body))
            if "/compare/" in words[0]:
                return {"commits": [{"sha": sha, "commit": {"message": f"{sha} (#{number})\n\nmore (#1)"}}
                                    for sha, number in (("engine", 11), ("page", 12), ("crate", 13))]}
            names = {"engine": "src/game.rs", "crate": "crates/civvis-rules/src/rules.rs"}
            return {"files": [{"filename": names.get(words[0].rsplit("/", 1)[1], "web/a.js")}]}
        turns = [[MOVE]] * 200
        result = live.compare(made("old", *turns), made("new", *([[STAY]] * changed + turns[changed:])))
        with mock.patch.object(live, "gh", answer), mock.patch.object(live, "repository_slug", return_value="o/r"):
            live.publish(result, "https://run")
        return calls

    def test_the_commit_always_has_its_count(self):
        (path, body), = self.published(1)
        self.assertEqual("repos/o/r/statuses/new", path)
        self.assertEqual(("success", "live-decisions"), (body["state"], body["context"]))
        self.assertIn("1 of 200", body["description"])

    def test_the_pull_requests_hear_of_a_hundredth(self):
        told = [(path, body) for path, body in self.published(2) if path.endswith("/comments")]
        self.assertEqual(["repos/o/r/issues/11/comments", "repos/o/r/issues/13/comments"],
                         [path for path, _ in told])
        self.assertIn("**2 of 200 recorded live decisions changed**", told[0][1]["body"])


if __name__ == "__main__":
    unittest.main()

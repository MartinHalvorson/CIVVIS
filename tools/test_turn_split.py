#!/usr/bin/env python3
"""Where a turn goes at the controls of Civilization VI (`turn_split`)."""

from __future__ import annotations

import json
import pathlib
import sys
import unittest

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import turn_split  # noqa: E402

ROOT = pathlib.Path(__file__).resolve().parent.parent


def recording(*events: tuple) -> bytes:
    """Rows as the harness writes them: the kind, the second, the turn, the frame."""
    lines = []
    for kind, second, turn, *frame in events:
        # `map_view` is the harness's own row; the rest are the control mod's.
        row = {"kind": kind, **({} if kind == "map_view" else {"ctx": "agent"}), "turn": turn, "utc": f"2026-12-22T10:{int(second) // 60:02d}:{second % 60:06.3f}Z"}
        lines.append(json.dumps({**row, **({"frame": frame[0]} if frame else {})}))
    return "\n".join(lines).encode()


TURN = (
    ("end_turn_wait", 10.0, 80),
    ("moves_restored", 12.5, 81),
    ("state", 12.6, 81), ("orders", 12.8, 81, 0),
    ("host_move", 12.9, 81),
    ("state", 13.0, 81, 1), ("orders", 13.1, 81, 1),
    ("mirror_caught_up", 14.0, 81),
    ("end_turn_wait", 14.0, 81),
)


class Turns(unittest.TestCase):
    def split(self, *events) -> dict:
        return {turn: tuple(round(part, 3) for part in parts) for turn, parts in turn_split.turns(turn_split.rows(recording(*events))).items()}

    def test_a_turn_is_the_other_seats_then_the_orders_and_the_deciding(self):
        self.assertEqual(turn_split.PARTS, ("others", "orders", "deciding"))
        # 2.5 s to our moves back; 1.5 s more, of which 0.2 and 0.1 deciding.
        self.assertEqual(self.split(*TURN), {81: (2.5, 1.2, 0.3)})

    def test_the_other_seats_play_while_the_end_of_our_turn_goes_untold(self):
        """`end_turn_wait` came 0.9 s after the mod's last row in turns 2 to
        10, and the other seats then took 0.05 s: they had been playing."""
        late = (("orders", 9.0, 80, 0), *TURN[:-1], ("map_view", 14.4, 81), ("turn_retry_settled", 14.6, 81), ("end_turn_wait", 15.0, 81),
                ("moves_restored", 15.1, 82), ("state", 15.2, 82), ("orders", 15.3, 82), ("end_turn_wait", 15.3, 82))
        self.assertEqual(self.split(*late), {81: (3.5, 1.2, 0.3), 82: (1.1, 0.1, 0.1)})

    def test_a_turn_without_its_beginning_is_left_out(self):
        self.assertEqual(self.split(*TURN[1:]), {})
        # A game reloaded two turns back does not make a turn of the gap.
        self.assertEqual(self.split(("end_turn_wait", 1.0, 78), *TURN[1:]), {})

    def test_a_turn_with_no_unit_to_wait_for_begins_at_its_first_board(self):
        self.assertEqual(self.split(TURN[0], *TURN[2:]), {81: (2.6, 1.1, 0.3)})

    def test_a_board_that_was_never_answered_is_not_deciding(self):
        self.assertEqual(self.split(*TURN[:3], *TURN[4:]), {81: (2.5, 1.4, 0.1)})

    def test_a_line_that_cannot_be_read_costs_only_itself(self):
        text = recording(*TURN) + b'\n{"kind": "state", "turn": \n{"kind": "orders"}\n[1, "kind", "state"]\n'
        self.assertEqual(len(turn_split.rows(text)), sum(kind in turn_split.KINDS for kind, *_ in TURN))


class Figures(unittest.TestCase):
    def test_each_game_counts_once_and_a_stretch_needs_its_games(self):
        long = {turn: (3.0, 1.0, 0.5) for turn in range(2, 101)}
        short = {turn: (1.0, 1.0, 0.1) for turn in range(2, 41)}
        few = turn_split.MIN_GAMES - 1
        read = turn_split.split([long] * few + [short] + [{}])
        self.assertEqual((read["games"], read["turns"]), (few + 1, few * 99 + 39))
        self.assertEqual(read["a_turn"], [2.9, 1.0, 0.48])
        # The short game played fifteen of the turns from 26 to 50, over half.
        self.assertEqual([(row["from"], row["to"], row["games"]) for row in read["stretches"]], [(1, 25, few + 1), (26, 50, few + 1)])

    def test_each_rival_is_read_on_the_newest_games_of_every_level(self):
        turns, most, least = turn_split.RIVAL_TURNS, turn_split.RIVAL_GAMES, turn_split.RIVAL_LEAST
        def games(mod: str, level: int, count: int, **more) -> list[dict]:
            return [{"mod": mod, "level": level, "day": f"2026-12-{day:02d}", "tags": [f"{mod}-{level}-{day}"], "clocked": True, "turns": turns + 20, **more}
                    for day in range(1, count + 1)]
        # Most games against the game's own AI were at the top level, which is
        # slower; the levels count alike.
        held = games("", 8, most + 9) + games("", 4, least) + games("rhai-5", 8, least) + games("rhai-5", 4, least) + games("rhai-5", 5, least) + games("ai-plus", 8, least)
        odd = [{**games("", 4, 1)[0], "tags": ["a", "b"]}, *games("rhai", 8, 1, turns=turns - 1), *games("rhai", 4, 1, clocked=False), {**games("rhai", 4, 1)[0], "level": None}]
        faced = turn_split.faced(sorted(held + odd, key=lambda game: game["day"]))
        self.assertEqual({mod: {level: len(of) for level, of in levels.items()} for mod, levels in faced.items()},
                         {"": {8: most, 4: least}, "rhai-5": {8: least, 4: least, 5: least}, "ai-plus": {8: least}})
        self.assertEqual(faced[""][8][0], (f"-8-{most + 9}", f"2026-12-{most + 9}"))
        others = {("", 8): 3.0, ("", 4): 1.0, ("rhai-5", 8): 5.0, ("rhai-5", 4): 3.0, ("rhai-5", 5): 90.0, ("ai-plus", 8): 2.0}
        # The turns past the last one read are slower, and not read.
        read = {tag: {turn: (others[mod, level] if turn <= turns else 99.0, 1.0, 0.5) for turn in range(2, turns + 21)}
                for mod, levels in faced.items() for level, of in levels.items() for tag, _ in of}
        said = turn_split.by_rival(faced, read)
        # A rival of one level cannot be read beside the rest, and only the
        # levels they share count.
        self.assertEqual([(row["mod"], row["games"], row["levels"], row["a_turn"]) for row in said],
                         [("", most + least, [4, 8], [2.0, 1.0, 0.5]), ("rhai-5", 2 * least, [4, 8], [4.0, 1.0, 0.5])])
        # A game whose recording lost its beginning does not count, and a level
        # one rival lacks the games of is read for none.
        read.update({tag: {turn: (1.0, 1.0, 0.5) for turn in range(100, turns)} for tag, _ in faced["rhai-5"][4]})
        self.assertEqual([(row["mod"], row["levels"]) for row in turn_split.by_rival(faced, read)], [("", [8]), ("rhai-5", [8])])
        self.assertEqual(turn_split.by_rival({}, {}), [])

    def test_the_committed_reading_is_whole(self):
        read = json.loads((ROOT / turn_split.OUT).read_text(encoding="utf-8"))
        self.assertEqual(tuple(read["parts"]), turn_split.PARTS)
        self.assertRegex(read["taken"], r"^\d{4}-\d\d-\d\d$")
        self.assertLessEqual(read["from"], read["to"])
        self.assertGreaterEqual(min(row["games"] for row in read["stretches"]), turn_split.MIN_GAMES)
        written = [f"{seconds:.2f}" for seconds in read["a_turn"]]
        table = (ROOT / "docs/CONTROL_GAME_TIME.md").read_text(encoding="utf-8").split("## Where a turn goes")[1].split("## How it")[0]
        for seconds in written:
            self.assertIn(f"| {seconds} |", table)
        self.assertIn(f"on {read['games']} games", table.replace("\n", " "))
        for row in read["rivals"]:
            self.assertIn(" | ".join(["", str(row["games"]), *(f"{seconds:.2f}" for seconds in row["a_turn"]), ""]).strip(), table)
        self.assertIn("", [row["mod"] for row in read["rivals"]])


if __name__ == "__main__":
    unittest.main()

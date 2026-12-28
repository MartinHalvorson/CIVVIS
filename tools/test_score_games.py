"""tools/score_games.py on small made-up rows files."""

from __future__ import annotations

import contextlib
import io
import json
import tempfile
import unittest
from pathlib import Path

import score_games

DUEL = {
    "kind": "header", "players": 2, "difficulty": "king", "rival_chairs": 1,
    "rival_mod": "rhai-5-live", "target_mix": "domination",
}
SIX = {
    "kind": "header", "players": 6, "difficulty": "deity", "rival_chairs": 5,
    "rival_mod": "rhai-5-live", "target_mix": "diplomatic",
}


def mark(production: float, turn: int = 125, **more) -> dict:
    return {"turn": turn, "alive": True, "cities": 5, "production": production, **more}


def game(seed: int, ours: dict | None, theirs: list[dict], *, land=(1.0,), **result) -> list[dict]:
    """The rows of one map: our seat's, then the rivals'."""
    shared = {"seed": seed, "turn": 125, "victory": "", **result}
    return [
        {"kind": "game", "starting_land": list(land), "trace": [ours] if ours else [], **shared},
        *({"kind": "rival", "trace": [board], **shared} for board in theirs),
    ]


class ScoreGames(unittest.TestCase):
    def setUp(self) -> None:
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = Path(folder.name)
        self.models = json.loads(score_games.WEIGHTS.read_text())

    def file(self, name: str, header: dict, *games: list[dict]) -> str:
        path = self.folder / name
        rows = [header, *(row for rows in games for row in rows)]
        path.write_text("".join(json.dumps(row) + "\n" for row in rows))
        return str(path)

    def scores(self, path: str, turn: int | None = None) -> dict[int, float]:
        found = score_games.scores(path, turn, self.models)[2]
        return {seed: score for seed, (score, _) in found.items()}

    def test_every_frozen_model_weighs_exactly_the_facts_its_table_reads(self) -> None:
        for name, header, rivals in (("duel", DUEL, 1), ("six", SIX, 5)):
            facts = score_games.TABLES[name]["facts"](header, mark(100), [mark(100)] * rivals)
            for turn, weights in self.models[name]["weights"].items():
                self.assertEqual(set(weights), set(facts), f"{name} at {turn}")
            self.assertIn(str(self.models[name]["turn"]), self.models[name]["weights"])

    def test_a_game_left_early_scores_as_the_whole_one_does_at_that_turn(self) -> None:
        boards = mark(150), [mark(120)]
        left = self.file("left.jsonl", {**DUEL, "stop_at": 125}, game(1, *boards))
        whole = self.file("whole.jsonl", DUEL, game(1, *boards, turn=190, victory="domination"))
        self.assertEqual(self.scores(left), self.scores(whole))

    def test_the_better_board_scores_higher(self) -> None:
        path = self.file(
            "rows.jsonl", DUEL, game(1, mark(80), [mark(160)]), game(2, mark(160), [mark(80)])
        )
        found = self.scores(path)
        self.assertLess(found[1], 0.5)
        self.assertGreater(found[2], 0.5)

    def test_a_game_that_is_over_counts_as_its_result_and_a_dead_seat_as_none(self) -> None:
        over = {"turn": 99, "victory": "domination"}
        path = self.file(
            "duel.jsonl", DUEL,
            game(1, None, [mark(100, turn=80)], win=True, **over),
            game(2, None, [mark(100, turn=80)], win=False, **over),
        )
        self.assertEqual(self.scores(path), {1: 1.0, 2: 0.0})
        dead = mark(0, turn=150)
        dead.update(alive=False, cities=0)
        path = self.file("six.jsonl", SIX, game(3, dead, [mark(100, turn=150)] * 5, turn=200))
        self.assertEqual(self.scores(path), {3: 0.0})

    def test_a_seed_that_became_another_map_is_not_a_pair(self) -> None:
        base = {1: (0.4, (1.0,)), 2: (0.4, (1.0,)), 3: (0.4, (1.0,))}
        ours = {1: (0.5, (1.0,)), 2: (0.9, (2.0,)), 4: (0.9, (1.0,))}
        gains, moved = score_games.compare(ours, base)
        self.assertEqual((len(gains), moved), (1, 1))
        self.assertAlmostEqual(gains[0], 0.1)

    def test_it_refuses_what_no_model_was_fitted_on(self) -> None:
        rows = game(1, mark(100), [mark(100)])
        for name, header, turn in (
            ("deity", {**DUEL, "difficulty": "deity"}, None),
            ("other rival", {**DUEL, "rival_mod": ""}, None),
            ("other turn", DUEL, 60),
            ("left before it", {**DUEL, "stop_at": 100}, 125),
        ):
            with self.subTest(name), self.assertRaises(SystemExit):
                self.scores(self.file("rows.jsonl", header, rows), turn)

    def test_incomplete_or_mixed_rows_do_not_become_wins_or_losses(self) -> None:
        rows = game(1, mark(100), [mark(100)])
        for bad in (rows[:1], rows + [{**DUEL, "stop_at": 125}],
                    game(1, mark(100), [mark(100, turn=75)]),
                    game(1, mark(100, turn=75), [mark(100)])):
            with self.subTest(rows=bad), self.assertRaises(SystemExit):
                self.scores(self.file("partial", DUEL, bad))

    def test_a_pair_needs_known_starting_land(self) -> None:
        self.assertEqual(score_games.compare({1: (0.6, ())}, {1: (0.2, ())}), ([], 1))

    def test_the_paired_gain_is_printed_with_its_error(self) -> None:
        maps = range(40)
        base = self.file(
            "base.jsonl", DUEL, *(game(seed, mark(100 + seed), [mark(120)]) for seed in maps)
        )
        ours = self.file(
            "ours.jsonl", DUEL, *(game(seed, mark(120 + seed), [mark(120)]) for seed in maps)
        )
        said = io.StringIO()
        with contextlib.redirect_stdout(said):
            self.assertEqual(score_games.main([ours, "--against", base]), 0)
        self.assertRegex(said.getvalue(), r"gain on 40 maps: \+\d+\.\d ± \d\.\d points, z \+")

    def test_a_fit_learns_which_side_wins(self) -> None:
        games = [
            game(seed, mark(100 + 3 * (seed % 30)), [mark(145)],
                 turn=200, victory="domination", win=(seed % 30) + (seed % 7) > 17)
            for seed in range(300)
        ]
        with contextlib.redirect_stderr(io.StringIO()):
            weights = score_games.fit_files([self.file("rows.jsonl", DUEL, *games)], 125, 1000)
        low, high = (
            score_games.chance(weights, score_games.duel_facts(DUEL, mark(p), [mark(145)]))
            for p in (105, 185)
        )
        self.assertLess(low, 0.2)
        self.assertGreater(high, 0.8)


if __name__ == "__main__":
    unittest.main()

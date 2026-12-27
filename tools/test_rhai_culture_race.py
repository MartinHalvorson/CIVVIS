"""The Culture race tool reads how near a rival is to a Culture victory, live and simulated."""

from __future__ import annotations

import contextlib
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import rhai_culture_race as race  # noqa: E402


def _rival(visitors: int, needs: int, tourism: float = 10.0, cities: int = 5) -> dict:
    return {"foreign_tourists": visitors, "culture_tourists_required": needs, "tourism": tourism,
            "public_stats": {"city_count": cities}}


def _frame(turn: int, rivals: list[dict]) -> dict:
    return {"kind": "state", "turn": turn, "rivals": rivals}


def _game(tag: str, frames: list[dict], whole: bool = True) -> dict:
    return {"tag": tag, "width": 74, "whole": whole, "frames": frames}


def _sample(turn: int, *, foreign: int = 0, domestic: int = 0, tourism: float = 0.0,
            alive: bool = True) -> dict:
    return {"turn": turn, "alive": alive, "foreign": foreign, "domestic": domestic, "tourism": tourism}


def _rows(path: Path, seed: int, ours: dict, rivals: list[list[dict]]) -> None:
    with path.open("a") as handle:
        handle.write(json.dumps({"kind": "header"}) + "\n")
        handle.write(json.dumps({"kind": "game", "seed": seed, **ours}) + "\n")
        for trace in rivals:
            handle.write(json.dumps({"kind": "rival", "seed": seed, "trace": trace}) + "\n")


class Live(unittest.TestCase):
    def test_the_share_is_the_nearest_rivals(self):
        frame = _frame(100, [_rival(10, 100), _rival(30, 60), {"foreign_tourists": 99}])
        self.assertAlmostEqual(race.live_share(frame), 0.5)
        self.assertIsNone(race.live_share(_frame(100, [{"foreign_tourists": 4}])),
                          "a rival with no count of the visitors it needs is not in the race")
        self.assertIsNone(race.live_share(_frame(100, [])))

    def test_only_a_rivals_culture_victory_counts(self):
        culture = {"kind": "victory", "victory": 3, "victory_type": "VICTORY_CULTURE", "won": False,
                   "turn": 126}
        self.assertEqual(race.rival_culture_win(culture), 126)
        self.assertIsNone(race.rival_culture_win({**culture, "won": True}), "ours")
        self.assertIsNone(race.rival_culture_win({**culture, "victory": 5, "victory_type": "VICTORY_TECHNOLOGY"}))
        self.assertIsNone(race.rival_culture_win({"kind": "defeat", "turn": 80}))
        self.assertIsNone(race.rival_culture_win(None))

    def test_the_race_reads_whole_games_at_the_marks(self):
        games = [
            _game("a", [_frame(99, [_rival(50, 50)]), _frame(100, [_rival(10, 40, tourism=30.0)]),
                        _frame(125, [_rival(30, 60, tourism=90.0), _rival(5, 60, tourism=10.0, cities=0)])]),
            _game("b", [_frame(100, [_rival(1, 10, tourism=4.0)])]),
            _game("late", [_frame(100, [_rival(9, 10)])], whole=False),
        ]
        ended = {"a": {"kind": "victory", "victory": 3, "won": False, "turn": 143},
                 "b": {"kind": "defeat", "turn": 101}}
        read = race.live_race(games, ended)
        self.assertEqual((read["games"], read["wins"]), (2, [143]))
        self.assertEqual(read["shares"][100], [0.25, 0.1])
        self.assertEqual(read["shares"][125], [0.5])
        self.assertEqual(read["tourism"][100], [30.0, 4.0])
        self.assertEqual(read["tourism"][125], [90.0], "a rival with no city to show is not counted")
        self.assertAlmostEqual(race.won_by(read, 125), 0.0)
        self.assertAlmostEqual(race.won_by(read, 150), 50.0)
        self.assertAlmostEqual(race.won_by(read, None), 50.0)

    def test_an_outcome_is_the_last_parts(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for name, outcome in (("game-1", {"kind": "defeat"}), ("game-1-cont1", {"kind": "victory"}),
                                  ("game-2", {"kind": "victory", "victory": 3})):
                run = root / "runs" / name
                run.mkdir(parents=True)
                (run / "summary.json").write_text(json.dumps({"outcome": outcome}))
            (root / "runs" / "broken").mkdir()
            found = race.outcomes(root)
        self.assertEqual(found, {"game-1": {"kind": "victory"}, "game-2": {"kind": "victory", "victory": 3}})


class Simulated(unittest.TestCase):
    def test_a_rival_needs_more_than_the_most_domestic_tourists_of_the_others(self):
        seats = [(True, _sample(100, domestic=19)), (False, _sample(100, foreign=10, domestic=80)),
                 (False, _sample(100, foreign=2, domestic=39))]
        # The first rival needs 40 (the second rival's 39 and one more), the second 81.
        self.assertAlmostEqual(race.simulated_share(seats), 0.25)
        self.assertIsNone(race.simulated_share([(True, _sample(100, domestic=5))]), "no rival left")

    def test_rows_are_read_while_our_seat_lives(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "rows.jsonl"
            _rows(path, 1, {"win": False, "victory": "culture", "alive": True, "turn": 140,
                            "trace": [_sample(100, domestic=9), _sample(125, domestic=9)]},
                  [[_sample(100, foreign=5, domestic=50, tourism=40.0), _sample(125, foreign=8, tourism=60.0)],
                   [_sample(100, foreign=1, domestic=30, tourism=20.0), _sample(125, alive=False)]])
            # Our seat dies before turn 125 and a rival wins on Culture afterwards: live, that
            # game ended at the death.
            _rows(path, 2, {"win": False, "victory": "culture", "alive": False, "turn": 180,
                            "trace": [_sample(100, domestic=4), _sample(125, alive=False)]},
                  [[_sample(100, foreign=3, domestic=10, tourism=10.0), _sample(125, foreign=90, tourism=99.0)],
                   [_sample(100, foreign=0, domestic=5, tourism=0.0), _sample(125, domestic=5)]])
            _rows(path, 3, {"win": True, "victory": "diplomatic", "alive": True, "turn": 152,
                            "trace": [_sample(100, domestic=1)]}, [[_sample(100, foreign=1, domestic=1)]])
            read = race.row_race([path])
        self.assertEqual((read["games"], read["wins"]), (3, [140]))
        # Game 1: 5 of 31 and 1 of 51. Game 2: 3 of 6 and 0 of 11. Game 3: 1 of 2.
        self.assertEqual([round(share, 3) for share in read["shares"][100]], [round(5 / 31, 3), 0.5, 0.5])
        self.assertEqual([round(share, 3) for share in read["shares"][125]], [0.8],
                         "game 1's living rival against our 9; game 2 is over")
        self.assertEqual(read["tourism"][100], [40.0, 20.0, 10.0, 0.0, 0.0])
        self.assertEqual(read["tourism"][125], [60.0, 99.0, 0.0], "living rivals, whatever became of us")


class Printed(unittest.TestCase):
    def test_quartiles(self):
        self.assertIsNone(race.quartiles([]))
        self.assertEqual(race.quartiles([0.4, 0.1, 0.2, 0.3]), (0.2, 0.25, 0.4))

    def test_the_report_names_the_wins_and_the_share(self):
        read = {"games": 4, "wins": [109, 160], "shares": {100: [0.1, 0.2, 0.3, 0.6], 125: []},
                "tourism": {100: [10.0, 30.0], 125: []}}
        lines = race.render("Live", read)
        self.assertIn("4 games, a rival won on Culture in 2", lines[0])
        self.assertIn("25% / 25% / 50% / 50%", lines[0])
        self.assertEqual(len(lines), 2, "a mark no game reached is left out")
        self.assertIn(" 20 /  25 /  60% of the visitors it needs", lines[1])
        self.assertIn("half or more in  25% of games", lines[1])
        self.assertIn("20.0 Tourism a turn", lines[1])

    def test_it_runs_on_an_empty_ledger_and_a_batch(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "rows.jsonl"
            _rows(path, 1, {"win": False, "victory": "science", "alive": True, "turn": 170,
                            "trace": [_sample(100, domestic=9)]}, [[_sample(100, foreign=5, domestic=50)]])
            wrote = Path(tmp) / "out.json"
            printed = io.StringIO()
            with contextlib.redirect_stdout(printed):
                code = race.main(["--root", str(Path(tmp) / "ledger"), "--rows", str(path),
                                  "--json", str(wrote)])
            self.assertEqual(code, 0)
            self.assertIn("Simulated: 1 games, a rival won on Culture in 0", printed.getvalue())
            self.assertEqual(json.loads(wrote.read_text())["simulated"]["shares"]["100"], [0.5])


if __name__ == "__main__":
    unittest.main()

"""The self-play benchmark hour: what the tournament finishes in an hour.

Operator 2026-11-24: "we should be benchmarking civvis self-play tournament
games as well. maybe every 6 hrs or so we can do 1 hr of civvis self-play
games on this machine". `tools/self_play_hour.py` watches the tournament the
continuous batch scheduler plays, reads the games it finished between two
lengths of its rows file, and adds the reading to the `ledger` branch. These
hold which games an hour counts, what the reading says of them, and that a
reading reaches the branch beside the verification games' results without
disturbing them.
"""

from __future__ import annotations

import io
import json
import os
import plistlib
import subprocess
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))

import civ6_ladder  # noqa: E402
import self_play_hold  # noqa: E402
import self_play_hour  # noqa: E402

BATCH = "20261123T202653Z-b999"
NEXT = "20261124T181500Z-c0de"
COMMIT = "6126321f33c9c391c2ae2e9668f9cdbcd607c061"

#: An identity for the commits the tests make, so they do not depend on the
#: machine's own.
IDENTITY = {
    "GIT_AUTHOR_NAME": "test", "GIT_AUTHOR_EMAIL": "test@example.invalid",
    "GIT_COMMITTER_NAME": "test", "GIT_COMMITTER_EMAIL": "test@example.invalid",
}


def seats(seed: int, secs: float, cpu: float | None = 40.0, turn: int = 200, victory: str = "science") -> str:
    """A finished game as the gene screen writes it: a row per seat, each
    with the game's whole wall time, written in one piece."""
    rows = []
    for seat in range(6):
        row = {"kind": "game", "seed": seed, "seat": seat, "secs": secs, "turn": turn, "victory": victory}
        if cpu is not None:
            row["cpu_secs"] = cpu
        rows.append(json.dumps(row))
    return "\n".join(rows) + "\n"


class Tournament:
    """A scheduler's state directory, as much of it as an hour reads."""

    def __init__(self, root: Path) -> None:
        self.root = root
        self.play(BATCH)

    def rows(self, batch: str) -> Path:
        return self.root / "batches" / batch / self_play_hour.ROWS

    def play(self, batch: str, **governor) -> None:
        """The scheduler says it is playing `batch`."""
        self.rows(batch).parent.mkdir(parents=True, exist_ok=True)
        if not self.rows(batch).exists():
            self.rows(batch).write_text(json.dumps({"kind": "header", "players": 6}) + "\n", encoding="utf-8")
        seen = {"workers": 14, "workers_running": 4, "games_cores": 3.9, "host_busy_percent": 41.0, "on_battery": False, **governor}
        (self.root / "status.json").write_text(json.dumps({"batch": batch, "source_commit": COMMIT, "governor": seen}), encoding="utf-8")

    def finish(self, batch: str, text: str) -> None:
        with self.rows(batch).open("a", encoding="utf-8") as out:
            out.write(text)


class TheGamesOfAnHour(unittest.TestCase):
    def setUp(self) -> None:
        self.scratch = tempfile.TemporaryDirectory()
        self.addCleanup(self.scratch.cleanup)
        self.state = Path(self.scratch.name)
        self.tournament = Tournament(self.state)

    def test_they_are_the_rows_written_between_two_marks_a_game_per_seed(self):
        self.tournament.finish(BATCH, seats(1, 90.0))  # before the hour
        start = self_play_hour.mark(self.state, now=1000.0)
        self.tournament.finish(BATCH, seats(2, 60.0, cpu=30.0, turn=150, victory="culture") + seats(3, 600.0, cpu=45.0))
        end = self_play_hour.mark(self.state, now=4600.0)
        self.tournament.finish(BATCH, seats(4, 75.0))  # after it
        games = self_play_hour.finished(self.state, start, end)
        self.assertEqual(games, [
            {"secs": 60.0, "cpu_secs": 30.0, "turn": 150, "victory": "culture"},
            {"secs": 600.0, "cpu_secs": 45.0, "turn": 200, "victory": "science"},
        ])
        self.assertEqual((start["batch"], start["commit"], end["at"] - start["at"]), (BATCH, COMMIT, 3600.0))

    def test_an_hour_in_which_nothing_finished_has_no_games(self):
        start = self_play_hour.mark(self.state, now=0.0)
        self.assertEqual(self_play_hour.finished(self.state, start, self_play_hour.mark(self.state, now=3600.0)), [])

    def test_a_batch_cut_during_the_hour_is_read_across_the_cut(self):
        start = self_play_hour.mark(self.state, now=0.0)
        self.tournament.finish(BATCH, seats(2, 60.0))
        # The batch is cut; one is played whole in between; a third begins.
        between = "20261124T170000Z-aaaa"
        self.tournament.play(between)
        self.tournament.finish(between, seats(2, 70.0))  # the same seed in another batch is another game
        self.tournament.play(NEXT)
        self.tournament.finish(NEXT, seats(9, 80.0))
        end = self_play_hour.mark(self.state, now=3600.0)
        self.tournament.finish(NEXT, seats(10, 85.0))
        self.assertEqual([game["secs"] for game in self_play_hour.finished(self.state, start, end)], [60.0, 70.0, 80.0])
        self.assertEqual(end["batch"], NEXT)

    def test_half_a_line_is_never_read_as_a_game(self):
        self.tournament.finish(BATCH, seats(1, 90.0))
        # The mark lands while a game's rows are being written...
        whole, half = seats(2, 60.0), seats(3, 70.0)
        self.tournament.finish(BATCH, whole[:40])
        start = self_play_hour.mark(self.state, now=0.0)
        self.tournament.finish(BATCH, whole[40:] + half[:50])
        end = self_play_hour.mark(self.state, now=3600.0)
        # ...so the game it cut is counted from its next whole row, and the
        # one still being written at the end is left for the next hour.
        self.assertEqual([game["secs"] for game in self_play_hour.finished(self.state, start, end)], [60.0])
        later = self_play_hour.mark(self.state, now=3600.0)
        self.tournament.finish(BATCH, half[50:])
        again = self_play_hour.finished(self.state, later, self_play_hour.mark(self.state, now=7200.0))
        self.assertEqual([game["secs"] for game in again], [70.0])

    def test_a_row_that_is_not_a_timed_game_is_left_out(self):
        start = self_play_hour.mark(self.state, now=0.0)
        odd = [
            {"kind": "header"}, {"kind": "game", "seed": 5, "secs": 0, "turn": 100}, {"kind": "game", "seed": 6, "secs": 50.0, "turn": 0},
            {"kind": "game", "seed": 7, "secs": True, "turn": 100}, {"kind": "game", "seed": 8, "secs": float("nan"), "turn": 100}, [1, 2],
        ]
        self.tournament.finish(BATCH, "not json\n" + "".join(json.dumps(row) + "\n" for row in odd) + seats(9, 80.0, cpu=None))
        games = self_play_hour.finished(self.state, start, self_play_hour.mark(self.state, now=3600.0))
        # A build from before rows carried the processor's clock still has its game.
        self.assertEqual(games, [{"secs": 80.0, "cpu_secs": None, "turn": 200, "victory": "science"}])

    def test_a_directory_that_is_no_tournament_s_is_refused(self):
        with tempfile.TemporaryDirectory() as empty:
            with self.assertRaises(RuntimeError):
                self_play_hour.mark(Path(empty))
        (self.state / "status.json").write_text("{half", encoding="utf-8")
        self.assertEqual(self_play_hour.status(self.state), {})


class TheChartsOfAnHour(unittest.TestCase):
    """An hour's games as the self-play charts read them (2026-12-09): the
    seats' cities, religion and civ with their wins, and how the games
    ended, only for a batch of the charts' table."""

    TABLE = {"kind": "header", **self_play_hour.SETUP}

    def setUp(self) -> None:
        self.scratch = tempfile.TemporaryDirectory()
        self.addCleanup(self.scratch.cleanup)
        self.state = Path(self.scratch.name)
        self.tournament = Tournament(self.state)
        self.tournament.rows(BATCH).write_text(json.dumps(self.TABLE) + "\n", encoding="utf-8")

    @staticmethod
    def game(seed: int, turn: int, victory: str, winner: int, **per_seat) -> str:
        """A finished game, a row a seat: seat `winner` won, and each keyword
        is a list of a figure per seat (left off where it is None)."""
        rows = []
        for seat in range(6):
            row = {"kind": "game", "seed": seed, "seat": seat, "secs": 60.0, "turn": turn, "victory": victory, "win": seat == winner}
            for key, values in per_seat.items():
                if values[seat] is not None:
                    row[key] = values[seat]
            rows.append(json.dumps(row))
        return "\n".join(rows) + "\n"

    def test_the_seats_and_endings_of_the_hour_are_tallied(self):
        self.tournament.finish(BATCH, self.game(1, 190, "science", 0, civ=["Rome"] * 6))  # before the hour
        start = self_play_hour.mark(self.state, now=1000.0)
        self.tournament.finish(BATCH, self.game(
            2, 201, "science", 0, civ=["Rome", "Inca", "Inca", "Maya", "Rome", "Gaul"],
            city_two_turn=[12, 14, None, 12, 20, 14], city_three_turn=[20, 25, None, 30, 41, 22],
            founded_religion=[True, False, False, True, False, False]))
        self.tournament.finish(BATCH, self.game(
            3, 180, "culture", 1, civ=["Rome", "Inca", "Maya", "Maya", "Gaul", "Gaul"],
            city_two_turn=[13, 12, 12, 15, 16, 18], city_three_turn=[22, 19, 24, 33, 35, 40],
            founded_religion=[False, True, False, False, False, True]))
        # A ten-seat CPL game of a mixed batch: an hour's game, not a chart's.
        self.tournament.finish(BATCH, self.game(4, 150, "science", 0, civ=["Mali"] * 6, table=["cpl"] * 6))
        end = self_play_hour.mark(self.state, now=4600.0)
        games = self_play_hour.finished(self.state, start, end)
        self.assertEqual([self_play_hour.reading(start, end, held, []).get("cpl_games") for held in (games, games[:2])], [1, None])
        got = self_play_hour.charts(self.state, start, end)
        self.assertEqual(got["seats"], 12)
        self.assertEqual(got["city2"], {"0": [1, 0], "12": [4, 2], "13": [1, 0], "14": [2, 0], "15": [1, 0], "16": [1, 0], "18": [1, 0], "20": [1, 0]})
        self.assertEqual(got["religion"], {"0": [8, 0], "1": [4, 2]})
        self.assertEqual(got["civs"], {"Gaul": [3, 0], "Inca": [3, 1], "Maya": [3, 0], "Rome": [3, 1]})
        self.assertEqual(got["endings"], {"culture": {"180": 1}, "science": {"201": 1}})
        self.assertEqual(sum(n for n, _ in got["city3"].values()), 12)

    def test_the_endings_are_told_apart_by_the_victories_the_games_allowed(self):
        """Added together, a victory that is off in two games of three reads
        as a third of what it wins where it is allowed."""
        start = self_play_hour.mark(self.state, now=1000.0)
        religious = [["diplomatic", "religious"]] * 6
        for seed, turn, victory, off in ((1, 180, "diplomatic", [None] * 6), (2, 180, "diplomatic", [None] * 6), (3, 201, "science", [["diplomatic"]] * 6),
                                         (4, 99, "science", religious), (5, 201, "science", religious)):
            self.tournament.finish(BATCH, self.game(seed, turn, victory, 0, victories_off=off))
        got = self_play_hour.charts(self.state, start, self_play_hour.mark(self.state, now=4600.0))
        self.assertEqual(got["endings"], {"diplomatic": {"180": 2}, "science": {"99": 1, "201": 2}})
        self.assertEqual(got["endings_allowed"], {"none": {"diplomatic": {"180": 2}}, "diplomatic": {"science": {"201": 1}},
                                                  "diplomatic+religious": {"science": {"99": 1, "201": 1}}})
        # In turn order, as a reader of the ledger expects them.
        self.assertEqual(list(got["endings"]["science"]), ["99", "201"])

    def test_the_seats_are_told_apart_by_the_victories_the_games_allowed(self):
        """An early third city is worth twice as much where the Diplomatic
        victory is off: the sets added together are of no game played."""
        start = self_play_hour.mark(self.state, now=1000.0)
        marks = dict(civ=["Rome", "Inca", "Inca", "Maya", "Rome", "Gaul"], city_two_turn=[12, 14, None, 12, 20, 14],
                     city_three_turn=[20, 25, None, 30, 41, 22], founded_religion=[True, False, False, True, False, False])
        self.tournament.finish(BATCH, self.game(1, 180, "diplomatic", 5, **marks))
        self.tournament.finish(BATCH, self.game(2, 201, "science", 0, victories_off=[["diplomatic"]] * 6, **marks))
        got = self_play_hour.charts(self.state, start, self_play_hour.mark(self.state, now=4600.0))
        self.assertEqual(list(got["seats_allowed"]), ["diplomatic", "none"])
        self.assertEqual(got["seats_allowed"]["diplomatic"], {
            "seats": 6, "city2": {"0": [1, 0], "12": [2, 1], "14": [2, 0], "20": [1, 0]},
            "city3": {"0": [1, 0], "20": [1, 1], "22": [1, 0], "25": [1, 0], "30": [1, 0], "41": [1, 0]},
            "religion": {"0": [4, 0], "1": [2, 1]}, "civs": {"Gaul": [1, 0], "Inca": [2, 0], "Maya": [1, 0], "Rome": [2, 1]}})
        # Together they are the hour's own tallies.
        for field in ("city2", "city3", "religion", "civs"):
            total: dict = {}
            for held in got["seats_allowed"].values():
                for key, (seats, wins) in held[field].items():
                    total[key] = [total.get(key, [0, 0])[0] + seats, total.get(key, [0, 0])[1] + wins]
            self.assertEqual(total, got[field])
        # An hour of games that all allow every victory has one set, its own.
        start = self_play_hour.mark(self.state, now=4600.0)
        self.tournament.finish(BATCH, self.game(3, 180, "science", 5, **marks))
        self.assertNotIn("seats_allowed", self_play_hour.charts(self.state, start, self_play_hour.mark(self.state, now=8200.0)))

    def test_a_batch_of_another_table_and_rows_without_a_win_are_left_out(self):
        self.tournament.play(NEXT)
        self.tournament.rows(NEXT).write_text(json.dumps({"kind": "header", **self_play_hour.SETUP, "turns": 150}) + "\n", encoding="utf-8")
        start = self_play_hour.mark(self.state, now=0.0)
        self.tournament.finish(NEXT, self.game(5, 140, "science", 2, civ=["Rome"] * 6))
        self.assertIsNone(self_play_hour.charts(self.state, start, self_play_hour.mark(self.state, now=3600.0)))
        # A batch of the table whose rows say no `win` gives the endings only.
        self.tournament.play(BATCH)
        start = self_play_hour.mark(self.state, now=3600.0)
        self.tournament.finish(BATCH, seats(6, 60.0))
        self.assertEqual(self_play_hour.charts(self.state, start, self_play_hour.mark(self.state, now=7200.0)),
                         {"seats": 0, "endings": {"science": {"200": 1}}})

    def test_the_reading_carries_them_and_an_hour_without_them_says_nothing(self):
        start = {"at": 0.0, "batch": BATCH, "commit": COMMIT}
        end = dict(start, at=3600.0)
        tallies = {"seats": 6, "civs": {"Rome": [6, 1]}}
        self.assertEqual(self_play_hour.reading(start, end, [], [], tallies=tallies)["charts"], tallies)
        self.assertNotIn("charts", self_play_hour.reading(start, end, [], []))


class TheReading(unittest.TestCase):
    def test_it_says_the_games_the_times_and_the_conditions(self):
        games = [{"secs": float(60 + 10 * n), "cpu_secs": 40.0 + n, "turn": 180 + 2 * n, "victory": "science"} for n in range(10)]
        samples = [
            {"civ6": True, "load": 12.0, "workers": 14, "running": 4, "cores": 3.8, "host_busy": 40.0, "battery": False},
            {"civ6": True, "load": 16.0, "workers": 14, "running": 2, "cores": 2.0, "host_busy": 60.0, "battery": False},
            {"civ6": False, "load": 8.0},  # the scheduler's status could not be read
        ]
        start = {"at": 1795546800.0, "batch": BATCH, "offset": 0, "commit": COMMIT}
        end = {"at": 1795546800.0 + 3600, "batch": NEXT, "offset": 0, "commit": "abcdef0123456789"}
        with mock.patch.object(self_play_hour, "machine", return_value={"machine": "Apple M5 Max", "machine_cores": 18}):
            row = self_play_hour.reading(start, end, games, samples, host="mbp-m5-max-128")
        self.assertEqual(row, {
            "taken": self_play_hour.utc(1795546800.0), "minutes": 60.0, "games": 10, "games_an_hour": 10.0,
            # Nearest rank on the ten games: the 1st, the 5th and the 9th.
            "p": [60.0, 100.0, 140.0],
            # Forty spans to a tenfold: 60 s is in span 71, 150 s in span 87.
            "spans": {"71": 1, "73": 1, "76": 1, "78": 1, "80": 1, "81": 1, "83": 1, "84": 1, "85": 1, "87": 1},
            "cpu_a_turn": round(44.0 / 188, 4), "cpu_a_game": 44.0, "turns": 188,
            "workers": 14, "running": 3.0, "cores": 2.9, "host_busy": 50.0, "load": 12.0, "civ6": 0.67, "battery": 0.0,
            "reserved": False, "build": "abcdef012", "batch": NEXT, "host": "mbp-m5-max-128", "machine": "Apple M5 Max", "machine_cores": 18,
        })
        self.assertRegex(row["taken"], r"^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ$")
        # It is one line of JSON and comes back the same.
        self.assertEqual(json.loads(json.dumps(row)), row)

    def test_the_spread_is_the_chart_s_own_and_holds_every_game(self):
        beta = str(Path(__file__).resolve().parents[1] / "beta")
        sys.path.insert(0, beta)
        self.addCleanup(sys.path.remove, beta)
        import performance_page
        self.assertEqual(self_play_hour.SPANS_PER_TENFOLD, performance_page.HOUR_SPANS_PER_TENFOLD)
        secs = [0.8, 1.0, 3.8, 5.0, 5.01, 6.4, 60.0, 99.9, 100.0, 4321.0]
        held = self_play_hour.spread(secs)
        self.assertEqual(sum(held.values()), len(secs))
        for value in secs:
            self.assertIn(str(performance_page.span(value, performance_page.HOUR_SPANS_PER_TENFOLD)), held)
        # An hour in which nothing finished has no spread to write.
        start = {"at": 1795546800.0, "batch": BATCH, "offset": 0, "commit": COMMIT}
        self.assertNotIn("spans", self_play_hour.reading(start, {**start, "at": start["at"] + 3600}, [], []))

    def test_a_shorter_or_longer_hour_is_scaled_to_an_hour(self):
        start = {"at": 0.0, "batch": BATCH, "offset": 0, "commit": COMMIT}
        games = [{"secs": 50.0, "cpu_secs": None, "turn": 100, "victory": ""}] * 30
        half = self_play_hour.reading(start, dict(start, at=1800.0), games, [])
        slept = self_play_hour.reading(start, dict(start, at=7200.0), games, [])
        self.assertEqual((half["minutes"], half["games_an_hour"]), (30.0, 60.0))
        self.assertEqual((slept["minutes"], slept["games_an_hour"]), (120.0, 15.0))

    def test_an_hour_with_no_game_or_no_sample_says_nothing_it_does_not_know(self):
        start = {"at": 0.0, "batch": BATCH, "offset": 0, "commit": ""}
        row = self_play_hour.reading(start, dict(start, at=3600.0), [], [])
        self.assertEqual((row["games"], row["games_an_hour"]), (0, 0.0))
        for name in ("p", "cpu_a_turn", "cpu_a_game", "turns", "workers", "running", "cores", "host_busy", "load", "civ6", "battery"):
            self.assertIsNone(row[name], name)

    def test_the_hour_is_watched_by_the_wall_clock(self):
        with tempfile.TemporaryDirectory() as scratch:
            state = Path(scratch)
            tournament = Tournament(state)
            now = [1000.0]

            def sleep(seconds: float) -> None:
                # A game finishes while the watch sleeps, and once the machine
                # sleeps too: twenty minutes pass in one step.
                tournament.finish(BATCH, seats(int(now[0]), 55.0))
                now[0] += 1200.0 if now[0] == 1060.0 else seconds

            with mock.patch.object(self_play_hour, "civ6_running", return_value=True):
                start, end, samples = self_play_hour.watch(state, 10.0, 30.0, clock=lambda: now[0], sleep=sleep)
            self.assertEqual(start["at"], 1000.0)
            # Asked for ten minutes; it ended at the first look past them.
            self.assertEqual(end["at"], 2260.0)
            self.assertEqual(len(samples), 4)
            self.assertEqual(samples[0], {"civ6": True, "load": samples[0]["load"], "workers": 14, "running": 4, "cores": 3.9, "host_busy": 41.0, "battery": False})
            self.assertEqual(len(self_play_hour.finished(state, start, end)), 3)

    def test_an_hour_the_tournament_was_held_through_runs_on_until_it_has_games(self):
        # The scheduled hour of 2026-11-24 20:00Z: no worker ran at any
        # sample and one game finished. One game is no reading of a game.
        with tempfile.TemporaryDirectory() as scratch:
            state = Path(scratch)
            tournament = Tournament(state)
            tournament.play(BATCH, workers_running=0, games_cores=0.0)
            now = [0.0]

            def watched(least_games: int, longest: float | None, finish_every: int) -> tuple[float, int, int]:
                now[0] = 0.0
                slept = [0]

                def sleep(seconds: float) -> None:
                    # Held: a game finishes only every `finish_every`th minute.
                    slept[0] += 1
                    if slept[0] % finish_every == 0:
                        tournament.finish(BATCH, seats(1000 * finish_every + slept[0] + int(tournament.rows(BATCH).stat().st_size), 55.0))
                    now[0] += seconds

                with mock.patch.object(self_play_hour, "civ6_running", return_value=True):
                    start, end, samples = self_play_hour.watch(state, 60.0, 60.0, least_games=least_games, longest=longest, clock=lambda: now[0], sleep=sleep)
                return (end["at"] - start["at"]) / 60, len(self_play_hour.finished(state, start, end)), len(samples)

            # Asked for nothing more: sixty minutes, whatever finished.
            self.assertEqual(watched(0, 240.0, 30), (60.0, 2, 61))
            # A game every half hour and five wanted: it ends at the look
            # that finds the fifth, two and a half hours in.
            self.assertEqual(watched(5, 240.0, 30), (150.0, 5, 151))
            # It never runs past the longest it may, with what it has.
            self.assertEqual(watched(20, 240.0, 30), (240.0, 8, 241))
            # An hour that has its games ends on the hour.
            self.assertEqual(watched(5, 240.0, 10), (60.0, 6, 61))
            # A longest shorter than the hour does not cut the hour short.
            self.assertEqual(watched(20, 30.0, 30), (60.0, 2, 61))

    def test_the_reading_says_what_it_was_asked_for(self):
        start = {"at": 0.0, "batch": BATCH, "offset": 0, "commit": COMMIT}
        games = [{"secs": 50.0, "cpu_secs": 40.0, "turn": 100, "victory": ""}] * 20
        ran_on = self_play_hour.reading(start, dict(start, at=143 * 60.0), games, [], asked=60.0)
        self.assertEqual((ran_on["asked"], ran_on["minutes"], ran_on["games"], ran_on["games_an_hour"]), (60.0, 143.0, 20, 8.4))
        self.assertNotIn("asked", self_play_hour.reading(start, dict(start, at=3600.0), games, []))


def git(repo: Path, *args: str, stdin: bytes | None = None) -> str:
    done = subprocess.run(["git", "-C", str(repo), *args], capture_output=True, check=True, input=stdin, env={**os.environ, **IDENTITY})
    return done.stdout.decode().strip()


class TheLedger(unittest.TestCase):
    """The readings reach `benchmarks/self_play_hours.jsonl` on the `ledger`
    branch of `origin`, beside the verification games' results."""

    def setUp(self) -> None:
        self.scratch = tempfile.TemporaryDirectory()
        self.addCleanup(self.scratch.cleanup)
        root = Path(self.scratch.name)
        self.origin, self.work = root / "origin.git", root / "work"
        subprocess.run(["git", "init", "-q", "--bare", str(self.origin)], check=True)
        subprocess.run(["git", "init", "-q", str(self.work)], check=True)
        git(self.work, "remote", "add", "origin", str(self.origin))
        # The branch as the verification games keep it: their results, a run.
        self.results = '{"tag":"civvis-1","outcome":"win"}\n'
        self.tip = self.commit(None, {"results.jsonl": self.results, "runs/civvis-1/summary.json": "{}"})
        git(self.work, "push", "-q", "origin", f"{self.tip}:refs/heads/ledger")

    def commit(self, parent: str | None, files: dict[str, str]) -> str:
        with tempfile.TemporaryDirectory() as scratch:
            return civ6_ladder._ledger_commit(self.work, parent, [(path, text.encode()) for path, text in files.items()], "ledger", Path(scratch), IDENTITY)

    def held(self, path: str = self_play_hour.LEDGER_PATH) -> str:
        return subprocess.run(["git", "-C", str(self.origin), "show", f"ledger:{path}"], capture_output=True, check=True).stdout.decode()

    def row(self, taken: str, games: int = 40, **fields) -> dict:
        return {"taken": taken, "host": "mbp-m5-max-128", "games": games, "minutes": 60.0, **fields}

    def test_a_reading_is_added_and_nothing_else_on_the_branch_moves(self):
        first = self.row("2026-11-24T20:00:00Z")
        self.assertEqual(self_play_hour.publish([first], repo=self.work, env=IDENTITY), "published")
        self.assertEqual(self_play_hour.parse(self.held().splitlines()), [first])
        self.assertEqual(self.held("results.jsonl"), self.results)
        self.assertEqual(self.held("runs/civvis-1/summary.json"), "{}")
        # It is a fast forward of the tip it was built on.
        self.assertEqual(git(self.origin, "rev-parse", "ledger~1"), self.tip)
        self.assertEqual(git(self.work, "rev-parse", "refs/remotes/origin/ledger"), git(self.origin, "rev-parse", "ledger"))

    def test_only_what_the_branch_lacks_is_sent_oldest_first(self):
        early, late = self.row("2026-11-24T08:00:00Z", 12), self.row("2026-11-24T20:00:00Z", 55)
        self.assertEqual(self_play_hour.publish([late], repo=self.work, env=IDENTITY), "published")
        self.assertEqual(self_play_hour.publish([late], repo=self.work, env=IDENTITY), "already")
        # The whole journal is offered every time; the missing hour goes in
        # at its place, and the branch's own line for an hour is not rewritten.
        changed = dict(late, games=999)
        self.assertEqual(self_play_hour.publish([changed, early], repo=self.work, env=IDENTITY), "published")
        self.assertEqual(self.held(), self_play_hour.written([early, late]))
        self.assertEqual([row["games"] for row in self_play_hour.on_ledger(self.work, git(self.origin, "rev-parse", "ledger"))], [12, 55])
        # The same hour offered twice in one journal is one line.
        self.assertEqual(self_play_hour.publish([early, dict(early), late], repo=self.work, env=IDENTITY), "already")
        twice = self.row("2026-11-25T02:00:00Z", 7)
        self.assertEqual(self_play_hour.publish([twice, dict(twice)], repo=self.work, env=IDENTITY), "published")
        self.assertEqual(self.held(), self_play_hour.written([early, late, twice]))
        self.assertEqual(self_play_hour.publish([twice], repo=self.work, env=IDENTITY), "already")
        # Another machine's hour at the same moment is another reading.
        other = dict(late, host="threadripper-9985", games=300)
        self.assertEqual(self_play_hour.publish([other], repo=self.work, env=IDENTITY), "published")
        self.assertEqual(len(self_play_hour.parse(self.held().splitlines())), 4)

    def test_a_game_that_reaches_the_branch_first_does_not_cost_the_reading(self):
        # A verification game finishes between our read of the tip and our
        # push: the push is refused, the tip read again, the commit rebuilt.
        real_tip = civ6_ladder.ledger_tip
        calls = []

        def tip(repo, remote="origin", branch="ledger", env=None):
            found = real_tip(repo, remote, branch, env=env)
            if not calls:
                moved = self.commit(found, {"results.jsonl": self.results + '{"tag":"civvis-2","outcome":"defeat"}\n'})
                git(self.work, "push", "-q", "origin", f"{moved}:refs/heads/ledger")
            calls.append(found)
            return found

        reading = self.row("2026-11-24T20:00:00Z")
        with mock.patch.object(civ6_ladder, "ledger_tip", tip):
            self.assertEqual(self_play_hour.publish([reading], repo=self.work, env=IDENTITY), "published")
        self.assertEqual(len(calls), 2)
        self.assertIn("civvis-2", self.held("results.jsonl"))
        self.assertEqual(self_play_hour.parse(self.held().splitlines()), [reading])

    def test_a_remote_without_the_branch_is_not_given_one(self):
        git(self.origin, "update-ref", "-d", "refs/heads/ledger")
        with self.assertRaises(RuntimeError):
            self_play_hour.publish([self.row("2026-11-24T20:00:00Z")], repo=self.work, env=IDENTITY)
        self.assertEqual(git(self.origin, "for-each-ref", "refs/heads"), "")

    def test_an_hour_is_journalled_first_and_a_failed_publish_leaves_it_for_the_next(self):
        state = Path(self.scratch.name) / "state"
        state.mkdir()
        Tournament(state)
        args = ["run", "--state-dir", str(state), "--minutes", "0.0001", "--sample-seconds", "0.001", "--record", "--repo", str(self.work), "--host", "mbp-m5-max-128"]
        hours = iter(["2026-11-24T20:00:00Z", "2026-11-25T02:00:00Z"])
        with mock.patch.dict(os.environ, IDENTITY), mock.patch.object(self_play_hour, "civ6_running", return_value=False), \
                mock.patch.object(self_play_hour, "utc", side_effect=lambda moment: next(hours)):
            with mock.patch.object(self_play_hour, "publish", side_effect=RuntimeError("no network")), redirect_stdout(io.StringIO()), redirect_stderr(io.StringIO()) as said:
                self.assertEqual(self_play_hour.main(args), 1)
            self.assertIn("not published", said.getvalue())
            kept = self_play_hour.journal(state)
            self.assertEqual(len(kept), 1)
            self.assertEqual((kept[0]["games"], kept[0]["host"], kept[0]["batch"], kept[0]["reserved"]), (0, "mbp-m5-max-128", BATCH, False))
            # The next hour's publish sends both.
            with redirect_stdout(io.StringIO()) as printed:
                self.assertEqual(self_play_hour.main(args), 0)
            self.assertIn("ledger: published", printed.getvalue())
            with redirect_stdout(io.StringIO()) as shown:
                self.assertEqual(self_play_hour.main(["show", "--repo", str(self.work)]), 0)
        self.assertEqual(len(self_play_hour.parse(self.held().splitlines())), 2)
        self.assertEqual(self_play_hour.parse(self.held().splitlines()), self_play_hour.journal(state))
        self.assertEqual(len(shown.getvalue().splitlines()), 3)


class TheSchedule(unittest.TestCase):
    def test_the_job_runs_an_hour_with_its_reading_published_six_hours_apart(self):
        job = self_play_hour.agent(Path("/state"), self_play_hour.HOURS, 60.0, Path("/repo"))
        self.assertEqual(job["Label"], "com.civvis.self-play-hour")
        # An hour the tournament was held through runs on to twenty games,
        # and is out two hours before the next is due.
        self.assertEqual(job["ProgramArguments"], [
            "/usr/bin/python3", "/repo/tools/self_play_hour.py", "run", "--state-dir", "/state", "--minutes", "60",
            "--min-games", "20", "--max-minutes", "240", "--record", "--repo", "/repo",
        ])
        self.assertEqual((self_play_hour.LEAST_GAMES, self_play_hour.LONGEST_MINUTES), (20, 240.0))
        self.assertLess(self_play_hour.LONGEST_MINUTES, 6 * 60)
        hours = [slot["Hour"] for slot in job["StartCalendarInterval"]]
        self.assertEqual(hours, [2, 8, 14, 20])
        self.assertEqual({(b - a) % 24 for a, b in zip(hours, hours[1:] + hours[:1])}, {6})
        # The command the job runs is one this tool takes.
        parser_args = job["ProgramArguments"][2:]
        with mock.patch.object(self_play_hour, "run", return_value=0) as ran:
            self.assertEqual(self_play_hour.main(parser_args), 0)
        self.assertTrue(ran.call_args[0][0].record)
        self.assertEqual(ran.call_args[0][0].minutes, 60.0)
        self.assertEqual((ran.call_args[0][0].min_games, ran.call_args[0][0].max_minutes), (20, 240.0))
        # By hand it watches exactly its minutes unless told otherwise.
        with mock.patch.object(self_play_hour, "run", return_value=0) as ran:
            self.assertEqual(self_play_hour.main(["run", "--state-dir", "/state", "--minutes", "3"]), 0)
        self.assertEqual((ran.call_args[0][0].min_games, ran.call_args[0][0].max_minutes), (0, 240.0))
        # A machine's canonical fleet name is not always the one git is
        # configured with, so the job can be told it.
        named = self_play_hour.agent(Path("/state"), [8], 60.0, Path("/repo"), "mbp-m5-max-128")["ProgramArguments"]
        self.assertEqual(named[-2:], ["--host", "mbp-m5-max-128"])
        with mock.patch.object(self_play_hour, "run", return_value=0) as ran:
            self.assertEqual(self_play_hour.main(named[2:]), 0)
        self.assertEqual(ran.call_args[0][0].host, "mbp-m5-max-128")
        # It watches; it is not the work. And it is a plist launchd can read.
        self.assertEqual(job["ProcessType"], "Background")
        self.assertEqual(plistlib.loads(plistlib.dumps(job)), job)

        # Opting into --reserved passes the flag through and remains parseable.
        reserved_job = self_play_hour.agent(Path("/state"), [2], 60.0, Path("/repo"), "mbp-m5-max-128", reserved=True)
        self.assertIn("--reserved", reserved_job["ProgramArguments"])
        with mock.patch.object(self_play_hour, "run", return_value=0) as ran:
            self.assertEqual(self_play_hour.main(reserved_job["ProgramArguments"][2:]), 0)
        self.assertTrue(ran.call_args[0][0].reserved)

    def test_hours_that_are_not_hours_are_refused(self):
        with tempfile.TemporaryDirectory() as scratch, redirect_stderr(io.StringIO()):
            Tournament(Path(scratch))
            for hours in ("24", "-1", ""):
                self.assertEqual(self_play_hour.main(["install", "--state-dir", scratch, "--hours", hours]), 2)


class TheReservedHour(unittest.TestCase):
    """Atomic between-game hold handshake with TTL + PID fail-safe, wait for
    in-flight Civ VI + governor linger, and supervisor boundary integration."""

    def setUp(self) -> None:
        self.scratch = tempfile.TemporaryDirectory()
        self.addCleanup(self.scratch.cleanup)
        self.root = Path(self.scratch.name)
        self.hold = self.root / "reserved.json"

    def test_hold_lifecycle_is_atomic_pid_safe_and_fails_open_on_expiry_or_crash(self):
        # Absent hold fails open.
        self.assertIsNone(self_play_hold.active_hold(self.hold, now=1000.0))
        self.assertEqual(self_play_hour.hold_status(self.hold), 1)

        # Acquire writes atomically and active_hold / hold-status see it.
        payload = self_play_hold.acquire_hold(
            self.hold, ttl_seconds=600.0, host="mbp-m5-max-128",
            state_dir=self.root, minutes=60.0, pid=os.getpid(), now=1000.0,
        )
        self.assertEqual(payload["schema"], self_play_hold.HOLD_SCHEMA)
        self.assertEqual(payload["expires_epoch"], 1600.0)
        self.assertIsNotNone(self_play_hold.active_hold(self.hold, now=1599.0))
        with mock.patch.object(self_play_hour.time, "time", return_value=1200.0), \
             redirect_stdout(io.StringIO()) as out:
            self.assertEqual(self_play_hour.main(["hold-status", "--hold-file", str(self.hold)]), 0)
        self.assertIn(f"pid {os.getpid()}", out.getvalue())

        # Expired TTL fails open immediately so verification can never wedge.
        self.assertIsNone(self_play_hold.active_hold(self.hold, now=1600.0))
        self.assertIsNone(self_play_hold.active_hold(self.hold, now=2000.0))

        # Dead holder PID fails open even before expiry.
        self.assertIsNone(self_play_hold.active_hold(self.hold, now=1200.0, alive=lambda _p: False))

        # Another live holder cannot clobber an active hold; a dead one CAN be reclaimed.
        with self.assertRaises(RuntimeError):
            self_play_hold.acquire_hold(
                self.hold, ttl_seconds=600.0, pid=os.getpid() + 1, now=1200.0, alive=lambda _p: True,
            )
        reclaimed = self_play_hold.acquire_hold(
            self.hold, ttl_seconds=600.0, pid=os.getpid() + 1, now=1200.0, alive=lambda _p: False,
        )
        self.assertEqual(reclaimed["pid"], os.getpid() + 1)

        # Release refuses to delete another PID's hold, and removes only its own.
        self.assertFalse(self_play_hold.release_hold(self.hold, pid=os.getpid()))
        self.assertTrue(self.hold.is_file())
        self.assertTrue(self_play_hold.release_hold(self.hold, pid=os.getpid() + 1))
        self.assertFalse(self.hold.exists())

        # Malformed JSON fails open.
        self.hold.write_text("{corrupt", encoding="utf-8")
        self.assertIsNone(self_play_hold.active_hold(self.hold, now=1200.0))

    def test_refresh_hold_extends_only_own_hold(self):
        self_play_hold.acquire_hold(self.hold, ttl_seconds=300.0, pid=os.getpid(), now=1000.0)
        self.assertIsNone(self_play_hold.refresh_hold(self.hold, ttl_seconds=900.0, pid=os.getpid() + 1, now=1100.0))
        refreshed = self_play_hold.refresh_hold(self.hold, ttl_seconds=900.0, pid=os.getpid(), now=1100.0)
        self.assertIsNotNone(refreshed)
        self.assertEqual(refreshed["expires_epoch"], 2000.0)

    def test_wait_for_civ6_idle_waits_for_game_and_governor_linger_without_interrupting(self):
        state = self.root / "state"
        tournament = Tournament(state)
        now = [0.0]
        civ6_polls = [True, True, False]
        gov_polls = [True, False]

        def sleep(seconds: float) -> None:
            now[0] += seconds

        def civ6_probe() -> bool:
            return civ6_polls.pop(0) if civ6_polls else False

        def gov_probe(_dir: Path) -> bool:
            return gov_polls.pop(0) if gov_polls else False

        waited = self_play_hour.wait_for_civ6_idle(
            state, wait_civ6_seconds=120.0, wait_governor_seconds=120.0, poll_seconds=10.0,
            is_civ6_running=civ6_probe, is_governor_lingering=gov_probe,
            clock=lambda: now[0], sleep=sleep,
        )
        self.assertEqual(waited, {"civ6_waited_s": 20.0, "governor_waited_s": 10.0})

        # Governor linger detection reads status.json's `governor.foreground`.
        tournament.play(BATCH, foreground="Civ6_Exe_Child")
        self.assertTrue(self_play_hour.governor_civ6_lingering(state))
        tournament.play(BATCH, foreground="rustc")
        self.assertFalse(self_play_hour.governor_civ6_lingering(state))

        # Timeout raises cleanly without touching Civ VI.
        now[0] = 0.0
        with self.assertRaises(TimeoutError):
            self_play_hour.wait_for_civ6_idle(
                state, wait_civ6_seconds=25.0, poll_seconds=10.0,
                is_civ6_running=lambda: True, clock=lambda: now[0], sleep=sleep,
            )

    def test_reserved_run_records_reserved_true_and_always_releases_hold(self):
        state = self.root / "state"
        Tournament(state)
        seen_during_watch = []

        def fake_watch(*args, **kwargs):
            seen_during_watch.append(self_play_hold.active_hold(self.hold) is not None)
            start = self_play_hour.mark(state, now=1000.0)
            end = self_play_hour.mark(state, now=1060.0)
            return start, end, [{"civ6": False, "load": 4.0, "workers": 14, "running": 12, "cores": 11.8}]

        args = [
            "run", "--state-dir", str(state), "--minutes", "1", "--sample-seconds", "1",
            "--reserved", "--hold-file", str(self.hold), "--wait-civ6-minutes", "1",
            "--wait-governor-minutes", "0", "--wait-poll-seconds", "0.01", "--host", "mbp-m5-max-128",
        ]
        with mock.patch.object(self_play_hour, "civ6_running", return_value=False), \
             mock.patch.object(self_play_hour, "watch", side_effect=fake_watch), \
             redirect_stdout(io.StringIO()) as out:
            rc = self_play_hour.main(args)
        self.assertEqual(rc, 0)
        self.assertEqual(seen_during_watch, [True])
        self.assertFalse(self.hold.exists(), "hold must be released in finally:")
        row = json.loads(out.getvalue().strip())
        self.assertTrue(row["reserved"])
        self.assertTrue(self_play_hour.journal(state)[-1]["reserved"])

        # Timeout while Civ VI is running returns 1 and STILL releases the hold.
        with mock.patch.object(self_play_hour, "civ6_running", return_value=True), \
             redirect_stderr(io.StringIO()) as err:
            rc_timeout = self_play_hour.main([
                "run", "--state-dir", str(state), "--minutes", "1", "--sample-seconds", "1",
                "--reserved", "--hold-file", str(self.hold), "--wait-civ6-minutes", "0",
                "--wait-governor-minutes", "0", "--wait-poll-seconds", "0.01",
            ])
        self.assertEqual(rc_timeout, 1)
        self.assertIn("reserved hour aborted", err.getvalue())
        self.assertFalse(self.hold.exists(), "hold must be released after wait timeout")

        # Unexpected exception inside watch() STILL releases the hold.
        with mock.patch.object(self_play_hour, "civ6_running", return_value=False), \
             mock.patch.object(self_play_hour, "watch", side_effect=RuntimeError("boom")):
            with self.assertRaises(RuntimeError):
                self_play_hour.main(args)
        self.assertFalse(self.hold.exists(), "hold must be released on exception")

    def test_supervisor_respects_reserved_hold_between_games_and_stops_prebuild(self):
        import shutil
        if not shutil.which("zsh"):
            self.skipTest("requires zsh")
        supervisor = (Path(__file__).resolve().parent / "ops" / "civvis-game-supervisor.sh").read_text(encoding="utf-8")

        def slice_block(begin: str, end: str) -> str:
            i = supervisor.index(begin)
            return supervisor[i:supervisor.index(end, i)]

        hold_fn = slice_block("# >>> self-play reserved hold\n", "# <<< self-play reserved hold\n")
        boundary = slice_block("  # >>> self-play reserved boundary\n", "  # <<< self-play reserved boundary\n")
        repo = Path(__file__).resolve().parent.parent

        # Active live hold: stops prebuild, waits, resets stall counter, skips launch.
        self_play_hold.acquire_hold(self.hold, ttl_seconds=600.0, pid=os.getpid())
        script = "\n".join([
            "set -u",
            f"HEAD_REPO={repo}",
            f"CIVVIS_SELF_PLAY_RESERVED_FILE={self.hold}",
            "CIVVIS_SELF_PLAY_HOLD_POLL_S=7",
            "LAUNCH_REACHED=0",
            'say() { print -r -- "say $*" }',
            'prebuild_stop() { print "prebuild-stopped" }',
            'sleep() { print -r -- "sleep $1" }',
            hold_fn,
            "for _ in 1; do",
            boundary,
            "print launch",
            "done",
            'print "launch_reached=$LAUNCH_REACHED"',
        ])
        done = subprocess.run(["zsh", "-c", script], capture_output=True, text=True, check=True, timeout=10)
        lines = done.stdout.splitlines()
        self.assertIn("prebuild-stopped", lines)
        self.assertIn("sleep 7", lines)
        self.assertNotIn("launch", lines)
        self.assertIn("launch_reached=1", lines)

        # Absent hold: fast-path without spawning python3, proceeds to launch.
        self_play_hold.release_hold(self.hold)
        done_free = subprocess.run(["zsh", "-c", script.replace(
            "for _ in 1; do",
            'python3() { print "unexpected-python3"; return 1 }\nfor _ in 1; do',
        )], capture_output=True, text=True, check=True, timeout=10)
        self.assertEqual(done_free.stdout.splitlines(), ["launch", "launch_reached=0"])

        # Expired hold: fails open and proceeds to launch.
        self_play_hold.acquire_hold(self.hold, ttl_seconds=1.0, pid=os.getpid(), now=100.0)
        done_expired = subprocess.run(["zsh", "-c", script], capture_output=True, text=True, check=True, timeout=10)
        self.assertEqual(done_expired.stdout.splitlines(), ["launch", "launch_reached=0"])

    def test_supervisor_boundary_wait_cuts_steam_poll_and_fast_stamp_mismatch(self):
        import shutil
        if not shutil.which("zsh"):
            self.skipTest("requires zsh")
        supervisor = (Path(__file__).resolve().parent / "ops" / "civvis-game-supervisor.sh").read_text(encoding="utf-8")

        def slice_block(begin: str, end: str) -> str:
            i = supervisor.index(begin)
            return supervisor[i:supervisor.index(end, i)]

        # 1. Steam ready wait finishes early once steam_osx appears instead of sleeping flat 45s.
        steam_block = slice_block("  # >>> steam ready wait\n", "  # <<< steam ready wait\n")
        steam_script = "\n".join([
            "set -u",
            "polls=0",
            'say() { print -r -- "say $*" }',
            'open() { print -r -- "open $*" }',
            'sleep() { print -r -- "sleep $1" }',
            "pgrep() { polls=$((polls + 1)); (( polls >= 4 )) && return 0; return 1 }",
            steam_block,
        ])
        done = subprocess.run(["zsh", "-c", steam_script], capture_output=True, text=True, check=True, timeout=10)
        sleeps = [line for line in done.stdout.splitlines() if line.startswith("sleep ")]
        self.assertEqual(sleeps, ["sleep 1", "sleep 1", "sleep 5"])

        # 2. build_stamp_matches short-circuits on mismatched revision without running shasum.
        prebuild = slice_block("# >>> next-head prebuild\n", "# <<< next-head prebuild\n")
        bindir = self.root / "bin"
        bindir.mkdir()
        (bindir / "civvis_orders").write_text("orders", encoding="utf-8")
        (bindir / "civvis").write_text("mirror", encoding="utf-8")
        (bindir / ".civvis-built-revision").write_text(f"{'a' * 40} dead beef\n", encoding="utf-8")
        stamp_script = "\n".join([
            "set -u",
            "LOGS=/tmp",
            'say() { : }',
            prebuild,
            'shasum() { print "SHASUM_CALLED"; return 1 }',
            f"build_stamp_matches {bindir} {'b' * 40} && print MATCH || print MISMATCH",
        ])
        done_stamp = subprocess.run(["zsh", "-c", stamp_script], capture_output=True, text=True, check=True, timeout=10)
        self.assertEqual(done_stamp.stdout.splitlines(), ["MISMATCH"])
        self.assertNotIn("SHASUM_CALLED", done_stamp.stdout)

        # 3. finish_interrupted_prebuild records build time so slow hosts replay on the next cycle.
        fn_start = supervisor.index("finish_interrupted_prebuild() {")
        fn_end = supervisor.index("\n}\n", fn_start)
        fn_body = supervisor[fn_start:fn_end]
        self.assertIn("note_build_seconds", fn_body)
        self.assertIn("keep_prebuilt", fn_body)


if __name__ == "__main__":
    unittest.main()

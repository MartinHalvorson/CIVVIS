"""The headless benchmark times one game from its launch, counts every core's
games through the games-per-minute test, and plays the games it says it plays."""

import json
from pathlib import Path
import re
import stat
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import games_per_minute as gpm  # noqa: E402
import headless_benchmark as bench  # noqa: E402

REPO = Path(__file__).resolve().parent.parent
SETUP_RS = (REPO / "crates" / "civvis-rules" / "src" / "setup.rs").read_text(encoding="utf-8")
GENE_SCREEN = (REPO / "src" / "bin" / "gene_screen.rs").read_text(encoding="utf-8")
OPTIONS = (REPO / "src" / "bin" / "gene_screen" / "options.rs").read_text(encoding="utf-8")

#: Stands in for `gene_screen` playing one game: it takes a moment, writes a
#: header and the game's rows, and exits. `--turn-structure` is said back in
#: the header, as the real program says it.
FAKE_GAME = """#!/usr/bin/env python3
import json, sys, time
args = sys.argv[1:]
seed = int(args[args.index("--start-seed") + 1])
if "--fail" in args:
    sys.stderr.write("no such map\\n")
    sys.exit(2)
time.sleep(0.05)
players = int(args[args.index("--players") + 1]) if "--players" in args else 6
structure = args[args.index("--turn-structure") + 1] if "--turn-structure" in args else "sequential"
with open(args[args.index("--out") + 1], "a") as out:
    out.write(json.dumps({"kind": "header", "players": players, "map": "continents",
                          "turn_structure": structure,
                          "build": {"commit": "abc123", "dirty": False}}) + "\\n")
    for seat in range(players):
        out.write(json.dumps({"seed": seed, "seat": seat, "turn": 100 + seed % 10,
                              "victory": "science", "secs": 0.04}) + "\\n")
"""

#: Stands in for a throughput worker: a header, then a game every 0.2 s.
FAKE_WORKER = """#!/usr/bin/env python3
import json, sys, time
args = sys.argv[1:]
seed = int(args[args.index("--start-seed") + 1])
out = open(args[args.index("--out") + 1], "a")
out.write(json.dumps({"kind": "header", "players": 2, "map": "pangaea",
                      "build": {"commit": "abc123", "dirty": False}}) + "\\n")
out.flush()
while True:
    time.sleep(0.2)
    for seat in range(2):
        out.write(json.dumps({"seed": seed, "seat": seat, "turn": 80,
                              "victory": "domination", "secs": 0.2}) + "\\n")
    out.flush()
    seed += 1
"""


def program(folder: str, text: str) -> Path:
    binary = Path(folder) / "gene_screen"
    binary.write_text(text)
    binary.chmod(binary.stat().st_mode | stat.S_IXUSR)
    return binary


def flag(args: list[str], name: str) -> str:
    return args[args.index(name) + 1]


def civ6_size(size: str) -> dict[str, int]:
    """Civilization VI's own row for a map size, as `src/setup.rs` holds it."""
    row = re.search(r'MapSize \{\s*id: "%s",(.*?)\}' % size, SETUP_RS, re.S)[1]
    return {key: int(value) for key, value in re.findall(r"(\w+): (\d+),", row)}


class TheGames(unittest.TestCase):
    def test_the_standard_game_is_the_programs_own_defaults(self):
        # The game every other benchmark here plays: no argument changes it.
        standard = bench.SETUPS[0]
        self.assertEqual((standard["key"], standard["args"]), ("standard", []))
        self.assertEqual(standard["players"], int(re.search(r"const SCREEN_PLAYERS: usize = (\d+);", GENE_SCREEN)[1]))

    def test_a_smaller_game_is_civilization_vis_own_row_for_its_players(self):
        for key, size in (("tennis4", "tiny"), ("duel", "duel")):
            setup, row = bench.setup_named(key), civ6_size(size)
            args = setup["args"]
            self.assertEqual(int(flag(args, "--players")), row["default_players"], key)
            self.assertEqual(setup["players"], row["default_players"], key)
            self.assertEqual((int(flag(args, "--width")), int(flag(args, "--height"))), (row["width"], row["height"]), key)
            self.assertEqual(int(flag(args, "--city-states")), row["default_city_states"], key)

    def test_a_game_names_a_map_the_program_knows(self):
        for setup in bench.SETUPS[1:]:
            self.assertIn('=> "%s"' % flag(setup["args"], "--map"), SETUP_RS, setup["key"])

    def test_a_game_says_in_words_what_its_arguments_ask_for(self):
        for setup in bench.SETUPS[1:]:
            args = setup["args"]
            self.assertIn(f'{flag(args, "--width")}x{flag(args, "--height")}', setup["about"])
            self.assertIn(str(setup["players"]), setup["name"])
        self.assertIn("74x46", bench.SETUPS[0]["about"])

    def test_the_two_ways_of_taking_a_turn_are_the_programs(self):
        self.assertEqual(bench.MODES["sequential"], [])
        self.assertEqual(bench.MODES["simultaneous"], ["--turn-structure", "simultaneous"])
        self.assertIn('Some("simultaneous") =>', OPTIONS)
        # One planner thread a seat, the program's own default.
        self.assertIn('number(args, "--planners", self.players as i64)', OPTIONS)
        duel = bench.setup_named("duel")
        self.assertEqual((bench.threads(duel, "sequential"), bench.threads(duel, "simultaneous")), (1, 2))

    def test_latency_plays_the_seeds_of_the_speed_timelines_one_core_reading(self):
        self.assertEqual(bench.SEED_BASE, gpm.SEED_BASE)
        self.assertEqual(bench.GAMES, 12)
        timeline = (REPO / "docs" / "SPEEDUP_TIMELINE.md").read_text(encoding="utf-8")
        self.assertIn(f"--games {bench.GAMES} --target-games {bench.GAMES} --start-seed {bench.SEED_BASE} --jobs 1", timeline)


class Latency(unittest.TestCase):
    def test_the_middle_game_is_the_upper_of_two(self):
        self.assertEqual(bench.middle([3.0, 1.0, 2.0]), 2.0)
        self.assertEqual(bench.middle([4.0, 1.0, 3.0, 2.0]), 3.0)
        self.assertEqual(bench.middle([7.5]), 7.5)

    def test_the_figure_is_the_fastest_game_and_it_says_which_game_that_was(self):
        games = [
            {"seed": 1, "seconds": 9.0, "game_seconds": 8.8, "cpu_seconds": 8.9, "turn": 200, "victory": "science"},
            {"seed": 2, "seconds": 3.0, "game_seconds": 2.8, "cpu_seconds": 2.9, "turn": 70, "victory": "domination"},
            {"seed": 3, "seconds": 6.0, "game_seconds": 5.8, "cpu_seconds": 5.9, "turn": 130, "victory": "culture"},
        ]
        run = bench.summarise_latency(games)
        self.assertEqual(run["fastest_seconds"], 3.0)
        self.assertEqual(run["fastest"], {"seed": 2, "turn": 70, "victory": "domination", "game_seconds": 2.8})
        self.assertEqual(run["median_seconds"], 6.0)
        self.assertEqual(run["mean_seconds"], 6.0)
        self.assertEqual(run["mean_turns"], 133.3)
        # A turn's time is by the games' own clocks: the launch is no turn.
        self.assertEqual(run["ms_per_turn"], round(1000 * 17.4 / 400, 1))

    def test_a_game_is_timed_from_its_launch_and_is_a_process_of_its_own(self):
        with tempfile.TemporaryDirectory() as folder:
            binary = program(folder, FAKE_GAME)
            run = bench.latency(binary, None, bench.setup_named("duel"), "simultaneous", 3, 500,
                                Path(folder), False, lambda text: None)
        self.assertEqual((run["kind"], run["setup"], run["mode"], run["threads"]), ("latency", "duel", "simultaneous", 2))
        self.assertEqual([game["seed"] for game in run["games"]], [500, 501, 502])
        for game in run["games"]:
            # The launch and the exit are in the time, so it is past the game's own.
            self.assertGreater(game["seconds"], game["game_seconds"])
            self.assertGreaterEqual(game["seconds"], 0.05)
        self.assertEqual(run["fastest_seconds"], min(game["seconds"] for game in run["games"]))
        self.assertEqual(run["build"]["commit"], "abc123")
        self.assertEqual(run["played"]["players"], 2)
        self.assertEqual(run["played"]["turn_structure"], "simultaneous")
        self.assertEqual(run["game_args"][-2:], ["--turn-structure", "simultaneous"])
        self.assertFalse(run["conditions"]["quiesced"])
        self.assertIn("load_before", run["conditions"])

    def test_a_game_that_fails_stops_the_run_with_the_programs_own_words(self):
        with tempfile.TemporaryDirectory() as folder:
            binary = program(folder, FAKE_GAME)
            with self.assertRaises(RuntimeError) as failure:
                bench.play_one(binary, None, 1, ["--fail"], Path(folder) / "rows.jsonl")
        self.assertIn("no such map", str(failure.exception))


class Throughput(unittest.TestCase):
    def test_throughput_is_the_games_per_minute_test_on_the_game_asked_for(self):
        with tempfile.TemporaryDirectory() as folder:
            binary = program(folder, FAKE_WORKER)
            with mock.patch.object(gpm, "MINUTE", 1.0):
                run = bench.throughput(binary, None, bench.setup_named("duel"), 3, 2, 900,
                                       Path(folder) / "run", False, lambda text: None)
        self.assertEqual((run["kind"], run["setup"], run["mode"], run["workers"]), ("throughput", "duel", "sequential", 3))
        self.assertEqual(len(run["minutes"]), 2)
        self.assertEqual(run["games_per_second"], round(run["games_per_minute"] / 60, 3))
        self.assertEqual(run["game_args"], bench.setup_named("duel")["args"])
        self.assertEqual(run["build"]["commit"], "abc123")
        # What the header says was played stands beside the game's key.
        self.assertEqual((run["played"]["players"], run["played"]["map"]), (2, "pangaea"))

    def test_only_a_standard_run_on_a_quiet_machine_is_a_games_per_minute_record_run(self):
        run = {
            "kind": "throughput", "setup": "standard", "mode": "sequential", "workers": 18,
            "games_per_second": 0.5, "games_per_minute": 30.0, "game_args": [],
            "machine": {"cores": 18, "power": "mains"},
            "build": {"commit": "abc123", "dirty": False},
            "conditions": {"quiesced": True},
            "played": {"players": 6, "map": "continents"},
        }
        self.assertTrue(bench.standard_record(run))
        for change in (
            {"setup": "duel"}, {"workers": 9}, {"conditions": {"quiesced": False}},
            {"machine": {"cores": 18, "power": "battery"}},
            {"build": {"commit": "abc123", "dirty": True}}, {"build": {"commit": None, "dirty": False}},
            {"kind": "latency"},
        ):
            self.assertFalse(bench.standard_record({**run, **change}), change)
        kept = bench.games_per_minute_run(run)
        # As that ledger keeps a run: the figures, and nothing of this tool's own.
        self.assertEqual(kept["games_per_minute"], 30.0)
        self.assertEqual(kept["game_args"], [])
        self.assertEqual(kept["setup"], {"players": 6, "map": "continents"})
        for key in ("kind", "mode", "games_per_second", "played"):
            self.assertNotIn(key, kept)


class TheLedger(unittest.TestCase):
    def test_recording_appends_newest_last_and_names_the_games(self):
        with tempfile.TemporaryDirectory() as folder:
            ledger = Path(folder) / "headless_benchmark.json"
            bench.record([{"kind": "latency", "fastest_seconds": 3.0}], ledger)
            bench.record([{"kind": "throughput", "games_per_second": 2.0}, {"kind": "latency", "fastest_seconds": 2.5}], ledger)
            book = json.loads(ledger.read_text())
        self.assertEqual([run["kind"] for run in book["runs"]], ["latency", "throughput", "latency"])
        self.assertEqual([setup["key"] for setup in book["setups"]], [setup["key"] for setup in bench.SETUPS])
        self.assertIn("docs/HEADLESS_BENCHMARK.md", book["about"])

    def test_the_write_up_and_the_ledger_are_there(self):
        self.assertTrue((REPO / "docs" / "HEADLESS_BENCHMARK.md").is_file())
        book = json.loads(bench.LEDGER.read_text())
        self.assertIn("docs/HEADLESS_BENCHMARK.md", book["about"])
        # Every run in the ledger is of a game and a mode this tool plays.
        for run in book["runs"]:
            self.assertIn(run["kind"], ("latency", "throughput"))
            bench.setup_named(run["setup"])
            self.assertIn(run["mode"], bench.MODES)

    def test_a_whole_run_records_both_figures_and_reports_them(self):
        with tempfile.TemporaryDirectory() as folder:
            binary = program(folder, FAKE_GAME)
            ledger = Path(folder) / "headless_benchmark.json"
            out = Path(folder) / "run"
            with mock.patch.object(bench, "LEDGER", ledger), mock.patch("sys.stdout") as stdout, mock.patch("sys.stderr"):
                code = bench.main(["--binary", str(binary), "--only", "latency", "--setup", "tennis4",
                                   "--games", "2", "--out", str(out), "--record"])
            self.assertEqual(code, 0)
            book = json.loads(ledger.read_text())
            kept = json.loads((out / "runs.json").read_text())
            printed = "".join(call.args[0] for call in stdout.write.call_args_list)
        self.assertEqual([(run["setup"], run["mode"]) for run in book["runs"]],
                         [("tennis4", "sequential"), ("tennis4", "simultaneous")])
        # The run directory keeps the same runs, recorded or not.
        self.assertEqual(kept, book["runs"])
        self.assertIn("latency · 4P Tennis Ball · sequential (1 thread(s))", printed)
        self.assertIn("latency · 4P Tennis Ball · simultaneous (4 thread(s))", printed)


if __name__ == "__main__":
    unittest.main()

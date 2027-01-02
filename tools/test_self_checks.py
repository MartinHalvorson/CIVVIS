#!/usr/bin/env python3
"""The nightly self-checks switch on every check the engine has and name the game that stops."""

from __future__ import annotations

import datetime
import io
import os
import subprocess
import sys
import tempfile
import textwrap
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))

import self_checks  # noqa: E402

#: A gene_screen that stops in game 1 when a check is on, and writes a row otherwise.
A_GAME = """#!/usr/bin/env python3
import os, sys
at = sys.argv.index
if "--start-seed" in sys.argv and "--replay-game" not in sys.argv:
    seed = sys.argv[at("--start-seed") + 1]
    if seed == "73":
        sys.exit("thread 'main' (7) panicked at src/game/turn.rs:3:1:\\nno city")
    print("=== 1 games ===\\nVIOLATION x2      a ship on dry land - e.g. t9" if seed == "71"
          else "=== 1 games ===\\nno rule violations")
    sys.exit(seed == "71")
if sys.argv[1] == "simulate":
    if sys.argv[at("--seed") + 1] == "71" and os.environ.get("CIVVIS_LENS_AUDIT"):
        sys.exit("thread 'main' (7) panicked at src/game/lens.rs:12:5:\\nCIVVIS_LENS_AUDIT: turn 9")
    print({"72": "[5.1s]\\nDraw: turn limit reached on turn 250", "73": "No winner: turn 251 of 250, and no one"}.get(
        sys.argv[at("--seed") + 1], "[5.1s]\\nWinner: China (player 3) by score on turn 250"))
    sys.exit(0)
if sys.argv[at("--replay-game") + 1] == "1" and os.environ.get("CIVVIS_LENS_AUDIT"):
    sys.stderr.write("thread 'main' (7) panicked at src/game/lens.rs:12:5:\\n"
                     "CIVVIS_LENS_AUDIT: turn 9\\n  left: 1\\n right: 2\\n"
                     "note: run with `RUST_BACKTRACE=1`\\n")
    sys.exit(101)
if sys.argv[at("--replay-game") + 1] != "3":
    open(sys.argv[at("--out") + 1], "w").write('{"kind":"game"}\\n')
"""


class SelfChecks(unittest.TestCase):
    def setUp(self) -> None:
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.binary = Path(folder.name) / "gene_screen"
        self.binary.write_text(A_GAME, encoding="utf-8")
        self.binary.chmod(0o755)

    def run_it(self, *options: str) -> tuple[int, str]:
        said = io.StringIO()
        with redirect_stdout(said), redirect_stderr(said):
            status = self_checks.main(["--bin", str(self.binary), "--seed", "70", *options])
        return status, said.getvalue()

    def test_every_check_the_engine_reads_is_switched_on(self) -> None:
        names = self_checks.switches()
        self.assertIn("PUBLIC_RATE", names)
        self.assertGreater(len(names), 1)
        on = self_checks.with_checks({"PATH": "/bin", "CIVVIS_OLD_AUDIT": "1"}, names)
        self.assertEqual({key for key in on if key.startswith("CIVVIS_")},
                         {f"CIVVIS_{name}_AUDIT" for name in names})
        self.assertEqual(on["PATH"], "/bin")

    def test_a_game_that_stops_is_named_with_what_plays_it_again(self) -> None:
        status, said = self.run_it("--games", "3")
        self.assertEqual(status, 1)
        self.assertIn("game 1 stopped at src/game/lens.rs:12:5\nCIVVIS_LENS_AUDIT: turn 9", said)
        self.assertIn("again: python3 tools/self_checks.py --seed 70 --games 3 --game 1\n", said)
        self.assertNotIn("RUST_BACKTRACE", said)
        self.assertIn("2 of 3 games ended", said)

    def test_a_game_that_ends_after_a_check_reported_a_difference_is_no_clean_game(self) -> None:
        for said in ["STALE turn=54 enemy=scout#7", "danger-field: STALE field, seat 0 turn 135: kept 6",
                     "PURCHASE AUDIT: the price refused a unit the score took"]:
            done = subprocess.CompletedProcess([], 0, "Winner: Rome\n", f"[1.2s]\n{said}\n  gained=[]\n")
            with self.subTest(said=said), mock.patch.object(subprocess, "run", return_value=done):
                ended = self_checks.play(self.binary, 70, 1, 0, [], "shapes")
            self.assertEqual(ended.stopped, f"a kept answer that was no longer right\n{said}")

    def test_what_the_engine_prints_at_a_difference_is_what_is_looked_for(self) -> None:
        sources = [self_checks.ROOT / "src/ai" / name for name in
                   ("attack_envelopes.rs", "advanced/battle_planner.rs", "advanced.rs")]
        told = "\n".join(line.strip().lstrip('"') for path in sources
                         for line in path.read_text(encoding="utf-8").replace('eprintln!("', "\n").splitlines())
        self.assertEqual({report.split(maxsplit=1)[0] for report in self_checks.A_REPORT.findall(told)},
                         {"STALE", "danger-field:", "PURCHASE"})

    def test_a_large_table_checks_fewer_envelopes_and_rays_and_every_other_answer(self) -> None:
        names = ["ENVELOPE", "RAY_CACHE", "LENS"]
        # Five players and nine city-states fill a map as eight players do.
        for players, city_states, envelopes, rays in [
                ("6", "6", "1", "3"), ("2", "9", "1", "3"), ("5", "9", "16", "16"),
                ("8", "0", "16", "16"), ("12", "9", "16", "16")]:
            options = ["simulate", "--players", players, "--city-states", city_states]
            on = self_checks.with_checks({}, names, self_checks.crowded(options))
            self.assertEqual(on, {"CIVVIS_ENVELOPE_AUDIT": envelopes, "CIVVIS_RAY_CACHE_AUDIT": rays,
                                  "CIVVIS_LENS_AUDIT": "1"})
        self.assertFalse(self_checks.crowded(["--games", "3"]))

    def test_a_check_left_out_does_not_stop_a_game(self) -> None:
        with mock.patch.dict(os.environ, {"CIVVIS_LENS_AUDIT": "1"}):
            self.assertEqual(self.run_it("--games", "3", "--only", "MEMORY")[0], 0)
        status, said = self.run_it("--games", "3", "--only", "LENS")
        self.assertEqual(status, 1)
        self.assertIn("--game 1 --only LENS", said)

    def test_a_game_that_wrote_nothing_has_not_ended(self) -> None:
        status, said = self.run_it("--games", "4", "--game", "3")
        self.assertEqual(status, 1)
        self.assertIn("exit 0, and no game was written", said)

    def test_games_of_every_kind_are_drawn_from_their_seed_alone(self) -> None:
        status, said = self.run_it("--shapes", "4")
        self.assertEqual(status, 1)
        self.assertIn("game 1 stopped at src/game/lens.rs:12:5\nCIVVIS_LENS_AUDIT: turn 9", said)
        self.assertIn("  played: civvis simulate --seed 71 --players ", said)
        self.assertIn("  again: python3 tools/self_checks.py --shapes 1 --seed 71\n", said)
        self.assertIn("game 3 stopped at exit 0, and no game was written\n"
                      "No winner: turn 251 of 250, and no one\n", said)
        self.assertIn("2 of 4 games ended", said)
        self.assertEqual(self_checks.shape(71), self_checks.shape(71))

    def test_simulations_with_more_seats_or_turns_get_more_time_and_still_stop(self) -> None:
        for kind, seats, speed, limit in [
            ("shapes", 12, "standard", 3600),
            ("shapes", 6, "standard", 3600),
            ("shapes", 2, "standard", 1800),
            ("shapes", 12, "quick", 3600),
            ("shapes", 12, "online", 3600),
            ("shapes", 10, "online", 3000),
            ("shapes", 6, "online", 1800),
            ("rules", 12, "standard", 1800),
            ("games", 12, "standard", 1800),
        ]:
            options = ["--players", str(seats), "--speed", speed]
            expired = subprocess.TimeoutExpired("game", limit)
            with self.subTest(kind=kind, seats=seats, speed=speed), \
                    mock.patch.object(self_checks, "shape", return_value=options), \
                    mock.patch.object(subprocess, "run", side_effect=expired) as run:
                ended = self_checks.play(self.binary, 70, 1, 0, [], kind)
                self.assertEqual(run.call_args.kwargs["timeout"], limit)
                self.assertEqual(ended.stopped, f"still playing after {limit} s")

    def test_a_city_state_gets_a_simulation_half_a_seats_time(self) -> None:
        for city_states, limit in [(0, 1980), (3, 2574), (9, 3600)]:
            options = ["--players", "5", "--speed", "quick", "--city-states", str(city_states)]
            self.assertEqual(self_checks.simulation_timeout(options), limit)

    def test_the_game_nearest_to_its_own_limit_is_named(self) -> None:
        took = {0: (900.0, 2400), 1: (700.0, 1200), 2: (30.0, 1200)}
        with mock.patch.object(self_checks, "play", side_effect=lambda _bin, _seed, _games, game, *_:
                               self_checks.Ended(game, "", *took[game])):
            status, said = self.run_it("--shapes", "3")
        self.assertEqual(status, 0)
        self.assertIn("nearest to its time limit: game 1, 700 of 1200 s\n3 of 3 games ended", said)
        played = self_checks.play(self.binary, 70, 1, 0, [], "shapes")
        self.assertEqual(played.stopped, "")
        self.assertTrue(0 < played.seconds < played.limit)

    def test_a_broken_rule_is_named_with_its_game(self) -> None:
        status, said = self.run_it("--rules", "4")
        self.assertEqual(status, 1)
        self.assertIn("game 1 stopped at a broken rule\na ship on dry land - e.g. t9\n", said)
        self.assertIn("  played: audit --start-seed 71 --players ", said)
        self.assertIn("  again: python3 tools/self_checks.py --rules 1 --seed 71\n", said)
        self.assertIn("game 3 stopped at src/game/turn.rs:3:1\nno city", said)
        self.assertIn("2 of 4 games ended", said)
        self.assertEqual(self.run_it("--rules", "1")[0], 0)

    def test_the_rule_checker_reads_every_option_it_is_given(self) -> None:
        checker = (self_checks.ROOT / "src/bin/audit.rs").read_text(encoding="utf-8")
        given = {option for seed in range(200) for option in self_checks.checker(seed)[::2]}
        self.assertEqual(given, set(self_checks.CHECKER_OPTIONS.values()))
        for option in given:
            self.assertIn(f'"{option}"', checker)
        self.assertNotIn("random", {word for seed in range(200) for word in self_checks.checker(seed)})

    def test_the_kinds_of_game_cover_what_civvis_offers(self) -> None:
        drawn: dict[str, set[str]] = {}
        for seed in range(600):
            options = self_checks.shape(seed)
            for option, value in zip(options[::2], options[1::2]):
                drawn.setdefault(option, set()).update(value.split(","))
        for option in ["--map", "--start-era", "--ruleset", "--difficulty", "--game-modes", "--victories",
                       "--poles", "--turn-structure"]:
            self.assertEqual(drawn[option], set(self_checks.offered(option)), option)
        self.assertEqual(drawn["--cheat-levels"], set("-0123456"))
        self.assertIn("mirror_planet", drawn["--map"])
        self.assertFalse(self_checks.NOT_DRAWN & set().union(*drawn.values()))
        with self.assertRaises(ValueError):
            self_checks.offered("--no-such-option")

    def test_the_leagues_own_leaders_are_named_where_they_can_sit_down(self) -> None:
        # Nobody draws them at random: until 2026-12-28 no nightly game had one.
        named: set[str] = set()
        for seed in range(1500):
            options = self_checks.shape(seed)
            chosen = dict(zip(options[::2], options[1::2]))
            civs = chosen.get("--civs", "").split(",") if "--civs" in chosen else []
            welcome = chosen.get("--ruleset") == "cpl_practice" and chosen["--map"] != "true_start_earth" \
                and chosen.get("--leader-pool", "civ6") == "civ6"
            self.assertEqual(bool(civs), welcome, options)
            self.assertLessEqual(len(civs), int(chosen["--players"]))
            self.assertEqual(len(civs), len(set(civs)))
            named.update(civs)
        self.assertEqual(named, set(self_checks.league_leaders()))
        self.assertEqual(len(named), 12)

    def test_a_night_goes_on_until_enough_games_had_a_league_leader(self) -> None:
        def seated(games: list[int]) -> int:
            return sum("--civs" in self_checks.shape(20261229000 + game) for game in games)
        self.assertEqual(self_checks.wanted_games(20261229000, 50, 0), list(range(50)))
        games = self_checks.wanted_games(20261229000, 50, 12)
        self.assertEqual(games[:50], list(range(50)))
        self.assertEqual(seated(games), 12)
        self.assertEqual(seated(games[50:]), len(games) - 50)
        self.assertEqual(sorted(set(games)), games)
        # Enough already: nothing is added.
        self.assertEqual(self_checks.wanted_games(20261229000, 200, 1), list(range(200)))

    def scripts_of_the_replay(self) -> list[str]:
        """The shell of the workflow's named steps, in their order."""
        workflow = (self_checks.ROOT / ".github/workflows/self-checks-again-manual-only.yml").read_text(encoding="utf-8")
        return [textwrap.dedent(part.split("        run: |\n")[1].split("\n      - ")[0])
                for part in workflow.split("      - name: ")[1:]]

    def test_github_puts_one_merge_alone_on_an_older_commit(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            origin, clone = Path(folder) / "origin", Path(folder) / "clone"
            who = {"GIT_CONFIG_GLOBAL": os.devnull, "GIT_CONFIG_SYSTEM": os.devnull, "PATH": "/usr/bin:/bin"}
            for role in ("AUTHOR", "COMMITTER"):
                who |= {f"GIT_{role}_NAME": "test", f"GIT_{role}_EMAIL": "test@users.noreply.github.com"}

            def git(at: Path, *words: str) -> str:
                return subprocess.run(["git", "-C", str(at), *words], env=who, check=True,
                                      capture_output=True, text=True).stdout.strip()

            origin.mkdir()
            git(origin, "init", "-q")
            git(origin, "config", "uploadpack.allowAnySHA1InWant", "true")
            commits = []
            for changed in ({"src/a": "old\n", "src/b": "old\n"}, {"src/a": "other\n"},
                            {"src/b": "fix\n", "docs/c": "told\n"}):
                for name, text in changed.items():
                    (origin / name).parent.mkdir(exist_ok=True)
                    (origin / name).write_text(text, encoding="utf-8")
                git(origin, "add", ".")
                git(origin, "commit", "-qm", "one")
                commits.append(git(origin, "rev-parse", "HEAD"))
            clone.mkdir()
            git(clone, "init", "-q")
            git(clone, "remote", "add", "origin", origin.as_uri())
            git(clone, "fetch", "-q", "--depth=1", "origin", commits[0])
            git(clone, "checkout", "-q", "FETCH_HEAD")
            subprocess.run(["bash", "-eo", "pipefail", "-c", self.scripts_of_the_replay()[0]], cwd=clone, check=True,
                           env=who | {"MERGES": commits[2]}, capture_output=True)
            self.assertEqual([(clone / name).read_text(encoding="utf-8") for name in ("src/a", "src/b")],
                             ["old\n", "fix\n"])
            self.assertFalse((clone / "docs/c").exists())

    def test_github_plays_again_what_a_night_names(self) -> None:
        _, build, play = self.scripts_of_the_replay()
        lines = [self_checks.again(70, 3, 1, self_checks.switches(), kind) for kind in self_checks.PLAYERS]
        asked = "; ".join(line.removeprefix("python3 tools/self_checks.py ") for line in lines)
        with tempfile.TemporaryDirectory() as folder:
            for name in ("cargo", "python3"):
                stub = Path(folder) / name
                stub.write_text('#!/bin/sh\necho "$(basename "$0") $*"\n', encoding="utf-8")
                stub.chmod(0o755)

            def said(script: str, again: str) -> subprocess.CompletedProcess[str]:
                return subprocess.run(["bash", "-eo", "pipefail", "-c", script], capture_output=True, text=True,
                                      env={"PATH": f"{folder}:/usr/bin:/bin", "AGAIN": again})

            self.assertEqual(sorted(said(play, asked).stdout.splitlines()), sorted(lines))
            for (binary, _), line in zip(self_checks.PLAYERS.values(), lines):
                built = said(build, line).stdout
                self.assertEqual(built.split("--bin ")[1:], [f"{binary}\n"])
            self.assertNotEqual(said(build, "--seed 70").returncode, 0)

    def test_nothing_checked_is_no_pass(self) -> None:
        self.assertEqual(self.run_it("--only", "NO_SUCH")[0], 2)
        self.assertEqual(self.run_it("--games", "0")[0], 2)
        self.assertEqual(self.run_it("--shapes", "0")[0], 2)
        self.assertEqual(self.run_it("--rules", "0")[0], 2)
        self.binary.unlink()
        self.assertEqual(self.run_it()[0], 2)

    def test_each_night_plays_other_maps(self) -> None:
        nights = [self_checks.tonight(datetime.date(2026, 12, day)) for day in (27, 28)]
        self.assertEqual(nights[1] - nights[0], 1000)


if __name__ == "__main__":
    unittest.main()

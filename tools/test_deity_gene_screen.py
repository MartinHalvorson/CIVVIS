#!/usr/bin/env python3
"""Tests for `tools/deity_gene_screen.py`."""

from __future__ import annotations

import contextlib
import io
import json
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest import mock

TOOLS = Path(__file__).resolve().parent
if str(TOOLS) not in sys.path:
    sys.path.insert(0, str(TOOLS))

import deity_gene_screen as dgs  # noqa: E402

# Rows copied from GENE_HEURISTIC_RANKING.md on 2026-12-23. Every batch rewrites
# the real table, so a test that needs a number or a default reads this one: a
# gene at -0.01% turned positive in the next batch, and the test that expected
# it negative kept that batch from publishing.
FIXED_RANKING = (
    "| Rank | Gene | Description | Best version \\| Total versions | Default | P(>0) | Last | Prior | Third "
    "| Total (on) | Total (off) | Diff | Score | Techs |\n"
    "|---:|---|---|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|\n"
    "| 17 | `settle-sooner` | Price a Settler's walk per turn. | 1 \\| 1 | off | 100.0% | +18 | +17 | +21 "
    "| 17.41% (n=44,956) | 16.42% (n=135,044) | 0.99% | +0.14% ±0.12% | +0.15% ±0.20% |\n"
    "| 24 | `battle-planner` | The force's turn is planned jointly. | 1 \\| 3 | off | 100.0% | +7 | +16 | +8 "
    "| v1 17.37% (n=26,916) · v3 16.98% (n=81,050) | v1 16.54% (n=153,084) · v3 16.41% (n=98,950) | 0.83% "
    "| +0.16% ±0.18% | +0.13% ±0.29% |\n"
    "| 484 | `raids-cut-tourism` | Raids cut tourism. | 1 \\| 1 | **on** | 48.0% | +10 | -6 | -4 "
    "| 16.66% (n=105,301) | 16.67% (n=74,699) | -0.01% | -0.31% ±0.12% | -0.41% ±0.20% |\n"
)


def _fixed_ranking(root: Path) -> Path:
    path = root / "ranking.md"
    path.write_text(FIXED_RANKING, encoding="utf-8")
    return path


def _make_header(
    genes: list[str],
    screened: list[str] | None = None,
    turns: int = 120,
    rivals: str = "firaxis-faithful",
    rival_mod: str = "rhai-5-live",
) -> dict:
    return {
        "kind": "header",
        "genes": genes,
        "screened": screened if screened is not None else [],
        "players": 6,
        "turns": turns,
        "start_seed": 92000000,
        "difficulty": "deity",
        "rivals": rivals,
        "handicap": "rivals",
        "rival_chairs": 5,
        "rival_mod": rival_mod,
        "build": {
            "commit": "abcdef1234567890",
            "genes_sha256": "1111222233334444",
            "binary_sha256": "5555666677778888",
        },
    }


def _make_game_rows(
    seed: int,
    *,
    genome: str = "101",
    win: bool = False,
    alive: bool = True,
    turn: int = 120,
    victory: str = "score",
    score: int = 300,
    best_rival_score: int = 1000,
    rival_victory: str = "score",
    cities_lost: int = 0,
    cities_lost_100: int | None = None,
    cities_taken: int = 0,
    units_killed: int = 20,
    units_lost: int = 10,
    capital_held: bool = True,
    trace: list[dict] | None = None,
) -> list[dict]:
    if trace is None:
        trace = [
            {"turn": 80, "alive": alive, "production": 50.0 if alive else 0.0, "cities": 4 if alive else 0},
            {"turn": 100, "alive": alive, "production": 80.0 if alive else 0.0, "cities": 5 if alive else 0},
        ]
    measured = {
        "kind": "game",
        "seed": seed,
        "arm": 0,
        "seat": 0,
        "genome": genome,
        "win": win,
        "winner": 0 if win else 1,
        "victory": victory,
        "turn": turn,
        "score": score,
        "score_share": score / max(1, score + best_rival_score),
        "alive": alive,
        "cities_lost": cities_lost,
        "cities_taken": cities_taken,
        "units_killed": units_killed,
        "units_lost": units_lost,
        "capital_held": capital_held,
        "trace": trace,
    }
    if cities_lost_100 is not None:
        measured["cities_lost_100"] = cities_lost_100
    rival = {
        "kind": "rival",
        "seed": seed,
        "arm": 0,
        "seat": 1,
        "genome": "",
        "win": not win,
        "winner": 0 if win else 1,
        "victory": rival_victory,
        "turn": turn,
        "score": best_rival_score,
        "score_share": best_rival_score / max(1, score + best_rival_score),
        "alive": True,
    }
    return [measured, rival]


def _write_jsonl(path: Path, header: dict, rows: list[dict]) -> Path:
    lines = [json.dumps(header)] + [json.dumps(r) for r in rows]
    path.write_text("\n".join(lines) + "\n", encoding="utf-8")
    return path


class TestProfilesAndCliArgs(unittest.TestCase):
    def test_expected_profiles_exist_with_calibrated_flags(self) -> None:
        self.assertEqual(
            set(dgs.PROFILES.keys()),
            {
                "rhai-5-live",
                "rhai-5-live-whole",
                "rhai-5-live-science",
                "deity-no-diplo",
                "deity-no-diplo-religion",
                "deity-duel-domination",
                "cpl-stressor-viable",
                "cpl-stressor-science",
                "cpl-stressor-whole",
            },
        )
        rhai = dgs.PROFILES["rhai-5-live"]
        self.assertIn("--rival-mod", rhai.gene_screen_args)
        self.assertIn("rhai-5-live", rhai.gene_screen_args)
        self.assertIn("--rival-host-tactics", rhai.gene_screen_args)
        args = rhai.gene_screen_args
        self.assertEqual(args[args.index("--rival-war-pace") + 1], "560")
        self.assertEqual(args[args.index("--rival-luxury-sales") + 1], "60")
        self.assertIn("--rival-live-yields", args)
        self.assertEqual(args[args.index("--rival-peace-rate") + 1], "65")
        self.assertIn("120", rhai.gene_screen_args)
        self.assertIn("--trace", rhai.gene_screen_args)

        whole = dgs.PROFILES["rhai-5-live-whole"]
        fight = args[: args.index("--turns")]
        self.assertEqual(whole.gene_screen_args[: len(fight)], fight)
        self.assertEqual(whole.gene_screen_args[whole.gene_screen_args.index("--turns") + 1], "250")
        self.assertNotIn("--victories", whole.gene_screen_args)
        self.assertIn("--rival-live-yields", whole.gene_screen_args)
        self.assertNotIn("--seat-cheat-level", whole.gene_screen_args)

        even = dgs.PROFILES["rhai-5-live-science"].gene_screen_args
        shared = dgs.RHAI_WHOLE_GAME_ARGS
        self.assertEqual(whole.gene_screen_args[: len(shared)], shared)
        self.assertEqual(even[: len(shared)], shared)
        self.assertEqual(shared[shared.index("--rival-peace-rate") + 1], "65")
        self.assertIn("--rival-statue", whole.gene_screen_args)
        self.assertIn("--assigned-lanes-stay", whole.gene_screen_args, "the seat plays as a live seat")
        self.assertNotIn("--assigned-lanes-stay", shared)
        self.assertEqual(shared[shared.index("--rival-victory-pace") + 1], "280")
        self.assertNotIn("diplomatic", even[even.index("--victories") + 1])
        self.assertEqual(even[even.index("--seat-cheat-level") + 1], "2")

        nodip = dgs.PROFILES["deity-no-diplo-religion"]
        self.assertIn("domination,science,culture,score", nodip.gene_screen_args)
        self.assertIn("--rival-rung", nodip.gene_screen_args)
        self.assertIn("--rival-pace", nodip.gene_screen_args)

        # The roadmap's target closes one victory, and our seat gets no bonuses.
        target = dgs.PROFILES["deity-no-diplo"].gene_screen_args
        self.assertEqual(set(target[target.index("--victories") + 1].split(",")),
                         {"domination", "science", "culture", "religious", "score"})
        self.assertNotIn("--seat-cheat-level", target)
        for profile in (target, nodip.gene_screen_args):
            self.assertEqual(profile[: len(dgs.STOCK_RIVAL_ARGS)], dgs.STOCK_RIVAL_ARGS, "the same rivals")

        duel = dgs.PROFILES["deity-duel-domination"]
        self.assertIn("pangaea", duel.gene_screen_args)
        self.assertIn("domination,score", duel.gene_screen_args)
        self.assertIn("--players", duel.gene_screen_args)
        self.assertIn("2", duel.gene_screen_args)

        self.assertEqual(
            dgs.CPL_STRESSOR_BASE_ARGS,
            (
                "--table-mix", "cpl:100",
                "--cpl-unstack",
                "--cpl-refuse", "both",
                "--cpl-seconds-per-order", "3",
                "--cpl-raiders", "2",
                "--cpl-ffa", "6",
                "--turns", "250",
            ),
        )
        expected_cpl_metrics = (
            "finish_pp",
            "game_elo",
            "win_pp",
            "turn_margin",
            "score_ratio",
        )
        self.assertEqual(dgs.CPL_STRESSOR_PRIMARY_METRICS, expected_cpl_metrics)

        cpl_viable = dgs.PROFILES["cpl-stressor-viable"]
        cpl_science = dgs.PROFILES["cpl-stressor-science"]
        cpl_whole = dgs.PROFILES["cpl-stressor-whole"]
        for name, prof, expected_args in (
            (
                "cpl-stressor-viable",
                cpl_viable,
                (*dgs.CPL_STRESSOR_BASE_ARGS, "--target-mix", "science,culture,domination,production,civvis"),
            ),
            (
                "cpl-stressor-science",
                cpl_science,
                (*dgs.CPL_STRESSOR_BASE_ARGS, "--target-mix", "science"),
            ),
            (
                "cpl-stressor-whole",
                cpl_whole,
                dgs.CPL_STRESSOR_BASE_ARGS,
            ),
        ):
            self.assertEqual(prof.name, name)
            self.assertEqual(prof.gene_screen_args, expected_args)
            self.assertEqual(prof.primary_metrics, expected_cpl_metrics)
            self.assertEqual(prof.default_turns, 250)
            self.assertIsNone(prof.live_reference)
            self.assertTrue(prof.description)
            self.assertTrue(prof.reference_note)

    def test_profile_cli_overrides_do_not_mutate_profile(self) -> None:
        prof = dgs.PROFILES["rhai-5-live"]
        original = prof.gene_screen_args
        overridden = dgs.profile_cli_args(
            prof,
            turns=250,
            difficulty="immortal",
            target_mix="science,domination",
            extra_args=["--seat-civ", "Rome"],
        )
        self.assertEqual(prof.gene_screen_args, original)
        self.assertEqual(overridden[overridden.index("--turns") + 1], "250")
        self.assertEqual(overridden[overridden.index("--difficulty") + 1], "immortal")
        self.assertEqual(overridden[overridden.index("--target-mix") + 1], "science,domination")
        self.assertIn("--seat-civ", overridden)
        self.assertIn("Rome", overridden)


    def test_whole_games_on_the_short_rhai_field_are_warned_about(self) -> None:
        short, whole = dgs.PROFILES["rhai-5-live"], dgs.PROFILES["rhai-5-live-whole"]
        self.assertIsNone(dgs.short_field_warning(short, None))
        self.assertIsNone(dgs.short_field_warning(short, 120))
        self.assertIn("rhai-5-live-whole", dgs.short_field_warning(short, 250) or "")
        self.assertIsNone(dgs.short_field_warning(whole, None))
        self.assertIsNone(dgs.short_field_warning(whole, 250))


class TestTheBuildThatPlaysTestGames(unittest.TestCase):
    ROOT = Path(__file__).resolve().parents[1]

    def profile(self, name):
        manifest = (self.ROOT / "Cargo.toml").read_text(encoding="utf-8")
        body = manifest.split(f"\n[profile.{name}]\n", 1)[1].split("\n[", 1)[0]
        lines = [line.split(" = ") for line in body.splitlines() if " = " in line and line[0] != "#"]
        return dict(lines)

    def test_it_is_the_gates_build_without_the_debug_assertions(self):
        """And nothing else apart, or it is no longer known to play the same
        games; and the gate's own keeps them."""
        self.assertEqual(self.profile("games"), {"inherits": '"ci"', "debug-assertions": "false"})
        self.assertEqual(self.profile("ci")["debug-assertions"], "true")

    def test_nothing_the_gate_runs_is_built_with_it(self):
        for workflow in (self.ROOT / ".github" / "workflows").glob("*.yml"):
            with self.subTest(workflow=workflow.name):
                self.assertNotRegex(workflow.read_text(encoding="utf-8"), r"profile[ =]games")

    def test_the_newest_build_plays_whichever_profile_made_it(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder) / "tree"
            env = {k: v for k, v in os.environ.items() if k != "CIVVIS_GENE_SCREEN_BIN"}
            with mock.patch.object(dgs, "ROOT", root), mock.patch.dict(os.environ, env, clear=True):
                with self.assertRaisesRegex(FileNotFoundError, "--profile games "):
                    dgs.discover_gene_screen_binary()
                for age, profile in enumerate(("release", "ci", "games", "release")):
                    program = root / "target" / profile / "gene_screen"
                    program.parent.mkdir(parents=True, exist_ok=True)
                    program.write_text("")
                    program.chmod(0o755)
                    os.utime(program, (1000 + age, 1000 + age))
                    self.assertEqual(dgs.discover_gene_screen_binary(), program)


class TestVersionFamiliesAndGenomes(unittest.TestCase):
    def test_build_families_and_toggle_replaces_active_sibling(self) -> None:
        tags = [
            "battle-planner",
            "battle-planner-2",
            "battle-planner-3",
            "settle-sooner",
            "raids-cut-tourism",
            "connect-the-luxury",
            "connect-the-luxury-2",
            "duel-war-learns-the-castle-2",
            "duel-war-learns-the-castle-3",
        ]
        fams = dgs.build_families(tags)
        self.assertEqual(
            fams["battle-planner"],
            ("battle-planner", "battle-planner-2", "battle-planner-3"),
        )
        self.assertEqual(
            fams["duel-war-learns-the-castle-2"],
            ("duel-war-learns-the-castle-2", "duel-war-learns-the-castle-3"),
        )
        self.assertNotIn("settle-sooner", fams)

        baseline = ["battle-planner-3", "connect-the-luxury", "raids-cut-tourism"]
        toggled, was_on, replaced = dgs.toggle_gene_in_genome(baseline, "battle-planner", fams)
        self.assertFalse(was_on)
        self.assertEqual(replaced, ["battle-planner-3"])
        self.assertIn("battle-planner", toggled)
        self.assertNotIn("battle-planner-3", toggled)

        toggled_off, was_on_2, replaced_2 = dgs.toggle_gene_in_genome(baseline, "raids-cut-tourism", fams)
        self.assertTrue(was_on_2)
        self.assertEqual(replaced_2, [])
        self.assertNotIn("raids-cut-tourism", toggled_off)

    def test_apply_genome_bundle_and_validation(self) -> None:
        fams = dgs.build_families(["bp", "bp-2", "alpha", "beta"])
        baseline = ["bp-2", "alpha"]
        treated, replaced = dgs.apply_genome_bundle(baseline, ["bp", "beta"], ["alpha"], fams)
        self.assertEqual(set(treated), {"bp", "beta"})
        self.assertEqual(replaced, ["bp-2"])

        with self.assertRaises(ValueError):
            dgs.apply_genome_bundle(baseline, ["alpha"], ["alpha"], fams)
        with self.assertRaises(ValueError):
            dgs.apply_genome_bundle(baseline, ["bp", "bp-2"], [], fams)

    def test_expand_random_screen_genes_includes_default_on_siblings(self) -> None:
        fams = dgs.build_families(["bp", "bp-2", "bp-3", "solo"])
        expanded = dgs.expand_random_screen_genes(["bp", "solo"], ["bp-3"], fams)
        self.assertEqual(expanded, ["bp", "bp-2", "bp-3", "solo"])


class TestMetricExtraction(unittest.TestCase):
    def test_extracts_all_graded_metrics_for_win_elim_rival_win_and_duel(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "rows.jsonl"
            header = _make_header(["g1", "g2"], turns=250)
            rows: list[dict] = []
            # Seed 1: our Science win at t170
            rows.extend(
                _make_game_rows(
                    1,
                    win=True,
                    alive=True,
                    turn=170,
                    victory="science",
                    score=900,
                    best_rival_score=1000,
                    cities_taken=2,
                    units_killed=30,
                    units_lost=10,
                    trace=[
                        {"turn": 80, "alive": True, "production": 90.0},
                        {"turn": 100, "alive": True, "production": 145.5},
                    ],
                )
            )
            # Seed 2: eliminated between t80 and t90 (game ran to t200)
            rows.extend(
                _make_game_rows(
                    2,
                    win=False,
                    alive=False,
                    turn=200,
                    victory="science",
                    rival_victory="science",
                    score=60,
                    best_rival_score=1200,
                    cities_lost=4,
                    cities_lost_100=3,
                    units_killed=12,
                    units_lost=0,
                    capital_held=False,
                    trace=[
                        {"turn": 80, "alive": True, "production": 25.0},
                        {"turn": 90, "alive": False, "production": 0.0},
                        {"turn": 100, "alive": False, "production": 0.0},
                    ],
                )
            )
            # Seed 3: alive loss to rival Science victory at t180
            rows.extend(
                _make_game_rows(
                    3,
                    win=False,
                    alive=True,
                    turn=180,
                    victory="science",
                    rival_victory="science",
                    score=500,
                    best_rival_score=1000,
                    cities_lost=1,
                    cities_lost_100=0,
                    cities_taken=1,
                    units_killed=15,
                    units_lost=5,
                    trace=[
                        {"turn": 80, "alive": True, "production": 60.0},
                        {"turn": 100, "alive": True, "production": 110.0},
                    ],
                )
            )
            _write_jsonl(path, header, rows)
            _, records = dgs.extract_game_records(path)
            self.assertEqual(len(records), 3)

            r1, r2, r3 = records
            self.assertEqual(r1.metrics["win_pp"], 100.0)
            self.assertAlmostEqual(r1.metrics["turn_margin"], 80.0)
            self.assertAlmostEqual(r1.metrics["score_ratio"], 0.9)
            self.assertAlmostEqual(r1.metrics["t100_production"], 145.5)
            self.assertAlmostEqual(r1.metrics["kd_ratio"], 3.0)

            self.assertEqual(r2.metrics["alive_t80_pp"], 100.0)
            self.assertEqual(r2.metrics["alive_t100_pp"], 0.0)
            self.assertEqual(r2.death_turn, 90)
            self.assertAlmostEqual(r2.metrics["turn_margin"], -160.0)
            self.assertAlmostEqual(r2.metrics["cities_lost_100"], 3.0)
            self.assertAlmostEqual(r2.metrics["cities_lost"], 4.0)
            self.assertAlmostEqual(r2.metrics["t100_production"], 0.0)
            self.assertAlmostEqual(r2.metrics["kd_ratio"], 12.0)  # div by max(1, 0)

            self.assertEqual(r3.metrics["win_pp"], 0.0)
            self.assertAlmostEqual(r3.metrics["turn_margin"], -70.0)
            self.assertEqual(r3.rival_victory, "science")
            self.assertEqual(r3.rival_win_turn, 180)
            self.assertAlmostEqual(r3.metrics["cities_taken"], 1.0)

            # Written before a row said how close the seat came: the Score stands in.
            self.assertAlmostEqual(r1.metrics["finish_pp"], 100.0)
            self.assertAlmostEqual(r1.metrics["game_elo"], 380.0)
            self.assertLess(r2.metrics["finish_pp"], 100.0)

    def test_finish_and_game_elo_come_off_the_row(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "rows.jsonl"
            rows = _make_game_rows(1, win=False, score=100, best_rival_score=1000)
            for row in rows:
                if row["kind"] == "game":
                    row["finish"] = 0.8
            _write_jsonl(path, _make_header(["g1"], turns=250), rows)
            _, (record,) = dgs.extract_game_records(path)
        self.assertAlmostEqual(record.metrics["finish_pp"], 80.0)
        self.assertAlmostEqual(record.metrics["game_elo"], 128.0)  # 160 x 0.8, and no win


class TestFieldAgainstLiveGames(unittest.TestCase):
    """A field that stops treating the seat as live rivals do says so."""

    def records(self, wars, contacts, friends=2, games=60):
        rows = []
        for seed in range(games):
            measured, rival = _make_game_rows(seed, alive=seed % 3 != 0)
            if wars is not None and wars[seed % len(wars)]:  # the screen leaves an empty list out
                measured["war_starts"] = wars[seed % len(wars)]
            if wars is not None:
                measured["rival_contacts"] = [{"turn": turn, "rival": turn} for turn in contacts]
                measured["rival_friend_census"] = [[10, 0], [20, 0], [20, friends], [30, 30]]
            rows += [measured, rival]
        with tempfile.TemporaryDirectory() as tmp:
            path = _write_jsonl(Path(tmp) / "f.jsonl", _make_header(["settle-sooner"], turns=120), rows)
            return dgs.extract_game_records(path)[1]

    def checked(self, *args):
        profile = dgs.PROFILES["rhai-5-live"]
        return {c["mark"]: c for c in dgs.summarize_records(self.records(*args), profile)["field_check"]}

    def test_a_field_like_the_live_games_passes(self):
        found = self.checked([[40, 70], [50, 90, 110], [44], [60, 80, 99]], [20, 50, 70, 90, 115])
        self.assertEqual(set(found), set(dgs.PROFILES["rhai-5-live"].live_reference))
        self.assertEqual([c["mark"] for c in found.values() if c["off"]], [])
        self.assertAlmostEqual(found["wars_100"]["field"], 2.0)  # turns 110 and 115 are past the mark
        self.assertAlmostEqual(found["met_100"]["field"], 4.0)

    def test_whole_games_whose_rivals_launch_early_are_called_off(self):
        """A rival's Science win is read, any other end of the game is not."""
        for end, off in ((174, False), (125, True)):
            rows = []
            for seed in range(60):
                measured, rival = _make_game_rows(seed, alive=seed % 3 != 0, turn=end + seed % 5)
                rival.update(win=seed % 2 == 0, victory="science" if seed % 4 == 0 else "culture")
                rows += [measured, rival]
            with tempfile.TemporaryDirectory() as tmp:
                path = _write_jsonl(Path(tmp) / "w.jsonl", _make_header(["settle-sooner"], turns=250), rows)
                records = dgs.extract_game_records(path)[1]
            marks = {c["mark"]: c for c in dgs.field_check(dgs.PROFILES["rhai-5-live-whole"], records)}
            self.assertEqual(marks["rival_science_turn"]["games"], 15)
            self.assertEqual(marks["rival_science_turn"]["off"], off)
            short = {c["mark"] for c in dgs.field_check(dgs.PROFILES["rhai-5-live"], records)}
            self.assertNotIn("rival_science_turn", short)

    def test_our_own_growth_is_read_at_turn_100(self):
        """A seat that grows unlike the live one is called off, and a dead one has no economy to compare."""
        def field(population, **last):
            rows = []
            for seed in range(40):
                measured, rival = _make_game_rows(seed)
                measured["trace"] = [
                    {"turn": 90, "alive": True, "cities": 1, "population": 1, "science": 1.0, "production": 1.0, "techs": 1},
                    {"turn": 100, "alive": True, "cities": 6 + seed % 2, "population": population + seed % 5,
                     "science": 60.0, "production": 90.0, "techs": 25, **last}]
                rows += [measured, rival]
            with tempfile.TemporaryDirectory() as tmp:
                path = _write_jsonl(Path(tmp) / "g.jsonl", _make_header(["settle-sooner"], turns=250), rows)
                records = dgs.extract_game_records(path)[1]
            return {c["mark"]: c for c in dgs.field_check(dgs.PROFILES["deity-no-diplo"], records)}

        live = field(40)
        self.assertAlmostEqual(live["population_100"]["field"], 42.0)
        self.assertAlmostEqual(live["cities_100"]["field"], 6.5)
        self.assertEqual([name for name, c in live.items() if c["off"]], [])
        self.assertTrue(field(80)["population_100"]["off"])
        self.assertNotIn("population_100", field(40, alive=False))

    def test_a_game_without_a_war_counts_as_none(self):
        found = self.checked([[40, 70, 90], []], [20, 50, 70, 90])
        self.assertAlmostEqual(found["wars_100"]["field"], 1.5)
        self.assertAlmostEqual(found["war_by_45"]["field"], 0.5)
        self.assertEqual(found["wars_100"]["games"], 60)

    def test_the_wars_of_2026_12_24_are_called_off(self):
        """Contact as live, wars three weeks of turns early: 88% at war by t45."""
        found = self.checked([[21, 30, 39], [25, 33, 60], [31, 40, 70]], [20, 50, 70, 90])
        self.assertTrue(found["wars_100"]["off"] and found["war_by_45"]["off"])
        self.assertFalse(found["met_100"]["off"])

    def test_the_friendships_of_2026_12_24_are_called_off(self):
        """Chairs that befriended the seat at the rate of Firaxis' own AI."""
        live, firaxis = (self.checked([[40, 70]], [20, 50, 70, 90], friends)["friends_90"] for friends in (2, 9))
        self.assertAlmostEqual(live["field"], 0.04)  # the band from turn 91 is not read
        self.assertFalse(live["off"])
        self.assertAlmostEqual(firaxis["field"], 0.18)
        self.assertTrue(firaxis["off"])

    def test_the_report_warns_and_a_file_without_the_readings_does_not(self):
        profile = dgs.PROFILES["rhai-5-live"]
        for wars, warns in (([[21, 30, 39]], True), (None, False)):
            report = {"profile": profile.name, "meta": {"generated_utc": "", "mode": "paired"}, "results": [],
                      "summary": {}, "baseline_summary": dgs.summarize_records(self.records(wars, [20]), profile)}
            said = dgs.render_markdown(report)
            self.assertEqual("no longer treats the seat as live rivals do" in said, warns)
            self.assertIn("alive at t100 0.67 (live 0.67)", said)


class TestStatisticsAndInversions(unittest.TestCase):
    def test_paired_delta_and_lower_is_better_orientation(self) -> None:
        on_scores = {i: 0.50 + 0.01 * (i % 4) for i in range(20)}
        off_scores = {i: 0.40 + 0.01 * (i % 4) for i in range(20)}
        d = dgs.paired_metric_delta("score_ratio", on_scores, off_scores, bootstrap_samples=500)
        self.assertAlmostEqual(d.delta, 0.10, places=6)
        self.assertEqual(d.se, 0.0)
        self.assertEqual(d.p_beneficial, 1.0)

        # Noisy beneficial reduction in cities_lost_100 (negative delta is good!)
        on_lost = {i: float(1 if i % 3 == 0 else 0) for i in range(30)}
        off_lost = {i: float(2 + (i % 2)) for i in range(30)}
        d_lost = dgs.paired_metric_delta("cities_lost_100", on_lost, off_lost, bootstrap_samples=800)
        self.assertLess(d_lost.delta, -1.0)
        self.assertLess(d_lost.z, -5.0)
        self.assertGreater(d_lost.signed_z, 5.0)
        self.assertGreater(d_lost.p_beneficial, 0.99)
        self.assertLess(d_lost.ci95_high, 0.0)

    def test_spearman_rank_correlation(self) -> None:
        self.assertAlmostEqual(dgs.spearman_rank_correlation([1, 2, 3, 4], [10, 20, 30, 40]), 1.0)
        self.assertAlmostEqual(dgs.spearman_rank_correlation([1, 2, 3, 4], [40, 30, 20, 10]), -1.0)
        self.assertIsNone(dgs.spearman_rank_correlation([1, 2], [2, 1]))

    def test_orthogonal_hadamard_and_plackett_burman_foldover_matrices(self) -> None:
        for order, k in ((4, 3), (8, 7), (12, 11), (16, 15)):
            with self.subTest(order=order, k=k):
                mat, design = dgs.foldover_design_matrix(order, k, seed=12345)
                self.assertEqual(design, f"orthogonal-hadamard-{order}")
                self.assertEqual(len(mat), order)
                for c in range(k):
                    self.assertEqual(sum(row[c] for row in mat), 0)
                    for c2 in range(k):
                        dot = sum(row[c] * row[c2] for row in mat)
                        self.assertEqual(dot, order if c == c2 else 0)

        # Fallback when k >= blocks or non-Hadamard block count
        mat_fb, design_fb = dgs.foldover_design_matrix(6, 5, seed=99)
        self.assertEqual(design_fb, "balanced-random-foldover")
        self.assertEqual(len(mat_fb), 6)
        for c in range(5):
            self.assertEqual(sum(row[c] for row in mat_fb), 0)

    def test_prince_ranking_parser_reads_real_ranking_table(self) -> None:
        # What stays true from one batch to the next: the layout, not the numbers.
        entries = dgs.parse_prince_ranking(dgs.DEFAULT_RANKING)
        self.assertGreater(len(entries), 800)
        self.assertEqual({entry.default_on for entry in entries.values()}, {True, False})
        measured = [entry for entry in entries.values() if entry.diff_pp is not None]
        self.assertGreater(len(measured), 700)
        for entry in measured:
            self.assertLess(abs(entry.diff_pp or 0.0), 20.0, entry.tag)
            if entry.p_positive_pct is not None:
                self.assertTrue(0.0 <= entry.p_positive_pct <= 100.0, entry.tag)

    def test_prince_ranking_parser_reads_each_column(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            entries = dgs.parse_prince_ranking(_fixed_ranking(Path(tmp)))
        self.assertEqual(sorted(entries), ["battle-planner", "raids-cut-tourism", "settle-sooner"])
        bp = entries["battle-planner"]
        self.assertEqual((bp.rank, bp.default_on, bp.p_positive_pct, bp.diff_pp), (24, False, 100.0, 0.83))
        self.assertEqual(bp.batch_deltas, (7, 16, 8))
        rct = entries["raids-cut-tourism"]
        self.assertEqual((rct.rank, rct.default_on, rct.p_positive_pct, rct.diff_pp), (484, True, 48.0, -0.01))
        self.assertEqual(rct.batch_deltas, (10, -6, -4))

    def test_inversion_and_agreement_classification(self) -> None:
        profile = dgs.PROFILES["rhai-5-live"]
        prince_good = dgs.PrinceRankingEntry(
            rank=20, tag="prince-star", description="", versions="1 | 1",
            default_on=False, p_positive_pct=99.0, batch_deltas=(10, 10, 10), diff_pp=0.60,
        )
        prince_bad = dgs.PrinceRankingEntry(
            rank=810, tag="prince-dud", description="", versions="1 | 1",
            default_on=True, p_positive_pct=3.0, batch_deltas=(-10, -10, -10), diff_pp=-0.45,
        )

        # Strong negative on Deity -> INVERSION (strong) vs prince_good
        hurt_deltas = {
            "alive_t80_pp": dgs.MetricDelta("alive_t80_pp", 40, 40, True, 60, 80, -20, 8, -2.5, -35, -5, 0.01),
            "alive_t100_pp": dgs.MetricDelta("alive_t100_pp", 40, 40, True, 45, 65, -20, 8, -2.5, -35, -5, 0.01),
            "cities_lost_100": dgs.MetricDelta("cities_lost_100", 40, 40, True, 2.5, 1.8, 0.7, 0.3, 2.33, 0.1, 1.3, 0.01),
            "score_ratio": dgs.MetricDelta("score_ratio", 40, 40, True, 0.20, 0.26, -0.06, 0.025, -2.4, -0.11, -0.01, 0.01),
            "win_pp": dgs.MetricDelta("win_pp", 40, 40, True, 0, 0, 0, 0, 0, 0, 0, 0.5),
        }
        v_inv = dgs.summarize_gene_verdict(profile, hurt_deltas, prince_good)
        self.assertTrue(v_inv["inverted"])
        self.assertEqual(v_inv["prince_vs_deity"], "INVERSION (strong)")
        self.assertEqual(v_inv["deity_signal"], "hurts")

        # Same hurt_deltas vs prince_bad -> AGREE (strong)
        v_agree = dgs.summarize_gene_verdict(profile, hurt_deltas, prince_bad)
        self.assertFalse(v_agree["inverted"])
        self.assertEqual(v_agree["prince_vs_deity"], "AGREE (strong)")

        # Flat noise -> unresolved (never falsely labeled inverted)
        flat_deltas = {
            "alive_t80_pp": dgs.MetricDelta("alive_t80_pp", 40, 40, True, 79, 80, -1, 5, -0.2, -11, 9, 0.42),
            "alive_t100_pp": dgs.MetricDelta("alive_t100_pp", 40, 40, True, 61, 62, -1, 6, -0.17, -13, 11, 0.43),
            "cities_lost_100": dgs.MetricDelta("cities_lost_100", 40, 40, True, 1.9, 1.85, 0.05, 0.3, 0.17, -0.5, 0.6, 0.43),
            "score_ratio": dgs.MetricDelta("score_ratio", 40, 40, True, 0.22, 0.225, -0.005, 0.02, -0.25, -0.04, 0.03, 0.40),
            "win_pp": dgs.MetricDelta("win_pp", 40, 40, True, 0, 0, 0, 0, 0, 0, 0, 0.5),
        }
        v_flat = dgs.summarize_gene_verdict(profile, flat_deltas, prince_good)
        self.assertFalse(v_flat["inverted"])
        self.assertEqual(v_flat["prince_vs_deity"], "unresolved")


class TestEndToEndAnalyzeAndModes(unittest.TestCase):
    def test_paired_and_paired_random_and_random_analysis_and_markdown(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            genes = ["settle-sooner", "raids-cut-tourism"]
            hdr = _make_header(genes, screened=genes, turns=120)

            base_rows, arm_ss_rows, arm_rct_rows = [], [], []
            for s in range(100, 120):
                base_alive = (s % 2 == 0)
                base_rows.extend(
                    _make_game_rows(
                        s, genome="01", alive=base_alive, score=220 if base_alive else 70,
                        cities_lost=1 if base_alive else 4, cities_lost_100=1 if base_alive else 4,
                    )
                )
                # settle-sooner ON hurts survival & score (creates inversion vs Prince!)
                ss_alive = (s % 4 == 0)
                arm_ss_rows.extend(
                    _make_game_rows(
                        s, genome="11", alive=ss_alive, score=170 if ss_alive else 55,
                        cities_lost=2 if ss_alive else 5, cities_lost_100=2 if ss_alive else 5,
                    )
                )
                # raids-cut-tourism turned OFF hurts -> meaning ON helps (also inversion vs Prince!)
                rct_off_alive = (s % 5 == 0)
                arm_rct_rows.extend(
                    _make_game_rows(
                        s, genome="00", alive=rct_off_alive, score=150 if rct_off_alive else 50,
                        cities_lost=2 if rct_off_alive else 5, cities_lost_100=2 if rct_off_alive else 5,
                    )
                )

            base_path = _write_jsonl(root / "base.jsonl", hdr, base_rows)
            ss_path = _write_jsonl(root / "ss.jsonl", hdr, arm_ss_rows)
            rct_path = _write_jsonl(root / "rct.jsonl", hdr, arm_rct_rows)

            manifest = {
                "profile": "rhai-5-live",
                "mode": "paired",
                "games": 20,
                "start_seed": 100,
                "baseline_jsonl": str(base_path),
                "arms": [
                    {"tag": "settle-sooner", "jsonl": str(ss_path), "baseline_was_on": False, "replaced_siblings": []},
                    {"tag": "raids-cut-tourism", "jsonl": str(rct_path), "baseline_was_on": True, "replaced_siblings": []},
                ],
            }
            manifest_path = root / "manifest.json"
            manifest_path.write_text(json.dumps(manifest), encoding="utf-8")

            json_out = root / "report.json"
            md_out = root / "report.md"
            ranking = _fixed_ranking(root)
            buf = io.StringIO()
            with contextlib.redirect_stdout(buf):
                rc = dgs.main([
                    "analyze",
                    "--manifest", str(manifest_path),
                    "--ranking", str(ranking),
                    "--bootstrap", "300",
                    "--json", str(json_out),
                    "--markdown", str(md_out),
                ])
            self.assertEqual(rc, 0)
            rep = json.loads(json_out.read_text(encoding="utf-8"))
            self.assertEqual(rep["profile"], "rhai-5-live")
            by_tag = {r["tag"]: r for r in rep["results"]}
            # settle-sooner ON hurt -> negative delta on alive_t100_pp
            self.assertLess(by_tag["settle-sooner"]["metrics"]["alive_t100_pp"]["delta"], -10.0)
            self.assertTrue(by_tag["settle-sooner"]["verdict"]["inverted"])
            # raids-cut-tourism ON helped (baseline was ON, arm was OFF & worse) -> positive delta
            self.assertGreater(by_tag["raids-cut-tourism"]["metrics"]["alive_t100_pp"]["delta"], 10.0)
            self.assertTrue(by_tag["raids-cut-tourism"]["verdict"]["inverted"])
            md_text = md_out.read_text(encoding="utf-8")
            self.assertIn("INVERSION", md_text)
            self.assertIn("`settle-sooner`", md_text)
            self.assertIn("`raids-cut-tourism`", md_text)

            # Random multi-gene screen analysis on combined rows
            rand_path = _write_jsonl(root / "random.jsonl", hdr, base_rows + arm_ss_rows + arm_rct_rows)
            buf2 = io.StringIO()
            with contextlib.redirect_stdout(buf2):
                rc2 = dgs.main([
                    "analyze",
                    "--profile", "rhai-5-live",
                    "--random", str(rand_path),
                    "--ranking", str(ranking),
                    "--bootstrap", "200",
                ])
            self.assertEqual(rc2, 0)
            self.assertIn("`settle-sooner`", buf2.getvalue())

            # Paired-random foldover blocks
            pr_manifest = {
                "profile": "rhai-5-live",
                "mode": "paired-random",
                "games": 20,
                "start_seed": 100,
                "genes": ["settle-sooner", "raids-cut-tourism"],
                "baseline_tags": ["raids-cut-tourism"],
                "blocks": [
                    {
                        "block": 0,
                        "start_seed": 100,
                        "games": 20,
                        "genome_a": ["settle-sooner"],
                        "genome_b": ["raids-cut-tourism"],
                        "jsonl_a": str(arm_ss_rows and ss_path),
                        "jsonl_b": str(base_path),
                    }
                ],
            }
            pr_rep = dgs.analyze_manifest(pr_manifest, dgs.parse_prince_ranking(ranking), bootstrap_samples=200)
            self.assertEqual(len(pr_rep["results"]), 2)
            pr_by_tag = {r["tag"]: r for r in pr_rep["results"]}
            self.assertEqual(pr_by_tag["settle-sooner"]["pairs"], 20)
            self.assertLess(pr_by_tag["settle-sooner"]["metrics"]["score_ratio"]["delta"], 0.0)
            self.assertGreater(pr_by_tag["raids-cut-tourism"]["metrics"]["score_ratio"]["delta"], 0.0)

    def test_the_seat_plays_the_live_list_unless_told_otherwise(self) -> None:
        defaults = dgs.load_baseline_genome()
        forced = dgs.lane_force.parse((dgs.ROOT / "deploy/live-force-on.txt").read_text(encoding="utf-8"))
        live, name = dgs.baseline_genome()
        self.assertEqual(live[:len(defaults)], defaults)
        self.assertEqual(set(live), set(defaults) | set(forced))
        self.assertEqual(len(live), len(set(live)))
        self.assertGreater(len(live), len(defaults))
        self.assertIn(f"{len(live)} genes", name)
        for lane in dgs.lane_force.lane_files():
            self.assertLessEqual(set(live), set(dgs.baseline_genome(f"live-{lane}")[0]))
        self.assertGreater(len(dgs.baseline_genome("live-science")[0]), len(live))
        self.assertEqual(dgs.baseline_genome("defaults")[0], defaults)
        self.assertIn("not what a live seat plays", dgs.baseline_genome("defaults")[1])
        with self.assertRaises(SystemExit):
            dgs.baseline_genome("live-chess")

    def test_dry_run_all_modes_with_stub_binary(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            stub_bin = root / "gene_screen"
            stub_bin.write_text("#!/bin/sh\nexit 0\n", encoding="utf-8")
            stub_bin.chmod(0o755)
            for mode, extra in (
                ("paired", ["--genes", "settle-sooner,battle-planner"]),
                ("bundle", ["--with", "settle-sooner", "--without", "raids-cut-tourism"]),
                ("paired-random", ["--genes", "settle-sooner,raids-cut-tourism", "--blocks", "4"]),
                ("random", ["--genes", "battle-planner,settle-sooner"]),
            ):
                with self.subTest(mode=mode):
                    buf = io.StringIO()
                    with contextlib.redirect_stdout(buf):
                        rc = dgs.main([
                            "run",
                            "--profile", "rhai-5-live",
                            "--mode", mode,
                            "--games", "8",
                            "--binary", str(stub_bin),
                            "--dry-run",
                            *extra,
                        ])
                    self.assertEqual(rc, 0)
                    out = buf.getvalue()
                    self.assertIn("DRY RUN:", out)
                    self.assertIn("--rival-mod rhai-5-live", out)
                    if mode == "random":
                        # battle-planner should auto-expand to include battle-planner-3!
                        self.assertIn("battle-planner-3", out)

    def test_baseline_loaders_resume_check_profiles_and_adhoc_arm_cli(self) -> None:
        buf = io.StringIO()
        with contextlib.redirect_stdout(buf):
            self.assertEqual(dgs.main(["profiles"]), 0)
        for name in ("rhai-5-live", "deity-no-diplo-religion", "deity-duel-domination"):
            self.assertIn(name, buf.getvalue())

        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            # Plain tag list with comments
            txt = root / "tags.txt"
            txt.write_text("# comment\nalpha, beta # inline\ngamma\n", encoding="utf-8")
            self.assertEqual(dgs.load_baseline_genome(txt), ["alpha", "beta", "gamma"])

            # Run summary JSON format
            summary = root / "summary.json"
            summary.write_text(
                json.dumps({
                    "genome_treatments": {
                        "production_on": ["prod-a"],
                        "treatments": ["opt-b", "prod-a"],
                    }
                }),
                encoding="utf-8",
            )
            self.assertEqual(dgs.load_baseline_genome(summary), ["prod-a", "opt-b"])

            # Resume check on partial vs complete JSONL
            hdr = _make_header(["alpha"], turns=120)
            p_jsonl = _write_jsonl(root / "arm.jsonl", hdr, _make_game_rows(10) + _make_game_rows(11))
            self.assertTrue(dgs._jsonl_has_seeds(p_jsonl, 10, 2))
            self.assertFalse(dgs._jsonl_has_seeds(p_jsonl, 10, 3))
            self.assertFalse(dgs._jsonl_has_seeds(root / "missing.jsonl", 10, 1))

            # Fallback alive_at_turn when trace is absent
            row_no_trace = {"turn": 120, "alive": False, "trajectory": [{"turn": 80, "cities": 2}, {"turn": 100, "cities": 0}]}
            self.assertTrue(dgs._alive_at_turn(row_no_trace, 80))
            self.assertFalse(dgs._alive_at_turn(row_no_trace, 100))

            # Ad-hoc `analyze --baseline --arm TAG=PATH`
            base_path = _write_jsonl(
                root / "base.jsonl", hdr,
                _make_game_rows(10, score=200, alive=True) + _make_game_rows(11, score=200, alive=True),
            )
            arm_path = _write_jsonl(
                root / "arm_a.jsonl", hdr,
                _make_game_rows(10, score=300, alive=True) + _make_game_rows(11, score=320, alive=True),
            )
            buf2 = io.StringIO()
            with contextlib.redirect_stdout(buf2):
                rc = dgs.main([
                    "analyze",
                    "--profile", "rhai-5-live",
                    "--baseline", str(base_path),
                    "--arm", f"settle-sooner={arm_path}",
                    "--baseline-genome", str(txt),
                    "--bootstrap", "100",
                ])
            self.assertEqual(rc, 0)
            self.assertIn("`settle-sooner`", buf2.getvalue())


class TestMultiBlockAndButterflyBias(unittest.TestCase):
    def _build_block_rows(
        self,
        start_seed: int,
        n: int,
        *,
        genome: str,
        alive_every: int,
        score_alive: int,
        score_dead: int = 60,
        lost_alive: int = 1,
        lost_dead: int = 4,
    ) -> list[dict]:
        rows: list[dict] = []
        for i in range(n):
            seed = start_seed + i
            alive = (i % alive_every) == 0 if alive_every > 0 else True
            rows.extend(
                _make_game_rows(
                    seed,
                    genome=genome,
                    alive=alive,
                    score=score_alive + (i % 5) * 3 if alive else score_dead,
                    cities_lost=lost_alive if alive else lost_dead,
                    cities_lost_100=lost_alive if alive else lost_dead,
                )
            )
        return rows

    def test_multi_block_consistent_vs_sign_flip_and_inert_end_to_end(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            genes = ["settle-sooner", "raids-cut-tourism", "battle-planner"]
            hdr0 = _make_header(genes, screened=genes, turns=120)
            hdr1 = _make_header(genes, screened=genes, turns=120)
            hdr1["start_seed"] = 100100

            # Block 0 (seeds 100..119) and Block 1 (seeds 100100..100119)
            # Identical baseline distribution across blocks -> no baseline drift (50% alive).
            base_b0 = self._build_block_rows(100, 20, genome="010", alive_every=2, score_alive=240, lost_alive=1)
            base_b1 = self._build_block_rows(100100, 20, genome="010", alive_every=2, score_alive=240, lost_alive=1)

            # `settle-sooner` (baseline_was_on=False): HURTS consistently in BOTH blocks (25% alive)!
            ss_b0 = self._build_block_rows(100, 20, genome="110", alive_every=4, score_alive=160, lost_alive=3)
            ss_b1 = self._build_block_rows(100100, 20, genome="110", alive_every=4, score_alive=165, lost_alive=3)

            # `raids-cut-tourism` (baseline_was_on=True): FLIPS SIGN across blocks!
            # Block 0: OFF arm is much worse (20% alive) -> ON looks strongly helpful (+comp_z)
            # Block 1: OFF arm is much better (100% alive) -> ON looks harmful (-comp_z)
            rct_b0 = self._build_block_rows(100, 20, genome="000", alive_every=5, score_alive=140, lost_alive=3)
            rct_b1 = self._build_block_rows(100100, 20, genome="000", alive_every=0, score_alive=320, lost_alive=0)

            # `battle-planner` (baseline_was_on=False): completely INERT (identical to baseline in both blocks)
            bp_b0 = self._build_block_rows(100, 20, genome="010", alive_every=2, score_alive=240, lost_alive=1)
            bp_b1 = self._build_block_rows(100100, 20, genome="010", alive_every=2, score_alive=240, lost_alive=1)

            paths = {
                "base_b0": _write_jsonl(root / "b0_base.jsonl", hdr0, base_b0),
                "base_b1": _write_jsonl(root / "b1_base.jsonl", hdr1, base_b1),
                "ss_b0": _write_jsonl(root / "b0_ss.jsonl", hdr0, ss_b0),
                "ss_b1": _write_jsonl(root / "b1_ss.jsonl", hdr1, ss_b1),
                "rct_b0": _write_jsonl(root / "b0_rct.jsonl", hdr0, rct_b0),
                "rct_b1": _write_jsonl(root / "b1_rct.jsonl", hdr1, rct_b1),
                "bp_b0": _write_jsonl(root / "b0_bp.jsonl", hdr0, bp_b0),
                "bp_b1": _write_jsonl(root / "b1_bp.jsonl", hdr1, bp_b1),
            }

            manifest = {
                "kind": "deity_gene_screen_manifest",
                "profile": "rhai-5-live",
                "mode": "paired",
                "games": 20,
                "start_seed": 100,
                "confirm_blocks": 2,
                "block_stride": 100000,
                "confirm_runs": [
                    {
                        "block": 0,
                        "start_seed": 100,
                        "games": 20,
                        "baseline_jsonl": str(paths["base_b0"]),
                        "arms": [
                            {"tag": "settle-sooner", "jsonl": str(paths["ss_b0"]), "baseline_was_on": False, "replaced_siblings": []},
                            {"tag": "raids-cut-tourism", "jsonl": str(paths["rct_b0"]), "baseline_was_on": True, "replaced_siblings": []},
                            {"tag": "battle-planner", "jsonl": str(paths["bp_b0"]), "baseline_was_on": False, "replaced_siblings": []},
                        ],
                    },
                    {
                        "block": 1,
                        "start_seed": 100100,
                        "games": 20,
                        "baseline_jsonl": str(paths["base_b1"]),
                        "arms": [
                            {"tag": "settle-sooner", "jsonl": str(paths["ss_b1"]), "baseline_was_on": False, "replaced_siblings": []},
                            {"tag": "raids-cut-tourism", "jsonl": str(paths["rct_b1"]), "baseline_was_on": True, "replaced_siblings": []},
                            {"tag": "battle-planner", "jsonl": str(paths["bp_b1"]), "baseline_was_on": False, "replaced_siblings": []},
                        ],
                    },
                ],
            }
            manifest_path = root / "manifest.json"
            manifest_path.write_text(json.dumps(manifest), encoding="utf-8")
            ranking = _fixed_ranking(root)

            rep = dgs.analyze_manifest(manifest, dgs.parse_prince_ranking(ranking), bootstrap_samples=250)
            self.assertEqual(rep["meta"]["confirm_blocks"], 2)
            self.assertEqual(rep["meta"]["block_seeds"], [100, 100100])
            self.assertEqual(len(rep["block_baselines"]), 2)
            self.assertEqual(rep["baseline_summary"]["games"], 40)

            by_tag = {r["tag"]: r for r in rep["results"]}

            # settle-sooner: 40 pooled pairs, consistently negative across both blocks
            ss = by_tag["settle-sooner"]
            self.assertEqual(ss["pairs"], 40)
            self.assertGreater(ss["changed_pairs"], 0)
            bc_ss = ss["block_confirmation"]
            self.assertTrue(bc_ss["sign_consistent"])
            self.assertFalse(bc_ss["sign_flip"])
            self.assertEqual(bc_ss["status"], "confirmed-hurts")
            self.assertLess(bc_ss["block_composite_zs"][0], -1.0)
            self.assertLess(bc_ss["block_composite_zs"][1], -1.0)

            # raids-cut-tourism: flipped sign strongly across blocks
            rct = by_tag["raids-cut-tourism"]
            bc_rct = rct["block_confirmation"]
            self.assertFalse(bc_rct["sign_consistent"])
            self.assertTrue(bc_rct["sign_flip"])
            self.assertTrue(bc_rct["strong_sign_flip"])
            self.assertEqual(bc_rct["status"], "sign-flip")
            self.assertGreater(bc_rct["block_composite_zs"][0], 0.0)
            self.assertLess(bc_rct["block_composite_zs"][1], 0.0)

            # battle-planner: inert in both blocks
            bp = by_tag["battle-planner"]
            self.assertEqual(bp["changed_pairs"], 0)
            self.assertEqual(bp["block_confirmation"]["status"], "inert")
            self.assertFalse(bp["block_confirmation"]["sign_flip"])

            # Butterfly-bias diagnostic flags the cross-block sign flip on raids-cut-tourism!
            bb = rep["butterfly_bias"]
            self.assertTrue(bb["flagged"])
            self.assertEqual([a["tag"] for a in bb["sign_flip_arms"]], ["raids-cut-tourism"])
            self.assertEqual(bb["baseline_block_drift"], [])
            # Inactive/inert battle-planner must NOT inflate n_active
            self.assertEqual(bb["blocks"][0]["n_active"], 2)
            self.assertEqual(bb["blocks"][1]["n_active"], 2)

            md = dgs.render_markdown(rep)
            self.assertIn("40 paired maps per arm across 2 independent blocks", md)
            self.assertIn("Block 0 baseline", md)
            self.assertIn("Block 1 baseline", md)
            self.assertIn("Shared-baseline butterfly-bias warning", md)
            self.assertIn("Block Comp z", md)
            self.assertIn("confirmed-hurts (2/2)", md)
            self.assertIn("**sign-flip**", md)

    def test_a_pooled_lean_is_not_a_confirmation(self) -> None:
        """Blocks of one sign confirm only a pooled `helps` or `hurts`."""
        status = lambda signal, **kw: dgs.block_confirmation_status(
            zero_blocks=kw.get("zero", 0),
            num_blocks=2,
            sign_flip=kw.get("flip", False),
            sign_consistent=kw.get("consistent", True),
            pooled_signal=signal,
        )
        self.assertEqual(status("helps"), "confirmed-helps")
        self.assertEqual(status("hurts"), "confirmed-hurts")
        for lean in ("leans-helps", "leans-hurts", "flat"):
            self.assertEqual(status(lean), "consistent-weak", lean)
        self.assertEqual(status("helps", flip=True, consistent=False), "sign-flip")
        self.assertEqual(status("helps", zero=2), "inert")
        self.assertEqual(status("helps", zero=1, consistent=False), "partial-inert")

    def test_overlapping_block_seeds_raises_value_error(self) -> None:
        profile = dgs.PROFILES["rhai-5-live"]
        with tempfile.TemporaryDirectory() as tmp:
            hdr = _make_header(["settle-sooner"], turns=120)
            p = _write_jsonl(Path(tmp) / "dup.jsonl", hdr, _make_game_rows(100) + _make_game_rows(101))
            _, recs = dgs.extract_game_records(p)
            with self.assertRaises(ValueError):
                dgs.evaluate_multi_block_arm(
                    profile=profile,
                    tag="settle-sooner",
                    block_runs=[
                        {"block": 0, "start_seed": 100, "baseline_records": recs, "arm_records": recs},
                        {"block": 1, "start_seed": 100, "baseline_records": recs, "arm_records": recs},
                    ],
                    baseline_was_on=False,
                    replaced_siblings=(),
                    prince=None,
                    bootstrap_samples=50,
                )

    def test_butterfly_bias_detects_lucky_and_unlucky_shared_baseline_with_mixed_arm_orientations(self) -> None:
        profile = dgs.PROFILES["rhai-5-live"]
        # Simulate 5 arms against a lucky shared baseline:
        # 3 dropped arms (`baseline_was_on=True`, so ON-OFF > 0 means arm < baseline!)
        # 2 added arms (`baseline_was_on=False`, so ON-OFF < 0 means arm < baseline!)
        # ALL 5 arms are worse than the shared baseline (100% same sign in arm - baseline coords)!
        mixed_lucky_results = [
            {"tag": "drop_a", "baseline_default_on": True, "arm_vs_base_composite_z": -1.30, "verdict": {"composite_z": +1.30}},
            {"tag": "drop_b", "baseline_default_on": True, "arm_vs_base_composite_z": -0.95, "verdict": {"composite_z": +0.95}},
            {"tag": "drop_c", "baseline_default_on": True, "arm_vs_base_composite_z": -1.10, "verdict": {"composite_z": +1.10}},
            {"tag": "add_d", "baseline_default_on": False, "arm_vs_base_composite_z": -0.80, "verdict": {"composite_z": -0.80}},
            {"tag": "add_e", "baseline_default_on": False, "arm_vs_base_composite_z": -1.45, "verdict": {"composite_z": -1.45}},
        ]
        diag_lucky = dgs.diagnose_butterfly_bias(profile, mixed_lucky_results)
        self.assertTrue(diag_lucky["flagged"])
        blk0 = diag_lucky["blocks"][0]
        self.assertEqual(blk0["n_active"], 5)
        self.assertEqual(blk0["n_worse_than_baseline"], 5)
        self.assertAlmostEqual(blk0["same_sign_fraction"], 1.0)
        self.assertEqual(blk0["majority_direction"], "worse-than-baseline")
        self.assertAlmostEqual(blk0["binom_p"], 2.0 / 32.0)
        self.assertTrue(any("lucky shared baseline" in r for r in diag_lucky["reasons"]))

        # Exactly 4/5 = 80% better-than-baseline -> flagged as possible unlucky baseline
        unlucky_results = [
            {"tag": f"arm_{i}", "baseline_default_on": False, "arm_vs_base_composite_z": z, "verdict": {"composite_z": z}}
            for i, z in enumerate((+1.1, +0.9, +0.7, +1.3, -0.2))
        ]
        diag_unlucky = dgs.diagnose_butterfly_bias(profile, unlucky_results)
        self.assertTrue(diag_unlucky["flagged"])
        self.assertAlmostEqual(diag_unlucky["blocks"][0]["same_sign_fraction"], 0.80)
        self.assertEqual(diag_unlucky["blocks"][0]["majority_direction"], "better-than-baseline")
        self.assertTrue(any("unlucky shared baseline" in r for r in diag_unlucky["reasons"]))

        # Clean balanced 2 better vs 2 worse (50%) -> not flagged!
        clean_results = [
            {"tag": f"arm_{i}", "baseline_default_on": False, "arm_vs_base_composite_z": z, "verdict": {"composite_z": z}}
            for i, z in enumerate((+1.1, -0.9, +0.5, -0.7))
        ]
        diag_clean = dgs.diagnose_butterfly_bias(profile, clean_results)
        self.assertFalse(diag_clean["flagged"])
        self.assertEqual(diag_clean["reasons"], [])
        self.assertAlmostEqual(diag_clean["blocks"][0]["same_sign_fraction"], 0.50)

        # Primary-metric-only strong sign flip (composite_z stays negative in both blocks,
        # yet cities_lost_100 flips from signed_z=+2.60 in B0 to -0.45 in B1) -> flagged!
        pm_flip_results = [
            {
                "tag": "metric_flipper",
                "baseline_default_on": False,
                "arm_vs_base_composite_z": -0.50,
                "verdict": {"composite_z": -0.50},
                "block_confirmation": {
                    "num_blocks": 2,
                    "block_composite_zs": [-0.20, -0.80],
                    "arm_vs_base_composite_zs": [-0.20, -0.80],
                    "sign_flip": False,
                    "strong_sign_flip": True,
                    "primary_metric_flips": [
                        {"metric": "cities_lost_100", "block_signed_zs": [+2.60, -0.45], "max_abs_signed_z": 2.60}
                    ],
                    "blocks": [{"block": 0}, {"block": 1}],
                },
            }
        ]
        diag_pm = dgs.diagnose_butterfly_bias(profile, pm_flip_results)
        self.assertTrue(diag_pm["flagged"])
        self.assertEqual(diag_pm["sign_flip_arms"], [])
        self.assertEqual([a["tag"] for a in diag_pm["strong_sign_flip_arms"]], ["metric_flipper"])
        self.assertTrue(any("Primary-metric cross-block sign flip" in r for r in diag_pm["reasons"]))

    def test_butterfly_bias_detects_inter_block_baseline_drift_and_clean_markdown(self) -> None:
        profile = dgs.PROFILES["rhai-5-live"]
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            hdr = _make_header(["settle-sooner"], turns=120)
            # Block 0 baseline: lucky (100% alive, 0 cities lost, high score)
            # Block 1 baseline: unlucky (50% alive, 3 cities lost, low score)
            b0_rows = self._build_block_rows(100, 30, genome="0", alive_every=0, score_alive=400, lost_alive=0)
            b1_rows = self._build_block_rows(100100, 30, genome="0", alive_every=2, score_alive=180, lost_alive=3)
            _, b0_recs = dgs.extract_game_records(_write_jsonl(root / "b0.jsonl", hdr, b0_rows))
            _, b1_recs = dgs.extract_game_records(_write_jsonl(root / "b1.jsonl", hdr, b1_rows))

            diag = dgs.diagnose_butterfly_bias(
                profile,
                results=[],
                block_baseline_records=[(0, b0_recs), (1, b1_recs)],
            )
            self.assertTrue(diag["flagged"])
            drifted_metrics = {d["metric"] for d in diag["baseline_block_drift"]}
            self.assertIn("alive_t100_pp", drifted_metrics)
            self.assertIn("cities_lost_100", drifted_metrics)
            self.assertTrue(any("Baseline drift" in r for r in diag["reasons"]))

            # Clean multi-arm report renders clean butterfly-bias check line
            clean_report = {
                "profile": profile.name,
                "meta": {"generated_utc": "2026-12-24 16:00 UTC", "mode": "paired", "confirm_blocks": 1},
                "baseline_summary": dgs.summarize_records(b0_recs, profile),
                "butterfly_bias": dgs.diagnose_butterfly_bias(
                    profile,
                    [
                        {"tag": "a", "baseline_default_on": False, "arm_vs_base_composite_z": +0.8, "verdict": {"composite_z": +0.8}},
                        {"tag": "b", "baseline_default_on": False, "arm_vs_base_composite_z": -0.6, "verdict": {"composite_z": -0.6}},
                        {"tag": "c", "baseline_default_on": False, "arm_vs_base_composite_z": +0.4, "verdict": {"composite_z": +0.4}},
                        {"tag": "d", "baseline_default_on": False, "arm_vs_base_composite_z": -0.3, "verdict": {"composite_z": -0.3}},
                    ],
                ),
                "summary": {"spearman_rho_prince_vs_deity": None, "inversion_count": 0, "inversions": []},
                "results": [],
            }
            md = dgs.render_markdown(clean_report)
            self.assertIn("Shared-baseline butterfly-bias check:** clean", md)

    def test_dry_run_and_resume_with_confirm_blocks_and_validation(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            stub_bin = root / "gene_screen"
            stub_bin.write_text("#!/bin/sh\nexit 0\n", encoding="utf-8")
            stub_bin.chmod(0o755)

            # Paired mode with 2 confirm blocks and stride 100000
            wd_paired = root / "wd_paired"
            buf = io.StringIO()
            with contextlib.redirect_stdout(buf):
                rc = dgs.main([
                    "run",
                    "--profile", "rhai-5-live",
                    "--mode", "paired",
                    "--genes", "settle-sooner,battle-planner",
                    "--games", "16",
                    "--start-seed", "95000000",
                    "--confirm-blocks", "2",
                    "--block-stride", "100000",
                    "--work-dir", str(wd_paired),
                    "--binary", str(stub_bin),
                    "--dry-run",
                ])
            self.assertEqual(rc, 0)
            out = buf.getvalue()
            # 2 blocks * (1 baseline + 2 arms) = 6 commands
            self.assertIn("6 command(s)", out)
            self.assertIn("--start-seed 95000000", out)
            self.assertIn("--start-seed 95100000", out)
            manifest = json.loads((wd_paired / "manifest.json").read_text(encoding="utf-8"))
            self.assertEqual(manifest["confirm_blocks"], 2)
            self.assertEqual(manifest["block_stride"], 100000)
            self.assertEqual(len(manifest["confirm_runs"]), 2)
            self.assertEqual([r["start_seed"] for r in manifest["confirm_runs"]], [95000000, 95100000])

            # Pre-populate block 0 JSONLs -> --resume skips block 0 and only plans block 1 (3 commands)!
            hdr = _make_header(["settle-sooner", "battle-planner"], turns=120)
            b0_rows = [r for s in range(95000000, 95000016) for r in _make_game_rows(s)]
            _write_jsonl(wd_paired / "block_00_baseline.jsonl", hdr, b0_rows)
            _write_jsonl(wd_paired / "block_00_arm_settle-sooner.jsonl", hdr, b0_rows)
            _write_jsonl(wd_paired / "block_00_arm_battle-planner.jsonl", hdr, b0_rows)
            buf_res = io.StringIO()
            with contextlib.redirect_stdout(buf_res):
                rc_res = dgs.main([
                    "run",
                    "--profile", "rhai-5-live",
                    "--mode", "paired",
                    "--genes", "settle-sooner,battle-planner",
                    "--games", "16",
                    "--start-seed", "95000000",
                    "--confirm-blocks", "2",
                    "--block-stride", "100000",
                    "--work-dir", str(wd_paired),
                    "--resume",
                    "--binary", str(stub_bin),
                    "--dry-run",
                ])
            self.assertEqual(rc_res, 0)
            self.assertIn("3 command(s)", buf_res.getvalue())
            self.assertNotIn("--start-seed 95000000", buf_res.getvalue())
            self.assertIn("--start-seed 95100000", buf_res.getvalue())

            # Bundle mode with 2 confirm blocks
            wd_bundle = root / "wd_bundle"
            buf_b = io.StringIO()
            with contextlib.redirect_stdout(buf_b):
                rc_b = dgs.main([
                    "run",
                    "--profile", "deity-no-diplo-religion",
                    "--mode", "bundle",
                    "--without", "raids-cut-tourism",
                    "--games", "8",
                    "--start-seed", "96000000",
                    "--confirm-blocks", "2",
                    "--block-stride", "50000",
                    "--work-dir", str(wd_bundle),
                    "--binary", str(stub_bin),
                    "--dry-run",
                ])
            self.assertEqual(rc_b, 0)
            self.assertIn("4 command(s)", buf_b.getvalue())
            self.assertIn("--start-seed 96000000", buf_b.getvalue())
            self.assertIn("--start-seed 96050000", buf_b.getvalue())

            # Validation errors: stride < games, confirm_blocks < 1, unsupported mode
            for bad_args in (
                ["--mode", "paired", "--genes", "settle-sooner", "--games", "32", "--confirm-blocks", "2", "--block-stride", "16"],
                ["--mode", "paired", "--genes", "settle-sooner", "--games", "8", "--confirm-blocks", "0"],
                ["--mode", "random", "--genes", "settle-sooner", "--games", "8", "--confirm-blocks", "2"],
            ):
                with self.subTest(bad_args=bad_args), self.assertRaises(SystemExit):
                    dgs.main([
                        "run",
                        "--profile", "rhai-5-live",
                        "--binary", str(stub_bin),
                        "--dry-run",
                        *bad_args,
                    ])


class TestDeityNoDiploProductionCalibration(unittest.TestCase):
    def test_deity_no_diplo_attaches_and_renders_live_scaled_t100_production(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            ranking = _fixed_ranking(root)
            hdr = _make_header(["settle-sooner"], turns=250, rival_mod="")
            base_rows: list[dict] = []
            arm_rows: list[dict] = []
            for seed in range(1, 17):
                b = _make_game_rows(
                    seed,
                    turn=190,
                    trace=[
                        {"turn": 80, "alive": True, "production": 95.0, "cities": 6},
                        {"turn": 100, "alive": True, "production": 133.0, "cities": 7, "pop": 44, "science": 61.0, "techs": 25},
                    ],
                )
                a = _make_game_rows(
                    seed,
                    turn=186,
                    trace=[
                        {"turn": 80, "alive": True, "production": 100.0, "cities": 6},
                        {"turn": 100, "alive": True, "production": 143.0, "cities": 7, "pop": 45, "science": 63.0, "techs": 26},
                    ],
                )
                base_rows.extend(b)
                arm_rows.extend(a)
            base_p = _write_jsonl(root / "base.jsonl", hdr, base_rows)
            arm_p = _write_jsonl(root / "arm.jsonl", hdr, arm_rows)
            manifest = {
                "profile": "deity-no-diplo",
                "mode": "paired",
                "games": 16,
                "start_seed": 1,
                "baseline_jsonl": str(base_p),
                "arms": [
                    {
                        "tag": "settle-sooner",
                        "jsonl": str(arm_p),
                        "baseline_was_on": False,
                        "replaced_siblings": [],
                    }
                ],
            }
            report = dgs.analyze_manifest(
                manifest,
                prince_map=dgs.parse_prince_ranking(ranking),
                bootstrap_samples=200,
            )
            pcal = report.get("production_calibration")
            self.assertIsNotNone(pcal)
            assert pcal is not None
            self.assertAlmostEqual(pcal["field_mean"], 133.0, places=2)
            self.assertAlmostEqual(pcal["live_mean"], 91.7, places=2)
            expected_scale = 91.7 / 133.0
            self.assertAlmostEqual(pcal["sim_to_live_scale"], expected_scale, places=5)
            self.assertTrue(pcal["inflated"])

            res = report["results"][0]
            self.assertAlmostEqual(res["metrics"]["t100_production"]["delta"], 10.0, places=3)
            cal = res.get("t100_production_calibrated")
            self.assertIsNotNone(cal)
            assert cal is not None
            self.assertAlmostEqual(cal["delta"], 10.0 * expected_scale, places=3)
            self.assertAlmostEqual(cal["mean_off"], 133.0 * expected_scale, places=3)

            md = dgs.render_markdown(report)
            self.assertIn("Turn-100 Production calibration:", md)
            self.assertIn("t100 Prod Δ (live-cal", md)

            # Profiles without production_100 in live_reference carry no production_calibration.
            manifest_rhai = {**manifest, "profile": "rhai-5-live"}
            report_rhai = dgs.analyze_manifest(
                manifest_rhai,
                prince_map=dgs.parse_prince_ranking(ranking),
                bootstrap_samples=100,
            )
            self.assertNotIn("production_calibration", report_rhai)
            self.assertNotIn("t100_production_calibrated", report_rhai["results"][0])


class TestPairedConcordanceAndFoldoverSpillover(unittest.TestCase):
    def _records_from_rows(self, tmp_root: Path, name: str, rows: list[dict], turns: int = 250) -> list[dgs.GameRecord]:
        hdr = _make_header(["g1", "g2", "g3", "g4"], turns=turns)
        path = _write_jsonl(tmp_root / name, hdr, rows)
        return dgs.extract_game_records(path)[1]

    def test_paired_concordance_win_sign_test_and_single_pair_boundaries(self) -> None:
        with self.assertRaises(ValueError):
            dgs.summarize_paired_concordance([], {}, {})

        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            # Single-pair (n=1, changed=1) boundary
            on_1 = {r.seed: r for r in self._records_from_rows(root, "on1.jsonl", _make_game_rows(1, win=True, turn=160))}
            off_1 = {r.seed: r for r in self._records_from_rows(root, "off1.jsonl", _make_game_rows(1, win=False, turn=180))}
            c1 = dgs.summarize_paired_concordance([1], on_1, off_1)
            self.assertEqual(c1["changed_pairs"], 1)
            self.assertAlmostEqual(c1["active_share"], 1.0)
            self.assertFalse(c1["inert"])
            self.assertAlmostEqual(c1["paired_efficiency_x"], 1.0)
            self.assertEqual((c1["wins_gained"], c1["wins_lost"], c1["wins_tied"]), (1, 0, 0))
            self.assertAlmostEqual(c1["win_sign_p"], 1.0)

            # Sparse 1/10 active boundary (kills changed_pairs > 0 -> > 1 and == 0 -> == 1)
            base_10_rows: list[dict] = []
            arm_10_rows: list[dict] = []
            for s in range(1, 11):
                both_win = s <= 3
                base_10_rows.extend(_make_game_rows(s, win=both_win, turn=155 if both_win else 185))
                if s == 10:
                    arm_10_rows.extend(_make_game_rows(s, win=False, turn=190, score=340))
                else:
                    arm_10_rows.extend(_make_game_rows(s, win=both_win, turn=155 if both_win else 185))
            b10 = {r.seed: r for r in self._records_from_rows(root, "b10.jsonl", base_10_rows)}
            a10 = {r.seed: r for r in self._records_from_rows(root, "a10.jsonl", arm_10_rows)}
            c10 = dgs.summarize_paired_concordance(list(range(1, 11)), a10, b10)
            self.assertEqual(c10["changed_pairs"], 1)
            self.assertAlmostEqual(c10["active_share"], 0.10)
            self.assertFalse(c10["inert"])
            self.assertAlmostEqual(c10["paired_efficiency_x"], 10.0)
            self.assertEqual((c10["wins_gained"], c10["wins_lost"], c10["wins_tied"]), (0, 0, 10))
            self.assertAlmostEqual(c10["win_sign_p"], 1.0)

            # 100% inert boundary (0/10 changed, with both shared wins and shared losses)
            c_inert = dgs.summarize_paired_concordance(list(range(1, 11)), b10, b10)
            self.assertEqual(c_inert["changed_pairs"], 0)
            self.assertEqual(c_inert["active_share"], 0.0)
            self.assertTrue(c_inert["inert"])
            self.assertIsNone(c_inert["paired_efficiency_x"])
            self.assertEqual((c_inert["wins_gained"], c_inert["wins_lost"], c_inert["wins_tied"]), (0, 0, 10))
            self.assertEqual(c_inert["win_sign_p"], 1.0)

            # Asymmetric discordant wins (6 gained, 1 lost, 3 both-won ties, 10 both-lost ties; 8/20 changed)
            off_20_rows: list[dict] = []
            on_20_rows: list[dict] = []
            for s in range(1, 21):
                if s <= 6:
                    # Gained win: ON won, OFF lost
                    off_20_rows.extend(_make_game_rows(s, win=False, turn=180, score=400))
                    on_20_rows.extend(_make_game_rows(s, win=True, turn=160, score=750))
                elif s == 7:
                    # Lost win: OFF won, ON lost
                    off_20_rows.extend(_make_game_rows(s, win=True, turn=162, score=730))
                    on_20_rows.extend(_make_game_rows(s, win=False, turn=178, score=410))
                elif s <= 10:
                    # Both won identically (3 pairs)
                    off_20_rows.extend(_make_game_rows(s, win=True, turn=158, score=780))
                    on_20_rows.extend(_make_game_rows(s, win=True, turn=158, score=780))
                elif s == 11:
                    # Both lost, yet map diverged on turn/score
                    off_20_rows.extend(_make_game_rows(s, win=False, turn=180, score=350))
                    on_20_rows.extend(_make_game_rows(s, win=False, turn=184, score=390))
                else:
                    # Both lost identically (9 pairs)
                    off_20_rows.extend(_make_game_rows(s, win=False, turn=175, score=320))
                    on_20_rows.extend(_make_game_rows(s, win=False, turn=175, score=320))
            off_recs = self._records_from_rows(root, "off20.jsonl", off_20_rows)
            on_recs = self._records_from_rows(root, "on20.jsonl", on_20_rows)
            profile = dgs.PROFILES["rhai-5-live-whole"]

            ev_added = dgs.evaluate_paired_arm(
                profile=profile,
                tag="science-chain-crosses-window",
                baseline_records=off_recs,
                arm_records=on_recs,
                baseline_was_on=False,
                replaced_siblings=(),
                prince=None,
                bootstrap_samples=100,
            )
            self.assertEqual(ev_added["changed_pairs"], 8)
            self.assertAlmostEqual(ev_added["active_share"], 0.40)
            self.assertFalse(ev_added["inert"])
            self.assertAlmostEqual(ev_added["paired_efficiency_x"], 2.50)
            self.assertEqual((ev_added["wins_gained"], ev_added["wins_lost"], ev_added["wins_tied"]), (6, 1, 13))
            # Exact two-sided Binomial(7, 0.5) for 6 vs 1: 2 * (C(7,6)+C(7,7)) / 128 = 16 / 128 = 0.125
            self.assertAlmostEqual(ev_added["win_sign_p"], 0.125)

            # Reverse orientation (baseline_was_on=True, baseline=off_recs as ON, arm=on_recs as OFF -> 1 gained, 6 lost)
            ev_dropped = dgs.evaluate_paired_arm(
                profile=profile,
                tag="dropped-rule",
                baseline_records=off_recs,
                arm_records=on_recs,
                baseline_was_on=True,
                replaced_siblings=(),
                prince=None,
                bootstrap_samples=100,
            )
            self.assertEqual((ev_dropped["wins_gained"], ev_dropped["wins_lost"], ev_dropped["wins_tied"]), (1, 6, 13))
            self.assertAlmostEqual(ev_dropped["win_sign_p"], 0.125)

    def test_single_block_and_multi_block_paired_and_bundle_markdown_concordance(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            ranking = _fixed_ranking(root)
            prince_map = dgs.parse_prince_ranking(ranking)
            hdr = _make_header(["settle-sooner", "battle-planner"], turns=250)

            base_b0, active_b0 = [], []
            for s in range(100, 110):
                base_b0.extend(_make_game_rows(s, win=(s == 109), turn=175, score=400))
                if s <= 102:
                    active_b0.extend(_make_game_rows(s, win=True, turn=155, score=760))
                elif s == 109:
                    active_b0.extend(_make_game_rows(s, win=False, turn=182, score=350))
                else:
                    active_b0.extend(_make_game_rows(s, win=False, turn=175, score=400))

            base_b1, active_b1 = [], []
            for s in range(200, 210):
                base_b1.extend(_make_game_rows(s, win=False, turn=175, score=400))
                if s <= 202:
                    active_b1.extend(_make_game_rows(s, win=True, turn=156, score=755))
                elif s == 203:
                    active_b1.extend(_make_game_rows(s, win=False, turn=180, score=430))
                else:
                    active_b1.extend(_make_game_rows(s, win=False, turn=175, score=400))

            p_base0 = _write_jsonl(root / "b0_base.jsonl", hdr, base_b0)
            p_act0 = _write_jsonl(root / "b0_act.jsonl", hdr, active_b0)
            p_inert0 = _write_jsonl(root / "b0_inert.jsonl", hdr, base_b0)
            p_base1 = _write_jsonl(root / "b1_base.jsonl", hdr, base_b1)
            p_act1 = _write_jsonl(root / "b1_act.jsonl", hdr, active_b1)
            p_inert1 = _write_jsonl(root / "b1_inert.jsonl", hdr, base_b1)

            # Single-block paired manifest (1 active arm + 1 inert arm)
            single_manifest = {
                "profile": "rhai-5-live-whole",
                "mode": "paired",
                "games": 10,
                "start_seed": 100,
                "baseline_jsonl": str(p_base0),
                "arms": [
                    {"tag": "settle-sooner", "jsonl": str(p_act0), "baseline_was_on": False, "replaced_siblings": []},
                    {"tag": "hint-runs-the-claims", "jsonl": str(p_inert0), "baseline_was_on": False, "replaced_siblings": []},
                ],
            }
            rep_single = dgs.analyze_manifest(single_manifest, prince_map, bootstrap_samples=100)
            self.assertNotIn("foldover_spillover", rep_single)
            by_tag_s = {r["tag"]: r for r in rep_single["results"]}
            self.assertEqual(by_tag_s["settle-sooner"]["changed_pairs"], 4)
            self.assertAlmostEqual(by_tag_s["settle-sooner"]["active_share"], 0.40)
            self.assertAlmostEqual(by_tag_s["settle-sooner"]["paired_efficiency_x"], 2.50)
            self.assertEqual(by_tag_s["settle-sooner"]["wins_gained"], 3)
            self.assertEqual(by_tag_s["settle-sooner"]["wins_lost"], 1)
            self.assertEqual(by_tag_s["settle-sooner"]["wins_tied"], 6)
            self.assertAlmostEqual(by_tag_s["settle-sooner"]["win_sign_p"], 0.625)
            self.assertTrue(by_tag_s["hint-runs-the-claims"]["inert"])
            self.assertIsNone(by_tag_s["hint-runs-the-claims"]["paired_efficiency_x"])

            md_single = dgs.render_markdown(rep_single)
            self.assertIn("| Changed | Wins +/− (sign p) |", md_single)
            self.assertIn("| 4/10 (40.0%) | +3/-1 (p=0.6250) |", md_single)
            self.assertIn("| 0/10 (0.0%, inert) | +0/-0 (p=1.0000) |", md_single)
            self.assertIn(
                "- **Paired concordance:** 4/10 maps changed (40.0% active, 2.50x paired efficiency) · "
                "wins +3 / -1 (6 tied, two-sided sign-test p=0.6250)\n\n| Metric |",
                md_single,
            )
            self.assertIn(
                "- **Paired concordance:** 0/10 maps changed (0.0% active, inert on baseline genome) · "
                "wins +0 / -0 (10 tied, two-sided sign-test p=1.0000)\n\n| Metric |",
                md_single,
            )

            # Single-block bundle manifest
            bundle_manifest = {
                "profile": "rhai-5-live-whole",
                "mode": "bundle",
                "games": 10,
                "start_seed": 100,
                "baseline_jsonl": str(p_base0),
                "arms": [
                    {"tag": "+settle-sooner", "jsonl": str(p_act0), "baseline_was_on": False, "replaced_siblings": []},
                ],
            }
            rep_bundle = dgs.analyze_manifest(bundle_manifest, prince_map, bootstrap_samples=100)
            self.assertEqual(rep_bundle["results"][0]["changed_pairs"], 4)
            self.assertEqual(rep_bundle["results"][0]["wins_gained"], 3)

            # Multi-block confirmation manifest (2 blocks x 10 maps = 20 pooled maps: 8/20 changed, +6/-1 wins)
            multi_manifest = {
                "profile": "rhai-5-live-whole",
                "mode": "paired",
                "games": 10,
                "start_seed": 100,
                "confirm_blocks": 2,
                "block_stride": 100,
                "confirm_runs": [
                    {
                        "block": 0,
                        "start_seed": 100,
                        "games": 10,
                        "baseline_jsonl": str(p_base0),
                        "arms": [
                            {"tag": "settle-sooner", "jsonl": str(p_act0), "baseline_was_on": False, "replaced_siblings": []},
                            {"tag": "hint-runs-the-claims", "jsonl": str(p_inert0), "baseline_was_on": False, "replaced_siblings": []},
                        ],
                    },
                    {
                        "block": 1,
                        "start_seed": 200,
                        "games": 10,
                        "baseline_jsonl": str(p_base1),
                        "arms": [
                            {"tag": "settle-sooner", "jsonl": str(p_act1), "baseline_was_on": False, "replaced_siblings": []},
                            {"tag": "hint-runs-the-claims", "jsonl": str(p_inert1), "baseline_was_on": False, "replaced_siblings": []},
                        ],
                    },
                ],
            }
            rep_multi = dgs.analyze_manifest(multi_manifest, prince_map, bootstrap_samples=100)
            by_tag_m = {r["tag"]: r for r in rep_multi["results"]}
            ss_m = by_tag_m["settle-sooner"]
            self.assertEqual(ss_m["changed_pairs"], 8)
            self.assertAlmostEqual(ss_m["active_share"], 0.40)
            self.assertAlmostEqual(ss_m["paired_efficiency_x"], 2.50)
            self.assertEqual((ss_m["wins_gained"], ss_m["wins_lost"], ss_m["wins_tied"]), (6, 1, 13))
            self.assertAlmostEqual(ss_m["win_sign_p"], 0.125)
            blk0_ev, blk1_ev = ss_m["block_confirmation"]["blocks"]
            self.assertEqual((blk0_ev["changed_pairs"], blk0_ev["wins_gained"], blk0_ev["wins_lost"]), (4, 3, 1))
            self.assertAlmostEqual(blk0_ev["active_share"], 0.40)
            self.assertFalse(blk0_ev["inert"])
            self.assertAlmostEqual(blk0_ev["paired_efficiency_x"], 2.50)
            self.assertEqual(blk0_ev["wins_tied"], 6)
            self.assertAlmostEqual(blk0_ev["win_sign_p"], 0.625)
            self.assertEqual((blk1_ev["changed_pairs"], blk1_ev["wins_gained"], blk1_ev["wins_lost"]), (4, 3, 0))

            md_multi = dgs.render_markdown(rep_multi)
            self.assertIn("| 8/20 (40.0%) | +6/-1 (p=0.1250) |", md_multi)
            self.assertIn("| Block | Seeds | Changed | Wins +/− |", md_multi)
            self.assertIn("|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|---|", md_multi)
            self.assertIn("| 0 | `100..109` | 4/10 (40.0%) | +3/-1 |", md_multi)
            self.assertIn("| 1 | `200..209` | 4/10 (40.0%) | +3/-0 |", md_multi)

            # Empty results report does not emit concordance columns
            empty_md = dgs.render_markdown({
                "profile": "rhai-5-live-whole",
                "meta": {"generated_utc": "", "mode": "paired"},
                "summary": {},
                "results": [],
            })
            self.assertNotIn("| Changed |", empty_md)

    def test_group_candidate_families_and_foldover_spillover_boundaries(self) -> None:
        self.assertEqual(
            dgs.group_candidate_families(["bp", "bp-2", "solo", "alpha", "bp-3"]),
            [["bp", "bp-2", "bp-3"], ["solo"], ["alpha"]],
        )
        empty_fs = dgs.diagnose_foldover_spillover(["g1", "g2", "g3", "g4"], [])
        self.assertEqual(empty_fs["foldover_pairs"], 0)
        self.assertEqual(empty_fs["foldover_diverged_pairs"], 0)
        self.assertEqual(empty_fs["foldover_diverged_share"], 0.0)
        self.assertFalse(empty_fs["flagged"])
        self.assertIsNone(empty_fs["note"])

        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            ranking = _fixed_ranking(root)
            prince_map = dgs.parse_prince_ranking(ranking)
            hdr = _make_header(["g1", "g2", "g3", "g4"], turns=250)

            def make_block_pair(prefix: str, start: int, count: int, diverged: int) -> tuple[Path, Path]:
                rows_a, rows_b = [], []
                for idx in range(count):
                    s = start + idx
                    rows_a.extend(_make_game_rows(s, win=(idx % 3 == 0), turn=170, score=420))
                    if idx < diverged:
                        rows_b.extend(_make_game_rows(s, win=(idx % 2 == 0), turn=178, score=360))
                    else:
                        rows_b.extend(_make_game_rows(s, win=(idx % 3 == 0), turn=170, score=420))
                return (
                    _write_jsonl(root / f"{prefix}_a.jsonl", hdr, rows_a),
                    _write_jsonl(root / f"{prefix}_b.jsonl", hdr, rows_b),
                )

            # Exact 17/20 = 0.85 threshold across 2 blocks with 4 orthogonal factors -> FLAGGED!
            b0_a, b0_b = make_block_pair("exact_b0", 1000, 10, 9)
            b1_a, b1_b = make_block_pair("exact_b1", 1010, 10, 8)
            manifest_85 = {
                "profile": "rhai-5-live-whole",
                "mode": "paired-random",
                "design": "orthogonal-hadamard-4",
                "games": 20,
                "start_seed": 1000,
                "genes": ["g1", "g2", "g3", "g4"],
                "baseline_tags": [],
                "blocks": [
                    {"block": 0, "start_seed": 1000, "games": 10, "genome_a": ["g1", "g2"], "genome_b": ["g3", "g4"], "jsonl_a": str(b0_a), "jsonl_b": str(b0_b)},
                    {"block": 1, "start_seed": 1010, "games": 10, "genome_a": ["g1", "g3"], "genome_b": ["g2", "g4"], "jsonl_a": str(b1_a), "jsonl_b": str(b1_b)},
                ],
            }
            rep_85 = dgs.analyze_manifest(manifest_85, prince_map, bootstrap_samples=100)
            fs_85 = rep_85["foldover_spillover"]
            self.assertTrue(fs_85["flagged"])
            self.assertEqual(fs_85["n_candidates"], 4)
            self.assertEqual(fs_85["n_factors"], 4)
            self.assertEqual(fs_85["min_factors"], 4)
            self.assertAlmostEqual(fs_85["diverged_threshold"], 0.85)
            self.assertEqual(fs_85["foldover_pairs"], 20)
            self.assertEqual(fs_85["foldover_diverged_pairs"], 17)
            self.assertAlmostEqual(fs_85["foldover_diverged_share"], 0.85)
            self.assertEqual(fs_85["recommended_followup"], "--mode paired --confirm-blocks 2")
            self.assertIn("17/20 (85.0%)", fs_85["note"])
            self.assertIn("--mode paired --confirm-blocks 2", fs_85["note"])

            md_85 = dgs.render_markdown(rep_85)
            self.assertNotIn("| Changed |", md_85)
            self.assertIn("- **Foldover map divergence:** 17/20 (85.0%) paired block maps diverged", md_85)
            self.assertIn("- ⚠ **Foldover butterfly-spillover diagnostic:**", md_85)
            self.assertIn("--mode paired --confirm-blocks 2", md_85)

            # 16/20 = 0.80 (< 0.85) with 4 orthogonal factors -> NOT flagged
            b1_low_a, b1_low_b = make_block_pair("low_b1", 1010, 10, 7)
            manifest_80 = {
                **manifest_85,
                "blocks": [
                    manifest_85["blocks"][0],
                    {**manifest_85["blocks"][1], "jsonl_a": str(b1_low_a), "jsonl_b": str(b1_low_b)},
                ],
            }
            rep_80 = dgs.analyze_manifest(manifest_80, prince_map, bootstrap_samples=100)
            fs_80 = rep_80["foldover_spillover"]
            self.assertFalse(fs_80["flagged"])
            self.assertEqual(fs_80["foldover_diverged_pairs"], 16)
            self.assertAlmostEqual(fs_80["foldover_diverged_share"], 0.80)
            self.assertIsNone(fs_80["note"])
            md_80 = dgs.render_markdown(rep_80)
            self.assertIn("- **Foldover map divergence:** 16/20 (80.0%) paired block maps diverged", md_80)
            self.assertNotIn("Foldover butterfly-spillover diagnostic:", md_80)

            # 4 candidate tags where 2 belong to one version family -> 3 orthogonal factors (< 4) -> NOT flagged even at 100% divergence
            full_a, full_b = make_block_pair("full", 2000, 10, 10)
            _, recs_full_a = dgs.extract_game_records(full_a)
            _, recs_full_b = dgs.extract_game_records(full_b)
            pairs_full = [(set(), recs_full_a, set(), recs_full_b)]
            fs_fam3 = dgs.diagnose_foldover_spillover(["bp", "bp-2", "g3", "g4"], pairs_full)
            self.assertEqual(fs_fam3["n_candidates"], 4)
            self.assertEqual(fs_fam3["n_factors"], 3)
            self.assertAlmostEqual(fs_fam3["foldover_diverged_share"], 1.0)
            self.assertFalse(fs_fam3["flagged"])
            self.assertIsNone(fs_fam3["note"])

            # 5 candidate tags where 2 belong to one version family -> 4 orthogonal factors -> FLAGGED at 100% divergence
            fs_fam4 = dgs.diagnose_foldover_spillover(["bp", "bp-2", "g3", "g4", "g5"], pairs_full)
            self.assertEqual(fs_fam4["n_candidates"], 5)
            self.assertEqual(fs_fam4["n_factors"], 4)
            self.assertTrue(fs_fam4["flagged"])


class TestMultiSeatMixedBoardAndCplStressorProfiles(unittest.TestCase):
    def _make_cpl_ten_seat_rows(
        self,
        seed: int,
        *,
        seat_a: tuple[int, bool, bool, int, float | None, str],
        seat_b: tuple[int, bool, bool, int, float | None, str],
        turn: int = 200,
        victory: str = "science",
        rival_win_seat: int | None = None,
        rival_victory: str = "science",
        seat_a_trace: list[dict] | None = None,
        seat_b_trace: list[dict] | None = None,
        reverse_measured_order: bool = False,
    ) -> list[dict]:
        """Build a 10-major CPL stressor board (8 `rival` chairs + 2 `game` measured seats)."""
        idx_a, win_a, alive_a, score_a, finish_a, genome_a = seat_a
        idx_b, win_b, alive_b, score_b, finish_b, genome_b = seat_b
        rival_indices = [i for i in range(10) if i not in (idx_a, idx_b)]
        rival_scores = {idx: 100 * (pos + 1) for pos, idx in enumerate(rival_indices)}
        total_score = max(1, score_a + score_b + sum(rival_scores.values()))

        rows: list[dict] = []
        for idx in rival_indices:
            r_win = rival_win_seat == idx
            r_score = 900 if r_win else rival_scores[idx]
            rows.append(
                {
                    "kind": "rival",
                    "seed": seed,
                    "arm": 0,
                    "seat": idx,
                    "genome": "",
                    "win": r_win,
                    "victory": rival_victory if r_win else victory,
                    "turn": turn,
                    "score": r_score,
                    "score_share": r_score / total_score,
                    "alive": True,
                }
            )

        def build_measured(
            idx: int,
            m_win: bool,
            m_alive: bool,
            m_score: int,
            m_finish: float | None,
            m_genome: str,
            m_trace: list[dict] | None,
        ) -> dict:
            if m_trace is None:
                m_trace = [
                    {"turn": 80, "alive": True, "production": 60.0, "cities": 5},
                    {
                        "turn": 100,
                        "alive": m_alive,
                        "production": 120.0 if m_alive else 0.0,
                        "cities": 6 if m_alive else 0,
                    },
                ]
            row: dict = {
                "kind": "game",
                "seed": seed,
                "arm": 0,
                "seat": idx,
                "genome": m_genome,
                "win": m_win,
                "victory": victory,
                "turn": turn,
                "score": m_score,
                "score_share": m_score / total_score,
                "alive": m_alive,
                "cities_lost": 0 if m_alive else 3,
                "cities_taken": 1 if m_win else 0,
                "units_killed": 24,
                "units_lost": 8,
                "capital_held": m_alive,
                "trace": m_trace,
            }
            if m_finish is not None:
                row["finish"] = m_finish
            return row

        measured_pair = [
            build_measured(idx_a, win_a, alive_a, score_a, finish_a, genome_a, seat_a_trace),
            build_measured(idx_b, win_b, alive_b, score_b, finish_b, genome_b, seat_b_trace),
        ]
        if reverse_measured_order:
            measured_pair.reverse()
        rows.extend(measured_pair)
        return rows

    def test_extract_game_records_mixed_board_sees_all_nine_other_seats(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            hdr = _make_header(["g1", "g2"], turns=250)
            # Seed 500: measured seat 8 wins Science at t190 (score 950); co-measured seat 9 loses (score 850).
            # The 8 CPL rival chairs have scores 100..800 and win=False.
            rows_500 = self._make_cpl_ten_seat_rows(
                500,
                seat_a=(8, True, True, 950, None, "10"),
                seat_b=(9, False, True, 850, None, "10"),
                turn=190,
                victory="science",
            )
            # Seed 501: CPL chair 3 wins Culture at t205 (score 900); co-measured seat 9 outscores all chairs (1000)
            # while measured seat 8 is eliminated at t90 (score 400). Emit seat 9 before seat 8 in JSONL.
            rows_501 = self._make_cpl_ten_seat_rows(
                501,
                seat_a=(8, False, False, 400, None, "10"),
                seat_b=(9, False, True, 1000, None, "01"),
                turn=205,
                victory="culture",
                rival_win_seat=3,
                rival_victory="culture",
                seat_a_trace=[
                    {"turn": 80, "alive": True, "production": 45.0, "cities": 4},
                    {"turn": 90, "alive": False, "production": 0.0, "cities": 0},
                    {"turn": 100, "alive": False, "production": 0.0, "cities": 0},
                ],
                reverse_measured_order=True,
            )
            path = _write_jsonl(root / "cpl.jsonl", hdr, rows_500 + rows_501)
            _, records = dgs.extract_game_records(path)
            self.assertEqual(len(records), 4)

            by_key = {(r.seed, r.seat): r for r in records}
            r500_8 = by_key[(500, 8)]
            r500_9 = by_key[(500, 9)]
            # Seat 8's highest opponent score is co-measured seat 9 (850), not CPL chair 7 (800).
            self.assertAlmostEqual(r500_8.metrics["score_ratio"], 950.0 / 850.0)
            self.assertIsNone(r500_8.rival_victory)
            self.assertIsNone(r500_8.rival_win_turn)
            self.assertAlmostEqual(r500_8.metrics["finish_pp"], 100.0)
            self.assertAlmostEqual(r500_8.metrics["turn_margin"], 60.0)

            # Seat 9 sees co-measured seat 8 as the rival winner (Science at t190, score 950) and finishes ahead of 8/9 opponents.
            self.assertAlmostEqual(r500_9.metrics["score_ratio"], 850.0 / 950.0)
            self.assertEqual(r500_9.rival_victory, "science")
            self.assertEqual(r500_9.rival_win_turn, 190)
            self.assertAlmostEqual(r500_9.metrics["turn_margin"], -60.0)
            self.assertAlmostEqual(r500_9.field["rival_science_turn"], 190.0)
            self.assertAlmostEqual(r500_9.metrics["finish_pp"], 100.0 * (8.0 / 9.0))

            r501_8 = by_key[(501, 8)]
            r501_9 = by_key[(501, 9)]
            # Seat 8 sees co-measured seat 9's score (1000) above winning CPL chair 3 (900).
            self.assertAlmostEqual(r501_8.metrics["score_ratio"], 400.0 / 1000.0)
            self.assertEqual(r501_8.rival_victory, "culture")
            self.assertEqual(r501_8.rival_win_turn, 205)
            # Seat 9 sees CPL chair 3's score (900) as highest among the other 9 seats.
            self.assertAlmostEqual(r501_9.metrics["score_ratio"], 1000.0 / 900.0)

            # Direct cluster_records_by_seed verification on single-seat vs out-of-order 2-seat seeds.
            single_only = dgs.cluster_records_by_seed([r500_8])
            self.assertIs(single_only[500], r500_8)
            self.assertEqual(single_only[500].seats, ())

            clustered = dgs.cluster_records_by_seed(records)
            self.assertEqual(sorted(clustered), [500, 501])
            c500 = clustered[500]
            c501 = clustered[501]
            self.assertEqual(c500.seat, -1)
            self.assertEqual([s.seat for s in c500.seats], [8, 9])
            self.assertTrue(c500.win)
            self.assertTrue(c500.alive)
            self.assertAlmostEqual(c500.metrics["win_pp"], 50.0)
            self.assertAlmostEqual(
                c500.metrics["finish_pp"],
                0.5 * (r500_8.metrics["finish_pp"] + r500_9.metrics["finish_pp"]),
            )
            # Out-of-order input [seat 9, seat 8] on seed 501 sorts by seat [8, 9], taking first=seat 8 (genome "10").
            self.assertEqual([s.seat for s in c501.seats], [8, 9])
            self.assertEqual(c501.genome, "10")
            self.assertFalse(c501.win)
            self.assertTrue(c501.alive)
            # Seat 8 died at t90 (no t100 alive sample -> no production_100 in field); seat 9 had production_100=120.0.
            self.assertAlmostEqual(c501.field["alive_100"], 0.5)
            self.assertAlmostEqual(c501.field["production_100"], 120.0)

            # _record_changed boundary checks on multi-seat clusters.
            c501_same = dgs.cluster_records_by_seed([r501_8, r501_9])[501]
            self.assertIs(dgs._record_changed(c501, c501_same), False)

            # Divergence on seat 9 alone (while seat 8 is identical) marks the cluster changed.
            r501_9_alt = dgs.GameRecord(
                **{**r501_9.__dict__, "metrics": {**r501_9.metrics, "score_ratio": 1.25}}
            )
            c501_seat9_changed = dgs.cluster_records_by_seed([r501_8, r501_9_alt])[501]
            self.assertIs(dgs._record_changed(c501, c501_seat9_changed), True)

            # Comparing a 2-seat cluster against a 1-seat record with matching averaged metrics still reports changed.
            synthetic_single = dgs.GameRecord(**{**c501.__dict__, "seat": 8, "seats": ()})
            self.assertIs(dgs._record_changed(c501, synthetic_single), True)
            self.assertIs(dgs._record_changed(synthetic_single, c501), True)

    def test_multi_seat_paired_bundle_foldover_and_block_drift_end_to_end(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            ranking = _fixed_ranking(root)
            prince_map = dgs.parse_prince_ranking(ranking)
            hdr = _make_header(["settle-sooner", "g2", "g3", "g4"], turns=250)

            base_rows: list[dict] = []
            arm_rows: list[dict] = []
            # 10 seeds (1000..1009), 2 measured seats (8 and 9) per seed = 20 measured seats per arm:
            # - Seeds 1000..1002 (3 seeds): arm gains a win on seat 9 (seat 8 unchanged) -> +3 wins_gained
            # - Seed 1003 (1 seed): baseline won on seat 8, arm wins on seat 9 (1 win vs 1 win -> tied win, changed pair!)
            # - Seed 1004 (1 seed): baseline won on seat 9, arm loses both -> +1 wins_lost
            # - Seed 1005 (1 seed): both lose, seat 8 unchanged, seat 9 improves finish/score -> changed pair, tied win
            # - Seeds 1006..1009 (4 seeds): completely identical across both seats -> 4 unchanged pairs
            for s in range(1000, 1010):
                if s <= 1002:
                    base_rows.extend(
                        self._make_cpl_ten_seat_rows(
                            s,
                            seat_a=(8, False, False, 300, 0.2, "0"),
                            seat_b=(9, False, True, 600, 0.6, "0"),
                            turn=195,
                            rival_win_seat=2,
                        )
                    )
                    arm_rows.extend(
                        self._make_cpl_ten_seat_rows(
                            s,
                            seat_a=(8, False, False, 300, 0.2, "1"),
                            seat_b=(9, True, True, 980, 1.0, "1"),
                            turn=180,
                        )
                    )
                elif s == 1003:
                    base_rows.extend(
                        self._make_cpl_ten_seat_rows(
                            s,
                            seat_a=(8, True, True, 960, 1.0, "0"),
                            seat_b=(9, False, True, 500, 0.5, "0"),
                            turn=185,
                        )
                    )
                    arm_rows.extend(
                        self._make_cpl_ten_seat_rows(
                            s,
                            seat_a=(8, False, True, 500, 0.5, "1"),
                            seat_b=(9, True, True, 960, 1.0, "1"),
                            turn=185,
                        )
                    )
                elif s == 1004:
                    base_rows.extend(
                        self._make_cpl_ten_seat_rows(
                            s,
                            seat_a=(8, False, True, 480, 0.4, "0"),
                            seat_b=(9, True, True, 940, 1.0, "0"),
                            turn=188,
                        )
                    )
                    arm_rows.extend(
                        self._make_cpl_ten_seat_rows(
                            s,
                            seat_a=(8, False, True, 480, 0.4, "1"),
                            seat_b=(9, False, True, 620, 0.7, "1"),
                            turn=196,
                            rival_win_seat=2,
                        )
                    )
                elif s == 1005:
                    base_rows.extend(
                        self._make_cpl_ten_seat_rows(
                            s,
                            seat_a=(8, False, True, 500, 0.5, "0"),
                            seat_b=(9, False, True, 520, 0.5, "0"),
                            turn=200,
                            rival_win_seat=2,
                        )
                    )
                    arm_rows.extend(
                        self._make_cpl_ten_seat_rows(
                            s,
                            seat_a=(8, False, True, 500, 0.5, "1"),
                            seat_b=(9, False, True, 760, 0.8, "1"),
                            turn=200,
                            rival_win_seat=2,
                        )
                    )
                else:
                    identical = self._make_cpl_ten_seat_rows(
                        s,
                        seat_a=(8, False, True, 510, 0.5, "0"),
                        seat_b=(9, False, True, 540, 0.6, "0"),
                        turn=200,
                        rival_win_seat=2,
                    )
                    base_rows.extend(identical)
                    arm_rows.extend(identical)

            p_base = _write_jsonl(root / "cpl_base.jsonl", hdr, base_rows)
            p_arm = _write_jsonl(root / "cpl_arm.jsonl", hdr, arm_rows)

            for mode, tag in (("paired", "settle-sooner"), ("bundle", "+settle-sooner")):
                manifest = {
                    "profile": "cpl-stressor-viable",
                    "mode": mode,
                    "games": 10,
                    "start_seed": 1000,
                    "baseline_jsonl": str(p_base),
                    "arms": [
                        {
                            "tag": tag,
                            "jsonl": str(p_arm),
                            "baseline_was_on": False,
                            "replaced_siblings": [],
                        }
                    ],
                }
                rep = dgs.analyze_manifest(manifest, prince_map, bootstrap_samples=150)
                res = rep["results"][0]
                self.assertEqual(res["pairs"], 10)
                self.assertEqual(res["changed_pairs"], 6)
                self.assertAlmostEqual(res["active_share"], 0.60)
                self.assertEqual((res["wins_gained"], res["wins_lost"], res["wins_tied"]), (3, 1, 6))
                self.assertAlmostEqual(res["win_sign_p"], 0.625)

                # Summaries reflect all 20 measured seats (2 seats x 10 seeds), preserving fractional per-seed wins & eliminations.
                self.assertEqual(res["off_summary"]["games"], 20)
                self.assertEqual(res["off_summary"]["wins"], 2)
                self.assertEqual(res["off_summary"]["eliminations"], 3)
                self.assertAlmostEqual(res["off_summary"]["means"]["win_pp"], 10.0)
                self.assertEqual(res["on_summary"]["games"], 20)
                self.assertEqual(res["on_summary"]["wins"], 4)
                self.assertEqual(res["on_summary"]["eliminations"], 3)
                self.assertAlmostEqual(res["on_summary"]["means"]["win_pp"], 20.0)
                self.assertAlmostEqual(res["metrics"]["win_pp"]["mean_off"], 10.0)
                self.assertAlmostEqual(res["metrics"]["win_pp"]["mean_on"], 20.0)
                self.assertAlmostEqual(res["metrics"]["win_pp"]["delta"], 10.0)

            # Multi-block confirmation & block-drift clustering check:
            # Block 1 (seeds 101000..101009): every seed has 1 winning seat (finish 1.0) and 1 losing seat (finish 0.0)
            # -> per-seed cluster win_pp is identically 50.0 (cluster variance 0.0, whereas raw seat variance is huge!).
            b1_base_rows: list[dict] = []
            for s in range(101000, 101010):
                b1_base_rows.extend(
                    self._make_cpl_ten_seat_rows(
                        s,
                        seat_a=(8, True, True, 970, 1.0, "0"),
                        seat_b=(9, False, True, 200, 0.0, "0"),
                        turn=182,
                    )
                )
            p_b1_base = _write_jsonl(root / "cpl_b1_base.jsonl", hdr, b1_base_rows)
            confirm_manifest = {
                "profile": "cpl-stressor-viable",
                "mode": "paired",
                "games": 10,
                "start_seed": 1000,
                "confirm_blocks": 2,
                "block_stride": 100000,
                "confirm_runs": [
                    {
                        "block": 0,
                        "start_seed": 1000,
                        "games": 10,
                        "baseline_jsonl": str(p_base),
                        "arms": [{"tag": "settle-sooner", "jsonl": str(p_arm), "baseline_was_on": False, "replaced_siblings": []}],
                    },
                    {
                        "block": 1,
                        "start_seed": 101000,
                        "games": 10,
                        "baseline_jsonl": str(p_b1_base),
                        "arms": [{"tag": "settle-sooner", "jsonl": str(p_b1_base), "baseline_was_on": False, "replaced_siblings": []}],
                    },
                ],
            }
            rep_confirm = dgs.analyze_manifest(confirm_manifest, prince_map, bootstrap_samples=100)
            self.assertEqual([b["games"] for b in rep_confirm["block_baselines"]], [10, 10])
            md_confirm = dgs.render_markdown(rep_confirm)
            self.assertIn("(seeds `1000..1009`, n=20): win 10.0% (2/20)", md_confirm)
            self.assertIn("(seeds `101000..101009`, n=20): win 50.0% (10/20)", md_confirm)
            drifted_metrics = {d["metric"] for d in rep_confirm["butterfly_bias"]["baseline_block_drift"]}
            self.assertIn("win_pp", drifted_metrics)

            # Cluster-level Welch drift test where unclustered seat variance would mask a real cluster shift:
            # Block A: 10 seeds, each [win_pp=100, win_pp=0] -> cluster mean 50.0, cluster variance 0.0 (seat SD ~51.3).
            # Block B: 9 seeds [40, 40] + 1 seed [42, 42] -> cluster mean 40.2, cluster SE 0.2 -> cluster z=+49.0 >= 2.5,
            # whereas unclustered seat SE is ~11.47 -> unclustered z=+0.85 < 2.5!
            _, b1_recs = dgs.extract_game_records(p_b1_base)
            synth_b: list[dgs.GameRecord] = []
            for idx, s in enumerate(range(202000, 202010)):
                val = 42.0 if idx == 9 else 40.0
                for st in (8, 9):
                    synth_b.append(
                        dgs.GameRecord(
                            seed=s,
                            arm=0,
                            seat=st,
                            genome="0",
                            win=False,
                            alive=True,
                            turn=200,
                            turn_limit=250,
                            victory="science",
                            rival_victory="science",
                            rival_win_turn=200,
                            death_turn=None,
                            metrics={k: val for k in dgs.ALL_METRIC_KEYS},
                        )
                    )
            cluster_drifts = dgs._baseline_block_drift(
                dgs.PROFILES["cpl-stressor-viable"],
                [(0, b1_recs), (1, synth_b)],
            )
            self.assertIn("win_pp", {d["metric"] for d in cluster_drifts})

            # Paired-random foldover & spillover on 2-seat CPL games (6/10 seeds diverged, several only on seat 9).
            pr_manifest = {
                "profile": "cpl-stressor-viable",
                "mode": "paired-random",
                "design": "orthogonal-hadamard-4",
                "games": 10,
                "start_seed": 1000,
                "genes": ["settle-sooner", "g2", "g3", "g4"],
                "baseline_tags": [],
                "blocks": [
                    {
                        "block": 0,
                        "start_seed": 1000,
                        "games": 10,
                        "genome_a": ["settle-sooner", "g2"],
                        "genome_b": ["g3", "g4"],
                        "jsonl_a": str(p_arm),
                        "jsonl_b": str(p_base),
                    }
                ],
            }
            rep_pr = dgs.analyze_manifest(pr_manifest, prince_map, bootstrap_samples=100)
            pr_by_tag = {r["tag"]: r for r in rep_pr["results"]}
            self.assertEqual(pr_by_tag["settle-sooner"]["pairs"], 10)
            self.assertAlmostEqual(pr_by_tag["settle-sooner"]["metrics"]["win_pp"]["delta"], 10.0)
            self.assertEqual(pr_by_tag["settle-sooner"]["on_summary"]["games"], 20)
            self.assertEqual(rep_pr["foldover_spillover"]["foldover_pairs"], 10)
            self.assertEqual(rep_pr["foldover_spillover"]["foldover_diverged_pairs"], 6)

    def test_cpl_stressor_profiles_cli_and_dry_run(self) -> None:
        buf_prof = io.StringIO()
        with contextlib.redirect_stdout(buf_prof):
            self.assertEqual(dgs.main(["profiles"]), 0)
        for name in ("cpl-stressor-viable", "cpl-stressor-science", "cpl-stressor-whole"):
            self.assertIn(name, buf_prof.getvalue())

        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            stub_bin = root / "gene_screen"
            stub_bin.write_text("#!/bin/sh\nexit 0\n", encoding="utf-8")
            stub_bin.chmod(0o755)
            for profile_name, expected_mix in (
                ("cpl-stressor-viable", "--target-mix science,culture,domination,production,civvis"),
                ("cpl-stressor-science", "--target-mix science"),
                ("cpl-stressor-whole", None),
            ):
                with self.subTest(profile=profile_name):
                    buf = io.StringIO()
                    with contextlib.redirect_stdout(buf):
                        rc = dgs.main([
                            "run",
                            "--profile", profile_name,
                            "--mode", "paired",
                            "--genes", "settle-sooner",
                            "--games", "8",
                            "--binary", str(stub_bin),
                            "--dry-run",
                        ])
                    self.assertEqual(rc, 0)
                    out = buf.getvalue()
                    self.assertIn(f"DRY RUN: profile={profile_name} mode=paired (2 command(s))", out)
                    self.assertIn("--table-mix cpl:100 --cpl-unstack --cpl-refuse both --cpl-seconds-per-order 3 --cpl-raiders 2 --cpl-ffa 6 --turns 250", out)
                    self.assertIn("--deployment-genome --live-genome", out)
                    if expected_mix is not None:
                        self.assertIn(expected_mix, out)
                    else:
                        self.assertNotIn("--target-mix", out)


if __name__ == "__main__":
    unittest.main()

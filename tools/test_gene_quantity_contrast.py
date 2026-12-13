#!/usr/bin/env python3
"""The quantity contrast has to be the screen's own estimator, not a second one.

The whole argument for reading `techs` off a screen's rows is that the same
arithmetic, run on `win`, reproduces what `gene_screen --analyze` prints. If it
did not, a tech reading would be a number from a tool nobody has checked.
"""

from __future__ import annotations

from contextlib import redirect_stdout
import io
import json
import math
import sys
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

sys.path.insert(0, str(Path(__file__).resolve().parent))

import gene_quantity_contrast as contrast  # noqa: E402

GENES = ["alpha", "beta", "gamma"]


def rows(spec):
    """A screen file from (pair, seat, genome, techs-arm0, techs-arm1) tuples."""
    out = [json.dumps({"kind": "header", "genes": GENES})]
    for pair, seat, genome, first, second in spec:
        flipped = "".join("1" if bit == "0" else "0" for bit in genome)
        for arm, genes_on, techs in ((0, genome, first), (1, flipped, second)):
            out.append(
                json.dumps(
                    {
                        "kind": "game",
                        "pair": pair,
                        "arm": arm,
                        "seed": 1000 + pair,
                        "seat": seat,
                        "genome": genes_on,
                        "techs": techs,
                        "win": techs > 50,
                    }
                )
            )
    return "\n".join(out) + "\n"


class QuantityContrast(unittest.TestCase):
    def analyse(self, spec, metric="techs", gene="alpha"):
        with TemporaryDirectory() as tmp:
            path = Path(tmp) / "run.jsonl"
            path.write_text(rows(spec))
            genes, game_rows = contrast.read([path])
            pairs = contrast.seat_pairs(game_rows)
            return contrast.contrast(pairs, genes, metric, gene)

    def test_a_clean_two_tech_edge_is_read_back_as_two(self):
        # `alpha` on in arm 0 of every pair, and arm 0 ends two techs ahead.
        spec = [(p, 0, "100", 52, 50) for p in range(6)]
        mean, se, z, clusters = self.analyse(spec)
        # The estimate is per unit of the +/-1 coding, so on-minus-off is twice
        # it: the two techs the fixture actually put there.
        self.assertAlmostEqual(2 * mean, 2.0)
        self.assertEqual(clusters, 6)
        self.assertEqual(se, 0.0)

    def test_the_sign_follows_the_genome_and_not_the_arm(self):
        # Same two-tech edge, but half the pairs carry `alpha` in arm 1
        # instead — and the edge follows the gene, so in those pairs it is arm
        # 1 that ends ahead. A reader that keyed off the arm rather than the
        # genome would cancel these to exactly zero.
        spec = [
            (p, 0, "100", 52, 50) if p % 2 == 0 else (p, 0, "011", 50, 52)
            for p in range(6)
        ]
        mean, _se, _z, _clusters = self.analyse(spec)
        self.assertAlmostEqual(2 * mean, 2.0)

    def test_a_gene_that_does_nothing_reads_zero(self):
        mean, _se, _z, _clusters = self.analyse(
            [(p, 0, "100", 50, 50) for p in range(6)], gene="beta"
        )
        self.assertAlmostEqual(mean, 0.0)

    def test_seats_of_one_game_are_one_cluster(self):
        # An all-seats run puts six seats of the same game in one pair; they
        # are not six independent observations and must not be counted so.
        spec = [(0, seat, "100", 52, 50) for seat in range(6)]
        spec += [(1, seat, "100", 52, 50) for seat in range(6)]
        _mean, _se, _z, clusters = self.analyse(spec)
        self.assertEqual(clusters, 2)

    def test_win_is_read_as_a_number_so_the_estimator_can_be_checked(self):
        # Arm 0 wins every pair, arm 1 never does: a 100-point on-minus-off
        # difference, which is what a screen would print as +100.0 pp.
        spec = [(p, 0, "100", 60, 40) for p in range(4)]
        mean, _se, _z, _clusters = self.analyse(spec, metric="win")
        self.assertAlmostEqual(2 * mean * 100, 100.0)

    def test_pooling_runs_that_screened_different_genes_is_refused(self):
        with TemporaryDirectory() as tmp:
            first = Path(tmp) / "a.jsonl"
            second = Path(tmp) / "b.jsonl"
            first.write_text(rows([(0, 0, "100", 52, 50)]))
            second.write_text(
                json.dumps({"kind": "header", "genes": ["alpha", "delta"]}) + "\n"
            )
            with self.assertRaises(SystemExit):
                contrast.read([first, second])

    def test_an_incomplete_pair_is_dropped_rather_than_half_counted(self):
        with TemporaryDirectory() as tmp:
            path = Path(tmp) / "run.jsonl"
            text = rows([(0, 0, "100", 52, 50), (1, 0, "100", 52, 50)])
            # Drop the last line: pair 1 now has arm 0 and no arm 1.
            path.write_text("\n".join(text.splitlines()[:-1]) + "\n")
            _genes, game_rows = contrast.read([path])
            self.assertEqual(len(contrast.seat_pairs(game_rows)), 1)



class AppendedGenes(unittest.TestCase):
    """A long run's file can carry more than one header.

    `gene_screen` writes one per window, so rebuilding the binary mid-run to
    add a gene makes every later window announce a longer list. The first draft
    of the reader refused the whole file and threw away 480 good rows over an
    append.
    """

    def write(self, tmp, blocks):
        path = Path(tmp) / "run.jsonl"
        path.write_text("\n".join(blocks) + "\n")
        return path

    def test_a_gene_appended_mid_run_does_not_discard_the_earlier_windows(self):
        early = json.dumps({"kind": "header", "genes": ["alpha", "beta"]})
        late = json.dumps({"kind": "header", "genes": ["alpha", "beta", "gamma"]})

        def game(pair, arm, genome, techs):
            return json.dumps(
                {
                    "kind": "game",
                    "pair": pair,
                    "arm": arm,
                    "seed": 500 + pair,
                    "seat": 0,
                    "genome": genome,
                    "techs": techs,
                }
            )

        blocks = [early]
        # Two pairs written before `gamma` existed: alpha on in arm 0, +2 techs.
        for pair in (0, 1):
            blocks += [game(pair, 0, "10", 52), game(pair, 1, "01", 50)]
        blocks.append(late)
        # Two more after the append, same alpha edge, now with a third bit.
        for pair in (2, 3):
            blocks += [game(pair, 0, "100", 52), game(pair, 1, "011", 50)]

        with TemporaryDirectory() as tmp:
            path = self.write(tmp, blocks)
            genes, rows = contrast.read([path])
            self.assertEqual(genes, ["alpha", "beta", "gamma"])
            pairs = contrast.seat_pairs(rows)
            self.assertEqual(len(pairs), 4, "no window is discarded")

            # `alpha` is in every header, so all four pairs carry its edge.
            mean, _se, _z, clusters = contrast.contrast(pairs, genes, "techs", "alpha")
            self.assertAlmostEqual(2 * mean, 2.0)
            self.assertEqual(clusters, 4)

            # `gamma` exists in only the later windows and must be read from
            # them alone — never off a two-bit genome that has no such column.
            got = contrast.contrast(pairs, genes, "techs", "gamma")
            self.assertEqual(got[3], 2, "only the windows that screened it")

    def test_a_reordered_gene_list_is_still_refused(self):
        with TemporaryDirectory() as tmp:
            path = self.write(
                tmp,
                [
                    json.dumps({"kind": "header", "genes": ["alpha", "beta"]}),
                    json.dumps({"kind": "header", "genes": ["beta", "alpha"]}),
                ],
            )
            with self.assertRaises(SystemExit):
                contrast.read([path])


class IndependentDraws(unittest.TestCase):
    header = {"kind": "header", "design": "independent", "genes": GENES,
              "screened": ["alpha", "beta"], "prior": [0.25, 0.75, 0.0]}

    @staticmethod
    def seats():
        # Both seats see the same map shock, 4 * seed. Only the difference
        # within the game contributes to the uncertainty in this fixture.
        return [
            {"kind": "game", "seed": seed, "seat": seat, "genome": ("101", "000")[seat],
             "techs": 40 + 4 * seed + (seed if seat == 0 else 0),
             "player_target": "score" if seed % 2 else "religion",
             "victory": "science", "victories_off": ["diplomatic"] if seed % 2 else [],
             "win": seat == 0, "victory_portfolio": {"trace": [seed]}}
            for seed in range(1, 7) for seat in range(2)
        ]

    def write(self, *records):
        tmp = TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        path = Path(tmp.name) / "seats.jsonl"
        path.write_text("\n".join(json.dumps(row) for row in records) + "\n")
        return path

    def test_interleaved_workers_and_seats_use_game_clustered_errors(self):
        rows = self.seats()
        path = self.write(self.header, *rows[::2], dict(self.header, start_seed=9),
                          {"kind": "rival"}, *rows[1::2])
        genes, measured = contrast.read([path], metric="techs")
        self.assertEqual(genes, GENES)
        self.assertNotIn("victory_portfolio", measured[0])
        games = contrast.independent_games(measured, "techs")
        delta, se, on, off = contrast.independent_contrast(games, 0)
        self.assertEqual((delta, on, off), (3.5, 6, 6))
        self.assertAlmostEqual(se, math.sqrt(3.5 / 6))
        self.assertIsNone(contrast.independent_contrast(games, 1))

    def test_lobby_filters_use_assigned_target_and_dealt_mask(self):
        path = self.write(self.header, *self.seats())
        _, measured = contrast.read([path], metric="techs")
        games = contrast.independent_games(measured, "techs", target="religious", mask="none")
        self.assertEqual(len(games), 3)
        # Fewer than 12 seats leaves the effect visible without a fitted error.
        self.assertEqual(contrast.independent_contrast(games, 0), (4, math.inf, 3, 3))
        with self.assertRaisesRegex(SystemExit, "no measured"):
            contrast.independent_games(measured, "techs", target="science")
        output = io.StringIO()
        with redirect_stdout(output):
            contrast.main([str(path), "--metric", "win", "--self-test",
                           "--mask", "diplomatic", "--target", "score"])
        self.assertIn("3 games · 6 measured seats", output.getvalue())
        self.assertIn("100.000", output.getvalue())
        self.assertIn("alpha", output.getvalue())
        self.assertNotIn("gamma", output.getvalue())

    def test_cluster_variance_and_floor_allow_unequal_arm_sizes(self):
        games = [[("1", 1.0), ("1", 0.0), ("0", 0.0)] for _ in range(6)]
        self.assertEqual(contrast.independent_contrast(games, 0), (0.5, 0.25, 12, 6))
        # A continuous metric with the same per-game means has no binary floor.
        games[0][0] = ("1", 0.75)
        games[0][1] = ("1", 0.25)
        self.assertEqual(contrast.independent_contrast(games, 0), (0.5, 0.0, 12, 6))

    def test_shared_game_shock_cancels_in_the_interaction(self):
        # In each game alpha gains i plus three with beta, i without it.
        # Both marginal errors are positive. Their difference is exact.
        games = [
            [("11", i + 3), ("01", 0), ("10", i), ("00", 0)]
            for i in range(1, 7)
        ]
        (met, missing), gap = contrast.conditional_contrast(games, 0, [[1]])
        self.assertEqual(met[:2], (6, 12))
        self.assertEqual(missing[:2], (6, 12))
        self.assertEqual(met[2][0], 6.5)
        self.assertEqual(missing[2][0], 3.5)
        self.assertGreater(met[2][1], 0)
        self.assertEqual(met[2][1], missing[2][1])
        self.assertEqual(gap, (3.0, 0.0))

    def test_game_with_only_one_group_still_contributes_to_joint_error(self):
        games = [[("11", i), ("01", 0)] for i in range(1, 7)]
        games.extend([[("10", 2 * i), ("00", 0)] for i in range(1, 7)])
        (met, missing), (delta, se) = contrast.conditional_contrast(games, 0, [[1]])
        self.assertEqual(met[2], contrast.independent_contrast(games[:6], 0))
        self.assertEqual(missing[2], contrast.independent_contrast(games[6:], 0))
        self.assertEqual(delta, -3.5)
        self.assertAlmostEqual(se, math.sqrt((17.5 + 70) / 36 * 12 / 11))

    def test_one_version_from_each_required_group_on_the_same_seat(self):
        header = dict(self.header, genes=["alpha", "beta", "beta-2", "gamma"],
                      families=[["beta", "beta-2"]], screened=["alpha", "beta", "beta-2", "gamma"],
                      prior=[0.25, 0.25, 0.25, 0.75])
        games = [
            dict(kind="game", seed=i, seat=j, genome=bits, techs=10 + plus,
                 player_target="score" if j < 5 else "culture", victories_off=["diplomatic"])
            for i in range(6)
            for j, (bits, plus) in enumerate([
                ("1101", 4), ("0011", 0), ("1100", 1), ("0001", 0), ("1001", 1), ("0011", 80),
            ])
        ]
        path = self.write(header, *games[:10], dict(header, start_seed=2), *games[10:])
        output = io.StringIO()
        with redirect_stdout(output):
            contrast.main([str(path), "--genes", "alpha", "--requires", "beta,beta-2",
                           "--requires", "gamma", "--target", "score", "--mask", "diplomatic"])
        text = output.getvalue()
        self.assertIn("6 games · 12 seats · 6 on · 6 off · +4.000000", text)
        self.assertIn("6 games · 18 seats · 12 on · 6 off · +1.000000", text)
        self.assertIn("Interaction (met minus missing) · +3.000000 · SE 0.000000", text)

    def test_absent_arms_and_binary_cells_do_not_invent_interaction_precision(self):
        games = [[("11", 1), ("01", 0), ("10", i % 2), ("00", 1 - i % 2)] for i in range(6)]
        _, gap = contrast.conditional_contrast(games, 0, [[1]])
        self.assertEqual(gap, (1.0, math.inf))
        groups, gap = contrast.conditional_contrast([g[:3] for g in games], 0, [[1]])
        self.assertEqual(groups[1], (6, 6, None))
        self.assertIsNone(gap)
        _, gap = contrast.conditional_contrast(games[:3], 0, [[1]])
        self.assertTrue(math.isinf(gap[1]))

    def test_reject_unknown_gates_and_ambiguous_treatment_groups(self):
        path = self.write(dict(self.header, families=[["beta", "gamma"]]), *self.seats())
        for gene, requires, reason in [
            ("alpha", "wrong", "unknown prerequisite"), ("alpha", "beta,", "unknown prerequisite"),
            ("alpha,beta", "gamma", "one screened"), ("gamma", "alpha", "one screened"),
            ("alpha", "alpha", "own prerequisite"), ("beta", "alpha", "unversioned"),
        ]:
            with self.subTest(gene=gene, requires=requires), self.assertRaisesRegex(SystemExit, reason):
                contrast.main([str(path), "--genes", gene, "--requires", requires])

    def test_a_repeated_seat_is_not_another_observation(self):
        path = self.write(self.header, *self.seats())
        with self.assertRaisesRegex(SystemExit, "duplicate"):
            contrast.main([str(path), str(path)])

    def test_inconsistent_or_unusable_observations_are_refused(self):
        a, b = self.seats()[:2]
        for change in [{"victories_off": []}, {"genome": "01"}, {"genome": "1x1"},
                       {"techs": None}, {"techs": float("nan")}]:
            with self.subTest(change=change):
                path = self.write(self.header, a, dict(b, **change))
                with self.assertRaises(SystemExit):
                    contrast.main([str(path)])

    def test_cannot_pool_different_designs_setups_or_draw_rates(self):
        for change in [{"design": "foldover"}, {"prior": [0.5, 0.5, 0.0]},
                       {"speed": "epic"}, {"genes": ["beta", "alpha", "gamma"]}]:
            with self.subTest(change=change):
                path = self.write(self.header, *self.seats(), dict(self.header, **change))
                with self.assertRaises(SystemExit):
                    contrast.read([path])


if __name__ == "__main__":
    unittest.main()
